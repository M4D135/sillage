//! Décodage par la puce vidéo du Mac ou de l’Apple TV, à travers VideoToolbox.
//!
//! Chaque appel rend son image avant de revenir. Les images restent dans la
//! mémoire du système et sont lues sur place. Au premier refus ou à la première
//! erreur, le décodeur Rust relit les accès gardés depuis le dernier point
//! d’entrée et prend la suite. Aucune image ne manque ni ne se répète.
#![allow(unsafe_code)]
use crate::video::{Picture, Range, Video, admit_avc, admit_hevc, hvcc, take_nal};
use anyhow::{Context, Result, anyhow, ensure};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, PoisonError};

/// Accès compressés gardés pour le décodeur de relais.
const KEPT_BYTES: usize = 64 << 20;

type Ref = *const c_void;
type Status = i32;

/// CMTime, passé par valeur au rappel.
#[repr(C)]
#[derive(Clone, Copy)]
struct Time {
    value: i64,
    scale: i32,
    flags: u32,
    epoch: i64,
}

type Callback = unsafe extern "C" fn(*mut c_void, *mut c_void, Status, u32, Ref, Time, Time);

#[repr(C)]
struct Output {
    callback: Callback,
    context: *const c_void,
}

/// Structures du système dont seule l’adresse sert.
#[repr(C)]
struct Opaque([u8; 0]);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: Ref;
    static kCFTypeDictionaryKeyCallBacks: Opaque;
    static kCFTypeDictionaryValueCallBacks: Opaque;
    fn CFRetain(object: Ref) -> Ref;
    fn CFRelease(object: Ref);
    fn CFNumberCreate(allocator: Ref, kind: isize, value: *const c_void) -> Ref;
    fn CFDictionaryCreate(
        allocator: Ref,
        keys: *const Ref,
        values: *const Ref,
        count: isize,
        key_calls: *const Opaque,
        value_calls: *const Opaque,
    ) -> Ref;
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMVideoFormatDescriptionCreateFromH264ParameterSets(
        allocator: Ref,
        count: usize,
        sets: *const *const u8,
        sizes: *const usize,
        prefix: i32,
        out: *mut Ref,
    ) -> Status;
    fn CMVideoFormatDescriptionCreateFromHEVCParameterSets(
        allocator: Ref,
        count: usize,
        sets: *const *const u8,
        sizes: *const usize,
        prefix: i32,
        extensions: Ref,
        out: *mut Ref,
    ) -> Status;
    fn CMBlockBufferCreateWithMemoryBlock(
        allocator: Ref,
        memory: *mut c_void,
        length: usize,
        block_allocator: Ref,
        source: *const c_void,
        offset: usize,
        size: usize,
        flags: u32,
        out: *mut Ref,
    ) -> Status;
    fn CMBlockBufferReplaceDataBytes(
        source: *const c_void,
        block: Ref,
        offset: usize,
        size: usize,
    ) -> Status;
    fn CMSampleBufferCreateReady(
        allocator: Ref,
        block: Ref,
        format: Ref,
        samples: isize,
        timings: isize,
        timing: *const c_void,
        sizes: isize,
        size: *const usize,
        out: *mut Ref,
    ) -> Status;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: Ref;
    fn CVPixelBufferGetPixelFormatType(image: Ref) -> u32;
    fn CVPixelBufferGetWidth(image: Ref) -> usize;
    fn CVPixelBufferGetHeight(image: Ref) -> usize;
    fn CVPixelBufferGetPlaneCount(image: Ref) -> usize;
    fn CVPixelBufferLockBaseAddress(image: Ref, flags: u64) -> Status;
    fn CVPixelBufferUnlockBaseAddress(image: Ref, flags: u64) -> Status;
    fn CVPixelBufferGetBaseAddressOfPlane(image: Ref, plane: usize) -> *const u8;
    fn CVPixelBufferGetBytesPerRowOfPlane(image: Ref, plane: usize) -> usize;
    fn CVPixelBufferGetHeightOfPlane(image: Ref, plane: usize) -> usize;
}

#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    static kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder: Ref;
    fn VTIsHardwareDecodeSupported(codec: u32) -> u8;
    fn VTDecompressionSessionCreate(
        allocator: Ref,
        format: Ref,
        decoder: Ref,
        images: Ref,
        output: *const Output,
        out: *mut Ref,
    ) -> Status;
    fn VTDecompressionSessionDecodeFrame(
        session: Ref,
        sample: Ref,
        flags: u32,
        frame: *mut c_void,
        info: *mut u32,
    ) -> Status;
    fn VTDecompressionSessionInvalidate(session: Ref);
}

/// Objet du système dont cette valeur détient une référence.
struct Object(Ref);

// SAFETY: les objets du système comptent leurs références de façon atomique et
// ne sont liés à aucun fil. Chacun n’est employé que par son détenteur.
unsafe impl Send for Object {}

impl Object {
    /// Reçoit le résultat d’une fonction de création.
    fn created(status: Status, object: Ref, what: &'static str) -> Result<Self> {
        ensure!(status == 0 && !object.is_null(), "{what}, erreur {status}");
        Ok(Self(object))
    }

    /// Dictionnaire d’une seule entrée, dont le système garde la valeur.
    fn single(key: Ref, value: Ref) -> Result<Self> {
        // SAFETY: une clé et une valeur du système, valides pendant l’appel,
        // avec les fonctions de rétention des objets CoreFoundation.
        let object = unsafe {
            CFDictionaryCreate(
                null(),
                &key,
                &value,
                1,
                &raw const kCFTypeDictionaryKeyCallBacks,
                &raw const kCFTypeDictionaryValueCallBacks,
            )
        };
        Self::created(0, object, "Réglage vidéo")
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: cette valeur détient une référence, rendue une seule fois.
        unsafe { CFRelease(self.0) }
    }
}

/// Image décodée, luminance puis chrominances entrelacées, hors de la mémoire
/// du programme. Le système réemploie sa place à l’abandon de cette valeur.
pub(crate) struct Buffer(Object);

// SAFETY: une image du système se transmet et se lit de plusieurs fils. Le
// verrou de lecture compte ses utilisateurs et rien ici n’écrit dedans.
unsafe impl Send for Buffer {}
// SAFETY: même justification, les accès partagés sont des lectures.
unsafe impl Sync for Buffer {}

/// Lignes d’un plan et leur pas en octets.
#[derive(Clone, Copy)]
pub(crate) struct Plane<'a> {
    data: &'a [u8],
    stride: usize,
}

impl<'a> Plane<'a> {
    pub fn row(&self, y: usize, width: usize) -> &'a [u8] {
        &self.data[y * self.stride..][..width]
    }
}

impl Buffer {
    pub(crate) fn pixel_buffer(&self) -> *const c_void {
        self.0.0
    }

    /// Prête la luminance et les chrominances d’une image de `w` sur `h`.
    pub fn read<T>(
        &self,
        w: usize,
        h: usize,
        work: impl FnOnce(Plane<'_>, Plane<'_>) -> T,
    ) -> Result<T> {
        const READ_ONLY: u64 = 1;
        struct Lock(Ref);
        impl Drop for Lock {
            fn drop(&mut self) {
                // SAFETY: rend le verrou pris ci-dessous, avec le même mode.
                unsafe { CVPixelBufferUnlockBaseAddress(self.0, READ_ONLY) };
            }
        }
        let image = self.0.0;
        // SAFETY: l’image reste détenue par `self` pendant toute la lecture.
        let status = unsafe { CVPixelBufferLockBaseAddress(image, READ_ONLY) };
        ensure!(status == 0, "Image du système illisible, erreur {status}");
        let _lock = Lock(image);
        let plane = |index, width: usize, lines: usize| -> Result<Plane<'_>> {
            // SAFETY: l’image est verrouillée et possède deux plans, contrôlés
            // à sa réception.
            let (base, stride, height) = unsafe {
                (
                    CVPixelBufferGetBaseAddressOfPlane(image, index),
                    CVPixelBufferGetBytesPerRowOfPlane(image, index),
                    CVPixelBufferGetHeightOfPlane(image, index),
                )
            };
            ensure!(
                !base.is_null() && stride >= width && height >= lines && lines > 0,
                "Plan du système incomplet"
            );
            // SAFETY: le plan compte au moins `lines` lignes de `stride` octets.
            // Seuls les octets utiles de la dernière sont empruntés, tant que
            // le verrou est tenu.
            let data = unsafe { std::slice::from_raw_parts(base, stride * (lines - 1) + width) };
            Ok(Plane { data, stride })
        };
        let cw = w.div_ceil(2) * 2;
        Ok(work(plane(0, w, h)?, plane(1, cw, h.div_ceil(2))?))
    }
}

/// Dernière image rendue par le système, avec son état.
#[derive(Default)]
struct Slot {
    status: Status,
    image: Option<Buffer>,
}

unsafe extern "C" fn receive(
    context: *mut c_void,
    _: *mut c_void,
    status: Status,
    _: u32,
    image: Ref,
    _: Time,
    _: Time,
) {
    // SAFETY: le contexte est l’adresse du `Slot` de la session, qui lui
    // survit. Une image reçue est retenue avant la fin du rappel.
    unsafe {
        let slot = &*context.cast::<Mutex<Slot>>();
        let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
        slot.status = status;
        slot.image = (!image.is_null()).then(|| Buffer(Object(CFRetain(image))));
    }
}

/// Ce que les paramètres annoncent de chaque image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shape {
    pub width: usize,
    pub height: usize,
    /// Images à attendre pour retrouver l’ordre de présentation.
    pub depth: usize,
}

struct Session {
    session: Object,
    format: Object,
    slot: Box<Mutex<Slot>>,
    shape: Shape,
    pixels: u32,
}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: session valide, sans décodage en cours. Aucun rappel ne
        // suit l’invalidation, `slot` peut donc disparaître.
        unsafe { VTDecompressionSessionInvalidate(self.session.0) };
    }
}

/// Le système annonce le codec. La session valide ensuite le profil et les dimensions.
pub(crate) fn available(hevc: bool) -> bool {
    let codec = u32::from_be_bytes(*if hevc { b"hvc1" } else { b"avc1" });
    // SAFETY: simple question au système.
    unsafe { VTIsHardwareDecodeSupported(codec) != 0 }
}

impl Session {
    fn new(hevc: bool, sets: &[Vec<u8>], shape: Shape, full: bool) -> Result<Self> {
        ensure!(available(hevc), "Pas de puce vidéo pour ce codec");
        let pointers: Vec<_> = sets.iter().map(|s| s.as_ptr()).collect();
        let sizes: Vec<_> = sets.iter().map(Vec::len).collect();
        let mut format = null();
        // SAFETY: les deux tableaux décrivent les `sets`, vivants pendant
        // l’appel, qui les copie.
        let status = unsafe {
            if hevc {
                CMVideoFormatDescriptionCreateFromHEVCParameterSets(
                    null(),
                    sets.len(),
                    pointers.as_ptr(),
                    sizes.as_ptr(),
                    4,
                    null(),
                    &mut format,
                )
            } else {
                CMVideoFormatDescriptionCreateFromH264ParameterSets(
                    null(),
                    sets.len(),
                    pointers.as_ptr(),
                    sizes.as_ptr(),
                    4,
                    &mut format,
                )
            }
        };
        let format = Object::created(status, format, "Paramètres vidéo")?;
        // Même échelle que le flux, donc aucune conversion par le système.
        let pixels = u32::from_be_bytes(*if full { b"420f" } else { b"420v" });
        let slot = Box::<Mutex<Slot>>::default();
        let mut session = null();
        // SAFETY: les objets créés ici vivent jusqu’à la fin de l’appel, le
        // système retient ceux qu’il garde. Le contexte du rappel est l’adresse
        // stable de `slot`, libérée après l’invalidation de la session. Le type
        // 3 est un entier signé de 32 bits.
        let status = unsafe {
            let kind = pixels as i32;
            let kind = Object::created(
                0,
                CFNumberCreate(null(), 3, (&raw const kind).cast()),
                "Réglage vidéo",
            )?;
            let images = Object::single(kCVPixelBufferPixelFormatTypeKey, kind.0)?;
            let decoder = Object::single(
                kVTVideoDecoderSpecification_RequireHardwareAcceleratedVideoDecoder,
                kCFBooleanTrue,
            )?;
            let output = Output {
                callback: receive,
                context: (&raw const *slot).cast(),
            };
            VTDecompressionSessionCreate(
                null(),
                format.0,
                decoder.0,
                images.0,
                &output,
                &mut session,
            )
        };
        Ok(Self {
            session: Object::created(status, session, "Puce vidéo indisponible")?,
            format,
            slot,
            shape,
            pixels,
        })
    }

    /// Décode un accès, préfixes de quatre octets compris.
    fn decode(&mut self, data: &[u8]) -> Result<Buffer> {
        let mut block = null();
        // SAFETY: le système alloue lui-même le bloc, à la taille demandée.
        let status = unsafe {
            CMBlockBufferCreateWithMemoryBlock(
                null(),
                null_mut(),
                data.len(),
                null(),
                null(),
                0,
                data.len(),
                1,
                &mut block,
            )
        };
        let block = Object::created(status, block, "Bloc vidéo")?;
        // SAFETY: copie `data` dans ce bloc de même taille, déjà alloué.
        let status =
            unsafe { CMBlockBufferReplaceDataBytes(data.as_ptr().cast(), block.0, 0, data.len()) };
        ensure!(status == 0, "Bloc vidéo, erreur {status}");
        let (mut sample, size) = (null(), data.len());
        // SAFETY: un seul échantillon, de la taille du bloc, sans horaire.
        let status = unsafe {
            CMSampleBufferCreateReady(
                null(),
                block.0,
                self.format.0,
                1,
                0,
                null(),
                1,
                &size,
                &mut sample,
            )
        };
        let sample = Object::created(status, sample, "Accès vidéo")?;
        // SAFETY: sans décodage différé, le rappel précède le retour. Aucun
        // autre appel n’utilise la session, empruntée exclusivement.
        let status = unsafe {
            VTDecompressionSessionDecodeFrame(self.session.0, sample.0, 0, null_mut(), null_mut())
        };
        let slot = std::mem::take(&mut *self.slot.lock().unwrap_or_else(PoisonError::into_inner));
        ensure!(
            status == 0 && slot.status == 0,
            "Décodage par la puce, erreur {}",
            if status == 0 { slot.status } else { status }
        );
        // Chaque accès admis porte une image à montrer.
        let Buffer(image) = slot.image.context("Image écartée par la puce")?;
        // SAFETY: lit les caractéristiques d’une image détenue.
        let (kind, planes, size) = unsafe {
            (
                CVPixelBufferGetPixelFormatType(image.0),
                CVPixelBufferGetPlaneCount(image.0),
                (
                    CVPixelBufferGetWidth(image.0),
                    CVPixelBufferGetHeight(image.0),
                ),
            )
        };
        ensure!(
            kind == self.pixels && planes == 2 && size == (self.shape.width, self.shape.height),
            "Image inattendue de la puce, {} × {}",
            size.0,
            size.1
        );
        Ok(Buffer(image))
    }
}

/// Place d’un accès dans le flux.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    /// Dépend des images précédentes.
    None,
    /// Point d’entrée dont les suivantes peuvent dépendre du groupe précédent.
    Open,
    /// Point d’entrée sans lien avec ce qui précède.
    Closed,
}

/// Contenu utile d’un accès.
struct Access<'a> {
    sets: Vec<&'a [u8]>,
    images: std::borrow::Cow<'a, [u8]>,
    entry: Entry,
    /// Image d’un groupe ouvert, illisible sans le groupe précédent.
    leading: bool,
    /// Image d’entrée BLA, qui coupe le lien avec le groupe précédent.
    broken: bool,
    /// Le groupe suivant repart de zéro.
    last: bool,
}

impl<'a> Access<'a> {
    fn read(hevc: bool, prefix: usize, mut data: &'a [u8]) -> Result<Self> {
        let mut access = Self {
            sets: Vec::new(),
            images: std::borrow::Cow::Borrowed(&[]),
            entry: Entry::None,
            leading: false,
            broken: false,
            last: false,
        };
        let source = data;
        let mut begin = 0;
        let mut starts = 0;
        while !data.is_empty() {
            let at = source.len() - data.len();
            let nal = if prefix > 0 {
                take_nal(&mut data, prefix)?
            } else {
                let Some(nal) = next_annex_b(&mut data) else {
                    break;
                };
                nal
            };
            let Some(&head) = nal.first() else { continue };
            // Les couches d’extension ne concernent pas l’image de base.
            if hevc && (nal.len() < 3 || head & 1 != 0 || nal[1] >> 3 != 0) {
                continue;
            }
            let kind = if hevc { head >> 1 & 63 } else { head & 31 };
            match (hevc, kind) {
                (true, 32..=34) | (false, 7 | 8) => access.sets.push(nal),
                (true, 0..=31) | (false, 1..=5) => {
                    ensure!(hevc || matches!(kind, 1 | 5), "AVC partitionné");
                    // Une image commence par sa première tranche, dont le
                    // premier bit utile vaut un.
                    let first = nal.get(if hevc { 2 } else { 1 }).copied().unwrap_or(0);
                    starts += usize::from(first & 0x80 != 0);
                    if access.images.is_empty() {
                        access.entry = match (hevc, kind) {
                            (true, 21) => Entry::Open,
                            (true, 16..=20) | (false, 5) => Entry::Closed,
                            _ => Entry::None,
                        };
                        access.leading = hevc && matches!(kind, 8 | 9);
                        access.broken = hevc && matches!(kind, 16..=18);
                    }
                    // VideoToolbox attend des longueurs sur quatre octets. Quand
                    // le conteneur les fournit déjà, emprunter les tranches
                    // consécutives, sans les en-têtes ou métadonnées voisins.
                    if access.images.is_empty() {
                        begin = at;
                    }
                    if prefix == 4
                        && matches!(access.images, std::borrow::Cow::Borrowed(_))
                        && access.images.len() == at - begin
                    {
                        access.images =
                            std::borrow::Cow::Borrowed(&source[begin..source.len() - data.len()]);
                    } else {
                        let bytes = access.images.to_mut();
                        bytes.reserve(4 + nal.len());
                        bytes.extend_from_slice(&u32::try_from(nal.len())?.to_be_bytes());
                        bytes.extend_from_slice(nal);
                    }
                }
                (true, 36 | 37) => access.last = true,
                _ => {}
            }
        }
        ensure!(starts == 1, "Accès de {starts} images");
        Ok(access)
    }
}

/// Détache le premier NAL d’un accès Annex B, sans son bourrage final.
fn next_annex_b<'a>(data: &mut &'a [u8]) -> Option<&'a [u8]> {
    let mark = |b: &[u8]| {
        // Sauter de trois en trois tant qu’aucun octet ne peut finir une marque.
        let mut i = 2;
        while let Some(&byte) = b.get(i) {
            match byte {
                0 => i += 1,
                1 if b[i - 2] == 0 && b[i - 1] == 0 => return Some(i - 2),
                _ => i += 3,
            }
        }
        None
    };
    let rest = &data[mark(data)? + 3..];
    let end = mark(rest).unwrap_or(rest.len());
    *data = &rest[end..];
    let nal = &rest[..end];
    Some(&nal[..nal.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1)])
}

/// Accès gardé pour le relais.
struct Kept {
    pts: i64,
    data: Vec<u8>,
    /// Son image est déjà sortie.
    given: bool,
    /// Paramètres reçus avec les images, en vigueur à ce point d’entrée.
    sets: Vec<Vec<u8>>,
}

/// Puce vidéo doublée du décodeur Rust.
pub(crate) struct Chip {
    hevc: bool,
    /// Longueur des préfixes de NAL, nulle en Annex B.
    prefix: usize,
    config: Option<Vec<u8>>,
    /// Fils accordés au décodeur de relais.
    workers: usize,
    sets: Vec<Vec<u8>>,
    /// Les paramètres ne sont plus ceux de la configuration.
    renewed: bool,
    session: Option<Session>,
    /// Paramètres à soumettre avant le prochain décodage.
    stale: bool,
    relay: Option<Box<Video>>,
    /// Dates déjà sorties que le relais doit encore taire.
    given: Vec<i64>,
    depth: Option<usize>,
    kept: Vec<Kept>,
    bytes: usize,
    /// Rang du dernier point d’entrée dans `kept`.
    entry: usize,
    /// La réserve a débordé depuis le dernier point d’entrée.
    lost: bool,
    /// Un premier point d’entrée a été soumis.
    begun: bool,
    /// Le dernier point d’entrée n’a pas de groupe précédent.
    fresh: bool,
    /// L’accès précédent terminait une séquence.
    ended: bool,
    #[cfg(test)]
    pub fail_after: Option<usize>,
}

impl Chip {
    /// Prépare la puce pour une piste. L’échec laisse le choix du décodeur à
    /// l’appelant. En Annex B, les paramètres viennent avec les images.
    pub fn new(hevc: bool, config: Option<&[u8]>, workers: usize) -> Result<Self> {
        let mut chip = Self {
            hevc,
            prefix: 0,
            config: config.map(<[u8]>::to_vec),
            workers,
            sets: Vec::new(),
            renewed: false,
            session: None,
            stale: false,
            relay: None,
            given: Vec::new(),
            depth: None,
            kept: Vec::new(),
            bytes: 0,
            entry: 0,
            lost: false,
            begun: false,
            fresh: true,
            ended: false,
            #[cfg(test)]
            fail_after: None,
        };
        if let Some(config) = config {
            let (sets, prefix) = configured(hevc, config)?;
            (chip.sets, chip.prefix) = (sets, prefix);
            chip.start()?;
        }
        Ok(chip)
    }

    pub fn hevc(&self) -> bool {
        self.hevc
    }

    pub fn prefix(&self) -> usize {
        self.prefix
    }

    pub fn hold(&self) -> usize {
        self.depth
            .or_else(|| self.relay.as_ref().map(|r| r.hold()))
            .unwrap_or(16)
    }

    /// Vrai tant que la puce décode.
    pub fn active(&self) -> bool {
        self.relay.is_none()
    }

    fn start(&mut self) -> Result<()> {
        let mut range = Range::default();
        let shape = shape(self.hevc, &self.sets, &mut range)?;
        // Une session garde des images pour ses références. La rendre avant
        // d’en ouvrir une autre.
        self.session = None;
        self.session = Some(Session::new(self.hevc, &self.sets, shape, range.is_full())?);
        self.depth = Some(self.depth.map_or(shape.depth, |d| d.max(shape.depth)));
        self.stale = false;
        Ok(())
    }

    /// Retient les paramètres d’un accès. Chacun remplace le précédent de même
    /// type et de même numéro.
    fn adopt(&mut self, sets: &[&[u8]]) {
        for set in sets {
            if self.sets.iter().any(|k| k == set) {
                continue;
            }
            let id = identity(self.hevc, set);
            self.sets.retain(|s| identity(self.hevc, s) != id);
            let at = self.sets.partition_point(|s| identity(self.hevc, s) < id);
            self.sets.insert(at, set.to_vec());
            (self.stale, self.renewed) = (true, true);
        }
    }

    /// `None` pour une image qui n’a pas ses références.
    fn decode(&mut self, access: &Access<'_>) -> Result<Option<Buffer>> {
        // Ailleurs, une nouvelle session perdrait les références.
        ensure!(
            access.entry != Entry::None || self.begun && !self.stale,
            "Départ ou nouveaux paramètres hors d’un point d’entrée"
        );
        if self.session.is_none() || self.stale {
            self.start()?;
        }
        if access.entry != Entry::None {
            self.fresh = !self.begun || self.ended || access.broken;
            self.begun = true;
        }
        self.ended = access.last;
        // Après un saut ou une coupure, ces images n’ont plus leurs références.
        if access.leading && self.fresh {
            return Ok(None);
        }
        #[cfg(test)]
        if let Some(left) = &mut self.fail_after {
            ensure!(*left > 0, "Panne simulée");
            *left -= 1;
        }
        let session = self.session.as_mut().context("Puce absente")?;
        session.decode(&access.images).map(Some)
    }

    /// Garde un accès lu par la puce. Un groupe ouvert garde aussi le précédent.
    fn keep(&mut self, pts: i64, data: Vec<u8>, entry: Entry, given: bool) {
        match entry {
            Entry::None => {}
            Entry::Closed => {
                self.kept.clear();
                (self.entry, self.lost, self.bytes) = (0, false, 0);
            }
            Entry::Open => {
                if self.lost {
                    self.kept.clear();
                    self.lost = false;
                    self.bytes = 0;
                } else {
                    for expired in self.kept.drain(..self.entry) {
                        self.bytes -= expired.data.len();
                    }
                }
                self.entry = self.kept.len();
            }
        }
        if self.lost {
            return;
        }
        self.bytes = self.bytes.saturating_add(data.len());
        if self.bytes > KEPT_BYTES {
            self.kept.clear();
            self.bytes = 0;
            self.lost = true;
        }
        if !self.lost {
            let sets = if entry != Entry::None && self.renewed {
                self.sets.clone()
            } else {
                Vec::new()
            };
            self.kept.push(Kept {
                pts,
                data,
                given,
                sets,
            });
        }
    }

    pub fn push(&mut self, pts: i64, data: Vec<u8>) -> Result<Vec<Picture>> {
        ensure!(!data.is_empty(), "Paquet vidéo vide");
        if let Some(relay) = &mut self.relay {
            let out = relay.push_with_handoff(pts, &data, &mut None)?;
            return Ok(self.silence(out));
        }
        let read = Access::read(self.hevc, self.prefix, &data).and_then(|access| {
            self.adopt(&access.sets);
            Ok((self.decode(&access)?, access.entry))
        });
        match read {
            Ok((image, entry)) => {
                self.keep(pts, data, entry, image.is_some());
                let shape = self.session.as_ref().context("Puce absente")?.shape;
                Ok(image
                    .map(|image| Picture::from_chip(pts, shape.width, shape.height, image))
                    .into_iter()
                    .collect())
            }
            Err(reason) => self.hand_over(pts, &data).context(reason),
        }
    }

    /// Relit les accès gardés avec le décodeur Rust, puis celui qui a échoué.
    fn hand_over(&mut self, pts: i64, data: &[u8]) -> Result<Vec<Picture>> {
        self.session = None;
        ensure!(!self.lost, "Point d’entrée trop ancien");
        let mut relay = match &self.config {
            Some(config) => Video::new(self.hevc, config, self.workers)?,
            None => Video::annex_b(self.hevc),
        };
        let mut kept = std::mem::take(&mut self.kept);
        self.given = kept.iter().filter(|k| k.given).map(|k| k.pts).collect();
        // Le point d’entrée gardé peut compter sur des paramètres antérieurs.
        if let Some(first) = kept.first_mut() {
            let mut access = Vec::new();
            for set in &first.sets {
                let size = u32::try_from(set.len())?.to_be_bytes();
                access.extend_from_slice(match self.prefix {
                    0 => &[0, 0, 0, 1],
                    n => &size[4 - n..],
                });
                access.extend_from_slice(set);
            }
            access.append(&mut first.data);
            first.data = access;
        }
        let mut out = Vec::new();
        for access in &kept {
            out.extend(relay.push_with_handoff(access.pts, &access.data, &mut None)?);
        }
        out.extend(relay.push_with_handoff(pts, data, &mut None)?);
        self.relay = Some(Box::new(relay));
        Ok(self.silence(out))
    }

    /// Écarte les images que la puce avait déjà rendues.
    fn silence(&mut self, mut out: Vec<Picture>) -> Vec<Picture> {
        if !self.given.is_empty() {
            out.retain(|p| {
                let known = self.given.iter().position(|&t| t == p.pts);
                known.map(|i| self.given.swap_remove(i)).is_none()
            });
        }
        out
    }

    pub fn finish(&mut self) -> Result<Vec<Picture>> {
        let Some(relay) = &mut self.relay else {
            // La puce a rendu chaque image avant de revenir.
            return Ok(Vec::new());
        };
        let out = relay.finish()?;
        Ok(self.silence(out))
    }
}

/// Type et numéro d’un jeu de paramètres. Celui des séquences HEVC, plus loin
/// dans le NAL, n’est pas lu car plusieurs formes d’images sont refusées.
fn identity(hevc: bool, nal: &[u8]) -> (u8, u32) {
    let (kind, id) = match (hevc, nal[0] >> 1 & 63, nal[0] & 31) {
        (true, 34, _) => (34, 2),
        (true, kind, _) => return (kind, 0),
        (false, _, 7) => (7, 4),
        (false, _, kind) => (kind, 1),
    };
    let mut bits = [0; 4];
    for (bit, byte) in bits.iter_mut().zip(nal.get(id..).unwrap_or_default()) {
        *bit = *byte;
    }
    // Code Exp-Golomb, gardé avec son décalage de un.
    let bits = u32::from_be_bytes(bits);
    let zeros = bits.leading_zeros().min(15);
    (kind, bits << zeros >> (31 - zeros))
}

/// Forme des images, si la puce les rend comme le décodeur Rust.
fn shape(hevc: bool, sets: &[Vec<u8>], range: &mut Range) -> Result<Shape> {
    let mut found: Option<Shape> = None;
    for set in sets {
        let (width, height, depth, origin) = if hevc {
            let nal = rust_h265::parse_nal(set).context("Paramètres HEVC illisibles")?;
            match nal.nal_unit_type {
                rust_h265::NalUnitType::Pps => {
                    ensure!(!rust_h265::can_hide_pictures(&nal)?, "Images HEVC masquées");
                    continue;
                }
                rust_h265::NalUnitType::Sps => {}
                _ => continue,
            }
            admit_hevc(&nal, range)?;
            let sps = rust_h265::parse_sps_info(&nal)?;
            // La surface NV12 réduit le Main 10 autrement que notre arrondi.
            // Rester en logiciel pour conserver les mêmes pixels sur chaque cible.
            ensure!(sps.bit_depth_luma == 8, "HEVC Main 10 en logiciel");
            (sps.width, sps.height, sps.reorder, sps.origin)
        } else {
            if set[0] & 31 != 7 {
                continue;
            }
            let framed = [&[0, 0, 1], set.as_slice()].concat();
            let nals = rust_h264::nal::parse_annex_b(&framed);
            let sps = rust_h264::sps::parse_sps(&nals.first().context("SPS illisible")?.rbsp)
                .map_err(|e| anyhow!("SPS illisible {e}"))?;
            admit_avc(&sps, range)?;
            let depth = sps.max_num_reorder_frames.unwrap_or(16);
            let origin = sps.crop_left() == 0 && sps.crop_top() == 0;
            (sps.width(), sps.height(), depth, origin)
        };
        ensure!(origin, "Image rognée en haut ou à gauche");
        ensure!(
            (16..=8192).contains(&width) && (16..=8192).contains(&height),
            "Image de {width} × {height}"
        );
        let next = Shape {
            width: width as usize,
            height: height as usize,
            depth: depth.min(16) as usize,
        };
        ensure!(
            found.replace(next).is_none_or(|old| old == next),
            "Plusieurs formes d’images"
        );
    }
    found.context("Paramètres vidéo absents")
}

/// Paramètres d’une configuration de fichier et longueur des préfixes.
fn configured(hevc: bool, config: &[u8]) -> Result<(Vec<Vec<u8>>, usize)> {
    let mut sets = Vec::new();
    if hevc {
        // Contrôle la structure, relue ensuite sans copie des NAL décodés.
        hvcc(config)?;
        let mut data = &config[23..];
        for _ in 0..config[22] {
            let (head, rest) = data.split_at_checked(3).context("Tableau hvcC tronqué")?;
            data = rest;
            for _ in 0..u16::from_be_bytes([head[1], head[2]]) {
                let nal = take_nal(&mut data, 2)?;
                if nal.len() > 2 && matches!(nal[0] >> 1 & 63, 32..=34) && nal[1] >> 3 == 0 {
                    sets.push(nal.to_vec());
                }
            }
        }
        sets.sort_by_key(|s| s[0] >> 1 & 63);
        return Ok((sets, usize::from(config[21] & 3) + 1));
    }
    ensure!(config.len() > 6, "avcC tronqué");
    let mut data = &config[5..];
    for mask in [31, 255] {
        let (&count, rest) = data.split_first().context("avcC tronqué")?;
        data = rest;
        for _ in 0..count & mask {
            sets.push(take_nal(&mut data, 2)?.to_vec());
        }
    }
    Ok((sets, usize::from(config[4] & 3) + 1))
}

#[cfg(test)]
mod tests;
