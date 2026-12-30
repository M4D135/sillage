//! Lecture d'un segment WebVTT à la fois. Les textes à cheval sur deux
//! segments sont présents dans chacun. On ne superpose jamais deux fenêtres.
use crate::hls::{Access, Level, MANIFEST};
use anyhow::{Context, Result, bail, ensure};
use m3u8_rs::{MediaPlaylist, Playlist};
use std::sync::Arc;
use url::Url;

pub(crate) type Cue = (i64, i64, String);
const WRAP: i64 = 1 << 33;

pub(crate) type TextWindow = Arc<std::sync::Mutex<Vec<Arc<TextTrack>>>>;

pub struct TextTrack {
    access: Access,
    url: Url,
    pub(crate) language: String,
    list: MediaPlaylist,
    starts: Vec<i64>,
    end: i64,
    period: i64,
    dash_origin: Option<i64>,
    init: Option<Arc<crate::fragment::Init>>,
}

impl TextTrack {
    pub fn new(
        access: Access,
        level: Level,
        language: String,
        period: i64,
        dash_origin: Option<i64>,
    ) -> Result<Self> {
        let mut starts = Vec::new();
        let mut end = period;
        ensure!(
            (1..=100_000).contains(&level.list.segments.len()),
            "Nombre de segments WebVTT invalide"
        );
        for s in &level.list.segments {
            ensure!(
                s.duration > 0.0
                    && s.duration <= 600.
                    && s.byte_range.is_none()
                    && s.key.is_none()
                    && s.map.as_ref().is_none_or(|m| m.byte_range.is_none()),
                "Segment WebVTT invalide"
            );
            starts.push(end);
            end += (f64::from(s.duration) * 1e6).round() as i64;
        }
        let init = if let Some(map) = level.list.segments[0].map.as_ref() {
            let data = access.read(&level.url.join(&map.uri)?, MANIFEST)?;
            if matches!(data.get(4..8), Some(b"ftyp" | b"moov")) {
                ensure!(
                    level
                        .list
                        .segments
                        .iter()
                        .all(|s| s.map.as_ref().is_none_or(|m| m == map)),
                    "Carte de sous-titres MP4 variable"
                );
                let init = crate::fragment::Init::from_bytes(&data)?;
                init.caption(None)?;
                Some(Arc::new(init))
            } else {
                None
            }
        } else {
            None
        };
        Ok(Self {
            init,
            access,
            url: level.url,
            language,
            list: level.list,
            starts,
            end,
            period,
            dash_origin,
        })
    }
    pub(crate) fn set_epoch(&mut self, epoch: i64) {
        self.period -= epoch;
        self.end -= epoch;
        for start in &mut self.starts {
            *start -= epoch;
        }
    }

    pub fn info(&self) -> serde_json::Value {
        serde_json::json!({"format":self.init.as_ref().and_then(|i|i.caption(None).ok()).map_or("WebVTT",|s|s.name),"name":self.language,"segments":self.starts.len(),"start_us":self.period})
    }
    fn reload(&self) -> Result<Self> {
        let Playlist::MediaPlaylist(list) = self.access.playlist(&self.url)? else {
            bail!("Liste WebVTT attendue")
        };
        let skip = list
            .media_sequence
            .checked_sub(self.list.media_sequence)
            .context("Séquence WebVTT décroissante")?;
        let n = usize::try_from(skip)?;
        ensure!(n <= self.starts.len(), "Fenêtre WebVTT dépassée");
        let at = self.starts.get(n).copied().unwrap_or(self.end);
        let mut new = Self::new(
            self.access.clone(),
            Level {
                rate: 0,
                url: self.url.clone(),
                list,
            },
            self.language.clone(),
            at,
            None,
        )?;
        ensure!(
            new.end > self.end || new.list.end_list,
            "Segment WebVTT direct indisponible"
        );
        new.period = self.period;
        Ok(new)
    }
    fn read(&self, i: usize, origin: i64) -> Result<Vec<Cue>> {
        let seg = &self.list.segments[i];
        if let Some(init) = &self.init {
            let data = self.access.read(&self.url.join(&seg.uri)?, MANIFEST)?;
            let shift = self
                .dash_origin
                .map_or_else(|| -(origin * 100 + 4).div_euclid(9), |o| self.period - o);
            return crate::fragment::Movie::segment_captions(init.clone(), data, shift);
        }
        let mut bytes = Vec::new();
        if let Some(m) = self.list.segments[..=i]
            .iter()
            .rev()
            .find_map(|s| s.map.as_ref())
        {
            bytes = self.access.read(&self.url.join(&m.uri)?, MANIFEST)?;
            bytes.extend_from_slice(b"\n\n");
        }
        bytes.extend(self.access.read(&self.url.join(&seg.uri)?, MANIFEST)?);
        parse(
            std::str::from_utf8(&bytes)?,
            self.starts[i],
            origin,
            self.dash_origin.map(|o| self.period - o),
        )
    }
}

pub struct Cursor {
    live: Option<TextWindow>,
    tracks: Vec<Arc<TextTrack>>,
    origin: i64,
    loaded: Option<(usize, i64)>,
}
impl Cursor {
    pub fn new(tracks: Vec<Arc<TextTrack>>, origin: i64, live: Option<TextWindow>) -> Self {
        Self {
            live,
            tracks,
            origin,
            loaded: None,
        }
    }
    pub fn update(&mut self, pts: i64, cues: &mut Vec<Cue>) -> Result<()> {
        // La mise à jour vidéo fournit aussi le texte du même MPD. Garder
        // l'ancienne fenêtre jusqu'à présentation des dernières images décodées.
        if let Some(window) = &self.live
            && self.tracks.last().is_none_or(|t| pts >= t.end)
        {
            let new = window
                .lock()
                .map_err(|_| anyhow::anyhow!("Fenêtre texte indisponible"))?;
            ensure!(
                new.first().is_some_and(|t| t.period <= pts)
                    && new.last().is_some_and(|t| t.end > pts),
                "Fenêtre texte DASH dépassée"
            );
            self.tracks.clone_from(&new);
            self.loaded = None;
        }
        let Some(n) = self.tracks.iter().rposition(|t| t.period <= pts) else {
            return Ok(());
        };
        let t = &mut self.tracks[n];
        if pts >= t.end && !t.list.end_list {
            *t = Arc::new(t.reload()?);
        }
        if pts >= t.end || pts < t.starts[0] {
            self.loaded = None;
            cues.clear();
            return Ok(());
        }
        let i = t.starts.partition_point(|p| *p <= pts) - 1;
        let key = (n, t.starts[i]);
        if self.loaded != Some(key) {
            *cues = t.read(i, self.origin)?;
            self.loaded = Some(key);
        }
        Ok(())
    }
}
fn timestamp(text: &str) -> Result<i64> {
    let (main, ms) = text
        .split_once('.')
        .context("Millisecondes WebVTT manquantes")?;
    let mut fields = main.rsplit(':');
    let parse = |s: &str| -> Result<i64> {
        ensure!(
            s.bytes().all(|c| c.is_ascii_digit()),
            "Horodatage WebVTT invalide"
        );
        Ok(s.parse()?)
    };
    let s = fields.next().context("Secondes absentes")?;
    let m = fields.next().context("Minutes absentes")?;
    let h = fields.next().unwrap_or("00");
    ensure!(
        s.len() == 2 && m.len() == 2 && h.len() >= 2 && ms.len() == 3 && fields.next().is_none(),
        "Temps WebVTT incomplet"
    );
    let (h, m, s) = (parse(h)?, parse(m)?, parse(s)?);
    ensure!(h < 168 && m < 60 && s < 60, "Temps WebVTT invalide");
    Ok((((h * 60 + m) * 60 + s) * 1000 + parse(ms)?) * 1000)
}

// L'époque 33 bits est celle qui rapproche le repère du segment courant.
pub(crate) fn project(ticks: i64, origin: i64, near: i64) -> i64 {
    let approx = near * 9 / 100;
    let delta = (ticks - origin - approx + WRAP / 2).rem_euclid(WRAP) - WRAP / 2;
    ((approx + delta) * 100 + 4).div_euclid(9)
}

fn parse(text: &str, at: i64, origin: i64, dash: Option<i64>) -> Result<Vec<Cue>> {
    let text = text
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut blocks = text.split("\n\n");
    let mut header = blocks.next().unwrap_or("").lines();
    ensure!(
        header
            .next()
            .and_then(|s| s.split_ascii_whitespace().next())
            == Some("WEBVTT"),
        "En-tête WebVTT absent"
    );
    let mut offset = dash.unwrap_or_else(|| project(0, origin, at));
    let mut mapped = false;
    for line in header {
        if let Some(mapping) = line.trim().strip_prefix("X-TIMESTAMP-MAP=") {
            ensure!(
                !mapped && dash.is_none(),
                "Carte temporelle WebVTT inattendue"
            );
            let (mut local, mut ticks) = (None, None);
            for item in mapping.split(',') {
                let (name, value) = item
                    .trim()
                    .split_once(':')
                    .context("Carte WebVTT invalide")?;
                match name {
                    "LOCAL" if local.is_none() => local = Some(timestamp(value)?),
                    "MPEGTS" if ticks.is_none() => ticks = Some(value.parse::<i64>()?),
                    _ => bail!("Champ WebVTT invalide"),
                }
            }
            let t = ticks.context("MPEGTS absent")?;
            ensure!((0..WRAP).contains(&t), "MPEGTS hors limites");
            offset = project(t, origin, at) - local.context("LOCAL absent")?;
            mapped = true;
        }
    }
    let mut cues = Vec::new();
    for block in blocks.map(str::trim).filter(|s| !s.is_empty()) {
        let mut lines = block.lines();
        let mut times = lines.next().context("Bloc WebVTT vide")?;
        if matches!(
            times.split_ascii_whitespace().next(),
            Some("NOTE" | "STYLE" | "REGION")
        ) {
            continue;
        }
        if !times.contains("-->") {
            times = lines.next().context("Intervalle absent")?;
        }
        let (a, b) = times
            .split_once("-->")
            .context("Intervalle WebVTT invalide")?;
        let from = timestamp(a.trim())? + offset;
        let end = timestamp(
            b.split_ascii_whitespace()
                .next()
                .context("Fin WebVTT manquante")?,
        )? + offset;
        ensure!(
            from < end && block.len() <= 8192 && cues.len() < 4096,
            "Réplique WebVTT incorrecte"
        );
        let body = plain(lines);
        if !body.is_empty() {
            cues.push((from, end, body));
        }
    }
    cues.sort_unstable();
    cues.dedup();
    Ok(cues)
}

pub(crate) fn plain<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let mut body = String::new();
    let mut tag = false;
    for line in lines {
        if !body.is_empty() {
            body.push('\n');
        }
        for c in line.chars() {
            match c {
                '<' => tag = true,
                '>' if tag => tag = false,
                _ if !tag => body.push(c),
                _ => {}
            }
        }
    }
    body.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn webvtt_wrap_and_boundaries() -> Result<()> {
        let text = "\u{feff}WEBVTT\r\nX-TIMESTAMP-MAP=MPEGTS:45000,LOCAL:00:00.500\r\n\r\nID\r\n00:00.500 --> 00:01.000 align:end\r\n<b>Été</b> &amp; air";
        assert_eq!(
            parse(text, 1_000_000, WRAP - 45000, None)?,
            vec![(1000000, 1500000, "Été & air".into())]
        );
        assert!(parse(&text.replace("45000", "8589934592"), 0, 0, None).is_err());
        assert!(parse(&text.replace("00:01.000", "00:00.100"), 0, 0, None).is_err());
        assert!(parse(&text.replace("00:01.000", "00:01.0"), 0, 0, None).is_err());
        Ok(())
    }
}
