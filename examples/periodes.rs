//! Deux lecteurs concurrents et une fenêtre locale d'une période de six secondes.
//! Le producteur attend que les deux lecteurs aient commencé la période courante.
use anyhow::{Context, Result, ensure};
use vibe_lib_core::Media;
use std::{fs, path::Path, sync::mpsc::sync_channel, thread, time::Instant};
use symphonia::core::formats::TrackType::*;

fn publish(root: &Path, i: usize, total: usize) -> Result<()> {
    let template = include_str!("../tests/segments/double.mpd");
    let period = template
        .split("<Period id=")
        .nth(1 + i % 2)
        .context("Période")?
        .split_once('>')
        .context("Ouverture")?
        .1
        .split("</Period>")
        .next()
        .context("Contenu")?;
    let mut groups = period
        .split("<AdaptationSet")
        .skip(1)
        .map(|s| format!("<AdaptationSet{s}"))
        .collect::<Vec<_>>();
    if i % 2 == 1 {
        groups.reverse();
    }
    let (_, text) = include_str!("../tests/segments/texte-mp4.mpd")
        .split_once("</AdaptationSet>")
        .context("Vidéo MPD")?;
    groups.push(
        text.split_once("</Period>")
            .context("Texte MPD")?
            .0
            .to_owned(),
    );
    let kind = if i + 1 == total { "static" } else { "dynamic" };
    let start = 120 + i * 6;
    let xml = format!(
        r#"<MPD type="{kind}"><Period id="p{i}" start="PT{start}S" duration="PT6S">{}</Period></MPD>"#,
        groups.concat()
    );
    fs::write(root.join("next"), xml)?;
    fs::rename(root.join("next"), root.join("live.mpd"))?;
    Ok(())
}
fn main() -> Result<()> {
    let total = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "600".into())
        .parse::<usize>()?;
    ensure!((2..=3600).contains(&total), "Nombre de périodes invalide");
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    for file in fs::read_dir("tests/segments")? {
        let file = file?;
        if file.path().extension().is_some_and(|ext| ext == "m4s") {
            fs::copy(file.path(), root.join(file.file_name()))?;
        }
    }
    publish(root, 0, total)?;
    let lang = std::env::args().nth(2);
    let mut m = Media::open_tracks(&root.join("live.mpd"), None, None, lang.as_deref())?;
    m.follow_live()?;
    let a = m.select(Audio, None, 0)?.context("Audio")?;
    let v = m.select(Video, None, 0)?.context("Vidéo")?;
    let start = Instant::now();
    let (ready, rx) = sync_channel(0);
    let (ack, resume) = sync_channel(0);
    let audio = thread::spawn(move || -> Result<_> {
        let mut count = 0usize;
        let mut pulses = Vec::new();
        a.audio(|hz, b| {
            ensure!(hz == 48000, "Fréquence");
            for sample in b {
                if count.is_multiple_of(288000) {
                    ready.send(count / 288000)?;
                    resume.recv()?;
                }
                if sample[0].abs() >= 0.25 && pulses.last().is_none_or(|&n| count - n > 4800) {
                    pulses.push(count);
                }
                count += 1;
            }
            Ok(true)
        })?;
        Ok((count, pulses))
    });
    let mut frames = 0usize;
    let mut flashes = Vec::new();
    let mut text_frames = 0;
    let mut peak_cache = 0;
    v.video(|f| {
        let i = frames / 150;
        if frames.is_multiple_of(150) {
            ensure!(rx.recv()? == i, "Périodes désynchronisées");
            let r = m.report()?;
            let groups = r["groups"].as_array().context("Groupes absents")?;
            ensure!(
                groups.len() == 2 && groups.iter().all(|g| g["period_start_us"] == i * 6_000_000),
                "Anciennes périodes retenues"
            );
            peak_cache = peak_cache.max(
                groups
                    .iter()
                    .map(|g| g["cache_bytes"].as_u64().unwrap_or_default())
                    .sum::<u64>(),
            );
            if i + 1 < total {
                publish(root, i + 1, total)?;
            }
            ack.send(())?;
        }
        ensure!(
            f.width == if i.is_multiple_of(2) { 160 } else { 320 },
            "Résolution incorrecte"
        );
        ensure!(f.pts == frames as i64 * 40000, "Horodatage incorrect");
        let flash = f.pixels.iter().all(|p| p & 0xe0e0e0 == 0xe0e0e0);
        if flash {
            flashes.push(f.pts);
        }
        let visible = !flash && f.pixels.contains(&0xffffff);
        let t = f.pts % 6_000_000;
        ensure!(
            visible
                == (lang.is_some()
                    && ((800000..1400000).contains(&t) || (2800000..4000000).contains(&t))),
            "Texte incorrect à {} µs",
            f.pts
        );
        text_frames += usize::from(visible);
        frames += 1;
        Ok(true)
    })?;
    drop(ack);
    drop(rx);
    let (samples, pulses) = audio
        .join()
        .map_err(|_| anyhow::anyhow!("Fil audio interrompu"))??;
    ensure!(
        frames == 150 * total && samples == 288000 * total,
        "Durée incorrecte"
    );
    ensure!(
        flashes.len() == 2 * total && pulses.len() == flashes.len(),
        "Repère manquant"
    );
    let gap = pulses
        .iter()
        .zip(flashes)
        .map(|(n, f)| (f - vibe_lib_core::micros(*n as u64, 48000)).abs())
        .max()
        .context("Aucun signal")?;
    ensure!(gap == 0, "Écart audio/vidéo");
    println!(
        "{}",
        serde_json::json!({"periods":total,"media_s":total*6,"frames":frames,"samples":samples,
        "lang":lang,"text_frames":text_frames,"max_av_us":gap,"marker_pairs":pulses.len(),"groups_per_boundary":2,"max_cache_bytes_at_boundaries":peak_cache,"wall_ms":start.elapsed().as_millis()})
    );
    Ok(())
}
