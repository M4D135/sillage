//! Pistes annoncées par un média, y compris celles que Vibe Lib ne lit pas.
//! L’ordre, les noms et le choix par défaut suivent VLC 3. Une application
//! présente ainsi la même liste avec l’un ou l’autre moteur.
use crate::{
    Origin, probe,
    timing::{be32, be64, find, movie, required, track_field},
    ts::Announced,
    video,
};
use anyhow::{Context, Result, bail, ensure};
use std::io::SeekFrom;
use symphonia::core::{
    codecs::{
        CodecParameters,
        audio::{AudioCodecParameters, well_known::CODEC_ID_AAC},
        video::well_known::{CODEC_ID_H264, CODEC_ID_HEVC, extra_data::*},
    },
    formats::{FormatReader, SeekMode, SeekTo, Track, TrackType},
    io::MediaSource,
    units::Timestamp,
};
use symphonia::default::get_codecs;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TrackInfo {
    /// Numéro Matroska, piste MP4 ou PID, à rendre à `Input`.
    pub id: u32,
    pub kind: TrackKind,
    pub name: Option<String>,
    /// Code ISO 639 du conteneur, absent s’il est indéterminé.
    pub language: Option<String>,
    /// Rang du choix automatique. `None` pour une piste que seul
    /// l’utilisateur peut retenir.
    pub priority: Option<i32>,
    /// Piste que le conteneur désigne, avant toute priorité.
    pub designated: bool,
    /// Motif pour lequel Vibe Lib ne lit pas cette piste.
    pub refusal: Option<String>,
}

impl TrackInfo {
    fn new(id: u32, kind: TrackKind) -> Self {
        Self {
            id,
            kind,
            name: None,
            language: None,
            priority: Some(0),
            designated: false,
            refusal: (kind == TrackKind::Subtitle).then(|| "Sous-titres".into()),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inventory {
    /// Ordre de création des pistes dans VLC. Leur rang leur sert
    /// d’identifiant dans un fichier.
    pub tracks: Vec<TrackInfo>,
    pub duration_us: Option<i64>,
    /// Le conteneur a un index. Sans lui, une reprise relirait le fichier.
    pub indexed: bool,
}

impl Inventory {
    /// Pistes d’un fichier MP4 ou Matroska. L’erreur signale un média dont
    /// la lecture par piste ignorerait une particularité.
    pub fn read(origin: &dyn Origin) -> Result<Self> {
        Self::inspect(origin, false).map(|p| p.0)
    }

    /// Lit une seule fois les métadonnées et indique la largeur du bus TV.
    /// Les applications stéréo conservent les refus de Inventory::read.
    pub fn read_for_tv(origin: &dyn Origin) -> Result<(Self, usize)> {
        Self::inspect(origin, true)
    }

    fn inspect(origin: &dyn Origin, surround: bool) -> Result<(Self, usize)> {
        let mut source = origin.open()?;
        let mut head = [0; 8];
        source.read_exact(&mut head)?;
        if head[..4] == *b"RIFF" {
            crate::autonome::Avi::open(source).map_err(anyhow::Error::msg)?;
            return Ok((
                Self {
                    tracks: vec![TrackInfo::new(0, TrackKind::Video)],
                    ..Self::default()
                },
                2,
            ));
        }
        let mut all = if head[..4] == [0x1a, 0x45, 0xdf, 0xa3] {
            Matroska::read(&mut *source)?.inventory()?
        } else if matches!(
            &head[4..],
            b"ftyp" | b"moov" | b"mdat" | b"free" | b"skip" | b"wide"
        ) {
            source.seek(SeekFrom::Start(0))?;
            mp4(&mut *source)?
        } else {
            bail!("Conteneur non pris en charge");
        };
        drop(source);
        let reader = probe(origin)?;
        let selected = all.choice(TrackKind::Audio).map(|t| t.id);
        let mut width = 2;
        for track in &mut all.tracks {
            if track.kind == TrackKind::Subtitle || track.refusal.is_some() {
                continue;
            }
            let params = reader
                .tracks()
                .iter()
                .find(|t| t.id == track.id)
                .and_then(|t| t.codec_params.as_ref());
            let wide = surround && selected == Some(track.id) && track.kind == TrackKind::Audio;
            if let Err(error) = readable(track.kind, params, wide) {
                track.refusal = Some(format!("{error:#}"));
            } else if wide && let Some(CodecParameters::Audio(p)) = params {
                width = p.channels.as_ref().map_or(2, |c| c.count().max(2));
            }
        }
        Ok((all, width))
    }

    /// Pistes d’un programme MPEG-TS, dans l’ordre de sa table.
    pub(crate) fn transport(announced: &[Announced]) -> Self {
        let mut tracks = Vec::new();
        for stream in announced {
            announced_tracks(stream, &mut tracks);
        }
        Self {
            tracks,
            ..Default::default()
        }
    }

    /// La piste vidéo, si Vibe Lib rend ce média comme VLC le montrerait.
    pub fn playable(&self) -> Result<u32> {
        let videos: Vec<_> = self.of(TrackKind::Video).collect();
        let [video] = videos[..] else {
            bail!("{} pistes vidéo", videos.len());
        };
        for (track, name) in [
            (Some(video), "Vidéo"),
            (self.choice(TrackKind::Audio), "Son"),
            (self.choice(TrackKind::Subtitle), "Affichage"),
        ] {
            if let Some(reason) = track.and_then(|t| t.refusal.as_ref()) {
                bail!("{name}. {reason}");
            }
        }
        Ok(video.id)
    }

    pub fn of(&self, kind: TrackKind) -> impl Iterator<Item = &TrackInfo> {
        self.tracks.iter().filter(move |t| t.kind == kind)
    }

    /// Choix de VLC 3 sans préférence de langue. Les sous-titres ne
    /// s’affichent d’eux-mêmes que si le conteneur les désigne.
    pub fn choice(&self, kind: TrackKind) -> Option<&TrackInfo> {
        self.of(kind).find(|t| t.designated).or_else(|| {
            let mut best: Option<&TrackInfo> = None;
            for track in self.of(kind).filter(|t| t.priority.is_some()) {
                if best.is_none_or(|b| track.priority > b.priority) {
                    best = Some(track);
                }
            }
            best.filter(|_| kind != TrackKind::Subtitle)
        })
    }
}

/// Une bande répliquée accompagne en pratique toutes les fréquences de base
/// jusqu’à celle-ci.
pub(crate) const NARROW_HZ: u32 = 24_000;

/// Vrai pour une AAC dont la configuration n’exclut pas la bande répliquée. Le
/// décodeur ne la voit pas et ne rendrait que la moitié basse du spectre.
pub(crate) fn maybe_narrow(p: &AudioCodecParameters) -> bool {
    // Objet 2, trois drapeaux nuls, puis l’extension 0x2b7 de l’objet 5 dont
    // le drapeau de présence est nul. L’encodeur de FFmpeg l’écrit toujours.
    let excluded = |config: &[u8]| {
        let Some(&[a, b, c, d, e]) = config.first_chunk() else {
            return false;
        };
        let bits = u64::from_be_bytes([0, 0, 0, a, b, c, d, e]);
        bits >> 35 == 2
            && bits >> 31 & 15 != 15
            && bits >> 24 & 7 == 0
            && bits >> 7 & 0x1_ffff == 0x2b7 << 6 | 5 << 1
    };
    p.codec == CODEC_ID_AAC && !p.extra_data.as_deref().is_some_and(excluded)
}

/// Vérifie qu’un décodeur existe et que sa sortie sera fidèle.
fn readable(kind: TrackKind, params: Option<&CodecParameters>, wide: bool) -> Result<()> {
    match (kind, params) {
        (TrackKind::Video, Some(CodecParameters::Video(p))) => {
            let (hevc, id) = match p.codec {
                CODEC_ID_H264 => (false, VIDEO_EXTRA_DATA_ID_AVC_DECODER_CONFIG),
                CODEC_ID_HEVC => (true, VIDEO_EXTRA_DATA_ID_HEVC_DECODER_CONFIG),
                _ => bail!("Codec vidéo {}", p.codec),
            };
            let config = p
                .extra_data
                .iter()
                .find(|e| e.id == id)
                .context("Configuration vidéo absente")?;
            video::admit_config(hevc, &config.data).map(drop)
        }
        (TrackKind::Audio, Some(CodecParameters::Audio(p))) => {
            ensure!(
                p.channels
                    .as_ref()
                    .is_none_or(|c| c.count() <= 2 || (wide && matches!(c.count(), 6 | 8))),
                "Plus de deux canaux"
            );
            ensure!(
                !maybe_narrow(p) || p.sample_rate.is_none_or(|hz| hz > NARROW_HZ),
                "AAC à bande répliquée possible"
            );
            get_codecs().make_audio_decoder(p, &Default::default())?;
            Ok(())
        }
        _ => bail!("Codec inconnu"),
    }
}

/// Place le lecteur sur l’image clé qui précède `start`, ou un peu avant
/// cette date pour le son. Rend la date du premier paquet utile à la vidéo.
pub(crate) fn seek_matroska(
    origin: &dyn Origin,
    reader: &mut Box<dyn FormatReader>,
    track: &Track,
    kind: TrackType,
    start: i64,
) -> Result<Option<i64>> {
    let mut source = origin.open()?;
    let index = Matroska::read(&mut *source)?;
    let base = track.time_base.context("Base de temps absente")?;
    let ticks = |us: i64| {
        i128::from(us) * i128::from(base.denom.get()) / (i128::from(base.numer.get()) * 1_000_000)
    };
    let video = kind == TrackType::Video;
    // Laisser au décodeur audio un préroulage pour sa transformée.
    let target = ticks(if video {
        start
    } else {
        (start - 250_000).max(0)
    });
    let mut cues = index
        .cues
        .iter()
        .filter(|(_, id)| !video || *id == track.id)
        .map(|(time, _)| i128::from(*time))
        .filter(|&time| time <= target);
    let first = cues.next();
    let Some(cue) = cues.next_back().or(first) else {
        return Ok(None);
    };
    let to = i64::try_from(if video { cue } else { target })?;
    if to == 0 {
        return Ok(None);
    }
    if let Some((offset, mut cues)) = index.cue_body {
        // Symphonia 0.6.1 utilise CueTime comme origine du groupe si un
        // CueRelativePosition saute son Timestamp. Une piste audio placée
        // avant l’image clé décale alors les deux horloges. Garder la position
        // du groupe et laisser le lecteur en lire la véritable origine.
        if hide_relative(&mut cues, &[0xbb, 0xb7, 0xf0])? {
            use crate::{Hint, MediaSourceStream};
            let view = crate::timing::MovieView::region(source, offset, cues)?;
            let stream = MediaSourceStream::new(Box::new(view), Default::default());
            let mut hint = Hint::new();
            hint.with_extension("mkv");
            *reader = symphonia::default::get_probe().probe(
                &hint,
                stream,
                Default::default(),
                Default::default(),
            )?;
        }
    }
    reader.seek(
        SeekMode::Accurate,
        SeekTo::Timestamp {
            ts: Timestamp::new(to),
            track_id: track.id,
        },
    )?;
    Ok(video.then_some(to))
}

/// Dans la seule vue de lecture, remplacer les identifiants F0 par Void.
/// Les tailles, les positions des groupes et les blocs audio et vidéo restent intacts.
fn hide_relative(mut data: &mut [u8], path: &[u32]) -> Result<bool> {
    let mut changed = false;
    while !data.is_empty() {
        let (id, size, head) = element(data)?;
        let len = usize::try_from(size.context("Longueur de repère inconnue")?)?;
        ensure!(len <= data.len() - head, "Repère tronqué");
        if id == path[0] {
            if path.len() == 1 {
                data[0] = 0xec;
                changed = true;
            } else {
                changed |= hide_relative(&mut data[head..head + len], &path[1..])?;
            }
        }
        data = &mut data[head + len..];
    }
    Ok(changed)
}

const MAX_ELEMENT: u64 = 64 * 1024 * 1024;

/// Longueur du préfixe, valeur sans le bit de longueur. `None` pour une
/// taille inconnue, tous ses bits étant à un.
fn size(b: &[u8]) -> Result<(usize, Option<u64>)> {
    let first = *b.first().context("Élément Matroska tronqué")?;
    let n = first.leading_zeros() as usize + 1;
    ensure!(n <= 8, "Taille Matroska invalide");
    let bytes = b.get(..n).context("Élément Matroska tronqué")?;
    let raw = bytes.iter().fold(0u64, |v, &b| v << 8 | u64::from(b));
    let mask = (1u64 << (7 * n)) - 1;
    Ok((n, (raw & mask != mask).then_some(raw & mask)))
}

/// Identifiant, taille du contenu et longueur de l’en-tête.
fn element(b: &[u8]) -> Result<(u32, Option<u64>, usize)> {
    let first = *b.first().context("Élément Matroska tronqué")?;
    let n = first.leading_zeros() as usize + 1;
    ensure!(n <= 4, "Identifiant Matroska invalide");
    let id = b.get(..n).context("Élément Matroska tronqué")?;
    let id = id.iter().fold(0u32, |v, &b| v << 8 | u32::from(b));
    let (len, size) = size(&b[n..])?;
    Ok((id, size, n + len))
}

/// Éléments d’un contenu déjà chargé.
fn children(mut data: &[u8]) -> impl Iterator<Item = Result<(u32, &[u8])>> {
    std::iter::from_fn(move || {
        if data.is_empty() {
            return None;
        }
        let item = element(data).and_then(|(id, size, head)| {
            let end = usize::try_from(size.context("Taille Matroska inconnue")?)?
                .checked_add(head)
                .context("Taille Matroska excessive")?;
            let body = data.get(head..end).context("Élément Matroska tronqué")?;
            data = &data[end..];
            Ok((id, body))
        });
        if item.is_err() {
            data = &[];
        }
        Some(item)
    })
}

fn number(b: &[u8]) -> Result<u64> {
    ensure!(b.len() <= 8, "Entier Matroska trop long");
    Ok(b.iter().fold(0, |v, &b| v << 8 | u64::from(b)))
}

fn text(b: &[u8]) -> Option<String> {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    (end > 0).then(|| String::from_utf8_lossy(&b[..end]).into_owned())
}

struct Entry {
    number: u32,
    kind: u64,
    codec: Option<String>,
    name: Option<String>,
    language: String,
    ietf: Option<String>,
    default: bool,
    forced: bool,
    enabled: bool,
    /// Transformation des paquets ou de l’image que Vibe Lib n’applique pas.
    altered: Option<&'static str>,
}

struct Matroska {
    entries: Vec<Entry>,
    scale: u64,
    duration: Option<f64>,
    cues: Vec<(u64, u32)>,
    cue_body: Option<(u64, Vec<u8>)>,
}

impl Matroska {
    fn read(source: &mut dyn MediaSource) -> Result<Self> {
        const SEEK_HEAD: u32 = 0x114d_9b74;
        const INFO: u32 = 0x1549_a966;
        const TRACKS: u32 = 0x1654_ae6b;
        const CUES: u32 = 0x1c53_bb6b;
        const CHAPTERS: u32 = 0x1043_a770;
        const CLUSTER: u32 = 0x1f43_b675;
        let total = source.byte_len().unwrap_or(u64::MAX);
        let head = |at: u64, source: &mut dyn MediaSource| -> Result<_> {
            let mut bytes = [0; 12];
            let n = usize::try_from(total.saturating_sub(at).min(12))?;
            source.seek(SeekFrom::Start(at))?;
            source.read_exact(&mut bytes[..n])?;
            element(&bytes[..n])
        };
        let (id, size, len) = head(0, source)?;
        ensure!(id == 0x1a45_dfa3, "En-tête Matroska absent");
        let start = size.context("En-tête Matroska sans taille")? + len as u64;
        let (id, _, len) = head(start, source)?;
        ensure!(id == 0x1853_8067, "Segment Matroska absent");
        let base = start + len as u64;
        let mut file = Self {
            entries: Vec::new(),
            scale: 1_000_000,
            duration: None,
            cues: Vec::new(),
            cue_body: None,
        };
        let mut later = Vec::new();
        let mut seen = Vec::new();
        let mut position = base;
        let mut scan = true;
        for _ in 0..10_000 {
            let at = if scan && position < total {
                position
            } else {
                scan = false;
                match later.pop() {
                    Some((id, _)) if seen.contains(&id) => continue,
                    Some((_, at)) => at,
                    None => break,
                }
            };
            let (id, size, len) = head(at, source)?;
            if scan && id == CLUSTER {
                scan = false;
                continue;
            }
            let wanted = [SEEK_HEAD, INFO, TRACKS, CUES, CHAPTERS].contains(&id);
            let Some(size) = size else {
                ensure!(!wanted, "Élément Matroska sans taille");
                scan = false;
                continue;
            };
            if scan {
                position = at
                    .checked_add(size)
                    .and_then(|p| p.checked_add(len as u64))
                    .context("Taille Matroska excessive")?;
            }
            if !wanted || (id != SEEK_HEAD && seen.contains(&id)) {
                continue;
            }
            seen.push(id);
            ensure!(size <= MAX_ELEMENT, "Élément Matroska trop grand");
            let mut body = vec![0; size as usize];
            source.seek(SeekFrom::Start(at + len as u64))?;
            source.read_exact(&mut body)?;
            match id {
                SEEK_HEAD => {
                    for seek in children(&body) {
                        let (0x4dbb, seek) = seek? else { continue };
                        let (mut id, mut at) = (0, None);
                        for field in children(seek) {
                            match field? {
                                (0x53ab, b) => id = number(b)?,
                                (0x53ac, b) => at = base.checked_add(number(b)?),
                                _ => {}
                            }
                        }
                        if let (Ok(id), Some(at)) = (u32::try_from(id), at)
                            && at < total
                        {
                            later.push((id, at));
                        }
                    }
                }
                INFO => file.info(&body)?,
                TRACKS => {
                    for entry in children(&body) {
                        if let (0xae, body) = entry? {
                            file.entries.push(Entry::read(body)?);
                        }
                    }
                }
                CUES => {
                    file.cues(&body)?;
                    file.cue_body = Some((at + len as u64, body));
                }
                _ => chapters(&body)?,
            }
        }
        file.entries.sort_by_key(|t| t.number);
        Ok(file)
    }

    fn info(&mut self, body: &[u8]) -> Result<()> {
        for field in children(body) {
            match field? {
                (0x2a_d7b1, b) => self.scale = number(b)?,
                (0x4489, b) => {
                    self.duration = match b.len() {
                        4 => Some(f32::from_be_bytes(b.try_into()?).into()),
                        8 => Some(f64::from_be_bytes(b.try_into()?)),
                        _ => None,
                    }
                }
                // Segment suivi ou précédé d’un autre fichier.
                (0x3e_b923 | 0x3c_b923, b) if !b.is_empty() => {
                    bail!("Segments Matroska liés")
                }
                _ => {}
            }
        }
        ensure!(self.scale > 0, "Échelle Matroska nulle");
        Ok(())
    }

    fn cues(&mut self, body: &[u8]) -> Result<()> {
        for point in children(body) {
            let (0xbb, point) = point? else { continue };
            let mut time = None;
            for field in children(point) {
                match field? {
                    (0xb3, b) => time = Some(number(b)?),
                    (0xb7, b) => {
                        for place in children(b) {
                            if let (0xf7, id) = place?
                                && let Some(time) = time
                            {
                                self.cues.push((time, u32::try_from(number(id)?)?));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        self.cues.sort_unstable();
        Ok(())
    }

    /// Règles de `ComputeTrackPriority` et `ESCreate` dans VLC 3.
    fn inventory(self) -> Result<Inventory> {
        let mut tracks = Vec::new();
        for kind in [TrackKind::Video, TrackKind::Audio] {
            ensure!(
                self.entries
                    .iter()
                    .all(|e| e.enabled || e.kind() != Some(kind)),
                "Piste Matroska désactivée"
            );
        }
        let flagged = |kind| {
            self.entries
                .iter()
                .any(|e| e.kind() == Some(kind) && (e.default || e.forced))
        };
        let mut lone = [flagged(TrackKind::Video), flagged(TrackKind::Audio)];
        let mut chosen = [None::<usize>; 3];
        for entry in &self.entries {
            let Some(kind) = entry.kind().filter(|_| entry.codec.is_some()) else {
                continue;
            };
            let mut default = entry.default;
            if let Some(found) = lone.get_mut(kind as usize)
                && !std::mem::replace(found, true)
            {
                default = true;
            }
            let mut track = TrackInfo::new(entry.number, kind);
            track.name.clone_from(&entry.name);
            let code = entry.ietf.as_deref().unwrap_or(&entry.language);
            let code = code.split('-').next().unwrap_or_default();
            track.language = (!matches!(code, "" | "und")).then(|| code.into());
            track.priority = Some(match (entry.forced, default) {
                (true, _) => 2,
                (_, true) => 1,
                _ => 0,
            });
            if let Some(reason) = entry.altered {
                track.refusal = Some(reason.into());
            }
            if default || entry.forced {
                let slot = &mut chosen[kind as usize];
                if slot.is_none() || default {
                    *slot = Some(tracks.len());
                }
            }
            tracks.push(track);
        }
        for i in chosen.into_iter().flatten() {
            tracks[i].designated = true;
        }
        Ok(Inventory {
            tracks,
            indexed: !self.cues.is_empty(),
            duration_us: self
                .duration
                .map(|d| d * self.scale as f64 / 1000.0)
                .filter(|us| us.is_finite() && (1.0..6e11).contains(us))
                .map(|us| us as i64),
        })
    }
}

impl Entry {
    fn kind(&self) -> Option<TrackKind> {
        match self.kind {
            1 => Some(TrackKind::Video),
            2 => Some(TrackKind::Audio),
            17 => Some(TrackKind::Subtitle),
            _ => None,
        }
    }

    fn read(body: &[u8]) -> Result<Self> {
        let mut entry = Self {
            number: 0,
            kind: 0,
            codec: None,
            name: None,
            language: "eng".into(),
            ietf: None,
            default: true,
            forced: false,
            enabled: true,
            altered: None,
        };
        for field in children(body) {
            match field? {
                (0xd7, b) => entry.number = u32::try_from(number(b)?)?,
                (0x83, b) => entry.kind = number(b)?,
                (0x86, b) => entry.codec = text(b),
                (0x536e, b) => entry.name = text(b),
                (0x22_b59c, b) => entry.language = text(b).unwrap_or_default(),
                (0x22_b59d, b) => entry.ietf = text(b),
                (0x88, b) => entry.default = number(b)? != 0,
                (0x55aa, b) => entry.forced = number(b)? != 0,
                (0xb9, b) => entry.enabled = number(b)? != 0,
                (0x6d80, _) => entry.altered = Some("Paquets Matroska compressés"),
                (0xe0, b) => {
                    for field in children(b) {
                        match field? {
                            (0x54aa | 0x54bb | 0x54cc | 0x54dd, b) if number(b)? != 0 => {
                                entry.altered = Some("Recadrage Matroska");
                            }
                            (0x9a, b) if number(b)? == 1 => {
                                entry.altered = Some("Vidéo entrelacée");
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(entry)
    }
}

/// VLC suit les chapitres ordonnés, la lecture par piste les ignorerait.
fn chapters(body: &[u8]) -> Result<()> {
    for edition in children(body) {
        let (0x45b9, edition) = edition? else {
            continue;
        };
        for field in children(edition) {
            if let (0x45dd, b) = field? {
                ensure!(number(b)? == 0, "Chapitres Matroska ordonnés");
            }
        }
    }
    Ok(())
}

/// Codes de langue des anciens fichiers QuickTime, dans l’ordre d’Apple.
const MAC_LANGUAGES: [&str; 25] = [
    "eng", "fra", "deu", "ita", "nld", "swe", "spa", "dan", "por", "nor", "heb", "jpn", "ara",
    "fin", "gre", "isl", "mlt", "tur", "hrv", "zho", "urd", "hin", "tha", "kor", "lit",
];

fn mp4_language(mdhd: &[u8]) -> Result<Option<String>> {
    let at = if mdhd.first() == Some(&1) { 32 } else { 20 };
    let code = (be32(mdhd, at)? >> 16) as u16;
    if code < 0x400 {
        return Ok(MAC_LANGUAGES
            .get(usize::from(code))
            .map(|&code| code.to_owned()));
    }
    let letters = [(code >> 10) & 31, (code >> 5) & 31, code & 31];
    let text: String = letters
        .into_iter()
        .map(|c| (c as u8 + b'`') as char)
        .collect();
    Ok((letters.iter().all(|c| (1..=26).contains(c)) && !matches!(&*text, "und")).then_some(text))
}

/// Règles de `MP4_TrackSetup` dans VLC 3.
fn mp4(source: &mut dyn MediaSource) -> Result<Inventory> {
    let mut brand = [0; 12];
    source.read_exact(&mut brand)?;
    let quicktime = &brand[4..] == b"ftypqt  ";
    source.seek(SeekFrom::Start(0))?;
    let (_, moov) = movie(source)?;
    let mvhd = required(&moov, b"mvhd")?;
    let scale = track_field(mvhd)?;
    ensure!(scale > 0, "Échelle de temps MP4 nulle");
    let length = |b: &[u8]| -> Result<u64> {
        Ok(if b.first() == Some(&1) {
            be64(b, 24)?
        } else {
            be32(b, 16)?.into()
        })
    };
    let mut traks = Vec::new();
    let mut boxes = &moov[..];
    while let Some(trak) = find(&mut boxes, b"trak")? {
        traks.push(trak);
    }
    let optional = |mut data, tag| find(&mut data, tag);
    let mut chapters = Vec::new();
    let mut enabled = false;
    for trak in &traks {
        enabled |= be32(required(trak, b"tkhd")?, 0)? & 1 != 0;
        if let Some(tref) = optional(trak, b"tref")?
            && let Some(ids) = optional(tref, b"chap")?
        {
            for id in ids.chunks_exact(4) {
                chapters.push(be32(id, 0)?);
            }
        }
    }
    let mut tracks = Vec::new();
    let mut longest = None;
    for trak in traks {
        let mdia = required(trak, b"mdia")?;
        let (Some(mdhd), Some(hdlr)) = (optional(mdia, b"mdhd")?, optional(mdia, b"hdlr")?) else {
            continue;
        };
        let kind = match hdlr.get(8..12).context("hdlr tronqué")? {
            b"vide" => TrackKind::Video,
            b"soun" => TrackKind::Audio,
            b"tx3g" | b"text" | b"subp" | b"subt" | b"sbtl" | b"clcp" => TrackKind::Subtitle,
            _ => continue,
        };
        let tkhd = required(trak, b"tkhd")?;
        let id = track_field(tkhd)?;
        let chapter = chapters.contains(&id);
        if chapter && !quicktime {
            continue;
        }
        let mut track = TrackInfo::new(id, kind);
        track.language = mp4_language(mdhd)?;
        let units = track_field(mdhd)?;
        ensure!(units > 0, "Échelle mdhd nulle");
        if kind != TrackKind::Subtitle {
            let us = u128::from(length(mdhd)?) * 1_000_000 / u128::from(units);
            longest = longest.max(i64::try_from(us).ok());
        }
        if let Some(udta) = optional(trak, b"udta")? {
            // Une boîte udta peut finir par quatre octets nuls.
            let mut rest = udta;
            while rest.len() >= 8 {
                let Ok(size) = usize::try_from(be32(rest, 0)?) else {
                    break;
                };
                let Some(body) = rest.get(8..size) else {
                    break;
                };
                match &rest[4..8] {
                    b"name" => track.name = text(body),
                    b"tsel" => bail!("Groupes de pistes MP4"),
                    _ => {}
                }
                rest = &rest[size..];
            }
        }
        if let Some(edts) = optional(trak, b"edts")?
            && let Some(elst) = optional(edts, b"elst")?
        {
            let wide = elst.first() == Some(&1);
            let rows = elst.get(8..).context("elst tronquée")?;
            for row in rows.chunks_exact(if wide { 20 } else { 12 }) {
                let (duration, media) = if wide {
                    (be64(row, 0)?, be64(row, 8)? as i64)
                } else {
                    (be32(row, 0)?.into(), i64::from(be32(row, 4)? as i32))
                };
                if media >= 0 && duration > 0 {
                    // L’édition la plus précoce l’emporte.
                    track.priority = Some(i32::MAX - i32::try_from(media).unwrap_or(i32::MAX));
                    break;
                }
            }
        }
        if chapter || (enabled && be32(tkhd, 0)? & 1 == 0) {
            track.priority = None;
        } else if !enabled {
            track.priority = Some(0);
        }
        match kind {
            TrackKind::Video => {
                let at = if tkhd.first() == Some(&1) { 52 } else { 40 };
                let cell = |i: usize| be32(tkhd, at + 4 * i).map(|v| v as i32);
                if cell(1)? != 0 || cell(3)? != 0 || cell(0)? <= 0 || cell(4)? <= 0 {
                    track.refusal = Some("Vidéo pivotée".into());
                }
            }
            TrackKind::Subtitle => {
                let stbl = required(required(mdia, b"minf")?, b"stbl")?;
                let stsd = required(stbl, b"stsd")?;
                // Sous-titres imposés dans la description d’un texte 3GPP.
                track.designated = matches!(stsd.get(12..16), Some(b"tx3g" | b"text"))
                    && be32(stsd, 24)? & 0xc000_0000 != 0;
            }
            TrackKind::Audio => {}
        }
        tracks.push(track);
    }
    let duration = u128::from(length(mvhd)?) * 1_000_000 / u128::from(scale);
    Ok(Inventory {
        tracks,
        indexed: true,
        duration_us: i64::try_from(duration)
            .ok()
            .filter(|&us| us > 0 && us < 604_800_000_000)
            .or(longest),
    })
}

/// Règles de `PIDFillFormat` et `PMTSetupEs0x06` dans VLC 3.
fn announced_tracks(stream: &Announced, tracks: &mut Vec<TrackInfo>) {
    let descriptors = || {
        let mut rest = &stream.descriptors[..];
        std::iter::from_fn(move || {
            let (&tag, tail) = rest.split_first()?;
            let (&n, tail) = tail.split_first()?;
            let (body, next) = tail.split_at_checked(usize::from(n))?;
            rest = next;
            Some((tag, body))
        })
    };
    let find = |tag: u8| descriptors().find(|d| d.0 == tag).map(|d| d.1);
    let registered = |name: &[u8]| descriptors().any(|(tag, b)| tag == 5 && b.starts_with(name));
    let audio = |codec: &str| (TrackKind::Audio, Some(format!("Codec audio {codec}")));
    let video = |codec: &str| (TrackKind::Video, Some(format!("Codec vidéo {codec}")));
    let text = |code: &[u8]| {
        let code = String::from_utf8_lossy(code).into_owned();
        (!matches!(&*code, "" | "und" | "\0\0\0")).then_some(code)
    };
    let private = stream.kind >= 0x80;
    let (kind, refusal) = match stream.kind {
        _ if private && registered(b"AC-3") => audio("AC-3"),
        _ if private && registered(b"EAC3") => audio("E-AC-3"),
        _ if private && (registered(b"DTS")) => audio("DTS"),
        _ if private && registered(b"BSSD") => audio("SMPTE 302M"),
        _ if private && registered(b"VC-1") => video("VC-1"),
        0x1b => (TrackKind::Video, None),
        0x24 => (TrackKind::Video, None),
        0x0f => (TrackKind::Audio, None),
        0x02 => (TrackKind::Video, None),
        0x01 | 0x80 => video("MPEG-2"),
        0x10 => video("MPEG-4"),
        0x42 => video("AVS"),
        0x03 | 0x04 => audio("MPEG"),
        0x11 => audio("AAC LATM"),
        0x1c => audio("AAC brut"),
        0x81 | 0x91 => audio("AC-3"),
        0x87 => audio("E-AC-3"),
        0x83 => audio("LPCM"),
        0x84 | 0x94 => audio("SDDS"),
        0x85 | 0x8a => audio("DTS"),
        0x82 | 0x92 => (TrackKind::Subtitle, None),
        0x06 => {
            if registered(b"EAC3") || find(0x7a).is_some() {
                audio("E-AC-3")
            } else if registered(b"AC-3") || find(0x6a).is_some() || find(0x81).is_some() {
                audio("AC-3")
            } else if registered(b"Opus") {
                audio("Opus")
            } else if registered(b"DTS") || find(0x73).is_some() {
                audio("DTS")
            } else if registered(b"BSSD") && find(0x59).is_none() {
                audio("SMPTE 302M")
            } else if registered(b"HEVC") {
                video("HEVC privé")
            } else {
                return captions(stream.pid, find, text, tracks);
            }
        }
        _ => return,
    };
    let mut track = TrackInfo::new(stream.pid.into(), kind);
    if kind != TrackKind::Subtitle {
        track.refusal = refusal;
    }
    if kind != TrackKind::Video
        && let Some([a, b, c, kind, ..]) = find(0x0a)
    {
        track.language = text(&[*a, *b, *c]);
        match kind {
            0 => track.priority = Some(1),
            1 => track.name = Some("clean effects".into()),
            2 => track.name = Some("hearing impaired".into()),
            _ => {}
        }
    }
    tracks.push(track);
}

/// Télétexte et sous-titres DVB. La première page garde le PID, les autres
/// reçoivent le rang que VLC leur donne.
fn captions<'a>(
    pid: u16,
    find: impl Fn(u8) -> Option<&'a [u8]>,
    text: impl Fn(&[u8]) -> Option<String>,
    tracks: &mut Vec<TrackInfo>,
) {
    let mut pages = Vec::new();
    let subtitles = find(0x59).unwrap_or_default();
    let dvb = |kind: u8| matches!(kind, 0x10..=0x14 | 0x20..=0x24);
    let first = subtitles
        .chunks_exact(8)
        .map(|s| s[3])
        .find(|&kind| dvb(kind) || (1..=3).contains(&kind));
    if first.is_some_and(dvb) {
        for s in subtitles.chunks_exact(8) {
            let name = match s[3] {
                0x10..=0x14 => Some("DVB subtitles"),
                0x20..=0x24 => Some("DVB subtitles: hearing impaired"),
                _ => None,
            };
            pages.push((name, text(&s[..3])));
        }
    } else if first.is_some() || [0x45, 0x46, 0x56].iter().any(|&t| find(t).is_some()) {
        const NAMES: [&str; 5] = [
            "Teletext",
            "Teletext subtitles",
            "Teletext: additional information",
            "Teletext: program schedule",
            "Teletext subtitles: hearing impaired",
        ];
        let name = |kind: u8| NAMES.get(usize::from(kind).wrapping_sub(1)).copied();
        for tag in [0x46, 0x56] {
            for page in find(tag).unwrap_or_default().chunks_exact(5) {
                if page[3] >> 3 < 6 {
                    pages.push((name(page[3] >> 3), text(&page[..3])));
                }
            }
        }
        for s in subtitles.chunks_exact(8) {
            match s[3] {
                1 => pages.push((name(2), text(&s[..3]))),
                2 | 3 => pages.push((name(3), text(&s[..3]))),
                _ => {}
            }
        }
        if pages.is_empty() {
            pages.push((name(1), None));
        }
    }
    for (i, (name, language)) in pages.into_iter().enumerate() {
        let id = if i == 0 {
            pid.into()
        } else {
            tracks.len() as u32
        };
        let mut track = TrackInfo::new(id, TrackKind::Subtitle);
        track.name = name.map(Into::into);
        track.language = language;
        tracks.push(track);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LocalFile;

    fn ebml(id: u32, body: &[u8]) -> Vec<u8> {
        let id = id.to_be_bytes();
        let mut out = id[id.iter().position(|&b| b != 0).unwrap()..].to_vec();
        out.extend((body.len() as u64 | 1 << 56).to_be_bytes());
        out.extend(body);
        out
    }
    fn entry(number: u8, kind: u8, extra: &[(u32, &[u8])]) -> Vec<u8> {
        let mut body = [
            ebml(0xd7, &[number]),
            ebml(0x83, &[kind]),
            ebml(0x86, b"X_TEST"),
        ]
        .concat();
        for (id, data) in extra {
            body.extend(ebml(*id, data));
        }
        ebml(0xae, &body)
    }
    fn file(entries: &[Vec<u8>], extra: &[Vec<u8>]) -> std::io::Cursor<Vec<u8>> {
        let body = [ebml(0x1654_ae6b, &entries.concat()), extra.concat()].concat();
        std::io::Cursor::new([ebml(0x1a45_dfa3, &[]), ebml(0x1853_8067, &body)].concat())
    }
    fn listed(entries: &[Vec<u8>]) -> Inventory {
        Matroska::read(&mut file(entries, &[]))
            .unwrap()
            .inventory()
            .unwrap()
    }

    #[test]
    fn matroska_default_audio_is_the_one_vlc_designates() {
        // Sans drapeau, la première piste. Avec plusieurs, la dernière.
        let off = (0x88, &[0u8][..]);
        let all = listed(&[entry(1, 1, &[]), entry(2, 2, &[off]), entry(3, 2, &[off])]);
        assert_eq!(all.choice(TrackKind::Audio).unwrap().id, 2);
        let all = listed(&[entry(1, 1, &[]), entry(2, 2, &[]), entry(3, 2, &[])]);
        assert_eq!(all.choice(TrackKind::Audio).unwrap().id, 3);
        let forced = (0x55aa, &[1u8][..]);
        let all = listed(&[
            entry(1, 1, &[]),
            entry(2, 2, &[off, forced]),
            entry(3, 2, &[off, forced]),
        ]);
        assert_eq!(all.choice(TrackKind::Audio).unwrap().id, 2);
    }

    #[test]
    fn matroska_subtitles_show_only_when_flagged() {
        let off = (0x88, &[0u8][..]);
        let all = listed(&[entry(4, 17, &[off]), entry(1, 1, &[])]);
        assert_eq!(all.tracks[0].id, 1);
        assert!(all.choice(TrackKind::Subtitle).is_none());
        let all = listed(&[entry(1, 1, &[]), entry(4, 17, &[])]);
        assert_eq!(all.choice(TrackKind::Subtitle).unwrap().id, 4);
    }

    #[test]
    fn matroska_names_and_languages() {
        let all = listed(&[
            entry(1, 2, &[(0x536e, b"Version originale")]),
            entry(2, 2, &[(0x22_b59c, b"und")]),
            entry(3, 2, &[(0x22_b59c, b"fre"), (0x22_b59d, b"fr-CA")]),
            entry(4, 3, &[]),
        ]);
        let seen: Vec<_> = all
            .tracks
            .iter()
            .map(|t| (t.name.as_deref(), t.language.as_deref()))
            .collect();
        assert_eq!(
            seen,
            [
                (Some("Version originale"), Some("eng")),
                (None, None),
                (None, Some("fr"))
            ]
        );
    }

    #[test]
    fn matroska_features_left_to_another_player() {
        let packed = listed(&[entry(1, 1, &[(0x6d80, &[])])]);
        assert!(packed.tracks[0].refusal.is_some());
        let ordered = ebml(0x1043_a770, &ebml(0x45b9, &ebml(0x45dd, &[1])));
        assert!(Matroska::read(&mut file(&[entry(1, 1, &[])], &[ordered])).is_err());
        let linked = ebml(0x1549_a966, &ebml(0x3e_b923, &[7; 16]));
        assert!(Matroska::read(&mut file(&[entry(1, 1, &[])], &[linked])).is_err());
        assert!(Matroska::read(&mut std::io::Cursor::new(b"\x1a\x45\xdf\xa3".to_vec())).is_err());
    }

    #[test]
    fn local_files_list_the_same_tracks_as_vlc() -> Result<()> {
        let read = |name: &str| {
            Inventory::read(&LocalFile(format!("tests/media/{name}"))).map(|all| {
                all.tracks
                    .iter()
                    .map(|t| (t.kind, t.refusal.is_none()))
                    .collect::<Vec<_>>()
            })
        };
        use TrackKind::*;
        assert_eq!(read("avc.mp4")?, [(Video, true), (Audio, true)]);
        assert_eq!(read("hevc.mp4")?, [(Video, true), (Audio, true)]);
        let mkv = Inventory::read(&LocalFile("tests/media/matroska.mkv"))?;
        assert!(mkv.of(Video).count() == 1 && mkv.duration_us.is_some());
        assert!(read("sample.mp3").is_err());
        Ok(())
    }

    #[test]
    fn only_an_explicit_absence_excludes_replicated_bands() {
        let narrow = |config: Option<&[u8]>| {
            let mut p = AudioCodecParameters::new();
            p.for_codec(CODEC_ID_AAC);
            if let Some(config) = config {
                p.with_extra_data(config.into());
            }
            maybe_narrow(&p)
        };
        // 16 kHz mono, écrit par l’encodeur de FFmpeg.
        assert!(!narrow(Some(&[0x14, 0x08, 0x56, 0xe5, 0x00])));
        assert!(narrow(Some(&[0x14, 0x08, 0x56, 0xe5, 0x80])));
        assert!(narrow(Some(&[0x14, 0x08])));
        assert!(narrow(Some(&[0x2c, 0x08, 0x56, 0xe5, 0x00])));
        assert!(narrow(None));
        assert!(!maybe_narrow(&AudioCodecParameters::new()));
    }

    #[test]
    fn transport_tables_follow_vlc() {
        let stream = |pid, kind, descriptors: &[u8]| Announced {
            pid,
            kind,
            descriptors: descriptors.to_vec(),
        };
        let all = Inventory::transport(&[
            stream(256, 0x1b, &[]),
            stream(257, 0x0f, b"\x0a\x04eng\x03"),
            stream(258, 0x0f, b"\x0a\x04fra\x00"),
            stream(259, 0x06, b"\x6a\x01\x00\x0a\x04deu\x00"),
            stream(
                260,
                0x06,
                b"\x59\x10fra\x10\x00\x01\x00\x01fra\x20\x00\x02\x00\x02",
            ),
            stream(261, 0x06, b"\x56\x05fra\x09\x00"),
            stream(262, 0x05, &[]),
        ]);
        let ids: Vec<_> = all.tracks.iter().map(|t| t.id).collect();
        assert_eq!(ids, [256, 257, 258, 259, 260, 5, 261]);
        assert_eq!(all.choice(TrackKind::Audio).unwrap().id, 258);
        assert!(all.tracks[3].refusal.is_some());
        let names: Vec<_> = all
            .of(TrackKind::Subtitle)
            .map(|t| (t.name.as_deref().unwrap(), t.language.as_deref().unwrap()))
            .collect();
        assert_eq!(
            names,
            [
                ("DVB subtitles", "fra"),
                ("DVB subtitles: hearing impaired", "fra"),
                ("Teletext", "fra")
            ]
        );
        assert!(all.choice(TrackKind::Subtitle).is_none());
    }
}
