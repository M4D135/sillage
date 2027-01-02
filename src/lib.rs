//! Lecture locale et HLS par piste. Une lecture indépendante par piste borne les files de restitution.
#![deny(unsafe_code)]
#[cfg(any(target_os = "tvos", all(feature = "cadence", target_os = "macos")))]
#[allow(unsafe_code)]
mod apple_clock;
pub mod autonome;
#[cfg(all(feature = "desktop", target_os = "macos"))]
#[allow(unsafe_code)]
pub mod macos;
mod subtitles;
mod webvtt;
pub use subtitles::Subtitles;
mod dash;
mod fragment;
#[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
mod hardware;
mod hls;
#[cfg(any(test, all(feature = "reserve", any(target_os = "linux", windows))))]
#[allow(unsafe_code)]
mod memory;
mod rgba;
mod timed_text;
mod timing;
mod transport;
mod ts;
pub use ts::pcr::PcrMonitor;
mod tracks;
pub use tracks::{Inventory, TrackInfo, TrackKind};
mod video;
pub use transport::Media;
pub use video::Picture;

use anyhow::{Context, Result, bail, ensure};
use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as AtomicOrder};
pub use symphonia::core::io::MediaSource;
use symphonia::core::{
    codecs::video::{
        VideoCodecId,
        well_known::{CODEC_ID_H264, CODEC_ID_HEVC, CODEC_ID_MPEG2, extra_data::*},
    },
    formats::{
        FormatReader, Track, TrackType,
        probe::Hint,
        well_known::{FORMAT_ID_ISOMP4, FORMAT_ID_MKV},
    },
    io::MediaSourceStream,
    packet::Packet,
};
use symphonia::default::{get_codecs, get_probe};
use timing::Timing;
pub use video::{Frame, rgb_crc};

/// Une livraison ordonnée au fil de présentation.
pub struct VideoUpdate {
    pub pts: i64,
    data: UpdateData,
}
enum UpdateData {
    Ready(Frame),
    Yuv(video::Prepared),
}
impl From<Frame> for VideoUpdate {
    fn from(frame: Frame) -> Self {
        Self {
            pts: frame.pts,
            data: UpdateData::Ready(frame),
        }
    }
}
impl VideoUpdate {
    /// Dimensions de la première image pour créer la fenêtre. Si la surface
    /// accepte les plans tels quels, ne pas créer un second tampon RGB.
    /// Le rendu de secours reste disponible via `frame` après redimensionnement.
    #[cfg(feature = "desktop")]
    pub fn display_size(&mut self) -> Result<(usize, usize)> {
        #[cfg(target_os = "macos")]
        if let UpdateData::Yuv(p) = &self.data
            && let Some(size) = p.full().and_then(video::Picture::surface_size)
        {
            return Ok(size);
        }
        let frame = self.frame()?;
        Ok((frame.width, frame.height))
    }

    /// Conserver les plans complets si la fenêtre sait les afficher directement.
    /// Une mise à jour partielle doit toujours repartir de l’image précédente.
    #[cfg(feature = "desktop")]
    pub fn compose(self, previous: Option<&mut Self>, direct: bool) -> Result<Self> {
        if matches!(self.data, UpdateData::Ready(_)) {
            return Ok(self);
        }
        let full = matches!(&self.data, UpdateData::Yuv(p) if p.full().is_some());
        if direct && full {
            return Ok(self);
        }
        let mut pixels = Vec::new();
        if let Some(prev) = previous {
            if !full {
                prev.frame()?;
            }
            if let UpdateData::Ready(f) = &mut prev.data {
                pixels = std::mem::take(&mut f.pixels);
            }
        }
        self.apply(pixels).map(Self::from)
    }

    /// Matérialiser le RGB pour une lecture des pixels ou un rendu de secours.
    #[cfg(feature = "desktop")]
    pub fn frame(&mut self) -> Result<&Frame> {
        if let UpdateData::Yuv(p) = &self.data {
            let mut f = p
                .full()
                .context("Mise à jour vidéo sans image de base")?
                .render(Vec::new(), None)?;
            f.pts = self.pts;
            self.data = UpdateData::Ready(f);
        }
        match &self.data {
            UpdateData::Ready(f) => Ok(f),
            UpdateData::Yuv(_) => unreachable!(),
        }
    }

    /// Fournir le tampon de l’image précédente, vide pour la première.
    pub fn apply(self, pixels: Vec<u32>) -> Result<Frame> {
        match self.data {
            UpdateData::Ready(f) => Ok(f),
            UpdateData::Yuv(p) => {
                let mut frame = p.render(pixels)?;
                frame.pts = self.pts;
                Ok(frame)
            }
        }
    }
}

#[cfg(all(test, feature = "desktop"))]
#[test]
fn display_size_preserves_ready_pixels() -> Result<()> {
    let frame = Frame {
        width: 2,
        height: 1,
        pts: 37,
        pixels: vec![0x010203, 0xabcdef],
    };
    let address = frame.pixels.as_ptr();
    let mut update = VideoUpdate::from(frame);
    assert_eq!(update.display_size()?, (2, 1));
    assert_eq!(update.frame()?.pixels.as_ptr(), address);
    assert_eq!(update.frame()?.pixels, [0x010203, 0xabcdef]);
    assert_eq!(update.pts, 37);
    Ok(())
}

use video::Video;

pub type Stereo = [f32; 2];

/// Un média repositionnable, ouvert une fois par piste. Chaque ouverture lit
/// à sa propre position.
pub trait Origin: Send + Sync {
    fn open(&self) -> Result<Box<dyn MediaSource>>;
    /// Extension du nom, pour reconnaître le conteneur.
    fn extension(&self) -> Option<&str>;
    /// Abandonne les lectures en cours. Les ouvertures suivantes restent
    /// possibles.
    fn cancel(&self) {}
}

/// Fichier local ordinaire.
pub struct LocalFile<P>(pub P);

impl<P: AsRef<Path> + Send + Sync> Origin for LocalFile<P> {
    fn open(&self) -> Result<Box<dyn MediaSource>> {
        let path = self.0.as_ref();
        let file = File::open(path).with_context(|| format!("Ouverture de {}", path.display()))?;
        ensure!(file.metadata()?.is_file(), "Fichier local ordinaire requis");
        Ok(Box::new(file))
    }
    fn extension(&self) -> Option<&str> {
        self.0.as_ref().extension().and_then(|s| s.to_str())
    }
}

pub fn open(path: &Path) -> Result<Box<dyn FormatReader>> {
    probe(&LocalFile(path))
}

fn probe(origin: &dyn Origin) -> Result<Box<dyn FormatReader>> {
    let stream = MediaSourceStream::new(origin.open()?, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = origin.extension() {
        hint.with_extension(ext);
    }
    let probe = |s| get_probe().probe(&hint, s, Default::default(), Default::default());
    match probe(stream) {
        Err(symphonia::core::errors::Error::DecodeError(
            "isomp4 (hvcC): atom size is greater than 1 kb",
        )) => {
            let src = timing::MovieView::x265(origin.open()?)?;
            Ok(probe(MediaSourceStream::new(
                Box::new(src),
                Default::default(),
            ))?)
        }
        result => Ok(result?),
    }
}

enum Reader {
    Avi(autonome::Avi<Box<dyn MediaSource>>),
    File(Box<dyn FormatReader>),
    Transport(Box<transport::Feed>),
    Fragment(Box<fragment::Feed>),
}

const FULL_HD: u32 = 1920 * 1080;
const UHD: u32 = 3840 * 2160;
const UHD_BYTES: usize = 64 * 1024 * 1024;

// Après le premier lot, la file peut absorber une pointe de coût de décodage
// à un changement de plan. Une place reste libre pour l’image en préparation.
// Taille nominale en 4:2:0 à huit bits, hors références internes du codec.
fn uhd_slots(pixels: u32, hevc: bool) -> usize {
    let bytes = if hevc { 2 * UHD_BYTES } else { UHD_BYTES };
    (bytes / 3 * 2 / pixels as usize).saturating_sub(1)
}

#[test]
fn uhd_lookahead_is_bounded_by_resolution() {
    assert_eq!(uhd_slots(UHD, false), 4);
    assert_eq!(uhd_slots(UHD, true), 9);
    assert_eq!(uhd_slots(UHD * 4, true), 1);
    assert_eq!(uhd_slots(UHD * 16, true), 0);
}

// La décision de paralléliser arrive après quatre intervalles. Attendre
// la sixième image, dans la limite du délai, couvre le lancement des nouveaux
// fils avant de démarrer l'horloge de présentation. Le surcoût ne concerne
// que le premier lot AVC UHD.
const AVC_PRIME: usize = 6;
// Même plafond pour le lot initial et la file pendant la lecture. Chaque
// place contient une seule image 4:2:0 à huit bits, hors références du codec.
const UHD_RESERVE_BYTES: usize = 3 * UHD_BYTES;
const UHD_RESERVE_FRAMES: usize = UHD_RESERVE_BYTES / (UHD as usize * 3 / 2);

// En UHD le premier lot est déjà entièrement décodé. Le transmettre
// par groupes bornés le fait entrer dans le même quota que la suite du film.
fn send_video_batch<T>(
    tx: &std::sync::mpsc::SyncSender<Vec<T>>,
    batch: &mut Vec<T>,
    group: Option<usize>,
) -> Option<()> {
    if let Some(size @ 1..) = group
        && batch.len() > size
    {
        let mut frames = batch.drain(..);
        while frames.len() > 0 {
            tx.send(frames.by_ref().take(size).collect()).ok()?;
        }
    } else {
        tx.send(std::mem::take(batch)).ok()?;
    }
    Some(())
}

#[test]
fn pair_delivery_preserves_odd_tail_and_order() {
    let (tx, rx) = std::sync::mpsc::sync_channel(3);
    let mut group = vec![1, 2, 3, 4, 5];
    assert_eq!(send_video_batch(&tx, &mut group, Some(2)), Some(()));
    assert!(group.is_empty());
    assert_eq!(
        rx.try_iter().collect::<Vec<_>>(),
        vec![vec![1, 2], vec![3, 4], vec![5]]
    );
}

#[test]
fn avc_prime_shares_queue_capacity_and_respects_cancellation() {
    use std::sync::mpsc::sync_channel;
    let (tx, rx) = sync_channel(UHD_RESERVE_FRAMES - 1);
    std::thread::scope(|scope| {
        let task = scope.spawn(move || {
            send_video_batch(&tx, &mut (0..UHD_RESERVE_FRAMES).collect(), Some(1))?;
            send_video_batch(&tx, &mut vec![UHD_RESERVE_FRAMES], Some(1))
        });
        for i in 0..=UHD_RESERVE_FRAMES {
            assert_eq!(rx.recv().unwrap(), vec![i]);
        }
        assert_eq!(task.join().unwrap(), Some(()));
    });
    let (tx, rx) = sync_channel(1);
    let mut group = vec![1, 2, 3];
    assert_eq!(send_video_batch(&tx, &mut group, None), Some(()));
    assert_eq!(rx.recv().unwrap(), vec![1, 2, 3]);
    drop(rx);
    assert_eq!(send_video_batch(&tx, &mut vec![4, 5], Some(1)), None);
}

// Avant la sixième image, une pointe de latence peut à elle seule
// dépasser l’ancien délai de 500 ms. Laisser le temps d’observer le lot
// tout en bornant l’attente, y compris si les dates sont incohérentes.
const UHD_START_CAP_MS: u64 = 1600;
fn avc_start_timeout(elapsed: std::time::Duration) -> std::time::Duration {
    use std::time::Duration;
    elapsed.saturating_mul(2).clamp(
        Duration::from_millis(900),
        Duration::from_millis(UHD_START_CAP_MS),
    )
}

// En cas de déficit persistant sur seize images, couvrir le travail
// manquant sur les quatre prochaines secondes. Une seule décision, sans
// étendre la file au cours de la lecture ni décaler les échéances.
const UHD_MAX_FRAMES: usize = 4 * UHD_RESERVE_FRAMES;
fn uhd_preroll(first: i64, current: i64, elapsed: std::time::Duration) -> usize {
    let span = current.saturating_sub(first);
    let cost = elapsed.as_micros().min(u64::MAX as u128);
    if span <= 0 || cost <= span as u128 {
        return UHD_RESERVE_FRAMES;
    }
    let duration = span as u128;
    let frames = 4_000_000 * (UHD_RESERVE_FRAMES - 1) as u128;
    let extra = (frames * (cost - duration)).div_ceil(cost * duration);
    UHD_RESERVE_FRAMES + extra.min((UHD_MAX_FRAMES - UHD_RESERVE_FRAMES) as u128) as usize
}

#[test]
fn uhd_preroll_follows_throughput_and_is_bounded() {
    use std::time::Duration as D;
    for (ms, count) in [(500, 16), (600, 16), (750, 36), (900, 50), (1200, 64)] {
        assert_eq!(uhd_preroll(100, 600_100, D::from_millis(ms)), count);
    }
    assert_eq!(uhd_preroll(100, 100, D::MAX), 16);
    assert_eq!(uhd_preroll(0, 1, D::MAX), 64);
    assert!(UHD_MAX_FRAMES * UHD as usize * 3 / 2 <= 4 * UHD_RESERVE_BYTES);
}

fn avc_start_limit(first: i64, current: i64, elapsed: std::time::Duration) -> usize {
    if !slow_start(first, current, elapsed) {
        return AVC_PRIME;
    }
    if elapsed.as_micros() > current.saturating_sub(first) as u128 {
        UHD_RESERVE_FRAMES
    } else {
        10
    }
}

#[test]
fn avc_start_respects_period_and_limits_backlog() {
    use std::time::Duration as D;
    // Un décalage de 535 ms dès la deuxième image ne doit pas
    // publier un lot incomplet avant la décision à six images.
    assert!(D::from_millis(535) < D::from_millis(UHD_START_CAP_MS));
    assert_eq!(avc_start_timeout(D::from_millis(200)), D::from_millis(900));
    assert_eq!(avc_start_timeout(D::from_millis(600)), D::from_millis(1200));
    assert_eq!(avc_start_timeout(D::MAX), D::from_millis(1600));
    // Cinq intervalles à 25 i/s.
    for (ms, count) in [(149, 6), (150, 10), (200, 10), (201, 16), (900, 16)] {
        let limit = avc_start_limit(400_000, 600_000, D::from_millis(ms));
        assert_eq!(limit, count);
        assert!(limit * UHD as usize * 3 / 2 <= 3 * UHD_BYTES);
    }
    assert_eq!(avc_start_limit(0, 100_000, D::from_millis(100)), 10);
    assert_eq!(avc_start_limit(20, 10, D::from_millis(900)), AVC_PRIME);
}

// La sélection ne concerne que les fichiers. Le direct et les fragments
// ont local_pixels() == 0 et gardent leur chemin à faible latence.
fn adaptive_file(pixels: u32) -> bool {
    cfg!(target_os = "macos") && (FULL_HD..=UHD).contains(&pixels)
}

// Le premier lot utilise les mêmes places que la file. En 4K locale,
// absorber les pointes de décodage sans retarder le direct ni les fragments.
fn pc_file_slots(pixels: u32, reuse: bool, codec: Option<VideoCodecId>) -> Option<usize> {
    if !reuse || pixels != UHD {
        return None;
    }
    let x64 = cfg!(all(
        target_arch = "x86_64",
        any(windows, target_os = "linux")
    ));
    match codec {
        Some(CODEC_ID_H264) if x64 => Some(if cfg!(windows) { 9 } else { 4 }),
        Some(CODEC_ID_HEVC) if x64 => Some(11),
        Some(CODEC_ID_H264) if cfg!(all(target_os = "linux", target_arch = "aarch64")) => Some(2),
        _ => None,
    }
}

fn file_workers(pixels: u32, hevc: bool) -> usize {
    // Sur les PC x64, deux images en vol peuvent ne pas tenir la cadence
    // UHD. Les flux en direct, les fragments et les images HD gardent leur
    // limite actuelle. Respecter le nombre de cœurs disponibles.
    #[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
    if pixels == UHD {
        let cap = if cfg!(windows) && !hevc { 5 } else { 3 };
        return std::thread::available_parallelism().map_or(2, |n| n.get().min(cap));
    }
    // Un troisième fil accélère l’AVC UHD sur la TV 4K. En HEVC,
    // il augmente le pic mémoire sans améliorer la cadence.
    if cfg!(target_os = "tvos") && pixels >= UHD && !hevc {
        return std::thread::available_parallelism().map_or(2, |n| n.get().min(3));
    }
    if adaptive_file(pixels) {
        return 1;
    }
    if pixels >= UHD && cfg!(target_os = "macos") && !hevc {
        std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 5))
    } else if pixels
        >= if cfg!(target_os = "tvos") {
            1280 * 720
        } else {
            UHD
        }
    {
        2
    } else {
        1
    }
}

// Sur les fichiers HD à UHD, commencer en série. Mesurer seulement le travail
// de décodage, sans inclure les attentes de présentation ou du canal.
// Un passage à plusieurs fils est définitif pour cette lecture.
#[derive(Default)]
struct DecodePace {
    first: Option<i64>,
    uhd: bool,
    under_pressure: bool,
    avc_reserve_us: Option<i128>,
    elapsed: std::time::Duration,
    count: usize,
}

impl DecodePace {
    // Lors du passage définitif au parallèle, éviter d’engager tous les
    // fils pour un déficit modéré. Une période et demie de calcul par
    // période affichée demande davantage de travail en vol.
    fn workers(&self, pts: i64, hevc: bool) -> usize {
        if hevc {
            // Les références HEVC coûtent de la mémoire. Une paire suffit
            // habituellement. Réserver les fils de plus aux déficits UHD.
            let span = self.first.map_or(0, |first| pts.saturating_sub(first));
            if self.uhd && span > 0 && self.elapsed.as_micros() * 4 >= 5 * span as u128 {
                return 4;
            }
            return 2;
        }
        if let (Some(_), Some(first)) = (self.avc_reserve_us, self.first) {
            let span = pts.saturating_sub(first);
            if span > 0 && self.elapsed.as_micros() * 2 >= 3 * span as u128 {
                return 6;
            }
        }
        3
    }

    fn observe(&mut self, pts: i64) -> bool {
        self.observe_buffered(pts, 0)
    }

    fn observe_buffered(&mut self, pts: i64, queued: usize) -> bool {
        if let Some(first) = self.first {
            self.count += 1;
            if self.count < 4 {
                // Ne pas attendre la fin du groupe si le temps de calcul
                // dépasse déjà six périodes pour la première image.
                let span = pts.saturating_sub(first);
                return self.avc_reserve_us.is_some()
                    && self.count == 1
                    && span > 0
                    && self.elapsed.as_micros() > 6 * span as u128;
            }
            let slow = slow_start(first, pts, self.elapsed);
            let span = i128::from(pts) - i128::from(first);
            // En HEVC UHD, un seul plan coûteux ne suffit pas à justifier le
            // surcoût des fils. Basculer dès que le décodage dépasse la
            // durée des images, ou après deux intervalles sous pression.
            if let Some(reserve) = &mut self.avc_reserve_us {
                // La marge du H.264 est exprimée en temps de vidéo. Garder
                // 10 % pour le rendu. Au plus deux périodes de crédit,
                // bascule après une période de déficit. Le canal bloquant
                // et les attentes de présentation ne sont jamais chronométrés.
                if span > 0 {
                    *reserve =
                        (*reserve + span * 9 / 10 - self.elapsed.as_micros() as i128).min(span / 2);
                    if *reserve < -span / 4 {
                        // Le décodeur parallèle reste actif jusqu’à la fin.
                        // Ne pas l’engager sur une seule pointe tant que la
                        // file couvre deux groupes et que le débit reste
                        // supérieur aux deux tiers de la cadence demandée.
                        if queued < 8 || self.elapsed.as_micros() * 2 >= 3 * span as u128 {
                            return true;
                        }
                        *reserve = -span / 4;
                    }
                } else {
                    *reserve = 0;
                }
            } else if slow
                && (!self.uhd
                    || self.under_pressure
                    || self.elapsed.as_micros() >= pts.saturating_sub(first) as u128)
            {
                return true;
            }
            self.under_pressure = slow;
        }
        self.first = Some(pts);
        self.count = 0;
        self.elapsed = std::time::Duration::ZERO;
        false
    }
}

#[test]
fn avc_handoff_scales_with_the_duration_of_the_deficit() {
    for (us, workers) in [(185_000, 3), (239_999, 3), (240_000, 6), (535_000, 6)] {
        let pace = DecodePace {
            first: Some(20_000),
            uhd: true,
            avc_reserve_us: Some(0),
            elapsed: std::time::Duration::from_micros(us),
            ..DecodePace::default()
        };
        assert_eq!(pace.workers(180_000, false), workers);
        assert_eq!(pace.workers(20_000, false), 3);
    }
}

#[test]
fn hevc_workers_expand_only_on_large_uhd_deficits() {
    for (uhd, us, workers) in [(true, 199_999, 2), (true, 200_000, 4), (false, 400_000, 2)] {
        let pace = DecodePace {
            first: Some(20_000),
            uhd,
            elapsed: std::time::Duration::from_micros(us),
            ..DecodePace::default()
        };
        assert_eq!(pace.workers(180_000, true), workers);
        assert_eq!(pace.workers(20_000, true), 2);
    }
}

#[test]
fn avc_uhd_absorbs_a_single_spike_but_promotes_on_sustained_deficit() {
    fn switch(costs: &[u64]) -> Option<usize> {
        let mut pace = DecodePace {
            uhd: true,
            avc_reserve_us: Some(0),
            ..DecodePace::default()
        };
        assert!(!pace.observe(0));
        for (i, &ms) in costs.iter().enumerate() {
            pace.elapsed = std::time::Duration::from_millis(ms);
            for j in 1..=4 {
                if pace.observe((4 * i + j) as i64 * 40_000) {
                    return Some(4 * i + j);
                }
            }
        }
        None
    }
    assert_eq!(switch(&[535]), Some(1));
    assert_eq!(switch(&[185]), Some(4));
    assert_eq!(switch(&[20, 20, 200, 80]), None);
    assert_eq!(switch(&[20, 20, 200, 210]), Some(16));
    assert_eq!(switch(&[160, 160, 160]), Some(12));
}

#[test]
fn avc_parallelism_respects_buffered_frames_and_severe_deficits() {
    for (queued, ms, switch) in [(7, 200, true), (8, 200, false), (8, 240, true)] {
        let mut pace = DecodePace {
            uhd: true,
            avc_reserve_us: Some(0),
            ..DecodePace::default()
        };
        for i in 0..4 {
            assert!(!pace.observe_buffered(i * 40_000, queued));
        }
        pace.elapsed = std::time::Duration::from_millis(ms);
        assert_eq!(pace.observe_buffered(160_000, queued), switch);
        if !switch {
            for i in 5..8 {
                assert!(!pace.observe_buffered(i * 40_000, 7));
            }
            pace.elapsed = std::time::Duration::from_millis(160);
            assert!(pace.observe_buffered(320_000, 7));
        }
    }
}

#[test]
fn parallelism_ignores_startup_and_uses_the_last_four_intervals() {
    let mut pace = DecodePace::default();
    for (i, ms) in [900, 20, 20, 20, 20, 30, 30, 30, 30]
        .into_iter()
        .enumerate()
    {
        pace.elapsed += std::time::Duration::from_millis(ms);
        assert_eq!(pace.observe(40_000 * i as i64), i == 8);
    }
}

#[test]
fn uhd_switches_on_a_deficit_or_two_consecutive_slow_groups() {
    for (cost, expected) in [([35, 18, 30, 30], 16), ([40, 20, 20, 20], 4)] {
        let mut pace = DecodePace {
            uhd: true,
            ..DecodePace::default()
        };
        assert!(!pace.observe(0));
        for n in 1..=expected {
            pace.elapsed += std::time::Duration::from_millis(cost[(n - 1) / 4]);
            assert_eq!(pace.observe(n as i64 * 40_000), n == expected);
        }
    }
}

// Deux petits lots HD permettent au producteur d'avancer pendant la
// présentation sans bloquer la première image sur un lot de dix images.
// Chaque lot après amorçage vise au plus 12 Mio de plans YUV 4:2:0.
fn hd_group(pixels: u32) -> Option<usize> {
    (FULL_HD..UHD)
        .contains(&pixels)
        .then(|| (8 * 1024 * 1024 / pixels as usize).min(4))
}

#[test]
fn hd_queue_boundaries() {
    assert_eq!(file_workers(0, false), 1);
    assert_eq!(file_workers(0, true), 1);
    assert_eq!(hd_group(0), None);
    assert_eq!(hd_group(FULL_HD - 1), None);
    assert_eq!(hd_group(FULL_HD), Some(4));
    assert_eq!(hd_group(2560 * 1440), Some(2));
    assert_eq!(hd_group(UHD - 1), Some(1));
    assert_eq!(hd_group(UHD), None);
    if cfg!(target_os = "macos") {
        assert_eq!(file_workers(UHD, false), 1);
        assert_eq!(file_workers(UHD, true), 1);
        assert!(!adaptive_file(UHD + 1));
        assert!(file_workers(UHD + 1, false) >= 2);
        assert_eq!(file_workers(FULL_HD, true), 1);
        assert_eq!(file_workers(FULL_HD, false), 1);
        assert_eq!(file_workers(FULL_HD - 1, false), 1);
    }
}

fn hevc_needs_reserve(first: i64, pts: i64, elapsed: std::time::Duration) -> bool {
    let span = pts.saturating_sub(first);
    span > 0 && elapsed.as_micros() >= span as u128
}

#[test]
fn hevc_reserve_uses_actual_intervals() {
    use std::time::Duration as D;
    assert!(!hevc_needs_reserve(50_000, 170_000, D::from_millis(119)));
    assert!(hevc_needs_reserve(50_000, 170_000, D::from_millis(120)));
    assert!(hevc_needs_reserve(0, 360_000, D::from_millis(365)));
    assert!(!hevc_needs_reserve(5, 5, D::MAX));
    assert!(!hevc_needs_reserve(5, -1, D::MAX));
}

// Une réserve plus longue aide les fichiers HD et UHD si la production des
// premières images consomme déjà les trois quarts du temps de lecture.
fn slow_start(first: i64, current: i64, elapsed: std::time::Duration) -> bool {
    let span = current.saturating_sub(first);
    span > 0 && elapsed.as_micros() * 4 >= span as u128 * 3
}

#[test]
fn reserve_uses_media_time_and_ignores_duplicate_dates() {
    let elapsed = std::time::Duration::from_millis(90);
    assert!(!slow_start(500_000, 620_001, elapsed));
    assert!(slow_start(500_000, 620_000, elapsed));
    assert!(slow_start(500_000, 560_000, elapsed));
    assert!(!slow_start(0, 0, elapsed));
    assert!(!slow_start(i64::MAX, i64::MIN, elapsed));
}

pub struct Input {
    reader: Reader,
    start: i64,
    pub duration_us: Option<i64>,
    track: Track,
    time: Timing,
    /// Date du premier paquet utile après un repère Matroska.
    entry: Option<i64>,
    pub subtitles: Subtitles,
    pub grayscale: bool,
    /// Refuser ce que la restitution rendrait mal sans le signaler. Vidéo
    /// entrelacée ou d’échelle variable, AAC à bande répliquée. Une position
    /// au-delà du dernier paquet termine alors la lecture sans erreur.
    pub strict: bool,
    /// Levé en mode strict dès qu’une image porte des sous-titres CEA.
    pub captions: Arc<AtomicBool>,
    /// Abandonne la lecture au paquet suivant, même si aucune image ni aucun
    /// son n’est encore sorti.
    pub cancel: Arc<AtomicBool>,
    /// Levé en mode strict pour une vidéo en pleine échelle.
    full_range: Arc<AtomicBool>,
    /// Confie [`Input::pictures`] à la puce vidéo si elle accepte la piste.
    /// Le décodeur Rust prend la suite à la première erreur.
    /// Disponible sous macOS ou tvOS avec l’option `materiel`.
    pub hardware: bool,
    /// Décodeur déjà ouvert sur la puce.
    #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
    chip: Option<Video>,
}

impl Input {
    /// Une piste d’un média repositionnable, à partir de `start` en
    /// microsecondes. `None` si la piste est absente ou déjà terminée.
    pub fn seekable(
        origin: &dyn Origin,
        kind: TrackKind,
        id: u32,
        start: i64,
    ) -> Result<Option<Self>> {
        ensure!(
            (0..=604_800_000_000).contains(&start),
            "Position hors limites"
        );
        let kind = match kind {
            TrackKind::Video => TrackType::Video,
            TrackKind::Audio => TrackType::Audio,
            TrackKind::Subtitle => bail!("Piste de sous-titres"),
        };
        if kind == TrackType::Video && id == 0 {
            use std::io::Read;
            let mut reader = origin.open()?;
            let mut head = [0; 4];
            reader.read_exact(&mut head)?;
            if &head == b"RIFF" {
                ensure!(start == 0, "AVI sans index");
                let avi = autonome::Avi::open(reader).map_err(anyhow::Error::msg)?;
                return Ok(Some(Self {
                    reader: Reader::Avi(avi),
                    start,
                    duration_us: None,
                    track: Track::new(0),
                    time: Timing::default(),
                    entry: None,
                    subtitles: Subtitles::default(),
                    grayscale: false,
                    strict: false,
                    captions: Default::default(),
                    cancel: Default::default(),
                    full_range: Default::default(),
                    hardware: false,
                    #[cfg(all(
                        feature = "materiel",
                        any(target_os = "macos", target_os = "tvos")
                    ))]
                    chip: None,
                }));
            }
        }
        Self::from_origin(origin, kind, Some(id), start)
    }

    pub fn select(path: &Path, kind: TrackType, id: Option<u32>) -> Result<Option<Self>> {
        Media::new(path, None)?.select(kind, id, 0)
    }

    fn local(path: &Path, kind: TrackType, id: Option<u32>, start: i64) -> Result<Option<Self>> {
        Self::from_origin(&LocalFile(path), kind, id, start)
    }

    fn from_origin(
        origin: &dyn Origin,
        kind: TrackType,
        id: Option<u32>,
        start: i64,
    ) -> Result<Option<Self>> {
        let mut reader = probe(origin)?;
        let track = match id {
            Some(id) => reader
                .tracks()
                .iter()
                .find(|t| t.id == id && t.track_type() == Some(kind))
                .with_context(|| format!("Piste {kind:?} {id} introuvable"))?,
            None => match reader.default_track(kind) {
                Some(t) => t,
                None => return Ok(None),
            },
        }
        .clone();
        let format = reader.format_info().format;
        let mut time = if format == FORMAT_ID_ISOMP4 {
            Timing::read(
                &mut *origin.open()?,
                track.id,
                start,
                kind == TrackType::Video,
            )?
        } else {
            Timing::default()
        };
        // Sans ce repère, une reprise décoderait le film depuis son début.
        let mut entry = None;
        if format == FORMAT_ID_MKV && start > 0 {
            entry = tracks::seek_matroska(origin, &mut reader, &track, kind, start)?;
        }
        let duration_us = time.duration_us.or_else(|| {
            let t = track.time_base?;
            let n = track.duration?.get();
            (i128::from(n) * i128::from(t.numer.get()) * 1_000_000 / i128::from(t.denom.get()))
                .try_into()
                .ok()
        });
        // Une piste MP4 peut finir avant sa voisine, notamment après une édition vide.
        if time.duration_us.is_some_and(|end| start >= end) {
            return Ok(None);
        }
        if time.seek.1 > 0 {
            use symphonia::core::{
                formats::{SeekMode, SeekTo},
                units::Timestamp,
            };
            let seek = SeekTo::Timestamp {
                ts: Timestamp::new(time.seek.1),
                track_id: track.id,
            };
            match reader.seek(SeekMode::Accurate, seek) {
                Ok(hit)
                    if hit.actual_ts.get() == time.seek.1
                        || kind == TrackType::Audio && hit.actual_ts.get() <= time.seek.1 =>
                {
                    time.skip_samples(time.seek.0)?;
                }
                _ => {
                    reader = probe(origin)?;
                    time.seek = (0, 0);
                }
            }
        }
        Ok(Some(Self {
            reader: Reader::File(reader),
            start,
            duration_us,
            track,
            time,
            entry,
            subtitles: Subtitles::default(),
            grayscale: false,
            strict: false,
            captions: Default::default(),
            cancel: Default::default(),
            full_range: Default::default(),
            hardware: false,
            #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
            chip: None,
        }))
    }

    fn interval(&self) -> (i64, i64) {
        let (start, end) = match &self.reader {
            Reader::Fragment(feed) => feed.interval(),
            Reader::Transport(feed) => (feed.video_floor, i64::MAX),
            _ => (0, i64::MAX),
        };
        (
            start.max(self.start),
            end.min(self.time.duration_us.unwrap_or(i64::MAX)),
        )
    }

    fn packet(&mut self) -> Result<Option<(i64, Packet, bool)>> {
        ensure!(
            !self.cancel.load(AtomicOrder::Relaxed),
            "Lecture abandonnée"
        );
        let reader = match &mut self.reader {
            Reader::Transport(feed) => {
                return feed.packet(&mut self.track, &mut self.time.duration_us);
            }
            Reader::Fragment(feed) => {
                return feed.packet(&mut self.track, &mut self.time.duration_us);
            }
            Reader::Avi(avi) => {
                use symphonia::core::units::{Duration, Timestamp};
                return Ok(avi
                    .packet()
                    .map_err(anyhow::Error::msg)?
                    .map(|(pts, data)| {
                        (
                            pts,
                            Packet::new(self.track.id, Timestamp::new(pts), Duration::ZERO, data),
                            false,
                        )
                    }));
            }
            Reader::File(reader) => reader,
        };
        let base = self.track.time_base.context("Base de temps absente")?;
        while let Some(p) = reader.next_packet()? {
            if p.track_id == self.track.id {
                // Le groupe contient des paquets antérieurs à l’image clé.
                if let Some(entry) = self.entry {
                    if p.pts.get() < entry {
                        continue;
                    }
                    ensure!(p.pts.get() == entry, "Repère Matroska inexact");
                    self.entry = None;
                }
                let pts = self
                    .time
                    .pts(p.pts.get(), base.numer.get(), base.denom.get())?;
                ensure!(
                    pts.unsigned_abs() <= 604_800_000_000,
                    "Horodatage hors de la plage de 7 jours"
                );
                return Ok(Some((pts, p, false)));
            }
        }
        Ok(None)
    }

    /// Fournit du PCM stéréo à fréquence native, recalé sur zéro. false arrête la lecture.
    pub fn audio(self, emit: impl FnMut(u32, &[Stereo]) -> Result<bool>) -> Result<()> {
        self.audio_bus::<2>(2, emit)
    }

    /// Préserve les positions FL, FR, centre, LFE, arrière G/D, côté G/D.
    /// En 5.1, la paire surround occupe toujours les cases 4 et 5.
    /// Le nombre de canaux attendus doit correspondre à la piste inspectée.
    pub fn audio_bus<const N: usize>(
        mut self,
        width: usize,
        mut emit: impl FnMut(u32, &[[f32; N]]) -> Result<bool>,
    ) -> Result<()> {
        ensure!(
            matches!(N, 2 | 8) && matches!(width, 2 | 6 | 8) && width <= N,
            "Bus audio non pris en charge"
        );
        use symphonia::core::audio::Channels;
        use symphonia::core::codecs::audio::well_known::CODEC_ID_FLAC;
        let flac = self
            .track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .is_some_and(|p| p.codec == CODEC_ID_FLAC);
        let mut decoder = self.audio_decoder()?;
        let mut switched = false;
        let mut emitted = false;
        let mut samples = Vec::<f32>::new();
        let mut block = Vec::new();
        let mut next = 0i64;
        let mut rate = 0;
        let base = self.track.time_base.context("Base de temps absente")?;
        while let Some((pts, p, reset)) = self.packet()? {
            if let Reader::Transport(feed) = &mut self.reader
                && std::mem::take(&mut feed.switched)
            {
                decoder = self.audio_decoder()?;
                switched = true;
            } else if reset {
                decoder.reset();
            }
            let narrow = self.strict && tracks::maybe_narrow(decoder.codec_params());
            let buf = decoder.decode(&p)?;
            let channels = buf.spec().channels().count();
            ensure!(
                channels == width || (channels == 1 && width == 2),
                "Nombre de canaux inattendu"
            );
            if width > 2 {
                // L'ordre des entrées FLAC est fixé par le format. Une piste discrète
                // d'un autre codec n'indique pas la position des enceintes.
                let known = match buf.spec().channels() {
                    Channels::Positioned(mask) => {
                        matches!((width, mask.bits()), (6, 0x3f | 0x60f) | (8, 0x63f))
                    }
                    Channels::Discrete(_) => flac,
                    _ => false,
                };
                ensure!(known, "Positions des canaux non reconnues");
            }
            let hz = buf.spec().rate();
            ensure!(
                (8000..=384000).contains(&hz) && (rate == 0 || rate == hz || switched),
                "Fréquence audio invalide ou variable"
            );
            if rate == 0 || switched {
                ensure!(
                    !(narrow && hz <= tracks::NARROW_HZ),
                    "AAC à bande répliquée possible"
                );
                // La nouvelle piste reprend à la date de l’ancienne.
                next = if rate == 0 {
                    sample_at(self.start, hz)
                } else {
                    next * i64::from(hz) / i64::from(rate)
                };
                switched = false;
            }
            rate = hz;
            samples.resize(buf.samples_interleaved(), 0.0);
            buf.copy_to_slice_interleaved(&mut samples);
            if samples.is_empty() {
                continue;
            }
            let at = sample_at(pts, hz);
            if at + (samples.len() / channels) as i64 <= next {
                continue;
            }
            // Les PTS Matroska sont souvent arrondis à la milliseconde.
            let tolerance = (hz as i64 * base.numer.get() as i64 / base.denom.get() as i64)
                .min(hz as i64 / 500);
            let start = if emitted && (at - next).abs() <= tolerance {
                next
            } else {
                at
            };
            ensure!(
                start - next <= 60 * hz as i64,
                "Discontinuité audio supérieure à 60 s"
            );
            let (lo, hi) = self.interval();
            let hi = match &self.reader {
                Reader::Fragment(feed) => hi.min(feed.audio_end().unwrap_or(hi)),
                _ => hi,
            };
            let limit = sample_at(hi, hz);
            let floor = sample_at(lo, hz);
            if start + (samples.len() / channels) as i64 <= floor {
                continue;
            }
            while next < start.max(floor).min(limit) {
                let n = (start.max(floor).min(limit) - next).min(2048) as usize;
                if !emit(hz, &[[0.0; N]; 2048][..n])? {
                    return Ok(());
                }
                next += n as i64;
                emitted = true;
            }
            if next >= limit {
                continue;
            }
            let skip = (next - start).max(0) as usize;
            block.clear();
            for frame in samples
                .chunks_exact(channels)
                .skip(skip)
                .take((limit - next) as usize)
            {
                ensure!(frame.iter().all(|v| v.is_finite()), "PCM non fini");
                let mut sample = [0.; N];
                sample[..channels].copy_from_slice(frame);
                if channels == 1 {
                    sample[1] = frame[0];
                }
                block.push(sample);
            }
            if !block.is_empty() && !emit(hz, &block)? {
                return Ok(());
            }
            emitted |= !block.is_empty();
            next += block.len() as i64;
        }
        ensure!(
            emitted || self.strict,
            "Aucun échantillon audio à cette position"
        );
        Ok(())
    }

    fn audio_decoder(&self) -> Result<Box<dyn symphonia::core::codecs::audio::AudioDecoder>> {
        let params = self
            .track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .context("Piste non audio")?;
        Ok(get_codecs().make_audio_decoder(params, &Default::default())?)
    }

    fn local_pixels(&self) -> u32 {
        if !matches!(self.reader, Reader::File(_)) {
            return 0;
        }
        self.track
            .codec_params
            .as_ref()
            .and_then(|p| p.video())
            .map_or(0, |p| {
                u32::from(p.width.unwrap_or(0)) * u32::from(p.height.unwrap_or(0))
            })
    }

    /// Codec de la vidéo, vrai pour HEVC, et configuration du fichier.
    fn video_config(&self) -> Result<(bool, Option<&[u8]>)> {
        let params = self
            .track
            .codec_params
            .as_ref()
            .and_then(|p| p.video())
            .context("Piste non vidéo")?;
        let (hevc, id) = match params.codec {
            CODEC_ID_H264 => (false, VIDEO_EXTRA_DATA_ID_AVC_DECODER_CONFIG),
            CODEC_ID_HEVC => (true, VIDEO_EXTRA_DATA_ID_HEVC_DECODER_CONFIG),
            _ => bail!("Codec vidéo non pris en charge ({})", params.codec),
        };
        let config = params.extra_data.iter().find(|e| e.id == id);
        Ok((hevc, config.map(|e| &*e.data)))
    }

    /// Échelle annoncée par la configuration, si la restitution la suit.
    fn range(&self) -> Result<video::Range> {
        if self.is_mpeg2() || matches!(self.reader, Reader::Avi(_)) {
            return Ok(Default::default());
        }
        let (hevc, config) = self.video_config()?;
        config.map_or(Ok(Default::default()), |c| video::admit_config(hevc, c))
    }

    /// Le système annonce un décodeur matériel pour le codec de cette piste.
    /// La résolution et le profil peuvent encore imposer le décodeur Rust.
    /// Utiliser `Picture::from_hardware` pour connaître le chemin réellement pris.
    pub fn hardware_available(&self) -> bool {
        #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
        {
            self.video_config()
                .is_ok_and(|(hevc, _)| hardware::available(hevc))
        }
        #[cfg(not(all(feature = "materiel", any(target_os = "macos", target_os = "tvos"))))]
        false
    }

    /// Décodeur de la puce, si elle accepte la piste.
    #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
    fn open_chip(&self) -> Option<Video> {
        let (hevc, config) = self.video_config().ok()?;
        let config = match self.reader {
            Reader::Transport(_) => None,
            _ => Some(config?),
        };
        let workers = file_workers(self.local_pixels(), hevc);
        let chip = hardware::Chip::new(hevc, config, workers).ok()?;
        Some(Video::Chip(Box::new(chip)))
    }

    fn is_mpeg2(&self) -> bool {
        self.track
            .codec_params
            .as_ref()
            .and_then(|c| c.video())
            .is_some_and(|p| p.codec == CODEC_ID_MPEG2)
    }

    fn decoder(&mut self) -> Result<Video> {
        if self.is_mpeg2() {
            return Ok(Video::Mpeg2(Default::default()));
        }
        if matches!(self.reader, Reader::Avi(_)) {
            return Ok(Video::Visual(Default::default()));
        }
        #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
        if self.hardware
            && let Some(decoder) = self.chip.take().or_else(|| self.open_chip())
        {
            return Ok(decoder);
        }
        let (hevc, config) = self.video_config()?;
        if matches!(self.reader, Reader::Transport(_)) {
            return Ok(Video::annex_b(hevc));
        }
        Video::new(
            hevc,
            config.context("Configuration AVC/HEVC absente")?,
            file_workers(self.local_pixels(), hevc),
        )
    }
    /// Les images livrées sont triées par PTS, en microsecondes.
    pub fn video(self, mut emit: impl FnMut(Frame) -> Result<bool>) -> Result<()> {
        self.render(false, |f| Ok((emit(f)?, Vec::new())))
    }

    /// Emprunte chaque image pendant le rappel. Le lecteur peut réutiliser sa
    /// mémoire au retour. Pour conserver des images, utiliser `video`.
    /// La réserve des fichiers locaux est bornée. Aucun délai ajouté au direct.
    pub fn video_ref(self, mut emit: impl FnMut(&Frame) -> Result<bool>) -> Result<()> {
        self.render(true, |f| Ok((emit(&f)?, f.pixels)))
    }

    fn render(
        mut self,
        recycle: bool,
        mut emit: impl FnMut(Frame) -> Result<(bool, Vec<u32>)>,
    ) -> Result<()> {
        let mut pixels = Vec::new();
        // Les chemins RGB et par différences travaillent sur des plans Rust.
        self.hardware = false;
        let mut previous_picture = None;
        let mut subtitles = std::mem::take(&mut self.subtitles);
        let grayscale = self.grayscale;
        let start = self.start;
        let reuse = recycle && !grayscale && subtitles.is_empty();
        let mut last = None;
        let mut show = |mut frame: Frame| -> Result<(bool, Vec<u32>)> {
            ensure!(
                last.is_none_or(|t| t < frame.pts),
                "PTS vidéo dupliqué ou désordonné"
            );
            last = Some(frame.pts);
            if grayscale {
                for p in &mut frame.pixels {
                    let luma =
                        (77 * (*p >> 16 & 255) + 150 * (*p >> 8 & 255) + 29 * (*p & 255) + 128)
                            >> 8;
                    *p = luma * 0x010101;
                }
            }
            subtitles.prepare(frame.pts)?;
            subtitles.draw(&mut frame);
            frame.pts -= start;
            emit(frame)
        };
        if !matches!(self.reader, Reader::File(_)) {
            return self.decode(|picture| {
                let frame =
                    picture.render(std::mem::take(&mut pixels), previous_picture.as_ref())?;
                previous_picture = reuse.then_some(picture);
                let (keep, returned) = show(frame)?;
                pixels = returned;
                Ok(keep)
            });
        }

        self.batches(reuse, reuse, |picture| {
            let frame = picture.render(std::mem::take(&mut pixels))?;
            let (keep, returned) = show(frame)?;
            pixels = returned;
            Ok(keep)
        })
    }

    /// Présentation progressive pour les fenêtres. Appliquer les mises à jour
    /// dans l’ordre, même si une image intermédiaire ne passe pas à l’écran.
    pub fn video_updates(
        mut self,
        mut emit: impl FnMut(VideoUpdate) -> Result<bool>,
    ) -> Result<()> {
        if self.grayscale || !self.subtitles.is_empty() || !matches!(self.reader, Reader::File(_)) {
            return self.video(|frame| emit(frame.into()));
        }
        let start = self.start;
        let mut last = None;
        self.hardware = false;
        self.batches(true, true, |picture| {
            let pts = picture.pts - start;
            ensure!(
                last.is_none_or(|t| t < pts),
                "PTS vidéo dupliqué ou désordonné"
            );
            last = Some(pts);
            emit(VideoUpdate {
                pts,
                data: UpdateData::Yuv(picture),
            })
        })
    }

    /// Images décodées en 4:2:0, entières et dans l’ordre de présentation, pour
    /// une application qui les affiche elle-même. Une image écartée ne coûte
    /// alors ni conversion ni copie. Dates relatives à la position demandée.
    pub fn pictures(mut self, mut emit: impl FnMut(Arc<Picture>) -> Result<bool>) -> Result<()> {
        ensure!(
            !self.grayscale && self.subtitles.is_empty(),
            "Sous-titres et gris réservés au rendu RGB"
        );
        let start = self.start;
        let full_range = self.full_range.clone();
        let mut last = None;
        let mut show = |mut picture: Picture| {
            picture.pts -= start;
            picture.full_range = full_range.load(AtomicOrder::Relaxed);
            ensure!(
                last.is_none_or(|t| t < picture.pts),
                "PTS vidéo dupliqué ou désordonné"
            );
            last = Some(picture.pts);
            emit(Arc::new(picture))
        };
        if self.direct_pictures() {
            return self.decode(show);
        }
        self.batches(true, false, |picture| {
            show(picture.into_full().context("Image entière attendue")?)
        })
    }

    // La file du lecteur suffit pour le direct et les surfaces matérielles.
    // Sur Apple TV, ouvrir une seule session pour un fichier et conserver
    // la réserve logicielle si la puce refuse son profil ou ses dimensions.
    fn direct_pictures(&mut self) -> bool {
        if !matches!(self.reader, Reader::File(_)) || cfg!(target_os = "macos") {
            return true;
        }
        #[cfg(all(feature = "materiel", target_os = "tvos"))]
        if self.hardware {
            if self.chip.is_none() {
                self.chip = self.open_chip();
            }
            self.hardware = self.chip.is_some();
            return self.hardware;
        }
        cfg!(any(windows, target_os = "linux", target_os = "android"))
            && (1..=FULL_HD).contains(&self.local_pixels())
    }

    // `reuse` choisit la réserve des fichiers, `changes` la livraison des
    // seules différences entre deux images.
    fn batches(
        self,
        reuse: bool,
        changes: bool,
        mut emit: impl FnMut(video::Prepared) -> Result<bool>,
    ) -> Result<()> {
        // La TV HD doit pouvoir anticiper un changement de plan. La réserve
        // ne concerne que les fichiers locaux HD avec réemploi du tampon.
        let pixels = self.local_pixels();
        let tv_file = cfg!(target_os = "tvos") && reuse;
        let uhd = tv_file && pixels >= 3840 * 2160;
        let mac_file = cfg!(target_os = "macos") && reuse;
        let mac_uhd = mac_file && pixels >= UHD;
        let group = if mac_file { hd_group(pixels) } else { None };
        let full_hd = tv_file && pixels == 1920 * 1080;
        let hd = full_hd || (tv_file && pixels == 1280 * 720);
        // Sur A8, le premier changement de plan AVC épuise une réserve
        // de six images. La file peut continuer à se remplir après l’amorçage.
        let codec = self
            .track
            .codec_params
            .as_ref()
            .and_then(|p| p.video())
            .map(|p| p.codec);
        // Fichiers locaux avec réemploi uniquement. Après le premier lot,
        // publier chaque image dès sa disponibilité. En AVC sur Linux ARM64,
        // trois images suffisent pour amorcer la file du décodeur à deux fils.
        // Sur Windows, pictures() alimente déjà la file du lecteur.
        // Garder la réserve de rendu intégrale et celle du HEVC Linux.
        let pc_slots = pc_file_slots(pixels, reuse, codec).map(|slots| {
            if cfg!(windows) && !changes {
                slots.min(4)
            } else {
                slots
            }
        });
        let pc_uhd = pc_slots.is_some();
        let avc_uhd = mac_uhd && pixels == UHD && codec == Some(CODEC_ID_H264);
        let hevc_uhd = mac_uhd && pixels == UHD && codec == Some(CODEC_ID_HEVC);
        let avc_full_hd = full_hd && codec == Some(CODEC_ID_H264);
        // La taille du canal en régime établi est distincte du premier lot.
        let slots = if let Some(slots) = pc_slots {
            slots
        } else if group.is_some() {
            2
        } else if full_hd {
            // Les 14 images d'amorçage AVC partagent cette réserve avec
            // les suivantes. La lecture par différences garde ses lots.
            if changes { 24 } else { 16 }
        } else if hd {
            5
        } else if avc_uhd {
            UHD_RESERVE_FRAMES - 1
        } else if mac_uhd {
            uhd_slots(pixels, codec == Some(CODEC_ID_HEVC))
        } else {
            0
        };
        let depth = AtomicUsize::new(0);
        let ready = avc_uhd.then_some(&depth);
        std::thread::scope(|scope| {
            // Le premier lot détermine la capacité. Publier le récepteur
            // une seule fois, même si le film se termine avant la cible.
            let (connect, open) = std::sync::mpsc::sync_channel(1);
            let worker = std::thread::Builder::new()
                .name("vibe-lib-video".into())
                .spawn_scoped(scope, move || {
                    #[cfg(any(target_os = "tvos", all(feature = "cadence", target_os = "macos")))]
                    apple_clock::video_worker();
                    // Budget de départ, ajustable une seule fois sur Mac.
                    let mib = 1024 * 1024;
                    let mut budget = if pc_uhd {
                        ((slots + 1) * UHD as usize * 3 / 2).div_ceil(mib)
                    } else if avc_uhd {
                        2 * UHD_BYTES / mib
                    } else if full_hd {
                        72
                    } else if hd {
                        24
                    } else if pixels >= 3840 * 2160 {
                        UHD_BYTES / mib
                    } else {
                        32
                    } * mib;
                    let mut reference = video::History::default();
                    let mut batch = Vec::new();
                    let mut bytes = 0;
                    // En lecture sans réemploi, livrer immédiatement.
                    let mut limit = if pc_uhd {
                        slots + 1
                    } else if avc_uhd {
                        AVC_PRIME
                    } else if uhd {
                        // Sur A8, attendre une autre image UHD coûte plusieurs périodes.
                        1
                    } else if avc_full_hd {
                        14
                    } else if full_hd {
                        8
                    } else if hd {
                        16
                    } else if reuse {
                        7
                    } else {
                        1
                    };
                    // Le délai de préparation commence à la première image
                    // décodée, après ouverture et réordonnancement.
                    let mut due = None;
                    let mut first_ready = None;
                    let mut priming = mac_uhd || group.is_some();
                    let mut per_slot = 1;
                    let mut queue = None;
                    let mut send = |batch: &mut Vec<video::Prepared>, budget: &mut usize| {
                        let count = batch.len();
                        if queue.is_none() {
                            let capacity = if avc_uhd {
                                // Le nombre total de places reste borné. Sur un
                                // démarrage lent, garder la remise immédiate.
                                if count <= UHD_RESERVE_FRAMES {
                                    per_slot = 2;
                                }
                                // Le consommateur garde la paire courante,
                                // le producteur peut en préparer une autre.
                                if per_slot == 2 {
                                    UHD_RESERVE_FRAMES / 2 - 2
                                } else {
                                    slots.max(count.saturating_sub(1))
                                }
                            } else if hevc_uhd && count > 10 {
                                // Le premier lot étendu partage la file de la
                                // suite du film. Ne pas doubler sa capacité.
                                count - 1
                            } else {
                                slots
                            };
                            let (tx, rx) = std::sync::mpsc::sync_channel(capacity);
                            connect.send(rx).ok()?;
                            queue = Some(tx);
                        }
                        if let Some(ready) = ready {
                            // Incrément avant l’envoi, car le lecteur peut
                            // recevoir le lot avant le retour de send.
                            ready.fetch_add(count, AtomicOrder::Relaxed);
                        }
                        let split =
                            pc_uhd || avc_uhd || (hevc_uhd && count > 10) || (full_hd && !changes);
                        send_video_batch(queue.as_ref()?, batch, split.then_some(per_slot))?;
                        if hd {
                            *budget = if full_hd { 3 } else { 6 } * mib;
                        }
                        Some((
                            if full_hd || uhd || mac_uhd || pc_uhd {
                                // Une file basse doit pouvoir être alimentée
                                // sans attendre l’image suivante.
                                if ready.is_some_and(|q| q.load(AtomicOrder::Relaxed) < 3) {
                                    1
                                } else {
                                    per_slot
                                }
                            } else if let Some(size) = group {
                                size
                            } else if hd {
                                4
                            } else {
                                (count + 1).next_power_of_two().min(24)
                            },
                            Some(
                                std::time::Instant::now()
                                    + std::time::Duration::from_millis(if per_slot == 2 {
                                        80
                                    } else if hd {
                                        160
                                    } else {
                                        20 * count as u64
                                    }),
                            ),
                        ))
                    };
                    let result = self.decode_buffered(ready, |picture| {
                        let picture =
                            video::Prepared::from_picture(picture, &mut reference, changes);
                        let n = picture.bytes();
                        if !batch.is_empty() && bytes + n > budget {
                            let Some(next) = send(&mut batch, &mut budget) else {
                                return Ok(false);
                            };
                            (limit, due) = next;
                            priming = false;
                            bytes = 0;
                        }
                        bytes += n;
                        batch.push(picture);
                        let now = std::time::Instant::now();
                        if priming {
                            let first = *first_ready.get_or_insert(now);
                            let count = if mac_uhd { 4 } else { 3 };
                            if (avc_uhd || hevc_uhd) && batch.len() == UHD_RESERVE_FRAMES {
                                limit = uhd_preroll(
                                    batch[0].pts,
                                    batch[UHD_RESERVE_FRAMES - 1].pts,
                                    now - first,
                                );
                                if limit > UHD_RESERVE_FRAMES {
                                    budget = 4 * UHD_RESERVE_BYTES;
                                    due = Some(first + std::time::Duration::from_secs(5));
                                }
                            } else if avc_uhd {
                                if batch.len() == AVC_PRIME {
                                    limit = avc_start_limit(
                                        batch[0].pts,
                                        batch[AVC_PRIME - 1].pts,
                                        now - first,
                                    );
                                    if limit > AVC_PRIME {
                                        budget = UHD_RESERVE_BYTES;
                                        due = Some(first + avc_start_timeout(now - first));
                                    }
                                }
                            } else if hevc_uhd
                                && matches!(batch.len(), 4 | 10)
                                && hevc_needs_reserve(
                                    batch[0].pts,
                                    batch[batch.len() - 1].pts,
                                    now - first,
                                )
                            {
                                // Attendre la mise en route des fils HEVC puis
                                // mesurer le débit réel à la seizième image.
                                budget = UHD_RESERVE_BYTES;
                                limit = UHD_RESERVE_FRAMES;
                                due = Some(
                                    first + std::time::Duration::from_millis(UHD_START_CAP_MS),
                                );
                            } else if batch.len() == count
                                && slow_start(batch[0].pts, batch[count - 1].pts, now - first)
                            {
                                // Le premier lot peut doubler si les premières
                                // images arrivent à peine en temps réel. Les
                                // dates de présentation restent inchangées.
                                let ms = if mac_uhd { 400 } else { 640 };
                                budget *= 2;
                                limit = if mac_uhd { 10 } else { 16 };
                                due = Some(first + std::time::Duration::from_millis(ms));
                            }
                        }
                        let deadline = *due.get_or_insert_with(|| {
                            now + std::time::Duration::from_millis(if pc_uhd {
                                500
                            } else if avc_uhd || hevc_uhd {
                                UHD_START_CAP_MS
                            } else if avc_full_hd {
                                2000
                            } else if full_hd || uhd {
                                1000
                            } else if hd {
                                700
                            } else {
                                150
                            })
                        });
                        if batch.len() >= limit || bytes + n > budget || now >= deadline {
                            let Some(next) = send(&mut batch, &mut budget) else {
                                return Ok(false);
                            };
                            (limit, due) = next;
                            priming = false;
                            bytes = 0;
                        }
                        Ok(true)
                    });
                    if !batch.is_empty() {
                        let _ = send(&mut batch, &mut budget);
                    }
                    result
                })?;
            if let Ok(rx) = open.recv() {
                for batch in rx {
                    for picture in batch {
                        if let Some(ready) = ready {
                            ready.fetch_sub(1, AtomicOrder::Relaxed);
                        }
                        if !emit(picture)? {
                            return Ok(());
                        }
                    }
                }
            }
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("Arrêt du décodeur vidéo"))?
        })
    }

    fn decode(self, deliver: impl FnMut(video::Picture) -> Result<bool>) -> Result<()> {
        self.decode_buffered(None, deliver)
    }

    fn decode_buffered(
        mut self,
        _ready: Option<&AtomicUsize>,
        mut deliver: impl FnMut(video::Picture) -> Result<bool>,
    ) -> Result<()> {
        // Ouverte avant le décodeur, elle se ferme après lui.
        #[cfg(all(feature = "reserve", any(target_os = "linux", windows)))]
        let _blocks = memory::Session::open();
        let mut decoder = self.decoder()?;
        let pixels = self.local_pixels();
        let mut pace = (adaptive_file(pixels) && !decoder.on_chip()).then(|| DecodePace {
            uhd: pixels >= UHD,
            avc_reserve_us: (pixels == UHD && matches!(&decoder, Video::Avc(..))).then_some(0),
            ..DecodePace::default()
        });
        let mut promote = None;
        let mut pending = Vec::new();
        let mut decoded = false;
        let mut active_floor = 0;
        // La borne basse est fixe pour un fichier. Aucune image admise
        // ne peut précéder celle qui tombe exactement sur cette borne.
        let floor = matches!(self.reader, Reader::File(_)).then(|| self.interval().0);
        // Les paramètres peuvent voyager avec les images et changer en cours
        // de route.
        let inspect = self.strict;
        let mut range = video::Range::default();
        if inspect {
            range.join(self.range()?)?;
            self.full_range.store(range.is_full(), AtomicOrder::Relaxed);
        }
        loop {
            let mut previous = self.interval();
            let packet = self.packet()?;
            let current = self.interval();
            let reset = packet.as_ref().is_some_and(|p| p.2);
            if reset
                && let Reader::Transport(feed) = &self.reader
                && feed.video_floor != active_floor
            {
                active_floor = feed.video_floor;
                if active_floor > 0 {
                    previous.1 = previous.1.min(active_floor);
                    pending.retain(|f: &video::Picture| f.pts < previous.1);
                }
            }
            let frames = if packet.is_none() || reset {
                decoder.finish()?
            } else {
                Vec::new()
            };
            let more = packet.is_some();
            let incoming = if let Some((pts, p, _)) = packet {
                if reset {
                    decoder = self.decoder()?;
                    if inspect {
                        range.join(self.range()?)?;
                    }
                }
                // Seule la file du fichier AVC UHD sur Mac donne un niveau.
                // L’indication est consultative. Une lecture concurrente un
                // peu ancienne ne change ni l’ordre ni les dates de sortie.
                #[cfg(all(feature = "cadence", target_os = "macos"))]
                if let Some(depth) = _ready
                    && let Video::Avc(video::AvcDecoder::Parallel(d, _), ..) = &mut decoder
                {
                    d.set_before_picture(Some(
                        if depth.load(AtomicOrder::Relaxed) < UHD_RESERVE_FRAMES / 2 {
                            apple_clock::urgent_picture
                        } else {
                            apple_clock::video_worker
                        },
                    ));
                }
                if inspect && !matches!(decoder, Video::Mpeg2(_) | Video::Visual(_)) {
                    let hevc = decoder.is_hevc();
                    if video::admit_access(hevc, decoder.prefix(), &p.data, &mut range)? {
                        self.captions.store(true, AtomicOrder::Relaxed);
                    }
                    self.full_range.store(range.is_full(), AtomicOrder::Relaxed);
                }
                let start = pace.as_ref().map(|_| std::time::Instant::now());
                let frames = decoder.push_packet(pts, p.data.into_vec(), &mut promote)?;
                if let (Some(p), Some(t)) = (&mut pace, start) {
                    p.elapsed += t.elapsed();
                }
                frames
            } else {
                Vec::new()
            };
            for (frame, (lo, hi)) in frames
                .into_iter()
                .map(|f| (f, previous))
                .chain(incoming.into_iter().map(|f| (f, current)))
            {
                if (lo..hi).contains(&frame.pts) {
                    let i = pending.partition_point(|f: &video::Picture| f.pts >= frame.pts);
                    pending.insert(i, frame);
                }
            }
            let keep = if more { decoder.hold() } else { 0 };
            while pending.len() > keep
                || (!decoded && pending.last().is_some_and(|f| Some(f.pts) == floor))
            {
                decoded = true;
                let frame = pending.pop().context("File vidéo vide")?;
                if let Some(p) = &mut pace
                    && if let Some(depth) = _ready {
                        p.observe_buffered(frame.pts, depth.load(AtomicOrder::Relaxed))
                    } else {
                        p.observe(frame.pts)
                    }
                {
                    promote = Some(p.workers(frame.pts, matches!(&decoder, Video::Hevc(..))));
                    pace = None;
                }
                if !deliver(frame)? {
                    return Ok(());
                }
            }
            if !more {
                break;
            }
        }
        ensure!(decoded || self.strict, "Aucune image");
        Ok(())
    }
}

pub fn sample_at(us: i64, rate: u32) -> i64 {
    ((us as i128 * rate as i128 + 500_000).div_euclid(1_000_000)) as i64
}

/// Attend une échéance monotone sans reporter la date après une préemption.
pub fn wait_until_presentation(due: std::time::Instant) {
    if due <= std::time::Instant::now() {
        return;
    }
    #[cfg(any(target_os = "tvos", all(feature = "cadence", target_os = "macos")))]
    apple_clock::wait_until(due);
    #[cfg(not(any(target_os = "tvos", all(feature = "cadence", target_os = "macos"))))]
    std::thread::sleep(due.saturating_duration_since(std::time::Instant::now()));
}

/// Classe de service du fil qui présente les images. Sans effet ailleurs que
/// sur les systèmes Apple.
pub fn presentation_thread() {
    #[cfg(all(feature = "cadence", target_os = "macos"))]
    apple_clock::urgent_picture();
    #[cfg(target_os = "tvos")]
    apple_clock::video_worker();
}

/// Classe de service d’un fil qui décode pour une présentation en cours.
pub fn decoding_thread() {
    #[cfg(any(target_os = "tvos", all(feature = "cadence", target_os = "macos")))]
    apple_clock::video_worker();
}

/// Attente relative pour les appelants qui ne possèdent pas de date absolue.
pub fn wait_for_presentation(delay: std::time::Duration) {
    if let Some(due) = std::time::Instant::now().checked_add(delay) {
        wait_until_presentation(due);
    } else {
        std::thread::sleep(delay);
    }
}

#[test]
fn presentation_wait_never_returns_early() {
    use std::time::{Duration, Instant};
    for delay in [
        Duration::ZERO,
        Duration::from_micros(1),
        Duration::from_millis(5),
    ] {
        let now = Instant::now();
        wait_for_presentation(delay);
        assert!(now.elapsed() >= delay);
        let due = Instant::now() + delay;
        wait_until_presentation(due);
        assert!(Instant::now() >= due);
        wait_until_presentation(due);
    }
}

pub fn micros(frames: u64, rate: u32) -> i64 {
    (frames as u128 * 1_000_000 / rate as u128) as i64
}

#[test]
fn bounded_reordering_delivers_before_eight_packets() -> Result<()> {
    for name in ["tests/media/b264.mp4", "tests/media/b265.mp4"] {
        let mut input = Input::select(Path::new(name), TrackType::Video, None)?.unwrap();
        let mut decoder = input.decoder()?;
        let mut pending = Vec::new();
        for n in 1..=7 {
            let (pts, p, reset) = input.packet()?.unwrap();
            assert!(!reset);
            pending.extend(decoder.push(pts, &p.data)?);
            if pending.len() > decoder.hold() {
                assert_eq!(pending.iter().map(|p| p.pts).min(), Some(0));
                println!("{name} première image après {n} paquets");
                break;
            }
        }
        assert!(pending.len() > decoder.hold(), "{name}");
    }
    Ok(())
}

#[test]
fn presentation_floor_keeps_all_b_frames_after_seek() -> Result<()> {
    for name in ["tests/media/b264.mp4", "tests/media/b265.mp4"] {
        let timeline = |start| -> Result<Vec<i64>> {
            let video = Input::local(Path::new(name), TrackType::Video, None, start)?.unwrap();
            let mut pts = Vec::new();
            video.decode(|p| {
                pts.push(p.pts);
                Ok(true)
            })?;
            Ok(pts)
        };
        let full = timeline(0)?;
        assert_eq!(full.first(), Some(&0));
        assert!(full.windows(2).all(|p| p[0] < p[1]));
        for start in [full[1] - 1, full[1], full[1] + 1] {
            let expected: Vec<_> = full.iter().copied().filter(|&t| t >= start).collect();
            assert_eq!(timeline(start)?, expected, "{name} à {start} µs");
        }
    }
    Ok(())
}

#[test]
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
fn local_uhd_queue_needs_texture_reuse_and_a_supported_codec() {
    assert_eq!(pc_file_slots(UHD, true, None), None);
    for (codec, slots) in [
        (CODEC_ID_H264, if cfg!(windows) { 9 } else { 4 }),
        (CODEC_ID_HEVC, 11),
    ] {
        assert_eq!(pc_file_slots(UHD, true, Some(codec)), Some(slots));
        assert_eq!(pc_file_slots(UHD, false, Some(codec)), None);
        for pixels in [0, FULL_HD, UHD - 1, UHD + 1] {
            assert_eq!(pc_file_slots(pixels, true, Some(codec)), None);
        }
    }
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn linux_uhd_workers_do_not_affect_other_files_or_streams() {
    let n = std::thread::available_parallelism().map_or(2, |n| n.get().min(3));
    assert_eq!(file_workers(UHD, true), n);
    assert_eq!(file_workers(UHD, false), n);
    for hevc in [true, false] {
        assert_eq!(file_workers(0, hevc), 1);
        assert_eq!(file_workers(FULL_HD, hevc), 1);
        assert_eq!(file_workers(UHD - 1, hevc), 1);
        assert_eq!(file_workers(UHD + 1, hevc), 2);
    }
}
