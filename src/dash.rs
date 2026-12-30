//! Lecture des périodes DASH à segments ISO BMFF. Le calcul du débit et
//! le chargement des ressources sont communs avec HLS.
use crate::hls::{Access, Hls, Level, MANIFEST};
use crate::subtitles::TextTrack;
use crate::transport::Playlist;
use anyhow::{Context, Result, bail, ensure};
use m3u8_rs::{Map, MediaPlaylist, MediaSegment};
use roxmltree::{Document, Node};
use std::path::Path;
use std::sync::{Arc, Mutex};
use url::Url;

fn child<'a, 'b>(node: Node<'a, 'b>, tag: &str) -> Option<Node<'a, 'b>> {
    node.children().find(|c| c.has_tag_name(tag))
}
fn base(url: &Url, node: Node<'_, '_>) -> Result<Url> {
    if let Some(text) = child(node, "BaseURL").and_then(|n| n.text()) {
        Ok(url.join(text.trim())?)
    } else {
        Ok(url.clone())
    }
}

fn duration(s: &str) -> Result<f64> {
    let s = s.strip_prefix("PT").context("Durée DASH attendue")?;
    let mut total = 0.0;
    let mut pos = 0;
    for (i, c) in s.char_indices() {
        if c.is_ascii_digit() || c == '.' {
            continue;
        }
        let n = s[pos..i].parse::<f64>()?;
        total += n * match c {
            'H' => 3600.,
            'M' => 60.,
            'S' => 1.,
            _ => bail!("Unité de durée DASH inconnue"),
        };
        pos = i + 1;
    }
    ensure!(
        pos == s.len() && pos != 0 && (0.0..=604800.).contains(&total),
        "Durée DASH hors limites"
    );
    Ok(total)
}

fn expand(mut pattern: &str, id: &str, rate: u64, number: u64, time: u64) -> Result<String> {
    ensure!(
        pattern.len() <= 4096 && id.len() <= 256,
        "Modèle DASH trop long"
    );
    let mut out = String::new();
    while let Some((head, tail)) = pattern.split_once('$') {
        out.push_str(head);
        let (token, rest) = tail.split_once('$').context("Variable DASH incomplète")?;
        match token {
            "" => out.push('$'),
            "RepresentationID" => out.push_str(id),
            _ => {
                let (name, width) = if let Some((name, fmt)) = token.split_once('%') {
                    let width = fmt
                        .strip_prefix('0')
                        .and_then(|x| x.strip_suffix('d'))
                        .context("Format DASH")?
                        .parse::<usize>()?;
                    ensure!(width <= 20, "Largeur DASH excessive");
                    (name, width)
                } else {
                    (token, 0)
                };
                let n = match name {
                    "Number" => number,
                    "Time" => time,
                    "Bandwidth" => rate,
                    _ => bail!("Variable DASH non prise en charge"),
                };
                out.push_str(&format!("{n:0width$}"));
            }
        }
        ensure!(out.len() <= 4096, "Adresse DASH excessive");
        pattern = rest;
    }
    out.push_str(pattern);
    Ok(out)
}

fn playlist(
    nodes: &[Node<'_, '_>],
    id: &str,
    rate: u64,
    seconds: Option<f64>,
    text: bool,
) -> Result<(MediaPlaylist, i64, i64)> {
    let explicit = nodes.iter().any(|&n| child(n, "SegmentList").is_some());
    let templates = nodes
        .iter()
        .rev()
        .filter_map(|&node| {
            child(
                node,
                if explicit {
                    "SegmentList"
                } else {
                    "SegmentTemplate"
                },
            )
        })
        .collect::<Vec<_>>();
    let mut links = Vec::new();
    if explicit {
        for node in &templates {
            for link in node.children().filter(|x| x.has_tag_name("SegmentURL")) {
                ensure!(
                    link.attribute("mediaRange").is_none()
                        && link.attribute("indexRange").is_none(),
                    "Plages DASH non gérées"
                );
                links.push(
                    link.attribute("media")
                        .context("Adresse SegmentURL absente")?,
                );
            }
            if !links.is_empty() {
                break;
            }
        }
        ensure!(
            !links.is_empty() && links.len() <= 100000,
            "Nombre de segments DASH invalide"
        );
    }
    let attr = |name: &str| templates.iter().find_map(|n| n.attribute(name));
    let scale = attr("timescale").unwrap_or("1").parse::<u64>()?;
    let origin = attr("presentationTimeOffset")
        .unwrap_or("0")
        .parse::<u64>()?;
    let start = attr("startNumber").unwrap_or("1").parse::<u64>()?;
    ensure!(
        (1..=u32::MAX as u64).contains(&scale) && origin <= i64::MAX as u64,
        "Échelle DASH invalide"
    );
    let limit = seconds.map(|s| origin + (s * scale as f64).round() as u64);
    let mut spans = Vec::new();
    if let Some(t) = templates.iter().find_map(|&n| child(n, "SegmentTimeline")) {
        let rows = t
            .children()
            .filter(|x| x.has_tag_name("S"))
            .collect::<Vec<_>>();
        let mut next = 0;
        for (i, s) in rows.iter().enumerate() {
            let at = s
                .attribute("t")
                .map(str::parse)
                .transpose()?
                .unwrap_or(next);
            ensure!(i == 0 || at == next, "Rupture de SegmentTimeline");
            let d = s
                .attribute("d")
                .context("Durée S absente")?
                .parse::<u64>()?;
            ensure!(d > 0 && d <= 600 * scale, "Durée S invalide");
            let repeat = s.attribute("r").unwrap_or("0").parse::<i64>()?;
            let count = match repeat {
                -1 => {
                    let end = rows
                        .get(i + 1)
                        .and_then(|n| n.attribute("t"))
                        .map(str::parse::<u64>)
                        .transpose()?
                        .or(limit)
                        .context("Fin de répétition DASH inconnue")?;
                    end.checked_sub(at)
                        .context("Temps DASH décroissant")?
                        .div_ceil(d)
                }
                n if n >= 0 => n as u64 + 1,
                _ => bail!("Répétition DASH invalide"),
            };
            ensure!(
                count > 0 && count <= 100000 - spans.len() as u64,
                "Répétition DASH excessive"
            );
            next = at;
            for _ in 0..count {
                spans.push((next, d));
                next = next.checked_add(d).context("Temps DASH excessif")?;
            }
        }
    } else {
        let d = attr("duration")
            .context("Durée SegmentTemplate absente")?
            .parse::<u64>()?;
        let length = if explicit {
            d.checked_mul(links.len() as u64)
                .context("Liste excessive")?
        } else {
            limit.context("Période DASH non bornée")? - origin
        };
        ensure!(
            d > 0 && d <= 600 * scale && length.div_ceil(d) <= 100_000,
            "Durée DASH invalide"
        );
        for i in 0..length.div_ceil(d) {
            spans.push((origin + i * d, d));
        }
    }
    let (init, template) = if text {
        ensure!(
            !explicit || links.len() == spans.len(),
            "Liste WebVTT incohérente"
        );
        (
            String::new(),
            if explicit {
                ""
            } else {
                attr("media").context("Modèle WebVTT absent")?
            },
        )
    } else if explicit {
        let init = templates
            .iter()
            .find_map(|&node| child(node, "Initialization"))
            .context("Initialization absente")?;
        ensure!(
            init.attribute("range").is_none() && links.len() == spans.len(),
            "Liste ou plage DASH incompatible"
        );
        (
            init.attribute("sourceURL")
                .context("sourceURL absente")?
                .to_owned(),
            "",
        )
    } else {
        (
            expand(
                attr("initialization").context("Initialisation DASH absente")?,
                id,
                rate,
                0,
                0,
            )?,
            attr("media").context("SegmentTemplate media absent")?,
        )
    };
    let mut list = MediaPlaylist {
        end_list: true,
        media_sequence: start,
        ..Default::default()
    };
    let mut budget = 0;
    let scaled = |t: u64| -> Result<i64> {
        Ok(((i128::from(t) * 1_000_000 + i128::from(scale / 2)) / i128::from(scale)).try_into()?)
    };
    let begin = spans.first().context("Chronologie DASH vide")?.0;
    let mut limit_us = 0;
    for (i, (t, d)) in spans.into_iter().enumerate() {
        let n = start
            .checked_add(i as u64)
            .context("Numéro DASH excessif")?;
        let uri = if explicit {
            links[i].to_owned()
        } else {
            expand(template, id, rate, n, t)?
        };
        budget += uri.len();
        ensure!(
            budget <= 16 * 1024 * 1024,
            "Adresses DASH trop volumineuses"
        );
        let length = limit.map_or(d, |end| end.saturating_sub(t).min(d));
        if length == 0 {
            break;
        }
        let map = (!text && i == 0).then(|| Map {
            uri: init.clone(),
            ..Default::default()
        });
        let end = scaled(t.checked_add(length).context("Temps DASH excessif")? - begin)?;
        let duration = (end - limit_us) as f64 / 1e6;
        limit_us = end;
        list.target_duration = list.target_duration.max(duration.ceil() as u64);
        list.segments.push(MediaSegment {
            uri,
            map,
            duration: duration as f32,
            ..Default::default()
        });
    }
    Ok((list, scaled(origin)?, scaled(begin)?))
}

struct Group {
    key: String,
    dynamic: bool,
    period: i64,
    end: Option<i64>,
    levels: Vec<Level>,
    origin: i64,
    begin: i64,
}
pub struct Update {
    pub text: Option<crate::webvtt::TextWindow>,
    url: Url,
    pub key: String,
    epoch: i64,
    period: i64,
    origin: i64,
    start: i64,
}

impl Group {
    fn build(
        self,
        access: &Access,
        url: &Url,
        cap: u64,
        epoch: i64,
        total: Option<i64>,
    ) -> Result<Hls> {
        let offset = self
            .origin
            .checked_add((epoch - self.period).max(0))
            .context("Origine temporelle excessive")?;
        let mut h = Hls::from_levels(access.clone(), self.levels, cap, Some(offset))?;
        h.period = (self.period - epoch).max(0);
        h.period_end = self.end.or(total).map(|t| t - epoch);
        h.total = total.map(|t| t - epoch);
        if self.dynamic {
            h.update = Some(Update {
                text: None,
                url: url.clone(),
                key: self.key,
                epoch,
                period: self.period,
                origin: self.origin,
                start: self.begin,
            });
        }
        Ok(h)
    }
}

pub struct Refresh {
    pub window_start: i64,
    pub levels: Vec<Level>,
    pub following: Option<Playlist>,
    pub end: Option<i64>,
}

impl Update {
    pub fn load(
        &self,
        access: &Access,
        cap: u64,
        next: u64,
        elapsed: i64,
        recover: bool,
    ) -> Result<Refresh> {
        let language = if let Some(window) = &self.text {
            let tracks = window
                .lock()
                .map_err(|_| anyhow::anyhow!("Fenêtre texte indisponible"))?;
            Some(
                tracks
                    .first()
                    .context("Langue DASH absente")?
                    .language
                    .clone(),
            )
        } else {
            None
        };
        let (groups, mut text) = read(access, &self.url, cap, language.as_deref(), true)?;
        let total = groups.last().and_then(|g| g.end);
        let window_start = (groups[0].period - self.epoch).max(0);
        let mut candidates = groups
            .into_iter()
            .filter(|g| g.period >= self.period && g.key == self.key)
            .peekable();
        let current = candidates.peek().context("Groupe DASH disparu")?;
        let (levels, end) = if current.period == self.period {
            let group = candidates.next().context("Groupe disparu")?;
            ensure!(group.origin == self.origin, "Origine DASH variable");
            let first = &group.levels[0].list;
            let skipped = next
                .checked_sub(first.media_sequence)
                .context("Séquence DASH manquante")?;
            let cursor = first
                .segments
                .iter()
                .take(usize::try_from(skipped)?)
                .map(|s| (f64::from(s.duration) * 1e6).round() as i64)
                .sum::<i64>();
            ensure!(
                (i128::from(group.begin) + i128::from(cursor)
                    - i128::from(self.start)
                    - i128::from(elapsed))
                .abs()
                    <= 1000,
                "Raccord DASH non contigu"
            );
            (group.levels, group.end)
        } else {
            // Le propriétaire du MPD a retiré notre période. Les numéros de
            // segments peuvent repartir à 1. Comparer les temps absolus.
            let expected = i128::from(self.period) + i128::from(self.start)
                - i128::from(self.origin)
                + i128::from(elapsed);
            ensure!(
                (i128::from(current.period) - expected).abs() <= 1000,
                "Période DASH retirée avec lacune ou chevauchement"
            );
            (Vec::new(), Some(current.period))
        };
        let mut suffix = Vec::new();
        let mut expected = end;
        for g in candidates {
            ensure!(
                expected == Some(g.period) && g.origin == g.begin,
                "Raccord entre périodes DASH impossible"
            );
            expected = g.end;
            let mut list = g.build(access, &self.url, cap, self.epoch, total)?;
            if let Some(update) = &mut list.update {
                update.text.clone_from(&self.text);
            }
            list.follow = true;
            list.recover = recover;
            suffix.push(list);
        }
        let mut following = None;
        for mut list in suffix.into_iter().rev() {
            list.following = following;
            following = Some(Arc::new(Mutex::new(list)));
        }
        if let Some(window) = &self.text {
            for track in &mut text {
                track.set_epoch(self.epoch);
            }
            *window
                .lock()
                .map_err(|_| anyhow::anyhow!("Fenêtre texte indisponible"))? =
                text.into_iter().map(Arc::new).collect();
        }
        Ok(Refresh {
            window_start,
            levels,
            following,
            end: end.map(|t| t - self.epoch),
        })
    }
}

pub fn open(
    path: &Path,
    cap: Option<u64>,
    language: Option<&str>,
) -> Result<(Vec<Hls>, Vec<TextTrack>)> {
    let (access, url) = Access::open(path)?;
    let cap = cap.unwrap_or(u64::MAX);
    let (groups, mut text) = read(&access, &url, cap, language, false)?;
    let first = groups.first().context("Période vide")?;
    let dynamic = first.dynamic;
    let base = if dynamic {
        groups
            .iter()
            .filter(|g| g.period == first.period)
            .map(|g| g.begin - g.origin)
            .min()
            .context("Origine DASH inconnue")?
    } else {
        0
    };
    ensure!(
        (0..=604_800_000_000).contains(&base),
        "Origine DASH hors limites"
    );
    let epoch = first.period + base;
    for track in &mut text {
        track.set_epoch(epoch);
    }
    let mut total = groups.last().and_then(|g| g.end);
    if groups.last().is_some_and(|g| g.period > first.period) && total.is_none() && !dynamic {
        total = groups
            .iter()
            .map(|g| {
                g.period
                    + g.levels[0]
                        .list
                        .segments
                        .iter()
                        .map(|s| (f64::from(s.duration) * 1e6).round() as i64)
                        .sum::<i64>()
            })
            .max();
    }
    let lists = groups
        .into_iter()
        .map(|g| g.build(&access, &url, cap, epoch, total))
        .collect::<Result<_>>()?;
    Ok((lists, text))
}

fn read(
    access: &Access,
    url: &Url,
    cap: u64,
    language: Option<&str>,
    refreshing: bool,
) -> Result<(Vec<Group>, Vec<TextTrack>)> {
    let mut text = Vec::new();
    let bytes = access.read(url, MANIFEST)?;
    let doc = Document::parse(std::str::from_utf8(&bytes)?)
        .map_err(|_| anyhow::anyhow!("XML DASH invalide"))?;
    let root = doc.root_element();
    let kind = root.attribute("type").unwrap_or("static");
    ensure!(
        root.has_tag_name("MPD") && matches!(kind, "static" | "dynamic"),
        "Type de MPD inconnu"
    );
    let live = kind == "dynamic";
    ensure!(
        !root
            .descendants()
            .any(|n| n.has_tag_name("ContentProtection")),
        "DASH protégé non pris en charge"
    );
    let periods = root
        .children()
        .filter(|x| x.has_tag_name("Period"))
        .collect::<Vec<_>>();
    ensure!(
        (1..=64).contains(&periods.len()),
        "Nombre de périodes DASH invalide"
    );
    let time = |value: &str| -> Result<i64> { Ok((duration(value)? * 1e6).round() as i64) };
    let total = root
        .attribute("mediaPresentationDuration")
        .map(time)
        .transpose()?;
    let mut groups = Vec::new();
    let mut cursor = 0;
    let mut count = 0;
    let mut bytes = 0;
    for (index, &period) in periods.iter().enumerate() {
        let start = period
            .attribute("start")
            .map(time)
            .transpose()?
            .unwrap_or(cursor);
        ensure!(
            start == cursor || index == 0 && (live || refreshing),
            "Périodes DASH non contiguës"
        );
        let next = periods.get(index + 1);
        let explicit = period
            .attribute("duration")
            .map(time)
            .transpose()?
            .map(|d| start + d);
        let implied = match next {
            Some(n) => n.attribute("start").map(time).transpose()?,
            None => total,
        };
        if let (Some(a), Some(b)) = (explicit, implied) {
            ensure!(a == b, "Durées de périodes DASH incohérentes");
        }
        let end = explicit.or(implied);
        ensure!(
            end.is_some() || next.is_none(),
            "Durée de période indéterminée"
        );
        if let Some(t) = end {
            ensure!(
                t > start && t <= 604_800_000_000,
                "Fin de période DASH invalide"
            );
            cursor = t;
        }
        let seconds = end.map(|t| (t - start) as f64 / 1e6);
        let before = groups.len();
        let mut found_text = false;
        let base_url = base(&base(url, root)?, period)?;
        for set in period
            .children()
            .filter(|x| x.has_tag_name("AdaptationSet"))
        {
            let folder = base(&base_url, set)?;
            let mut levels = Vec::new();
            let mut offset = None;
            let mut begin = None;
            let mut eligible = false;
            for rep in set.children().filter(|x| x.has_tag_name("Representation")) {
                let kind = rep
                    .attribute("mimeType")
                    .or_else(|| set.attribute("mimeType"))
                    .or_else(|| set.attribute("contentType"))
                    .unwrap_or("");
                let coding = rep
                    .attribute("codecs")
                    .or_else(|| set.attribute("codecs"))
                    .unwrap_or("");
                let boxed = matches!(kind, "application/mp4" | "text/mp4" | "text")
                    && matches!(coding.split('.').next(), Some("wvtt" | "stpp"));
                let caption = kind == "text/vtt" || boxed;
                let lang = rep
                    .attribute("lang")
                    .or_else(|| set.attribute("lang"))
                    .unwrap_or("und");
                if caption {
                    if found_text || !language.is_some_and(|s| s.eq_ignore_ascii_case(lang)) {
                        continue;
                    }
                } else if !matches!(kind, "audio" | "video" | "video/mp4" | "audio/mp4") {
                    continue;
                }
                eligible |= !caption;
                let rate = rep
                    .attribute("bandwidth")
                    .context("Débit DASH absent")?
                    .parse::<u64>()?;
                if !caption && rate > cap {
                    continue;
                }
                let id = rep.attribute("id").context("Identifiant DASH manquant")?;
                ensure!(
                    levels.len() < 32 && groups.len() - before < 16 && groups.len() < 128,
                    "Trop de représentations"
                );
                let (mut list, origin, first) =
                    playlist(&[period, set, rep], id, rate, seconds, caption && !boxed)?;
                count += list.segments.len();
                bytes += list.segments.iter().map(|s| s.uri.len()).sum::<usize>();
                ensure!(
                    count <= 400_000 && bytes <= 32 * 1024 * 1024,
                    "MPD développé trop volumineux"
                );
                if caption {
                    ensure!(first == origin, "Début de texte DASH décalé");
                    list.end_list = true;
                    let level = Level {
                        rate,
                        url: base(&folder, rep)?,
                        list,
                    };
                    text.push(TextTrack::new(
                        access.clone(),
                        level,
                        lang.to_owned(),
                        start,
                        Some(origin),
                    )?);
                    found_text = true;
                    continue;
                }
                list.end_list = !live || next.is_some();
                ensure!(
                    begin.is_none_or(|b| b == first),
                    "Chronologies de variantes différentes"
                );
                begin = Some(first);
                ensure!(
                    offset.is_none_or(|x| x == origin),
                    "Origines DASH différentes"
                );
                offset = Some(origin);
                levels.push(Level {
                    rate,
                    url: base(&folder, rep)?,
                    list,
                });
            }
            if eligible {
                let origin = offset.context("Aucune représentation sous le plafond")?;
                let begin = begin.context("Temps initial manquant")?;
                levels.sort_by_key(|l| l.rate);
                let key = set
                    .attribute("id")
                    .map(|id| format!("id/{id}"))
                    .unwrap_or_else(|| format!("rang/{}", groups.len() - before));
                ensure!(
                    !groups[before..].iter().any(|g: &Group| g.key == key),
                    "Identifiant de groupe DASH dupliqué"
                );
                groups.push(Group {
                    key,
                    dynamic: live,
                    period: start,
                    end,
                    levels,
                    origin,
                    begin,
                });
            }
        }
        ensure!(
            !(live || refreshing) || language.is_none() || found_text,
            "Langue absente de la période DASH"
        );
        ensure!(
            groups.len() > before,
            "Aucune représentation DASH compatible dans la période"
        );
    }
    ensure!(
        language.is_none() || !text.is_empty(),
        "Aucun sous-titre DASH dans cette langue"
    );
    Ok((groups, text))
}
