//! Texte chronométré dans un échantillon ISO BMFF. Les durées viennent de trun.
use crate::{
    timing::{header, required},
    webvtt::{Cue, plain},
};
use anyhow::{Context, Result, bail, ensure};

fn time(s: &str) -> Result<i64> {
    let seconds = if let Some(ms) = s.strip_suffix("ms") {
        ms.parse::<f64>()? / 1000.
    } else if let Some(value) = s.strip_suffix('s') {
        value.parse::<f64>()?
    } else {
        let mut parts = s.split(':');
        let h = parts.next().context("Heures TTML")?.parse::<u32>()?;
        let m = parts.next().context("Minutes TTML")?.parse::<u32>()?;
        let sec = parts.next().context("Secondes TTML")?.parse::<f64>()?;
        ensure!(
            m < 60 && (0.0..60.).contains(&sec) && parts.next().is_none(),
            "Temps TTML invalide"
        );
        f64::from(h) * 3600. + f64::from(m) * 60. + sec
    };
    ensure!(
        (0.0..=604800.).contains(&seconds),
        "Temps TTML hors limites"
    );
    Ok((seconds * 1e6).round() as i64)
}

fn ttml(bytes: &[u8], start: i64, end: i64, shift: i64, out: &mut Vec<Cue>) -> Result<()> {
    let doc = roxmltree::Document::parse(std::str::from_utf8(bytes)?)
        .map_err(|_| anyhow::anyhow!("XML TTML invalide"))?;
    ensure!(
        doc.root_element().has_tag_name("tt"),
        "Document TTML attendu"
    );
    for n in doc.descendants().filter(|n| n.is_element()) {
        ensure!(
            !n.has_tag_name("image") && n.attribute("timeContainer") != Some("seq"),
            "Profil TTML non pris en charge"
        );
        let p = n.has_tag_name("p");
        ensure!(
            p || ["begin", "end", "dur"]
                .iter()
                .all(|&a| n.attribute(a).is_none()),
            "Temps TTML imbriqués non gérés"
        );
        if !p {
            continue;
        }
        let value = |k| n.attribute(k).map(time).transpose();
        let begin = value("begin")?.unwrap_or(start);
        let mut stop = value("end")?.unwrap_or(end);
        if let Some(d) = value("dur")? {
            stop = stop.min(begin + d);
        }
        let from = start.max(begin);
        let to = end.min(stop);
        if from >= to {
            continue;
        }
        let mut body = String::new();
        for child in n.descendants() {
            if child.is_text() {
                body.push_str(child.text().unwrap_or_default());
            }
            if child.has_tag_name("br") {
                body.push('\n');
            }
        }
        ensure!(
            body.len() <= 8192 && out.len() < 32768,
            "Texte TTML excessif"
        );
        if !body.trim().is_empty() {
            out.push((from + shift, to + shift, body.trim().to_owned()));
        }
    }
    Ok(())
}

pub fn sample(
    codec: &str,
    mut bytes: &[u8],
    start: i64,
    end: i64,
    shift: i64,
    out: &mut Vec<Cue>,
) -> Result<()> {
    ensure!(
        start < end && bytes.len() <= 2 * 1024 * 1024,
        "Échantillon texte invalide"
    );
    if codec == "stpp" {
        return ttml(bytes, start, end, shift, out);
    }
    ensure!(codec == "wvtt", "Codec texte MP4 inattendu");
    let mut empty = false;
    let mut count = 0;
    while !bytes.is_empty() {
        let (tag, size, head) = header(bytes, bytes.len() as u64)?;
        let item = &bytes[head as usize..size as usize];
        bytes = &bytes[size as usize..];
        match &tag {
            b"vtte" => {
                ensure!(!empty && item.is_empty(), "Boîte vtte invalide");
                empty = true;
            }
            b"vttc" => {
                let text = std::str::from_utf8(required(item, b"payl")?)?;
                ensure!(
                    text.len() <= 8192 && count < 256,
                    "Échantillon WebVTT excessif"
                );
                let body = plain(text.lines());
                if !body.is_empty() {
                    out.push((start + shift, end + shift, body));
                }
                count += 1;
            }
            b"vtta" => {}
            _ => bail!("Boîte WebVTT non gérée"),
        }
    }
    ensure!(empty == (count == 0), "Échantillon WebVTT incohérent");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_bad_wvtt_and_unsupported_ttml() {
        for bad in [
            b"\x00\x00\x00\x08vttc".as_slice(),
            b"\x00\x00\x00\x09vtte",
            b"\x00\x00\x00\x08vtte\x00\x00\x00\x08vtte",
        ] {
            assert!(sample("wvtt", bad, 0, 100, 0, &mut vec![]).is_err());
        }
        for bad in [
            "<tt><body begin='2s'/></tt>",
            "<tt><p begin='NaNs'>a</p></tt>",
            "<tt><p begin='00:65:00'>b</p></tt>",
            "<xml/>",
        ] {
            assert!(sample("stpp", bad.as_bytes(), 0, 100, 0, &mut vec![]).is_err());
        }
    }
}
