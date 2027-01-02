//! Index des fragments ISO BMFF. Les positions des échantillons restent dans le fichier
//! ou le segment courant. Les temps de composition sont ajoutés avant toute conversion.
use crate::{
    Input, Reader, Subtitles, Timing,
    timing::{be32, be64, find, header, required, track_field},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::Arc,
};
use symphonia::core::{
    codecs::{
        CodecParameters,
        audio::{AudioCodecParameters, well_known::CODEC_ID_AAC},
        video::{
            VideoCodecParameters, VideoExtraData,
            well_known::{CODEC_ID_H264, CODEC_ID_HEVC, extra_data::*},
        },
    },
    formats::{Track, TrackType},
    packet::Packet,
    units::{Duration, TimeBase, Timestamp},
};

const MAX_BOX: u64 = 32 * 1024 * 1024;
const MAX_SAMPLES: usize = 2_000_000;

#[derive(Clone, Copy, Default)]
struct Defaults {
    duration: u32,
    size: u32,
    flags: u32,
}
pub struct Stream {
    pub track: Track,
    scale: u32,
    time: Timing,
    defaults: Defaults,
    pub(crate) name: &'static str,
}

pub struct Init {
    pub streams: BTreeMap<u32, Stream>,
}

fn descriptor(mut b: &[u8], tag: u8) -> Result<&[u8]> {
    ensure!(b.first() == Some(&tag), "Descripteur ES absent");
    b = &b[1..];
    let mut size = 0usize;
    for _ in 0..4 {
        let (&len, tail) = b.split_first().context("Descripteur ES tronqué")?;
        b = tail;
        size = size * 128 + (len & 127) as usize;
        if len & 128 == 0 {
            return b.get(..size).context("Taille ES incorrecte");
        }
    }
    bail!("Longueur ES excessive")
}

fn codec(stsd: &[u8]) -> Result<(CodecParameters, &'static str)> {
    ensure!(
        be32(stsd, 4)? == 1,
        "Une description d’échantillon attendue"
    );
    let (tag, size, head) = header(&stsd[8..], (stsd.len() - 8) as u64)?;
    let entry = &stsd[8 + head as usize..8 + size as usize];
    match &tag {
        b"avc1" | b"avc3" | b"hvc1" | b"hev1" => {
            let avc = &tag[..2] == b"av";
            let cfg = required(
                entry.get(78..).context("Entrée vidéo courte")?,
                if avc { b"avcC" } else { b"hvcC" },
            )?;
            let mut p = VideoCodecParameters::default();
            p.for_codec(if avc { CODEC_ID_H264 } else { CODEC_ID_HEVC });
            p.add_extra_data(VideoExtraData {
                id: if avc {
                    VIDEO_EXTRA_DATA_ID_AVC_DECODER_CONFIG
                } else {
                    VIDEO_EXTRA_DATA_ID_HEVC_DECODER_CONFIG
                },
                data: Box::from(cfg),
            });
            Ok((CodecParameters::Video(p), if avc { "Avc" } else { "Hevc" }))
        }
        b"wvtt" | b"stpp" => {
            use symphonia::core::codecs::subtitle::{
                SubtitleCodecParameters, well_known::CODEC_ID_WEBVTT,
            };
            let mut params = SubtitleCodecParameters::new();
            let config = entry
                .get(8..)
                .context("Description de sous-titres tronquée")?;
            let name = if &tag == b"wvtt" {
                params.for_codec(CODEC_ID_WEBVTT);
                std::str::from_utf8(required(config, b"vttC")?)?;
                "wvtt"
            } else {
                ensure!(
                    config.iter().filter(|&&b| b == 0).count() >= 3,
                    "Description stpp tronquée"
                );
                "stpp"
            };
            Ok((CodecParameters::Subtitle(params), name))
        }
        b"mp4a" => {
            let esds = required(entry.get(28..).context("Entrée audio courte")?, b"esds")?;
            let es = descriptor(esds.get(4..).context("esds")?, 3)?;
            ensure!(
                es.len() >= 3 && es[2] & 0xe0 == 0,
                "Options ES non prises en charge"
            );
            let decoder = descriptor(&es[3..], 4)?;
            ensure!(
                decoder.len() >= 13 && decoder[0] == 0x40,
                "Audio MPEG-4 AAC requis"
            );
            let asc = descriptor(&decoder[13..], 5)?;
            ensure!(
                (2..=64).contains(&asc.len()) && asc[0] >> 3 == 2,
                "Configuration AAC-LC attendue"
            );
            let mut audio = AudioCodecParameters::new();
            audio
                .for_codec(CODEC_ID_AAC)
                .with_extra_data(Box::from(asc));
            Ok((CodecParameters::Audio(audio), "Aac"))
        }
        _ => bail!(
            "Description MP4 non prise en charge {:?}",
            std::str::from_utf8(&tag)?
        ),
    }
}

impl Init {
    fn parse(moov: &[u8]) -> Result<Self> {
        let movie = track_field(required(moov, b"mvhd")?)?;
        ensure!(movie != 0, "Échelle MP4 nulle");
        let mut mvex = required(moov, b"mvex")?;
        let mut defaults = BTreeMap::new();
        while let Some(t) = find(&mut mvex, b"trex")? {
            ensure!(be32(t, 8)? == 1, "Description trex non prise en charge");
            defaults.insert(
                be32(t, 4)?,
                Defaults {
                    duration: be32(t, 12)?,
                    size: be32(t, 16)?,
                    flags: be32(t, 20)?,
                },
            );
        }
        let mut streams = BTreeMap::new();
        let mut boxes = moov;
        while let Some(trak) = find(&mut boxes, b"trak")? {
            let id = track_field(required(trak, b"tkhd")?)?;
            let mdia = required(trak, b"mdia")?;
            let scale = track_field(required(mdia, b"mdhd")?)?;
            ensure!(scale > 0, "Échelle de piste nulle");
            let mut time = Timing::default();
            let mut t = trak;
            if let Some(edts) = find(&mut t, b"edts")? {
                time.edits(required(edts, b"elst")?, movie)?;
            }
            let stbl = required(required(mdia, b"minf")?, b"stbl")?;
            let (params, name) = codec(required(stbl, b"stsd")?)?;
            let mut track = Track::new(id);
            if params.is_subtitle() {
                let mdhd = required(mdia, b"mdhd")?;
                let off = if mdhd[0] == 1 { 32 } else { 20 };
                let code = be32(mdhd, off)? >> 16;
                let letters = [(code >> 10) & 31, (code >> 5) & 31, code & 31];
                track.language = Some(if letters.iter().all(|c| (1..=26).contains(c)) {
                    letters
                        .into_iter()
                        .map(|c| (c as u8 + b'`') as char)
                        .collect()
                } else {
                    String::from("und")
                });
            }
            track
                .with_codec_params(params)
                .with_time_base(TimeBase::try_new(1, 1_000_000).context("Base de temps")?);
            let stream = Stream {
                track,
                scale,
                name,
                time,
                defaults: defaults
                    .remove(&id)
                    .context("trex manquant ou piste dupliquée")?,
            };
            streams.insert(id, stream);
        }
        ensure!(!streams.is_empty(), "Initialisation MP4 vide");
        Ok(Self { streams })
    }

    pub fn from_bytes(data: &[u8]) -> Result<Self> {
        Self::parse(required(data, b"moov")?)
    }

    pub fn tracks(&self) -> Vec<Value> {
        self.streams
            .iter()
            .map(|(id, s)| json!({"id":id,"codec":s.name,"timescale":s.scale,"language":s.track.language}))
            .collect()
    }
    pub fn select(&self, kind: TrackType, id: Option<u32>) -> Option<&Stream> {
        self.streams
            .values()
            .find(|s| s.track.track_type() == Some(kind) && id.is_none_or(|v| s.track.id == v))
    }
    pub(crate) fn caption(&self, lang: Option<&str>) -> Result<&Stream> {
        let mut choices = self.streams.values().filter(|s| {
            matches!(s.name, "wvtt" | "stpp")
                && lang.is_none_or(|l| {
                    s.track
                        .language
                        .as_deref()
                        .is_some_and(|code| code.eq_ignore_ascii_case(l))
                })
        });
        let stream = choices.next().context("Piste de sous-titres MP4 absente")?;
        ensure!(choices.next().is_none(), "Sous-titres MP4 ambigus");
        Ok(stream)
    }

    pub fn lead(&self) -> i64 {
        self.select(TrackType::Video, None)
            .map_or(0, |s| s.time.empty_us)
    }
}

struct Sample {
    pos: u64,
    size: u32,
    pts: i64,
    end: i64,
    key: bool,
}
struct Table {
    samples: Arc<[Sample]>,
    end: i64,
}
pub struct Movie {
    pub(crate) init: Arc<Init>,
    tables: BTreeMap<u32, Table>,
    fragments: usize,
}

fn field(b: &[u8], pos: &mut usize) -> Result<u32> {
    let value = be32(b, *pos)?;
    *pos += 4;
    Ok(value)
}

impl Stream {
    fn us(&self, ticks: i128) -> Result<i64> {
        let t = (ticks - i128::from(self.time.media_time)) * 1_000_000 / i128::from(self.scale)
            + i128::from(self.time.empty_us);
        ensure!(t.abs() <= 604_800_000_000, "Temps MP4 excessif");
        Ok(t as i64)
    }
    fn runs(
        &self,
        traf: &[u8],
        moof: u64,
        mdat: std::ops::Range<u64>,
        out: &mut Vec<Sample>,
    ) -> Result<()> {
        let tfhd = required(traf, b"tfhd")?;
        let flags = be32(tfhd, 0)?;
        ensure!(flags & 0x10000 == 0, "Fragment de durée vide");
        let mut i = 8;
        let base = if flags & 1 != 0 {
            i += 8;
            be64(tfhd, 8)?
        } else {
            moof
        };
        if flags & 2 != 0 {
            ensure!(field(tfhd, &mut i)? == 1, "Changement de description");
        }
        let mut d = self.defaults;
        if flags & 8 != 0 {
            d.duration = field(tfhd, &mut i)?;
        }
        if flags & 16 != 0 {
            d.size = field(tfhd, &mut i)?;
        }
        if flags & 32 != 0 {
            d.flags = field(tfhd, &mut i)?;
        }
        let tfdt = required(traf, b"tfdt")?;
        let mut ticks = match be32(tfdt, 0)? >> 24 {
            0 => i128::from(be32(tfdt, 4)?),
            1 => i128::from(be64(tfdt, 4)?),
            _ => bail!("Version tfdt"),
        };
        let mut cursor = traf;
        ensure!(find(&mut cursor, b"senc")?.is_none(), "Fragment chiffré");
        cursor = traf;
        let mut next = None;
        while let Some(run) = find(&mut cursor, b"trun")? {
            let f = be32(run, 0)?;
            let n = be32(run, 4)? as usize;
            ensure!(
                f >> 24 <= 1 && n > 0 && n <= MAX_SAMPLES - out.len(),
                "trun non pris en charge"
            );
            let mut p = 8;
            let mut offset = if f & 1 != 0 {
                base.checked_add_signed(field(run, &mut p)? as i32 as i64)
                    .context("Position de données invalide")?
            } else {
                next.or_else(|| (flags & 1 != 0).then_some(base))
                    .context("Position trun absente")?
            };
            let first = if f & 4 != 0 {
                field(run, &mut p)?
            } else {
                d.flags
            };
            for j in 0..n {
                let dur = if f & 256 != 0 {
                    field(run, &mut p)?
                } else {
                    d.duration
                };
                let size = if f & 512 != 0 {
                    field(run, &mut p)?
                } else {
                    d.size
                };
                let fl = if f & 1024 != 0 {
                    field(run, &mut p)?
                } else if j == 0 {
                    first
                } else {
                    d.flags
                };
                let cto = if f & 2048 != 0 {
                    field(run, &mut p)?
                } else {
                    0
                };
                let cto = if f >> 24 == 1 {
                    i128::from(cto as i32)
                } else {
                    i128::from(cto)
                };
                ensure!(
                    dur > 0
                        && size > 0
                        && size as u64 <= MAX_BOX
                        && mdat.contains(&offset)
                        && u64::from(size) <= mdat.end - offset,
                    "Échantillon hors mdat ou durée nulle"
                );
                let pts = self.us(ticks + cto)?;
                ticks += i128::from(dur);
                out.push(Sample {
                    pos: offset,
                    size,
                    pts,
                    end: self.us(ticks + cto)?,
                    key: fl & 0x10000 == 0,
                });
                offset += u64::from(size);
            }
            ensure!(p == run.len(), "Taille trun incohérente");
            next = Some(offset);
        }
        ensure!(next.is_some(), "trun absent");
        Ok(())
    }
}

impl Movie {
    pub fn file(path: &Path) -> Result<Option<Self>> {
        let mut file = File::open(path)?;
        Self::scan(&mut file, None)
    }
    fn scan(r: &mut impl Source, mut init: Option<Arc<Init>>) -> Result<Option<Self>> {
        let total = r.seek(SeekFrom::End(0))?;
        let mut pos = 0;
        let mut pending = None;
        let mut samples = BTreeMap::<u32, Vec<Sample>>::new();
        let mut fragments = 0;
        let mut count = 0;
        while pos < total {
            r.seek(SeekFrom::Start(pos))?;
            let (tag, size, head) = header(&mut *r, total - pos)?;
            match &tag {
                b"moov" | b"moof" => {
                    ensure!(size <= MAX_BOX, "Boîte de métadonnées trop grande");
                    let mut b = vec![0; (size - head) as usize];
                    r.read_exact(&mut b)?;
                    if &tag == b"moov" {
                        if find(&mut b.as_slice(), b"mvex")?.is_none() {
                            return Ok(None);
                        }
                        ensure!(init.is_none(), "Initialisation dupliquée");
                        init = Some(Arc::new(Init::parse(&b)?));
                    } else {
                        ensure!(
                            pending.is_none() && init.is_some(),
                            "moof sans initialisation ou sans mdat"
                        );
                        pending = Some((pos, b));
                    }
                }
                b"mdat" if pending.is_some() => {
                    let (origin, bytes) = pending.take().context("moof absent")?;
                    let mut moof = bytes.as_slice();
                    let config = init.as_ref().context("Initialisation absente")?;
                    while let Some(traf) = find(&mut moof, b"traf")? {
                        let id = be32(required(traf, b"tfhd")?, 4)?;
                        let stream = config
                            .streams
                            .get(&id)
                            .context("Piste de fragment inconnue")?;
                        let out = samples.entry(id).or_default();
                        let before = out.len();
                        stream.runs(traf, origin, pos + head..pos + size, out)?;
                        count += out.len() - before;
                        ensure!(count <= MAX_SAMPLES, "Index de fragments excessif");
                    }
                    fragments += 1;
                }
                _ => {}
            }
            pos += size;
        }
        ensure!(pending.is_none(), "Dernier fragment tronqué");
        let Some(init) = init else { return Ok(None) };
        ensure!(fragments > 0 && count > 0, "Pas de fragment MP4");
        let tables = samples
            .into_iter()
            .map(|(id, v)| {
                let end = v.iter().map(|s| s.end).max().unwrap_or_default();
                (
                    id,
                    Table {
                        samples: v.into(),
                        end,
                    },
                )
            })
            .collect();
        Ok(Some(Self {
            init,
            tables,
            fragments,
        }))
    }
    fn captions(
        &self,
        reader: &mut impl Source,
        lang: Option<&str>,
        shift: i64,
    ) -> Result<Vec<crate::webvtt::Cue>> {
        let stream = self.init.caption(lang)?;
        let table = self
            .tables
            .get(&stream.track.id)
            .context("Fragments de texte absents")?;
        let mut out = Vec::new();
        let mut budget = 8 * 1024 * 1024usize;
        for s in table.samples.iter() {
            budget = budget
                .checked_sub(s.size as usize)
                .context("Texte MP4 trop volumineux")?;
            reader.seek(SeekFrom::Start(s.pos))?;
            let mut bytes = vec![0; s.size as usize];
            reader.read_exact(&mut bytes)?;
            crate::timed_text::sample(stream.name, &bytes, s.pts, s.end, shift, &mut out)?;
            ensure!(out.len() <= 32768, "Trop de répliques MP4");
        }
        out.sort_unstable();
        out.dedup();
        Ok(out)
    }
    pub fn embedded(&self, path: &Path, lang: &str) -> Result<Subtitles> {
        Ok(Subtitles::embedded(self.captions(
            &mut File::open(path)?,
            Some(lang),
            0,
        )?))
    }
    pub fn segment_captions(
        init: Arc<Init>,
        data: Vec<u8>,
        shift: i64,
    ) -> Result<Vec<crate::webvtt::Cue>> {
        let mut r = std::io::Cursor::new(data);
        let movie = Self::scan(&mut r, Some(init))?.context("Segment de texte non fragmenté")?;
        movie.captions(&mut r, None, shift)
    }
    pub fn info(&self) -> Value {
        json!({"format":"fMP4","fragments":self.fragments,"tracks":self.init.tracks(),"duration_us":self.tables.values().map(|t|t.end).max()})
    }
    pub fn select(
        &self,
        path: &Path,
        kind: TrackType,
        id: Option<u32>,
        start: i64,
    ) -> Result<Option<Input>> {
        let Some(stream) = self.init.select(kind, id) else {
            ensure!(id.is_none(), "Piste MP4 introuvable");
            return Ok(None);
        };
        let track = stream.track.clone();
        let table = self
            .tables
            .get(&track.id)
            .context("Aucun échantillon de cette piste")?;
        if start >= table.end {
            return Ok(None);
        }
        let preroll = if kind == TrackType::Audio { 250_000 } else { 0 };
        let index = table
            .samples
            .iter()
            .rposition(|s| s.key && s.pts <= start - preroll)
            .unwrap_or(0);
        let feed = Feed {
            source: Box::new(File::open(path)?),
            samples: table.samples.clone(),
            index,
            shift: 0,
            adaptive: None,
        };
        Ok(Some(feed.input(track, start, Some(table.end))))
    }
}

trait Source: Read + Seek + Send {}
impl<T: Read + Seek + Send> Source for T {}
pub struct Feed {
    source: Box<dyn Source>,
    samples: Arc<[Sample]>,
    index: usize,
    shift: i64,
    adaptive: Option<Adaptive>,
}
impl Feed {
    // Le dernier paquet AAC peut ne contenir que quelques centaines
    // d'échantillons utiles même si le décodeur en livre toujours 1024.
    pub fn audio_end(&self) -> Option<i64> {
        self.samples
            .get(self.index.checked_sub(1)?)
            .map(|s| s.end + self.shift)
    }
    pub fn interval(&self) -> (i64, i64) {
        self.adaptive.as_ref().map_or((0, i64::MAX), |s| s.interval)
    }
    fn input(self, track: Track, start: i64, duration_us: Option<i64>) -> Input {
        let mut time = Timing::default();
        time.duration_us = duration_us;
        Input {
            reader: Reader::Fragment(Box::new(self)),
            track,
            start,
            duration_us,
            time,
            entry: None,
            subtitles: Subtitles::default(),
            grayscale: false,
            strict: false,
            captions: Default::default(),
            cancel: Default::default(),
            full_range: Default::default(),
            hardware: false,
            #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
            chip: None,
        }
    }
    pub fn packet(
        &mut self,
        track: &mut Track,
        duration: &mut Option<i64>,
    ) -> Result<Option<(i64, Packet, bool)>> {
        let mut reset = false;
        if self.index == self.samples.len() {
            let Some(state) = &mut self.adaptive else {
                return Ok(None);
            };
            state.number += 1;
            let segment = next_segment(&state.list, state.number)?;
            if let Some(window) = &state.window {
                crate::transport::advance(window, &state.list)?;
            }
            let seg = match segment {
                Some(segment) => segment,
                None => {
                    let (list, interval) = if let Some(item) = state.next.pop_front() {
                        item
                    } else {
                        let following = state
                            .list
                            .lock()
                            .map_err(|_| anyhow::anyhow!("Cache indisponible"))?
                            .following
                            .clone();
                        let Some(next) = following else {
                            return Ok(None);
                        };
                        let h = next
                            .lock()
                            .map_err(|_| anyhow::anyhow!("Cache indisponible"))?;
                        let interval = (h.period, h.period_end.unwrap_or(i64::MAX));
                        drop(h);
                        (next, interval)
                    };
                    state.list = list;
                    state.interval = interval;
                    reset = true;
                    next_segment(&state.list, 0)?.context("Période DASH vide")?
                }
            };
            state.number = seg.number;
            *duration = seg.duration;
            reset |= seg.cut || state.level != seg.level;
            state.level = seg.level;
            let (new, source, samples, shift) =
                decode_segment(&state.list, seg, state.kind, state.id)?;
            ensure!(
                new.track_type() == track.track_type(),
                "Type de piste variable"
            );
            if state.kind == TrackType::Audio {
                let asc = |t: &Track| {
                    t.codec_params
                        .as_ref()
                        .and_then(|p| p.audio())
                        .and_then(|a| a.extra_data.clone())
                };
                ensure!(asc(&new) == asc(track), "Configuration AAC variable");
            }
            if state.kind == TrackType::Video && reset {
                *track = new;
            }
            self.source = source;
            self.samples = samples;
            self.index = 0;
            self.shift = shift;
        }
        let s = self.samples.get(self.index).context("Segment vide")?;
        self.index += 1;
        let t = s.pts + self.shift;
        self.source.seek(SeekFrom::Start(s.pos))?;
        let mut data = vec![0; s.size as usize];
        self.source.read_exact(&mut data)?;
        Ok(Some((
            t,
            Packet::new(track.id, Timestamp::new(t), Duration::ZERO, data),
            reset,
        )))
    }
}

use crate::hls::Segment;
use crate::transport::{Playlist, next_segment};
struct Adaptive {
    window: Option<crate::transport::Window>,
    list: Playlist,
    interval: (i64, i64),
    next: std::collections::VecDeque<(Playlist, (i64, i64))>,
    number: usize,
    level: usize,
    kind: TrackType,
    id: Option<u32>,
}
type Decoded = (Track, Box<dyn Source>, Arc<[Sample]>, i64);

fn decode_segment(
    list: &Playlist,
    seg: Segment,
    kind: TrackType,
    id: Option<u32>,
) -> Result<Decoded> {
    let list = list
        .lock()
        .map_err(|_| anyhow::anyhow!("Cache indisponible"))?;
    let init = list.init[seg.level].clone();
    let dash_offset = list.dash_offset;
    let period = list.period;
    let variable_audio = list.video.is_some() && kind == TrackType::Audio;
    let dated = list.dated_audio_start(&seg)?;
    drop(list);
    let mut source = std::io::Cursor::new(seg.data);
    let movie = Movie::scan(&mut source, Some(init))?.context("Segment non fragmenté")?;
    let track = movie
        .init
        .select(kind, id)
        .context("Piste manquante dans la variante")?
        .track
        .clone();
    let table = movie
        .tables
        .get(&track.id)
        .context("Piste absente du segment")?;
    let shift = if let Some(offset) = dash_offset {
        ensure!(
            offset.unsigned_abs() <= 604_800_000_000,
            "Décalage DASH excessif"
        );
        period - offset
    } else if let Some(video) = movie.init.select(TrackType::Video, None) {
        let first = movie
            .tables
            .get(&video.track.id)
            .and_then(|t| t.samples.first())
            .context("Amorce vidéo du segment absente")?;
        seg.start - first.pts
    } else if let Some(anchor) = seg.anchor_90 {
        let first = table.samples.first().context("Fragment audio vide")?;
        if let Some(start) = dated {
            start - first.pts
        } else {
            let shift = -(anchor * 100 + 4).div_euclid(9);
            if variable_audio {
                // Une trame d'amorce AAC et l'arrondi cumulé sont tolérés.
                ensure!(
                    (first.pts + shift - seg.start).abs() <= first.end - first.pts + 1000,
                    "Origine du groupe audio HLS incompatible, dates explicites requises"
                );
            }
            shift
        }
    } else {
        -movie.init.lead()
    };
    Ok((track, Box::new(source), table.samples.clone(), shift))
}

pub fn video_origin(list: &Playlist) -> Result<i64> {
    let seg = list
        .lock()
        .map_err(|_| anyhow::anyhow!("Cache indisponible"))?
        .segment(0)?
        .context("Segment vidéo initial absent")?;
    let (_, _, _, shift) = decode_segment(list, seg, TrackType::Video, None)?;
    Ok((-shift * 9 + 50).div_euclid(100))
}

pub fn adaptive(
    groups: &[Playlist],
    window: Option<crate::transport::Window>,
    kind: TrackType,
    id: Option<u32>,
    start: i64,
) -> Result<Option<Input>> {
    // Une seule représentation logique par période, même si plusieurs langues existent.
    let mut periods = std::collections::BTreeMap::new();
    for list in crate::transport::expanded(groups)? {
        let hls = list
            .lock()
            .map_err(|_| anyhow::anyhow!("Cache indisponible"))?;
        if window.is_some() && hls.init[0].select(kind, id).is_none() {
            continue;
        }
        let entry = periods.entry(hls.period).or_insert(None);
        if entry.is_none() && hls.init[0].select(kind, id).is_some() {
            *entry = Some((
                list.clone(),
                (hls.period, hls.period_end.unwrap_or(i64::MAX)),
            ));
        }
    }
    if periods.values().all(Option::is_none) {
        ensure!(id.is_none(), "Aucune piste compatible avec l’identifiant");
        return Ok(None);
    }
    let mut next = std::collections::VecDeque::new();
    for item in periods.into_values() {
        let (list, interval) = item.context("Piste absente d’une période DASH")?;
        if start < interval.1 {
            next.push_back((list, interval));
        }
    }
    let Some((list, interval)) = next.pop_front() else {
        return Ok(None);
    };
    ensure!(
        start >= interval.0,
        "Position antérieure à la fenêtre DASH disponible"
    );
    let mut hls = list
        .lock()
        .map_err(|_| anyhow::anyhow!("Cache indisponible"))?;
    let preroll = if kind == TrackType::Audio { 250_000 } else { 0 };
    let number = hls.locate((start - interval.0 - preroll).max(0))?;
    let seg = hls.segment(number)?.context("Segment initial absent")?;
    drop(hls);
    let number = seg.number;
    let level = seg.level;
    let duration = seg.duration;
    let (track, source, samples, shift) = decode_segment(&list, seg, kind, id)?;
    let feed = Feed {
        source,
        samples,
        index: 0,
        shift,
        adaptive: Some(Adaptive {
            window,
            list,
            interval,
            next,
            number,
            level,
            kind,
            id,
        }),
    };
    Ok(Some(feed.input(track, start, duration)))
}
