use anyhow::{Context, Result, bail, ensure};
use m3u8_rs::{
    AlternativeMedia, AlternativeMediaType, MediaPlaylist, Playlist, parse_playlist_res,
};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use url::Url;

pub const MANIFEST: usize = 2 * 1024 * 1024;
const SEGMENT: usize = 32 * 1024 * 1024;

#[cfg(feature = "network")]
fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(15)))
        .build()
        .new_agent()
}

#[derive(Clone)]
pub struct Access {
    root: Option<PathBuf>,
    origin: url::Origin,
    #[cfg(feature = "network")]
    agent: ureq::Agent,
}
impl Access {
    pub fn open(path: &Path) -> Result<(Self, Url)> {
        let (url, root) = match path
            .to_str()
            .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
        {
            Some(url) => (Url::parse(url)?, None),
            None => {
                let file = path.canonicalize()?;
                (
                    Url::from_file_path(&file)
                        .ok()
                        .context("Chemin HLS invalide")?,
                    Some(file.parent().context("Dossier HLS absent")?.to_owned()),
                )
            }
        };
        let access = Access {
            root,
            origin: url.origin(),
            #[cfg(feature = "network")]
            agent: agent(),
        };
        Ok((access, url))
    }
    pub fn read(&self, url: &Url, max: usize) -> Result<Vec<u8>> {
        ensure!(
            url.username().is_empty() && url.password().is_none(),
            "Identifiants dans l'URL refusés"
        );
        let bytes = if let Some(root) = &self.root {
            let path = url
                .to_file_path()
                .ok()
                .context("Référence HLS locale attendue")?
                .canonicalize()?;
            ensure!(
                path.starts_with(root) && path.is_file(),
                "Segment hors du dossier HLS"
            );
            let mut data = Vec::new();
            File::open(path)?
                .take(max as u64 + 1)
                .read_to_end(&mut data)?;
            data
        } else {
            ensure!(
                url.origin() == self.origin && matches!(url.scheme(), "http" | "https"),
                "Origine HLS différente"
            );
            self.fetch(url, max)?
        };
        ensure!(
            !bytes.is_empty() && bytes.len() <= max,
            "Ressource vide ou trop grande"
        );
        Ok(bytes)
    }

    #[cfg(feature = "network")]
    fn fetch(&self, url: &Url, max: usize) -> Result<Vec<u8>> {
        let mut response = self
            .agent
            .get(url.as_str())
            .call()
            .map_err(|_| anyhow::anyhow!("Lecture HTTP impossible"))?;
        ensure!(response.status().is_success(), "Réponse HTTP refusée");
        response
            .body_mut()
            .with_config()
            .limit(max as u64)
            .read_to_vec()
            .map_err(|_| anyhow::anyhow!("Corps HTTP incomplet ou trop grand"))
    }

    #[cfg(not(feature = "network"))]
    fn fetch(&self, _: &Url, _: usize) -> Result<Vec<u8>> {
        bail!("Lecture HTTP absente de cette version")
    }

    pub(crate) fn playlist(&self, url: &Url) -> Result<Playlist> {
        let data = self.read(url, MANIFEST)?;
        let text = std::str::from_utf8(&data)?;
        ensure!(
            text.trim_start().starts_with("#EXTM3U"),
            "Manifeste HLS attendu"
        );
        for line in text.lines().map(str::trim) {
            ensure!(
                !line.starts_with("#EXT-X-KEY:") && !line.starts_with("#EXT-X-SESSION-KEY:"),
                "HLS chiffré non pris en charge"
            );
            ensure!(
                !line.starts_with("#EXT-X-BYTERANGE:") && !line.starts_with("#EXT-X-GAP"),
                "Segment HLS non pris en charge"
            );
        }
        let list =
            parse_playlist_res(&data).map_err(|_| anyhow::anyhow!("Manifeste HLS invalide"))?;
        if let Playlist::MediaPlaylist(ref p) = list {
            ensure!(
                p.segments.len() == text.lines().filter(|l| l.starts_with("#EXTINF:")).count(),
                "Liste HLS incomplète"
            );
        }
        Ok(list)
    }
}

pub struct Level {
    pub rate: u64,
    pub url: Url,
    pub list: MediaPlaylist,
}

pub struct Hls {
    renditions: Vec<(AlternativeMedia, Url)>,
    pub audio_groups: Vec<String>,
    pub video: Option<crate::transport::Playlist>,
    pub audio_choice: Option<String>,
    pub text_choice: Option<String>,
    pub recover: bool,
    missing: std::collections::BTreeSet<usize>,
    pub init: Vec<Arc<crate::fragment::Init>>,
    pub period: i64,
    pub period_end: Option<i64>,
    pub total: Option<i64>,
    pub dash_offset: Option<i64>,
    pub anchor_90: Option<i64>,
    pub update: Option<crate::dash::Update>,
    pub following: Option<crate::transport::Playlist>,
    pub window_start: Option<i64>,
    access: Access,
    levels: Vec<Level>,
    starts: Vec<i64>,
    pub duration: i64,
    pub follow: bool,
    refresh_after: Instant,
    limit: u64,
    estimate: Option<u64>,
    choices: Vec<Option<usize>>,
    cache: VecDeque<(usize, Arc<[u8]>)>,
    pub trace: Vec<Value>,
}

pub struct Segment {
    pub anchor_90: Option<i64>,
    pub number: usize,
    pub duration: Option<i64>,
    pub data: Arc<[u8]>,
    pub start: i64,
    pub cut: bool,
    pub level: usize,
}

fn select_rate(rates: impl Iterator<Item = u64>, estimate: Option<u64>, limit: u64) -> usize {
    let budget = estimate.unwrap_or(0).saturating_mul(4) / 5;
    rates
        .enumerate()
        .take_while(|(_, rate)| *rate <= budget.min(limit))
        .last()
        .map_or(0, |(i, _)| i)
}

impl Hls {
    pub fn open(path: &Path, limit: Option<u64>) -> Result<Self> {
        let (access, url) = Access::open(path)?;
        Self::load(access, url, limit)
    }
    fn load(access: Access, url: Url, limit: Option<u64>) -> Result<Self> {
        let mut levels = Vec::new();
        let mut renditions = Vec::new();
        let mut audio_groups = Vec::new();
        let mut text_group = None;
        let limit = limit.unwrap_or(u64::MAX);
        match access.playlist(&url)? {
            Playlist::MediaPlaylist(list) => levels.push(Level { rate: 0, url, list }),
            Playlist::MasterPlaylist(mut master) => {
                master.variants.sort_by_key(|v| v.bandwidth);
                ensure!(master.variants.len() <= 32, "Trop de variantes HLS");
                for v in master.variants {
                    if v.is_i_frame || v.bandwidth == 0 || v.bandwidth > limit {
                        continue;
                    }
                    ensure!(
                        text_group.as_ref().is_none_or(|t| t == &v.subtitles),
                        "Groupes de sous-titres HLS variables"
                    );
                    text_group = Some(v.subtitles);
                    if let Some(group) = v.audio {
                        audio_groups.push(group);
                    }
                    let link = url.join(&v.uri)?;
                    let Playlist::MediaPlaylist(list) = access.playlist(&link)? else {
                        bail!("Liste maître imbriquée")
                    };
                    levels.push(Level {
                        rate: v.bandwidth,
                        url: link,
                        list,
                    });
                }
                ensure!(
                    audio_groups.is_empty() || audio_groups.len() == levels.len(),
                    "Variante sans groupe audio"
                );
                let mut seen = std::collections::HashSet::new();
                for (kind, group) in audio_groups
                    .iter()
                    .map(|g| (AlternativeMediaType::Audio, g))
                    .chain(
                        text_group
                            .flatten()
                            .as_ref()
                            .map(|g| (AlternativeMediaType::Subtitles, g)),
                    )
                {
                    if !seen.insert((kind == AlternativeMediaType::Audio, group.clone())) {
                        continue;
                    }
                    let mut names = std::collections::HashSet::new();
                    let mut defaults = 0;
                    for alt in master
                        .alternatives
                        .iter()
                        .filter(|a| a.media_type == kind && &a.group_id == group)
                    {
                        defaults += usize::from(alt.default);
                        ensure!(
                            names.insert(&alt.name) && names.len() <= 64 && defaults <= 1,
                            "Groupe HLS ambigu"
                        );
                        renditions.push((alt.clone(), url.clone()));
                    }
                    ensure!(!names.is_empty(), "Groupe HLS non déclaré");
                }
            }
        }
        let mut h = Self::from_levels(access, levels, limit, None)?;
        h.audio_groups = audio_groups;
        h.renditions = renditions;
        Ok(h)
    }

    fn choose(
        &self,
        kind: AlternativeMediaType,
        request: Option<&str>,
    ) -> Result<Option<(String, Option<Url>)>> {
        let mut available = self.renditions.iter().filter(|(a, _)| {
            a.media_type == kind
                && (kind != AlternativeMediaType::Audio
                    || self.audio_groups.first() == Some(&a.group_id))
        });
        let selected = if let Some(value) = request {
            let by_name = available
                .clone()
                .find(|(a, _)| a.name.eq_ignore_ascii_case(value));
            let by_lang = available
                .filter(|(a, _)| {
                    a.language
                        .as_deref()
                        .is_some_and(|l| l.eq_ignore_ascii_case(value))
                })
                .max_by_key(|(a, _)| (a.default, a.autoselect));
            Some(
                by_name
                    .or(by_lang)
                    .context("Langue ou nom de piste HLS introuvable")?,
            )
        } else {
            available
                .clone()
                .find(|(a, _)| a.default)
                .or_else(|| available.clone().find(|(a, _)| a.autoselect))
                .or_else(|| available.next())
        };
        let Some((a, url)) = selected else {
            return Ok(None);
        };
        Ok(Some((
            a.name.clone(),
            a.uri.as_ref().map(|u| url.join(u)).transpose()?,
        )))
    }

    fn media(&self, url: Url) -> Result<Level> {
        let Playlist::MediaPlaylist(list) = self.access.playlist(&url)? else {
            bail!("Liste média HLS attendue")
        };
        Ok(Level { rate: 0, url, list })
    }

    pub fn audio(&mut self, language: Option<&str>) -> Result<Option<Self>> {
        let Some((name, uri)) = self.choose(AlternativeMediaType::Audio, language)? else {
            return Ok(None);
        };
        let Some(url) = uri else {
            ensure!(
                self.renditions
                    .iter()
                    .filter(|(a, _)| a.media_type == AlternativeMediaType::Audio && a.uri.is_none())
                    .count()
                    == 1
                    && self.audio_groups.iter().all(|g| g == &self.audio_groups[0]),
                "Plusieurs pistes audio internes, utiliser leur identifiant"
            );
            self.audio_choice = Some(name);
            return Ok(None);
        };
        let mut groups = vec![self.audio_groups[0].clone()];
        let mut levels = vec![self.media(url)?];
        let first = self
            .renditions
            .iter()
            .find(|(a, _)| {
                a.media_type == AlternativeMediaType::Audio
                    && a.group_id == groups[0]
                    && a.name == name
            })
            .context("Piste HLS absente")?;
        for group in &self.audio_groups {
            if groups.contains(group) {
                continue;
            }
            let alternatives = || {
                self.renditions.iter().filter(|(a, _)| {
                    a.media_type == AlternativeMediaType::Audio && &a.group_id == group
                })
            };
            let mut by_lang = alternatives().filter(|(a, _)| {
                first
                    .0
                    .language
                    .as_deref()
                    .zip(a.language.as_deref())
                    .is_some_and(|(x, y)| x.eq_ignore_ascii_case(y))
            });
            let (alt, base) = if let Some(item) =
                alternatives().find(|(a, _)| a.name == name && a.language == first.0.language)
            {
                item
            } else {
                let item = by_lang
                    .next()
                    .context("Langue absente d’un groupe audio HLS")?;
                ensure!(
                    by_lang.next().is_none(),
                    "Langue audio ambiguë entre groupes"
                );
                item
            };
            let link = base.join(
                alt.uri
                    .as_deref()
                    .context("Rendu audio interne et externe mélangé")?,
            )?;
            levels.push(self.media(link)?);
            groups.push(group.clone());
        }
        let mut h = Self::from_levels(self.access.clone(), levels, self.limit, None)?;
        h.audio_groups = groups;
        ensure!(
            self.levels[0].list.end_list == h.levels[0].list.end_list
                && (h.duration - self.duration).abs() <= 250_000,
            "Durées HLS audio et vidéo incompatibles"
        );
        self.audio_choice = Some(name);
        Ok(Some(h))
    }

    pub fn subtitles(&mut self, request: &str) -> Result<crate::subtitles::TextTrack> {
        let (name, uri) = self
            .choose(AlternativeMediaType::Subtitles, Some(request))?
            .context("Sous-titres HLS absents")?;
        let level = self.media(uri.context("Adresse WebVTT manquante")?)?;
        let track =
            crate::subtitles::TextTrack::new(self.access.clone(), level, name.clone(), 0, None)?;
        self.text_choice = Some(name);
        Ok(track)
    }

    pub fn names(&self, subtitles: bool) -> Vec<&str> {
        if self.follow || !self.levels[0].list.end_list {
            return Vec::new();
        }
        let kind = if subtitles {
            AlternativeMediaType::Subtitles
        } else {
            AlternativeMediaType::Audio
        };
        self.renditions
            .iter()
            .filter(|(a, _)| {
                a.media_type == kind
                    && (subtitles || self.audio_groups.first() == Some(&a.group_id))
            })
            .map(|(a, _)| a.name.as_str())
            .collect()
    }

    pub fn catalog(&self) -> Value {
        json!(self.renditions.iter().map(|(a,_)|json!({"type":if a.media_type==AlternativeMediaType::Audio{"audio"}else{"subtitles"},"name":a.name,"language":a.language,"group":a.group_id,"default":a.default,"forced":a.forced,"external":a.uri.is_some()})).collect::<Vec<_>>())
    }

    pub fn from_levels(
        access: Access,
        mut levels: Vec<Level>,
        limit: u64,
        dash_offset: Option<i64>,
    ) -> Result<Self> {
        levels.sort_by_key(|l| l.rate);
        let first = &levels
            .first()
            .context("Aucune variante sous le plafond choisi")?
            .list;
        let n = first.segments.len();
        ensure!(n > 0 && n <= 100_000, "Nombre de segments HLS invalide");
        let mut starts = Vec::with_capacity(n);
        let mut duration = 0;
        for seg in &first.segments {
            starts.push(duration);
            ensure!(
                seg.duration.is_finite() && seg.duration > 0.0 && seg.duration <= 600.0,
                "Durée HLS invalide"
            );
            duration += (f64::from(seg.duration) * 1e6).round() as i64;
        }
        let mut init = Vec::new();
        for level in &levels {
            let list = &level.list;
            ensure!(
                // Les rendus audio externes sont alignés par le temps média.
                (list.media_sequence == first.media_sequence
                    || (level.rate == 0 && dash_offset.is_none()))
                    && list.segments.len() == n
                    && list.end_list == first.end_list,
                "Fenêtres HLS non alignées"
            );
            let map = list.segments[0].map.as_ref();
            ensure!(
                map.is_some() == first.segments[0].map.is_some(),
                "Variantes de conteneurs différents"
            );
            if let Some(m) = map {
                ensure!(m.byte_range.is_none(), "Plage d’initialisation non gérée");
                let bytes = access.read(&level.url.join(&m.uri)?, MANIFEST)?;
                init.push(Arc::new(crate::fragment::Init::from_bytes(&bytes)?));
            }
            let mut pos = 0i64;
            for (i, s) in list.segments.iter().enumerate() {
                ensure!(
                    s.key.is_none()
                        && s.byte_range.is_none()
                        && (s.map.is_none() || s.map.as_ref() == map),
                    "Segment HLS incompatible"
                );
                ensure!(
                    s.duration.is_finite() && s.duration > 0.0 && s.duration <= 600.0,
                    "Durée HLS invalide"
                );
                pos += (f64::from(s.duration) * 1e6).round() as i64;
                let end = starts.get(i + 1).copied().unwrap_or(duration);
                ensure!(
                    s.discontinuity == first.segments[i].discontinuity && (pos - end).abs() <= 1000,
                    "Chronologies HLS incompatibles"
                );
            }
        }
        Ok(Self {
            access,
            renditions: Vec::new(),
            audio_groups: vec![],
            video: None,
            audio_choice: None,
            text_choice: None,
            init,
            period: 0,
            period_end: None,
            total: None,
            dash_offset,
            anchor_90: None,
            update: None,
            following: None,
            window_start: None,
            recover: false,
            missing: Default::default(),
            levels,
            starts,
            duration,
            limit,
            estimate: None,
            follow: false,
            refresh_after: Instant::now(),
            choices: vec![None; n],
            cache: VecDeque::new(),
            trace: vec![],
        })
    }

    pub fn pending(&self, index: usize) -> bool {
        self.follow && !self.levels[0].list.end_list && index >= self.starts.len()
    }

    pub fn target(&self) -> Duration {
        Duration::from_secs(self.levels[0].list.target_duration.clamp(1, 600))
    }

    // Raccorder par numéro de séquence. Ne jamais republier un segment ancien sous un nouvel indice.
    pub fn refresh(&mut self) -> Result<()> {
        if Instant::now() < self.refresh_after {
            return Ok(());
        }
        self.refresh_after = Instant::now() + self.target() / 2;
        let mut lists = Vec::new();
        let base = self.levels[0].list.media_sequence;
        let next = base
            .checked_add(self.starts.len() as u64)
            .context("Séquence excessive")?;
        let mut updated = if let Some(source) = &self.update {
            let refresh =
                source.load(&self.access, self.limit, next, self.duration, self.recover)?;
            self.window_start = Some(refresh.window_start);
            self.following = refresh.following;
            self.period_end = refresh.end;
            let levels = refresh.levels;
            if levels.is_empty() {
                ensure!(self.following.is_some(), "Période suivante absente");
                for v in &mut self.levels {
                    v.list.end_list = true;
                }
                return Ok(());
            }
            ensure!(levels.len() == self.levels.len(), "Groupe DASH variable");
            Some(levels.into_iter())
        } else {
            None
        };
        for level in &self.levels {
            let mut fresh = if let Some(levels) = &mut updated {
                let new = levels.next().context("Niveau DASH absent")?;
                ensure!(
                    new.url == level.url
                        && new.rate == level.rate
                        && new.list.segments.first().and_then(|s| s.map.as_ref())
                            == level.list.segments[0].map.as_ref(),
                    "Changement de représentation DASH"
                );
                new.list
            } else {
                let Playlist::MediaPlaylist(list) = self.access.playlist(&level.url)? else {
                    bail!("Liste média attendue")
                };
                list
            };
            let next = level
                .list
                .media_sequence
                .checked_add(self.starts.len() as u64)
                .context("Séquence excessive")?;
            ensure!(
                fresh.media_sequence <= next,
                "Fenêtre directe dépassée, segments manquants"
            );
            let skip = usize::try_from(next - fresh.media_sequence)?;
            if skip > fresh.segments.len() {
                return Ok(());
            }
            fresh.segments.drain(..skip);
            lists.push(fresh);
        }
        let count = lists
            .iter()
            .map(|l| l.segments.len())
            .min()
            .context("Aucune variante directe")?;
        ensure!(
            count + self.starts.len() <= 100_000,
            "Limite de 100 000 segments atteinte"
        );
        let done = lists
            .iter()
            .all(|l| l.end_list && l.segments.len() == count);
        let mut added = Vec::new();
        let mut duration = self.duration;
        for i in 0..count {
            let first = &lists[0].segments[i];
            for (k, list) in lists.iter().enumerate() {
                let seg = &list.segments[i];
                ensure!(
                    seg.duration > 0.0
                        && seg.duration <= 600.0
                        && (seg.duration - first.duration).abs() <= 0.001
                        && seg.discontinuity == first.discontinuity
                        && seg.key.is_none()
                        && (seg.map.is_none() || seg.map == self.levels[k].list.segments[0].map)
                        && seg.byte_range.is_none(),
                    "Segment direct incompatible"
                );
            }
            added.push(duration);
            duration += (f64::from(first.duration) * 1e6).round() as i64;
        }
        for (level, fresh) in self.levels.iter_mut().zip(lists) {
            level
                .list
                .segments
                .extend(fresh.segments.into_iter().take(count));
            level.list.end_list = done;
        }
        self.duration = duration;
        self.starts.extend(added);
        self.choices.resize(self.starts.len(), None);
        Ok(())
    }

    // Pour les groupes externes à horloges distinctes, les dates explicites
    // donnent le temps du premier échantillon de ce fragment dans la session.
    pub fn dated_audio_start(&self, seg: &Segment) -> Result<Option<i64>> {
        let Some(video) = &self.video else {
            return Ok(None);
        };
        let Some(date) = self.levels[seg.level].list.segments[seg.number].program_date_time else {
            return Ok(None);
        };
        let v = video
            .lock()
            .map_err(|_| anyhow::anyhow!("Cache vidéo indisponible"))?;
        let initial = v.choices[0].context("Variante vidéo initiale absente")?;
        let Some(origin) = v.levels[initial].list.segments[0].program_date_time else {
            return Ok(None);
        };
        let delta = date
            .timestamp_micros()
            .checked_sub(origin.timestamp_micros())
            .context("Date HLS excessive")?;
        ensure!(
            delta.abs_diff(seg.start) <= 1000,
            "Date incompatible avec la chronologie du groupe audio HLS"
        );
        Ok(Some(delta))
    }

    pub fn locate(&self, us: i64) -> Result<usize> {
        ensure!(
            (0..self.duration).contains(&us),
            "Position hors de la fenêtre HLS"
        );
        Ok(self.starts.partition_point(|t| *t <= us) - 1)
    }

    pub fn segment(&mut self, i: usize) -> Result<Option<Segment>> {
        if i >= self.starts.len() {
            return Ok(None);
        }
        // Les deux lecteurs doivent sauter le même trou. Ne jamais fabriquer une
        // durée pour un numéro de séquence absent du manifeste.
        for n in i..=(i + 3).min(self.starts.len() - 1) {
            if self.missing.contains(&n) {
                continue;
            }
            if let Some(mut segment) = self.fetch(n)? {
                segment.cut |= n != i;
                return Ok(Some(segment));
            }
            ensure!(
                self.recover && self.choices[n].is_none(),
                "Segment {} illisible ou incompatible",
                n + 1
            );
            self.missing.insert(n);
            self.trace
                .push(json!({"index":n,"start_us":self.starts[n],"skipped":true}));
            self.estimate = None;
        }
        bail!("Aucune reprise après le segment {}", i + 1)
    }

    fn fetch(&mut self, i: usize) -> Result<Option<Segment>> {
        let Some(&start) = self.starts.get(i) else {
            return Ok(None);
        };
        // La mise à jour peut transformer le MPD dynamique en présentation
        // terminée. La durée alors connue doit borner le dernier bloc AAC.
        let duration = if !self.follow {
            Some(self.total.unwrap_or(self.period + self.duration))
        } else if self.levels[0].list.end_list {
            Some(self.period_end.unwrap_or(self.period + self.duration))
        } else {
            None
        };
        let cut = self.levels[0].list.segments[i].discontinuity;
        if let Some((_, data)) = self.cache.iter().find(|(k, _)| *k == i) {
            return Ok(Some(Segment {
                anchor_90: self.anchor_90,
                number: i,
                duration,
                data: data.clone(),
                start,
                cut,
                level: self.choices[i].context("Niveau absent")?,
            }));
        }
        // Une seule décision par segment pour que les deux lecteurs restent sur la même variante.
        let preferred = if let Some(level) = self.choices[i] {
            level
        } else if let Some(video) = &self.video {
            // Les fragments audio et vidéo n'ont pas nécessairement les mêmes
            // numéros ni la même durée. Évaluer le groupe au milieu du fragment.
            let mut v = video
                .lock()
                .map_err(|_| anyhow::anyhow!("Cache vidéo indisponible"))?;
            let mid = (start + self.starts.get(i + 1).copied().unwrap_or(self.duration)) / 2;
            if mid >= v.duration && v.follow {
                v.refresh()?;
            }
            let n = v.locate(mid.min(v.duration - 1))?;
            let level = if let Some(level) = v.choices[n] {
                level
            } else {
                v.segment(n)?.context("Segment vidéo manquant")?.level
            };
            let group = v
                .audio_groups
                .get(level)
                .context("Groupe vidéo sans audio")?;
            self.audio_groups
                .iter()
                .position(|g| g == group)
                .context("Groupe audio HLS introuvable")?
        } else if self.access.root.is_some() && self.estimate.is_some() {
            // Le temps de lecture sur disque varie avec le cache et le partage
            // du CPU. Après amorçage, préférer le meilleur débit sous le plafond.
            self.levels.len() - 1
        } else {
            select_rate(
                self.levels.iter().map(|l| l.rate),
                self.estimate,
                self.limit,
            )
        };
        let lower = if self.video.is_some() { preferred } else { 0 };
        for level in (lower..=preferred).rev() {
            let variant = &self.levels[level];
            let seg = &variant.list.segments[i];
            let uri = variant.url.join(&seg.uri)?;
            let timer = Instant::now();
            let valid = |data: &Vec<u8>| {
                if self.init.is_empty() {
                    data.len().is_multiple_of(188) && data[0] == 0x47
                } else {
                    data.len() >= 8
                        && matches!(&data[4..8], b"moof" | b"styp" | b"sidx" | b"emsg" | b"free")
                }
            };
            let bytes = match self.access.read(&uri, SEGMENT) {
                Ok(data) if valid(&data) => data,
                _ if self.choices[i].is_none() && level > lower => continue,
                _ => return Ok(None),
            };
            let bps = (bytes.len() as u128 * 8_000_000 / timer.elapsed().as_micros().max(1)) as u64;
            if self.choices[i].is_none() {
                self.estimate = Some(match self.estimate {
                    _ if level < preferred => variant.rate,
                    Some(old) if bps >= old => (old * 3 + bps) / 4,
                    _ => bps,
                });
                self.choices[i] = Some(level);
                self.trace.push(
                    json!({"index":i,"start_us":start,"variant_bps":variant.rate,"measured_bps":bps,
                    "audio_group":self.audio_groups.get(level),"fallback":level<preferred,"discontinuity":cut}),
                );
            }
            let data: Arc<[u8]> = bytes.into();
            while self.cache.len() >= 8
                || self.cache.iter().map(|(_, b)| b.len()).sum::<usize>() + data.len()
                    > 64 * 1024 * 1024
            {
                self.cache.pop_front();
            }
            self.cache.push_back((i, data.clone()));
            return Ok(Some(Segment {
                anchor_90: self.anchor_90,
                number: i,
                duration,
                data,
                start,
                cut,
                level,
            }));
        }
        bail!("Aucune variante HLS disponible")
    }
    pub fn info(&self) -> Value {
        json!({"renditions":self.catalog(),"audio_selected":self.audio_choice,"subtitles_selected":self.text_choice,"skipped_segments":self.missing,"cache_bytes":self.cache.iter().map(|(_,b)|b.len()).sum::<usize>(),"cached_segments":self.cache.len(),"bitrates":self.levels.iter().map(|v|v.rate).collect::<Vec<_>>(),
        "period_start_us":self.period,"period_end_us":self.period_end,"presentation_us":self.total,"segments":self.starts.len(),"duration_us":self.duration,"end_list":self.levels[0].list.end_list,
        "decisions":self.trace})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_variants_ignore_disk_read_latency_after_startup() -> Result<()> {
        for (limit, expected) in [(None, 1), (Some(230000), 0)] {
            let mut list = Hls::open(Path::new("tests/segments/groupes.m3u8"), limit)?;
            assert_eq!(list.segment(0)?.unwrap().level, 0);
            list.estimate = Some(1);
            assert_eq!(list.segment(1)?.unwrap().level, expected);
            list.estimate = Some(50_000_000);
            assert_eq!(list.segment(2)?.unwrap().level, expected);
        }
        Ok(())
    }

    #[test]
    fn abr_margin_and_cap() {
        let levels = [120_000, 400_000, 800_000];
        let choose = |bps, cap| select_rate(levels.into_iter(), bps, cap);
        assert_eq!(choose(None, u64::MAX), 0);
        assert_eq!(choose(Some(500_000), u64::MAX), 1);
        assert_eq!(choose(Some(1_200_000), u64::MAX), 2);
        assert_eq!(choose(Some(250_000), u64::MAX), 0);
        assert_eq!(choose(Some(2_000_000), 500_000), 1);
    }
}

#[cfg(all(test, feature = "network"))]
mod http_tests {
    use super::*;
    use ureq::unversioned::resolver::DefaultResolver;
    use ureq::unversioned::transport::{
        Buffers, ConnectionDetails, Connector, LazyBuffers, NextTimeout, Transport,
    };

    // Remplace le transport TCP par deux réponses HTTP en mémoire. Aucun port ouvert.
    #[derive(Debug)]
    struct Mock;
    impl Connector<()> for Mock {
        type Out = Reply;
        fn connect(
            &self,
            details: &ConnectionDetails,
            _: Option<()>,
        ) -> Result<Option<Self::Out>, ureq::Error> {
            let content: &[u8] = match details.uri.path() {
                "/stream/media.m3u8" => {
                    b"#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\npart.ts\n#EXT-X-ENDLIST\n"
                }
                "/stream/part.ts" => include_bytes!("../tests/flux/low0.ts"),
                _ => panic!("URI inattendue"),
            };
            let mut raw = format!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                content.len()
            )
            .into_bytes();
            raw.extend_from_slice(content);
            Ok(Some(Reply {
                buffers: LazyBuffers::new(2048, 2048),
                bytes: std::io::Cursor::new(raw),
            }))
        }
    }

    #[derive(Debug)]
    struct Reply {
        buffers: LazyBuffers,
        bytes: std::io::Cursor<Vec<u8>>,
    }

    impl Transport for Reply {
        fn buffers(&mut self) -> &mut dyn Buffers {
            &mut self.buffers
        }
        fn transmit_output(&mut self, n: usize, _: NextTimeout) -> Result<(), ureq::Error> {
            assert!(self.buffers.output()[..n].starts_with(b"GET /stream/"));
            Ok(())
        }
        fn await_input(&mut self, _: NextTimeout) -> Result<bool, ureq::Error> {
            let n = self.bytes.read(self.buffers.input_append_buf())?;
            self.buffers.input_appended(n);
            Ok(n > 0)
        }
        fn is_open(&mut self) -> bool {
            self.bytes.position() < self.bytes.get_ref().len() as u64
        }
    }

    #[test]
    fn http_playlist_and_segment_in_memory() -> Result<()> {
        let url = Url::parse("http://192.0.2.1/stream/media.m3u8")?;
        let config = ureq::Agent::config_builder().proxy(None).build();
        let access = Access {
            root: None,
            origin: url.origin(),
            agent: ureq::Agent::with_parts(config, Mock, DefaultResolver::default()),
        };
        assert!(
            access
                .read(&url.join("file:///nonexistent")?, SEGMENT)
                .is_err()
        );
        assert!(
            access
                .read(&url.join("http://192.0.2.2/a")?, SEGMENT)
                .is_err()
        );
        let mut hls = Hls::load(access, url, None)?;
        let part = hls.segment(0)?.context("Segment attendu")?;
        assert_eq!(&*part.data, include_bytes!("../tests/flux/low0.ts"));
        let mut demux = crate::ts::Demux::new(&*part.data, Default::default());
        let mut pictures = 0;
        while let Some(u) = demux.next_unit()? {
            pictures += usize::from(u.codec == crate::ts::Codec::Avc);
        }
        assert_eq!(pictures, 25);
        assert_eq!(demux.stats.pcr_count, 25);
        assert!(hls.segment(1)?.is_none());
        Ok(())
    }
}
