use crate::{
    Input, Inventory, Reader, Subtitles, Timing,
    hls::Hls,
    ts::{Announced, Checkpoint, Codec, Demux, Options, Unit, random_access},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, Ordering::Relaxed},
};
use symphonia::core::{
    codecs::{
        CodecParameters,
        audio::{AudioCodecParameters, well_known::CODEC_ID_AAC},
        video::{
            VideoCodecParameters,
            well_known::{CODEC_ID_H264, CODEC_ID_HEVC, CODEC_ID_MPEG2},
        },
    },
    formats::{Track, TrackType},
    packet::Packet,
    units::{Duration, TimeBase, Timestamp},
};

type Source = Box<dyn Read + Send>;
pub(crate) type Playlist = Arc<Mutex<Hls>>;
pub(crate) type Window = Arc<Mutex<Vec<Playlist>>>;

// Seuls les lecteurs déjà ouverts gardent un accès à une période retirée.
// Chacun peut terminer son fragment sans retenir tout l'historique du direct.
pub(crate) fn advance(window: &Window, current: &Playlist) -> Result<()> {
    let (key, floor) = {
        let mut list = current
            .lock()
            .map_err(|_| anyhow::anyhow!("Cache indisponible"))?;
        let Some(floor) = list.window_start.take().filter(|&t| t > 0) else {
            return Ok(());
        };
        (
            list.update
                .as_ref()
                .context("Mise à jour DASH absente")?
                .key
                .clone(),
            floor,
        )
    };
    let mut groups = window
        .lock()
        .map_err(|_| anyhow::anyhow!("Fenêtre indisponible"))?;
    let mut keep = Vec::new();
    for root in groups.iter() {
        // Les périodes initiales sont indépendantes. Les nouvelles forment
        // une chaîne dont la première période peut rester dans le MPD suivant.
        let mut cursor = Some(root.clone());
        while let Some(list) = cursor {
            let h = list
                .lock()
                .map_err(|_| anyhow::anyhow!("Cache indisponible"))?;
            if h.period >= floor || h.update.as_ref().is_none_or(|u| u.key != key) {
                keep.push(list.clone());
                break;
            }
            cursor = h.following.clone();
        }
    }
    *groups = keep;
    Ok(())
}

pub(crate) fn expanded(groups: &[Playlist]) -> Result<Vec<Playlist>> {
    let mut all = groups.to_vec();
    let mut i = 0;
    while i < all.len() {
        let following = all[i]
            .lock()
            .map_err(|_| anyhow::anyhow!("Cache indisponible"))?
            .following
            .clone();
        if let Some(list) = following {
            ensure!(all.len() < 128, "Trop de groupes DASH successifs");
            all.push(list);
        }
        i += 1;
    }
    Ok(all)
}
type Index = Arc<Mutex<BTreeMap<i64, Checkpoint>>>;
type Reports = Arc<Mutex<BTreeMap<usize, Value>>>;

/// Une session par média. Les deux pistes partagent les choix de qualité et le cache.
pub struct Media {
    path: PathBuf,
    ts: bool,
    movie: Option<crate::fragment::Movie>,
    groups: Vec<Playlist>,
    live: Option<Window>,
    live_text: Option<crate::webvtt::TextWindow>,
    hls: Option<Playlist>,
    reports: Reports,
    points: Index,
    options: Options,
    audio: Option<Box<Media>>,
    text: Vec<Arc<crate::subtitles::TextTrack>>,
    embedded: Option<String>,
}

impl Media {
    pub fn new(path: &Path, max_bps: Option<u64>) -> Result<Self> {
        Self::open_tracks(path, max_bps, None, None)
    }

    /// Sélection HLS par langue ou nom et WebVTT DASH par langue.
    pub fn open_tracks(
        path: &Path,
        max_bps: Option<u64>,
        audio: Option<&str>,
        sub: Option<&str>,
    ) -> Result<Self> {
        let mut text = Vec::new();
        let remote = path
            .to_str()
            .is_some_and(|p| p.starts_with("https://") || p.starts_with("http://"));
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let mut groups = Vec::new();
        let mpd = if remote {
            url::Url::parse(path.to_str().context("URL")?)?
                .path()
                .to_ascii_lowercase()
                .ends_with(".mpd")
        } else {
            ext == "mpd"
        };
        if mpd {
            ensure!(audio.is_none(), "Choix audio par langue réservé à HLS");
            let (lists, tracks) = crate::dash::open(path, max_bps, sub)?;
            text = tracks.into_iter().map(Arc::new).collect();
            for list in lists {
                groups.push(Arc::new(Mutex::new(list)));
            }
        } else if remote || ext == "m3u8" {
            let mut list = Hls::open(path, max_bps)?;
            let external = list.audio(audio)?;
            if let Some(request) = sub {
                text.push(Arc::new(list.subtitles(request)?));
            }
            let mut session = Self::playlist(path, list);
            session.text = text;
            session.audio = external.map(|h| Box::new(Self::playlist(path, h)));
            return Ok(session);
        } else {
            ensure!(
                audio.is_none(),
                "Langue réservée aux manifestes de diffusion"
            );
        }
        let movie = if !remote && matches!(ext.as_str(), "mp4" | "m4v" | "m4a" | "mov") {
            crate::fragment::Movie::file(path)?
        } else {
            None
        };
        let embedded = if !mpd && let Some(language) = sub {
            movie
                .as_ref()
                .context("Sous-titres intégrés réservés au MP4 fragmenté")?
                .init
                .caption(Some(language))?;
            Some(language.to_owned())
        } else {
            None
        };
        let ts = !remote && matches!(ext.as_str(), "ts" | "mpegts");
        ensure!(
            max_bps.is_none() || !groups.is_empty(),
            "Plafond réservé à HLS et DASH"
        );
        Ok(Self {
            path: path.to_owned(),
            movie,
            groups,
            live: None,
            live_text: None,
            ts,
            hls: None,
            audio: None,
            text,
            embedded,
            reports: Default::default(),
            points: Default::default(),
            options: Options::default(),
        })
    }

    fn playlist(path: &Path, list: Hls) -> Self {
        let ts = list.init.is_empty();
        let list = Arc::new(Mutex::new(list));
        Self {
            path: path.to_owned(),
            ts,
            movie: None,
            live: None,
            live_text: None,
            groups: if ts { vec![] } else { vec![list.clone()] },
            hls: ts.then_some(list),
            reports: Default::default(),
            points: Default::default(),
            options: Options::default(),
            audio: None,
            text: Vec::new(),
            embedded: None,
        }
    }

    /// Indique si la fenêtre peut proposer un changement de langue HLS à la demande.
    pub fn hls_controls(&self) -> Result<[bool; 2]> {
        let Some(list) = self.hls.as_ref().or(self.groups.first()) else {
            return Ok([false; 2]);
        };
        let list = list
            .lock()
            .map_err(|_| anyhow::anyhow!("Cache indisponible"))?;
        Ok([list.names(false).len() > 1, !list.names(true).is_empty()])
    }

    /// Alterner les pistes d'une présentation HLS à la demande. Les lecteurs
    /// précédents peuvent finir avec leur piste d'origine. Le suivant repart au PTS demandé.
    pub fn cycle_hls(&mut self, subtitles: bool, backward: bool) -> Result<Option<String>> {
        let list = self
            .hls
            .as_ref()
            .or(self.groups.first())
            .context("HLS requis")?;
        let mut h = list
            .lock()
            .map_err(|_| anyhow::anyhow!("Cache indisponible"))?;
        let names = h.names(subtitles);
        ensure!(!names.is_empty(), "Aucune autre piste HLS");
        let current = if subtitles {
            &h.text_choice
        } else {
            &h.audio_choice
        };
        let n = names.len() + usize::from(subtitles);
        let at = names
            .iter()
            .position(|name| Some(*name) == current.as_deref())
            .unwrap_or(names.len());
        let next = if backward {
            (at + n - 1) % n
        } else {
            (at + 1) % n
        };
        let name = names.get(next).map(|x| x.to_string());
        if subtitles {
            if let Some(ref name) = name {
                self.text = vec![Arc::new(h.subtitles(name)?)];
            } else {
                self.text.clear();
                h.text_choice = None;
            }
        } else {
            self.audio = h.audio(name.as_deref())?.map(|mut track| {
                track.recover = self.options.recover;
                Box::new(Self::playlist(&self.path, track))
            });
            if let Some(track) = &mut self.audio {
                track.options.recover = self.options.recover;
            }
        }
        Ok(name)
    }

    /// Sélection d'un programme, par numéro PAT. Par défaut, le premier programme est choisi.
    pub fn with_transport(mut self, program: Option<u16>, recover: bool) -> Result<Self> {
        ensure!(
            self.ts || (program.is_none() && (!recover || !self.groups.is_empty())),
            "Option incompatible avec ce média"
        );
        self.options = Options { program, recover };
        if let Some(a) = self.audio.take() {
            self.audio = Some(Box::new(a.with_transport(None, recover)?));
        }
        for list in self.groups.iter().chain(self.hls.iter()) {
            list.lock()
                .map_err(|_| anyhow::anyhow!("Cache indisponible"))?
                .recover = recover;
        }
        self.points = Default::default();
        self.reports = Default::default();
        Ok(self)
    }

    /// Repartir au même temps du programme choisi, avec des décodeurs et index neufs.
    pub fn change_program(&mut self, number: u16) -> Result<()> {
        ensure!(self.ts, "Le changement de programme requiert MPEG-TS");
        self.options.program = Some(number);
        self.points = Default::default();
        self.reports = Default::default();
        Ok(())
    }

    pub fn follow_live(&mut self) -> Result<()> {
        if self.live.is_some() {
            return Ok(());
        }
        if let Some(a) = self.audio.as_mut() {
            a.follow_live()?;
        }
        if !self.groups.is_empty() {
            let mut dash = false;
            for g in &self.groups {
                let mut h = g
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Cache indisponible"))?;
                ensure!(
                    h.dash_offset.is_none() || h.update.is_some(),
                    "MPD statique, direct indisponible"
                );
                if !self.text.is_empty()
                    && h.init[0].select(TrackType::Video, None).is_some()
                    && let Some(update) = &mut h.update
                {
                    let window = self
                        .live_text
                        .get_or_insert_with(|| Arc::new(Mutex::new(self.text.clone())));
                    update.text = Some(window.clone());
                }
                h.follow = true;
                dash |= h.update.is_some();
            }
            if dash {
                self.live = Some(Arc::new(Mutex::new(std::mem::take(&mut self.groups))))
            }
            return Ok(());
        }
        self.hls
            .as_ref()
            .context("Le direct requiert une liste HLS")?
            .lock()
            .map_err(|_| anyhow::anyhow!("Cache HLS indisponible"))?
            .follow = true;
        Ok(())
    }

    fn current_groups(&self) -> Result<Vec<Playlist>> {
        if let Some(window) = &self.live {
            Ok(window
                .lock()
                .map_err(|_| anyhow::anyhow!("Fenêtre indisponible"))?
                .clone())
        } else {
            Ok(self.groups.clone())
        }
    }

    pub fn is_transport(&self) -> bool {
        self.ts || self.movie.is_some() || !self.groups.is_empty() || self.live.is_some()
    }

    fn first(&self, start: i64) -> Result<(Batch, usize, Option<i64>)> {
        if let Some(hls) = &self.hls {
            let mut list = hls
                .lock()
                .map_err(|_| anyhow::anyhow!("Cache HLS indisponible"))?;
            let i = list.locate(start)?;
            let seg = list.segment(i)?.context("Segment initial absent")?;
            let i = seg.number;
            let duration = seg.duration;
            drop(list);
            Ok((Batch::segment(seg, self.options)?, i, duration))
        } else {
            ensure!(self.path.is_file(), "Fichier TS ordinaire attendu");
            let checkpoint = self
                .points
                .lock()
                .map_err(|_| anyhow::anyhow!("Index TS indisponible"))?
                .range(..=start - 500_000)
                .next_back()
                .map(|(_, cp)| *cp);
            let mut file = File::open(&self.path)?;
            if let Some(cp) = checkpoint {
                file.seek(SeekFrom::Start(cp.byte))?;
            }
            let mut batch = Batch::open(
                Box::new(BufReader::new(file)),
                None,
                0,
                checkpoint,
                self.options,
            )?;
            batch.points = Some(self.points.clone());
            Ok((batch, 0, None))
        }
    }

    pub fn probe_transport(&self) -> Result<Value> {
        if let Some(movie) = &self.movie {
            return Ok(movie.info());
        }
        if self.live.is_some() || !self.groups.is_empty() {
            return self.report();
        }
        ensure!(self.ts, "Entrée TS ou HLS requise");
        let (batch, _, duration) = self.first(0)?;
        let streams = batch
            .demux
            .streams
            .iter()
            .map(|(pid, c)| json!({"pid":pid,"codec":format!("{c:?}")}))
            .collect::<Vec<_>>();
        let programs=batch.demux.programs.iter().map(|(number,p)|json!({"program":number,"pmt_pid":p.pmt,"pmt_version":p.version,"pcr_pid":p.pcr,
            "tracks":p.streams.iter().map(|(pid,c)|json!({"pid":pid,"codec":format!("{c:?}")})).collect::<Vec<_>>()})).collect::<Vec<_>>();
        let mut info = json!({"format":if self.hls.is_some() {"HLS"}else{"MPEG-TS"},
            "program":batch.demux.selected,"pat_version":batch.demux.stats.pat_version,"programs":programs,"pcr_pid":batch.demux.stats.pcr_pid,"tracks":streams,"duration_us":duration});
        if let Some(list) = &self.hls {
            info["hls"] = list
                .lock()
                .map_err(|_| anyhow::anyhow!("Cache HLS indisponible"))?
                .info();
        }
        if let Some(a) = &self.audio {
            info["external_audio"] = a.probe_transport()?;
        }
        Ok(info)
    }

    fn current_text(&self) -> Result<Vec<Arc<crate::webvtt::TextTrack>>> {
        if let Some(window) = &self.live_text {
            Ok(window
                .lock()
                .map_err(|_| anyhow::anyhow!("Fenêtre texte indisponible"))?
                .clone())
        } else {
            Ok(self.text.clone())
        }
    }

    pub fn report(&self) -> Result<Value> {
        let mut result = json!({});
        if let Some(movie) = &self.movie {
            result["fragmented"] = movie.info();
        }
        if self.live.is_some() || !self.groups.is_empty() {
            let mut groups = Vec::new();
            for g in expanded(&self.current_groups()?)? {
                let list = g
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Cache indisponible"))?;
                result["format"] = json!(if list.dash_offset.is_some() {
                    "DASH"
                } else {
                    "HLS/fMP4"
                });
                let mut info = list.info();
                info["tracks"] = json!(list.init[0].tracks());
                groups.push(info);
            }
            result["groups"] = json!(groups);
        }
        if self.ts {
            let reports = self
                .reports
                .lock()
                .map_err(|_| anyhow::anyhow!("Mesures PCR indisponibles"))?;
            result["transport"] = json!(reports.values().collect::<Vec<_>>());
        }
        if let Some(list) = &self.hls {
            result["hls"] = list
                .lock()
                .map_err(|_| anyhow::anyhow!("Cache HLS indisponible"))?
                .info();
        }
        if let Some(a) = &self.audio {
            result["external_audio"] = a.report()?;
        }
        if !self.text.is_empty() {
            result["subtitles"] = json!(
                self.current_text()?
                    .iter()
                    .map(|t| t.info())
                    .collect::<Vec<_>>()
            );
        }
        Ok(result)
    }

    fn video_origin(&self) -> Result<i64> {
        if self.hls.is_some() {
            let (batch, ..) = self.first(0)?;
            Ok(batch.demux.stats.origin_90 + (-batch.shift * 9 + 50).div_euclid(100))
        } else if let Some(list) = self.groups.first() {
            if list
                .lock()
                .map_err(|_| anyhow::anyhow!("Cache indisponible"))?
                .dash_offset
                .is_some()
            {
                return Ok(0);
            }
            crate::fragment::video_origin(list)
        } else {
            Ok(0)
        }
    }

    pub fn select(&self, kind: TrackType, id: Option<u32>, start: i64) -> Result<Option<Input>> {
        ensure!(
            (0..=604_800_000_000).contains(&start),
            "Position hors limites"
        );
        if kind == TrackType::Audio
            && let Some(audio) = &self.audio
        {
            let anchor = self.video_origin()?;
            for list in audio.hls.iter().chain(&audio.groups) {
                let mut h = list
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Cache indisponible"))?;
                h.anchor_90 = Some(anchor);
                if h.audio_groups.len() > 1 {
                    h.video = self.hls.as_ref().or(self.groups.first()).cloned();
                }
            }
            return Ok(Some(
                audio
                    .select(kind, id, start)?
                    .context("Piste audio externe absente")?,
            ));
        }
        let mut input = self.input(kind, id, start)?;
        if kind == TrackType::Video
            && let (Some(lang), Some(movie), Some(v)) = (&self.embedded, &self.movie, &mut input)
        {
            v.subtitles = movie.embedded(&self.path, lang)?;
        }
        if kind == TrackType::Video && !self.text.is_empty() {
            let v = input.as_mut().context("Sous-titres sans vidéo")?;
            let origin = self.video_origin()?;
            v.subtitles =
                Subtitles::segmented(self.current_text()?, origin, self.live_text.clone());
        }
        Ok(input)
    }

    fn input(&self, kind: TrackType, id: Option<u32>, start: i64) -> Result<Option<Input>> {
        if let Some(movie) = &self.movie {
            return movie.select(&self.path, kind, id, start);
        }
        if self.live.is_some() || !self.groups.is_empty() {
            return crate::fragment::adaptive(
                &self.current_groups()?,
                self.live.clone(),
                kind,
                id,
                start,
            );
        }
        if !self.ts {
            return Input::local(&self.path, kind, id, start);
        }
        Input::from_batch(
            self.first(start)?,
            kind,
            id,
            start,
            self.hls.clone(),
            self.reports.clone(),
            None,
        )
    }
}

impl Input {
    /// Une piste d'un transport non repositionnable avec PID PCR fixe.
    /// Les deux lectures du multiplex reçoivent les mêmes paquets à l'arrivée.
    pub fn live_ts(
        reader: impl Read + Send + 'static,
        kind: TrackType,
        pcr_pid: u16,
    ) -> Result<Self> {
        let batch = Batch::open(Box::new(reader), None, 0, None, Options::default())?;
        ensure!(
            batch.demux.stats.pcr_pid == Some(pcr_pid),
            "PID PCR différent de celui de la PMT"
        );
        ensure!(
            batch.demux.streams.iter().any(|&(_, c)| match kind {
                TrackType::Audio => c == Codec::Aac,
                TrackType::Video => c != Codec::Aac,
                _ => false,
            }),
            "Piste absente du direct"
        );
        Self::from_batch(
            (batch, 0, None),
            kind,
            None,
            0,
            None,
            Default::default(),
            Some(pcr_pid),
        )?
        .context("Piste absente du direct")
    }

    /// La vidéo d’un direct quelconque et les pistes que sa table annonce.
    /// Zéro correspond à la première image autonome du flux.
    pub fn direct_video(reader: impl Read + Send + 'static) -> Result<(Inventory, Self)> {
        let batch = Batch::direct(Box::new(reader), None)?;
        let inventory = Inventory::transport(batch.announced());
        let id = batch.demux.streams.iter().find(|(_, c)| *c != Codec::Aac);
        let id = id.map(|(pid, _)| u32::from(*pid));
        let input = Self::direct(batch, TrackType::Video, id, None)?;
        Ok((inventory, input))
    }

    /// Une piste audio du même direct, lue depuis le même octet et datée par
    /// la même image. Écrire un autre PID dans `choice` change de piste au
    /// paquet suivant, sans relire le flux.
    pub fn direct_audio(
        reader: impl Read + Send + 'static,
        choice: Arc<AtomicU32>,
    ) -> Result<Self> {
        let id = choice.load(Relaxed);
        let batch = Batch::direct(Box::new(reader), Some(u16::try_from(id)?))?;
        Self::direct(batch, TrackType::Audio, Some(id), Some(choice))
    }

    fn direct(
        batch: Batch,
        kind: TrackType,
        id: Option<u32>,
        choice: Option<Arc<AtomicU32>>,
    ) -> Result<Self> {
        let announced = batch.announced().to_vec();
        let batch = (batch, 0, None);
        let mut input = Self::from_batch(batch, kind, id, 0, None, Default::default(), None)?
            .context("Piste absente du direct")?;
        input.strict = true;
        if let Reader::Transport(feed) = &mut input.reader {
            feed.announced = Some(announced);
            feed.choice = choice;
        }
        Ok(input)
    }

    fn from_batch(
        batch: (Batch, usize, Option<i64>),
        kind: TrackType,
        id: Option<u32>,
        start: i64,
        hls: Option<Playlist>,
        reports: Reports,
        fixed_clock: Option<u16>,
    ) -> Result<Option<Self>> {
        let (mut batch, index, duration_us) = batch;
        let matches = |pid: u16, c: Codec| {
            id.is_none_or(|n| n == u32::from(pid))
                && match kind {
                    TrackType::Audio => c == Codec::Aac,
                    TrackType::Video => c != Codec::Aac,
                    _ => false,
                }
        };
        let initial = batch
            .demux
            .streams
            .iter()
            .copied()
            .find(|&(p, c)| matches(p, c));
        let (pid, _) = if let Some(track) = initial {
            track
        } else if hls.is_none() {
            // Dans un fichier TS, une PMT ultérieure peut introduire la
            // première piste du type demandé. Garder l'origine du multiplex.
            loop {
                let Some(u) = batch.next()? else {
                    ensure!(id.is_none(), "PID MPEG-TS introuvable");
                    return Ok(None);
                };
                if matches(u.pid, u.codec) {
                    let track = (u.pid, u.codec);
                    batch.buffered.push_front(u);
                    break track;
                }
            }
        } else {
            ensure!(id.is_none(), "PID MPEG-TS introuvable");
            return Ok(None);
        };
        let mut track = Track::new(pid.into());
        // La relève peut déjà avoir eu lieu pendant l'amorce audio. Le
        // codec du premier PES en attente détermine le premier décodeur.
        let first = batch
            .buffered
            .iter()
            .find(|unit| unit.pid == pid)
            .context("Piste vide")?;
        let asc = first.asc;
        let codec = first.codec;
        let params = if codec == Codec::Aac {
            let mut audio = AudioCodecParameters::new();
            audio
                .for_codec(CODEC_ID_AAC)
                .with_extra_data(Box::new(asc.context("Configuration AAC absente")?));
            CodecParameters::Audio(audio)
        } else {
            let mut video = VideoCodecParameters::default();
            video.for_codec(match codec {
                Codec::Avc => CODEC_ID_H264,
                Codec::Hevc => CODEC_ID_HEVC,
                Codec::Mpeg2 => CODEC_ID_MPEG2,
                Codec::Aac => bail!("Piste sans vidéo"),
            });
            CodecParameters::Video(video)
        };
        track
            .with_codec_params(params)
            .with_time_base(TimeBase::try_new(1, 1_000_000).context("Temps TS invalide")?);
        let mut feed = Feed {
            batch,
            auto_audio: kind == TrackType::Audio && id.is_none(),
            index,
            hls,
            reports,
            pid,
            codec,
            asc,
            reset: false,
            video_floor: 0,
            fixed_clock,
            announced: None,
            choice: None,
            switched: false,
        };
        if start > 0 && feed.hls.is_none() {
            feed.skip_to(start)?;
        }
        Ok(Some(Input {
            reader: Reader::Transport(Box::new(feed)),
            track,
            start,
            duration_us,
            time: {
                let mut time = Timing::default();
                time.duration_us = duration_us;
                time
            },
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
        }))
    }
}

struct Batch {
    demux: Demux<Source>,
    buffered: VecDeque<Unit>,
    shift: i64,
    level: usize,
    points: Option<Index>,
    base: u64,
}

impl Batch {
    fn segment(seg: crate::hls::Segment, options: Options) -> Result<Self> {
        let mut batch = Self::open(
            Box::new(Cursor::new(seg.data)),
            Some(seg.start),
            seg.level,
            None,
            options,
        )?;
        if let Some(anchor) = seg.anchor_90 {
            batch.shift = crate::webvtt::project(batch.demux.stats.origin_90, anchor, seg.start);
        }
        Ok(batch)
    }
    fn open(
        source: Source,
        start: Option<i64>,
        level: usize,
        checkpoint: Option<Checkpoint>,
        options: Options,
    ) -> Result<Self> {
        let mut demux = Demux::new(source, options);
        if let Some(cp) = checkpoint {
            demux.resume(cp);
        }
        let mut buffered = VecDeque::new();
        let mut bytes = 0;
        while let Some(unit) = demux.next_unit()? {
            bytes += unit.data.len();
            ensure!(
                bytes <= 32 * 1024 * 1024 && buffered.len() < 4096,
                "Amorce TS trop longue"
            );
            buffered.push_back(unit);
            if demux
                .streams
                .iter()
                .all(|(pid, _)| buffered.iter().any(|u| u.pid == *pid))
            {
                break;
            }
        }
        let first = buffered
            .iter()
            .map(|u| u.pts)
            .min()
            .context("Aucune unité TS")?;
        let shift = if let Some(cp) = checkpoint {
            cp.shift
        } else if let Some(start) = start {
            // Les EXTINF vidéo suivent les limites d'images, pas les paquets AAC.
            start
                - buffered
                    .iter()
                    .find(|u| u.codec != Codec::Aac)
                    .map_or(first, |u| u.pts)
        } else {
            -first
        };
        Ok(Self {
            demux,
            buffered,
            shift,
            level,
            base: checkpoint.map_or(0, |cp| cp.byte),
            points: None,
        })
    }
    /// Un direct commence rarement sur une image autonome, et une piste
    /// annoncée peut rester muette. Attendre la vidéo et la piste demandée.
    fn direct(source: Source, wanted: Option<u16>) -> Result<Self> {
        let options = Options {
            program: None,
            recover: true,
        };
        let mut demux = Demux::new(source, options);
        demux.await_access = true;
        if wanted.is_none() {
            // La prochaine image autonome peut être à dix secondes d’ici.
            demux.vet = Some(|announced| Inventory::transport(announced).playable().map(drop));
        }
        let mut buffered = VecDeque::new();
        let mut bytes = 0;
        let mut origin = None;
        while origin.is_none() || !buffered.iter().any(|u: &Unit| Some(u.pid) == wanted) {
            let unit = demux.next_unit()?.context("Direct sans image autonome")?;
            if unit.codec != Codec::Aac {
                origin.get_or_insert(unit.pts);
                // Une piste muette ne doit pas accumuler la vidéo.
                if wanted.is_some() {
                    continue;
                }
            }
            bytes += unit.data.len();
            ensure!(
                bytes <= 32 * 1024 * 1024 && buffered.len() < 4096,
                "Amorce TS trop longue"
            );
            buffered.push_back(unit);
            if wanted.is_none() && origin.is_some() {
                break;
            }
        }
        Ok(Self {
            demux,
            buffered,
            shift: -origin.context("Direct sans vidéo")?,
            level: 0,
            base: 0,
            points: None,
        })
    }

    fn announced(&self) -> &[Announced] {
        self.demux
            .selected
            .and_then(|number| self.demux.programs.get(&number))
            .map_or(&[], |program| &program.announced)
    }

    fn next(&mut self) -> Result<Option<Unit>> {
        let mut unit = match self.buffered.pop_front() {
            Some(u) => Some(u),
            None => self.demux.next_unit()?,
        };
        if let Some(points) = &self.points
            && let Some(u) = &mut unit
            && let Some(mut cp) = u.checkpoint.take()
            && random_access(u.codec, &u.data)
        {
            cp.shift = self.shift;
            let mut points = points
                .lock()
                .map_err(|_| anyhow::anyhow!("Index TS indisponible"))?;
            if points.len() < 100_000 {
                points.insert(u.pts + self.shift, cp);
            }
        }
        Ok(unit)
    }
}

pub(super) struct Feed {
    auto_audio: bool,
    batch: Batch,
    index: usize,
    hls: Option<Playlist>,
    reports: Reports,
    pid: u16,
    codec: Codec,
    asc: Option<[u8; 2]>,
    reset: bool,
    pub(super) video_floor: i64,
    fixed_clock: Option<u16>,
    /// Table du programme au départ d’un direct quelconque.
    announced: Option<Vec<Announced>>,
    choice: Option<Arc<AtomicU32>>,
    /// Le prochain paquet ouvre une autre piste, donc un autre décodeur.
    pub(super) switched: bool,
}

impl Input {
    pub fn programs(&self) -> Option<(u16, Vec<u16>)> {
        let Reader::Transport(feed) = &self.reader else {
            return None;
        };
        let demux = &feed.batch.demux;
        let ids = demux
            .programs
            .iter()
            .filter(|(_, p)| p.streams.iter().any(|(_, c)| *c != Codec::Aac))
            .map(|(n, _)| *n)
            .collect();
        Some((demux.selected?, ids))
    }
}

impl Feed {
    fn accepts(&self, unit: &Unit) -> bool {
        if self.auto_audio {
            unit.default_audio
        } else {
            unit.pid == self.pid
        }
    }
    // Pour un TS sans index, ne décoder que le dernier GOP autonome avant la cible.
    fn skip_to(&mut self, target: i64) -> Result<()> {
        let mut keep = VecDeque::new();
        let mut size = 0;
        while let Some(u) = self.batch.next()? {
            if !self.accepts(&u) {
                continue;
            }
            let t = u.pts + self.batch.shift;
            if self.codec == Codec::Aac && t < target - 250_000 {
                continue;
            }
            if t <= target && random_access(u.codec, &u.data) {
                self.reset = u.codec != self.codec;
                keep.clear();
                size = 0;
            }
            size += u.data.len();
            ensure!(
                size <= 64 * 1024 * 1024 && keep.len() < 16384,
                "Intervalle entre images clés excessif"
            );
            keep.push_back(u);
            if t >= target {
                break;
            }
        }
        keep.append(&mut self.batch.buffered);
        self.batch.buffered = keep;
        Ok(())
    }

    pub fn packet(
        &mut self,
        track: &mut Track,
        duration: &mut Option<i64>,
    ) -> Result<Option<(i64, Packet, bool)>> {
        loop {
            while let Some(u) = self.batch.next()? {
                if let Some(pid) = self.fixed_clock {
                    ensure!(
                        self.batch.demux.stats.pcr_pid == Some(pid),
                        "Le PID PCR du direct a changé"
                    );
                }
                if let Some(announced) = &self.announced {
                    ensure!(
                        self.batch.announced() == announced,
                        "Pistes du direct modifiées"
                    );
                }
                if let Some(choice) = &self.choice
                    && choice.load(Relaxed) != u32::from(self.pid)
                {
                    self.pid = u16::try_from(choice.load(Relaxed))?;
                    self.asc = None;
                }
                if !self.accepts(&u) {
                    continue;
                }
                if self.auto_audio && u.pid != self.pid {
                    self.pid = u.pid;
                    self.reset = true;
                }
                if self.choice.is_some() && self.asc.is_none() {
                    // Premier paquet d’une autre piste. Le décodeur suit sa
                    // configuration.
                    let mut audio = AudioCodecParameters::new();
                    audio
                        .for_codec(CODEC_ID_AAC)
                        .with_extra_data(Box::new(u.asc.context("Configuration AAC absente")?));
                    track.with_codec_params(CodecParameters::Audio(audio));
                    self.asc = u.asc;
                    self.reset = true;
                    self.switched = true;
                }
                ensure!(u.asc == self.asc, "Changement de format AAC");
                if u.codec != self.codec {
                    ensure!(
                        (u.reset || self.reset)
                            && u.codec != Codec::Aac
                            && self.codec != Codec::Aac,
                        "Changement de codec sans point d'accès"
                    );
                    let mut params = VideoCodecParameters::default();
                    params.for_codec(match u.codec {
                        Codec::Avc => CODEC_ID_H264,
                        Codec::Hevc => CODEC_ID_HEVC,
                        Codec::Mpeg2 => CODEC_ID_MPEG2,
                        Codec::Aac => bail!("Piste sans vidéo"),
                    });
                    track.with_codec_params(CodecParameters::Video(params));
                    self.codec = u.codec;
                }
                let t = u
                    .pts
                    .checked_add(self.batch.shift)
                    .context("PTS TS excessif")?;
                self.video_floor = u.floor.map_or(0, |time| time + self.batch.shift);
                let packet = Packet::new(track.id, Timestamp::new(t), Duration::ZERO, u.data);
                let reset = std::mem::take(&mut self.reset) || u.reset;
                return Ok(Some((t, packet, reset)));
            }
            let s = &self.batch.demux.stats;
            self.reports.lock().map_err(|_|anyhow::anyhow!("Mesures PCR indisponibles"))?.insert(self.index,
                json!({"index":self.index,"start_byte":self.batch.base,"packets":s.packets,"pcr_pid":s.pcr_pid,"pcr_count":s.pcr_count,
                    "psi":{"sections":s.psi_sections,"future":s.future_sections,"repeated":s.psi_repeats,"abandoned":s.psi_abandoned,"pending":s.psi_pending,"errors":s.psi_errors,"multi_pat":s.multi_pat,"multi_pmt":s.multi_pmt},
                    "recovery":{"unrecovered_pids":s.unresolved,"restored_headers":s.restored_headers,"repaired_packets":s.repaired,"reordered_packets":s.reordered,"lost_access":s.lost_access,"max_wait_us":s.longest_recovery_us},
                    "standby":{"programs_peak":s.reserve_peak,"payload_peak":s.reserve_peak_bytes,"payload_limit":crate::ts::RESERVE_BYTES,"overflow":s.reserve_overflow,"evictions":s.reserve_evictions,"handoffs":s.handoffs,"pes":s.preroll_count,"bytes":s.preroll_bytes,"losses":s.standby_losses,"pcr_handoffs":s.pcr_handoffs,"pcr_shift_us":s.pcr_shift_us},
                    "dts_pcr_min_us":s.dts_pcr_min_us,"dts_pcr_max_us":s.dts_pcr_max_us,
                    "filtered_packets":s.filtered_packets,"table_events":s.table_events,"pat_version":s.pat_version,"pat_changes":s.pat_changes,"programs_added":s.programs_added,"programs_removed":s.programs_removed,"pmt_moves":s.pmt_moves,"program_switches":s.switches,
                    "default_audio_switches":s.audio_switches,"tracks_added":s.added,"tracks_removed":s.removed,"final_tracks":self.batch.demux.streams.iter().map(|(pid,c)|json!({"id":pid,"codec":format!("{c:?}")})).collect::<Vec<_>>(),
                    "pmt_version":s.version,"pmt_changes":s.changes,"pid_changes":s.remaps,"pcr_pid_changes":s.clock_changes,"pcr_reanchors":s.pcr_reanchors,
                    "program":self.batch.demux.selected,"continuity_gaps":s.gaps,"unaligned_bytes":s.unaligned_bytes,"damaged_packets":s.damaged,
                    "duplicates":s.duplicates,"discarded_pes":s.discarded,"resumed":s.resumed,"pcr_us":s.pcr_us,"max_gap_us":s.max_gap_us,"wraps":s.wraps,"discontinuities":s.discontinuities}));
            let Some(list) = &self.hls else {
                return Ok(None);
            };
            self.index += 1;
            let Some(seg) = next_segment(list, self.index)? else {
                return Ok(None);
            };
            self.index = seg.number;
            *duration = seg.duration;
            self.reset = seg.cut || self.batch.level != seg.level;
            self.batch = Batch::segment(seg, self.batch.demux.options)?;
            if !self.batch.demux.streams.contains(&(self.pid, self.codec)) {
                let mut candidates = self
                    .batch
                    .demux
                    .streams
                    .iter()
                    .filter(|(_, c)| (*c == Codec::Aac) == (self.codec == Codec::Aac));
                let pid = candidates.next().context("Piste HLS manquante")?.0;
                if candidates.next().is_some() {
                    bail!("PID ambigu au segment {}", self.index + 1);
                }
                self.pid = pid;
                self.reset = true;
            }
        }
    }
}

pub(crate) fn next_segment(list: &Playlist, index: usize) -> Result<Option<crate::hls::Segment>> {
    let since = std::time::Instant::now();
    loop {
        let mut hls = list
            .lock()
            .map_err(|_| anyhow::anyhow!("Cache HLS indisponible"))?;
        if hls.pending(index) {
            hls.refresh()?;
        }
        if let Some(s) = hls.segment(index)? {
            return Ok(Some(s));
        }
        if !hls.pending(index) {
            return Ok(None);
        }
        ensure!(
            since.elapsed() < hls.target() * 4,
            "Aucun nouveau segment pendant quatre durées cibles"
        );
        drop(hls);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
