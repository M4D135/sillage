//! Producteur et lecteurs de liste glissante locale. Aucun serveur requis.
use anyhow::{Context, Result, ensure};
use vibe_lib_core::{Media, micros};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use symphonia::core::formats::TrackType::{Audio, Video};

fn publish_hls(root: &Path, n: u64, total: u64, window: u64, switch: bool) -> Result<()> {
    let length = if switch { 4 } else { 1 };
    let first = n.saturating_sub(window);
    let mut list = format!(
        "#EXTM3U\n#EXT-X-TARGETDURATION:{length}\n#EXT-X-MEDIA-SEQUENCE:{}\n#EXT-X-DISCONTINUITY-SEQUENCE:{}\n",
        first / length,
        first.saturating_sub(1) / 4
    );
    for i in (first..n).step_by(length as usize) {
        if i > 0 && i % 4 == 0 {
            list.push_str("#EXT-X-DISCONTINUITY\n");
        }
        let file = if switch {
            "pat_switch.ts".to_owned()
        } else {
            format!("low{}.ts", i % 4)
        };
        list.push_str(&format!("#EXTINF:{length},\n{file}\n"));
    }
    if n == total {
        list.push_str("#EXT-X-ENDLIST\n");
    }
    fs::write(root.join("next"), list)?;
    fs::rename(root.join("next"), root.join("live.m3u8"))?;
    Ok(())
}

// Ne traite que la mire du dépôt. Chaque paire moof + mdat conserve les
// décalages de données. Le numéro de fragment et les deux tfdt avancent.
fn produce_dash(root: &Path, from: u64, to: u64) -> Result<()> {
    let source = include_bytes!("../tests/segments/fragment.mp4");
    let cuts: Vec<_> = source
        .windows(4)
        .enumerate()
        .filter(|(_, tag)| matches!(*tag, b"moof" | b"mfra"))
        .map(|(i, _)| i - 4)
        .collect();
    ensure!(cuts.len() == 7, "Mire de six fragments attendue");
    if from == 0 {
        fs::write(root.join("init.mp4"), &source[..cuts[0]])?;
    }
    for second in from..to {
        let i = (second % 6) as usize;
        let mut bytes = source[cuts[i]..cuts[i + 1]].to_vec();
        let seq = bytes
            .windows(4)
            .position(|k| k == b"mfhd")
            .context("mfhd")?
            + 8;
        bytes[seq..seq + 4].copy_from_slice(&(second as u32 + 1).to_be_bytes());
        let positions = bytes
            .windows(4)
            .enumerate()
            .filter(|(_, b)| *b == b"tfdt")
            .map(|(p, _)| p + 8)
            .collect::<Vec<_>>();
        ensure!(positions.len() == 2, "Paire de tfdt attendue");
        for (pos, rate) in positions.into_iter().zip([12800, 48000]) {
            let time = u64::from_be_bytes(bytes[pos..pos + 8].try_into()?) + second / 6 * 6 * rate;
            bytes[pos..pos + 8].copy_from_slice(&time.to_be_bytes());
        }
        fs::write(root.join(format!("s{second}.m4s")), bytes)?;
    }
    Ok(())
}

fn publish(root: &Path, n: u64, total: u64, step: u64, window: u64, protocol: &str) -> Result<()> {
    if protocol != "dash" {
        return publish_hls(
            root,
            n,
            total,
            window,
            matches!(protocol, "bascule" | "quatre" | "copie"),
        );
    }
    produce_dash(root, n - step, n)?;
    let first = n.saturating_sub(window);
    let kind = if n == total { "static" } else { "dynamic" };
    let repeat = n - first - 1;
    let xml = format!(
        r#"<MPD type="{kind}"><Period><AdaptationSet mimeType="video/mp4">
        <Representation id="mux" bandwidth="500000">
        <SegmentTemplate timescale="1" startNumber="{first}" initialization="init.mp4" media="s$Time$.m4s">
        <SegmentTimeline><S t="{first}" d="1" r="{repeat}"/></SegmentTimeline></SegmentTemplate>
        </Representation></AdaptationSet></Period></MPD>"#
    );
    fs::write(root.join("next"), xml)?;
    fs::rename(root.join("next"), root.join("live.mpd"))?;
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let total = args
        .next()
        .context("durée média en secondes, multiple de quatre")?
        .parse::<u64>()?;
    let step = args.next().unwrap_or_else(|| "1".into()).parse::<u64>()?;
    let protocol = args.next().unwrap_or_else(|| "hls".into());
    ensure!(
        matches!(
            protocol.as_str(),
            "dash" | "hls" | "bascule" | "quatre" | "copie"
        ),
        "hls, bascule, quatre, copie ou dash"
    );
    let dash = protocol == "dash";
    let switch = matches!(protocol.as_str(), "bascule" | "quatre" | "copie");
    ensure!(
        !switch || step.is_multiple_of(4),
        "Pas multiple de quatre pour les bascules"
    );
    let expected_segments = if switch { total / 4 } else { total };
    let four = protocol == "quatre";
    let backup = protocol == "copie";
    let changes = if four { 3 } else { 1 };
    let clocks_per_segment = if four {
        52
    } else if switch {
        51
    } else {
        25
    };
    let period = if dash { 6 } else { 4 };
    ensure!(
        (4..=if dash { 7200 } else { 86400 }).contains(&total)
            && total.is_multiple_of(period)
            && (1..=240).contains(&step)
            && total.is_multiple_of(step),
        "durée ou pas invalide"
    );
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    if switch {
        let src = if four {
            "quatre.ts"
        } else if backup {
            "acces-double.ts"
        } else {
            "pat_switch.ts"
        };
        fs::copy(
            Path::new("tests/segments").join(src),
            root.join("pat_switch.ts"),
        )?;
    } else if !dash {
        for i in 0..4 {
            let file = format!("low{i}.ts");
            fs::copy(Path::new("tests/flux").join(&file), root.join(file))?;
        }
    }
    let window = 20 * step;
    publish(root, step, total, step, window, &protocol)?;
    let mut media = Media::new(
        &root.join(if dash { "live.mpd" } else { "live.m3u8" }),
        None,
    )?;
    if backup {
        media = media.with_transport(None, true)?;
    }
    media.follow_live()?;
    let a = media.select(Audio, None, 0)?.context("Audio")?;
    let v = media.select(Video, None, 0)?.context("Vidéo")?;
    let start = Instant::now();
    let seconds = Arc::new(AtomicU64::new(0));
    let progress = seconds.clone();
    let video = thread::spawn(move || -> Result<_> {
        let mut frames = 0;
        let mut flashes = vec![];
        v.video(|f| {
            ensure!(
                f.pts == frames * 40000,
                "PTS vidéo incorrect à l’image {frames}"
            );
            if four {
                let i = frames % 100;
                let gray = if (27..53).contains(&i) || i >= 77 {
                    ((298 * (70 + i - 16) + 128) >> 8) as u32
                } else if i == 10 {
                    255
                } else {
                    0
                };
                ensure!(
                    f.pixels.iter().all(|&p| p == gray * 0x010101),
                    "Contenu inattendu à {frames}"
                );
                if gray == 255 || gray == 168 {
                    flashes.push(f.pts);
                }
            } else if f.pixels.iter().all(|p| p & 0xe0e0e0 == 0xe0e0e0) {
                flashes.push(f.pts);
            }
            frames += 1;
            if frames % 25 == 0 {
                progress.store((frames / 25) as u64, Ordering::Relaxed);
            }
            Ok(true)
        })?;
        Ok((frames, flashes))
    });
    let audio = thread::spawn(move || -> Result<_> {
        let mut count = 0;
        let mut pulses = vec![];
        a.audio(|hz, b| {
            ensure!(hz == 48000, "Fréquence imprévue");
            for sample in b {
                if sample[0].abs() >= 0.25
                    && pulses
                        .last()
                        .is_none_or(|&prev| micros(count, hz) - prev > 100000)
                {
                    pulses.push(micros(count, hz));
                }
                count += 1;
            }
            Ok(true)
        })?;
        Ok((count, pulses))
    });
    for i in 1..total / step {
        thread::sleep(Duration::from_secs(i).saturating_sub(start.elapsed()));
        ensure!(
            !audio.is_finished() && !video.is_finished(),
            "Fin prématurée à {i} s"
        );
        publish(root, (i + 1) * step, total, step, window, &protocol)?;
        if i % 30 == 0 {
            eprintln!("écoulé={i}s vidéo={}s", seconds.load(Ordering::Relaxed));
        }
    }
    let (frames, flashes) = video.join().map_err(|_| anyhow::anyhow!("Arrêt vidéo"))??;
    let (samples, pulses) = audio.join().map_err(|_| anyhow::anyhow!("Arrêt audio"))??;
    let report = media.report()?;
    let info = if dash {
        &report["groups"][0]
    } else {
        &report["hls"]
    };
    let count = info["decisions"]
        .as_array()
        .context("Décisions absentes")?
        .len();
    if !dash {
        let segments = report["transport"].as_array().context("Rapport manquant")?;
        ensure!(
            segments.len() as u64 == expected_segments
                && segments.iter().all(|s| s["pcr_count"] == clocks_per_segment
                    && (!switch
                        || (s["program_switches"] == changes
                            && s["discarded_pes"] == 0
                            && s["standby"]["pcr_handoffs"] == changes
                            && (!backup || s["recovery"]["repaired_packets"] == 1)))),
            "Segments ou PCR manquants"
        );
    }
    let max_gap = flashes
        .iter()
        .zip(&pulses)
        .map(|(f, a)| (f - a).abs())
        .max()
        .context("Aucun signal")?;
    println!(
        "{}",
        serde_json::json!({"protocol":protocol,"cache_bytes":info["cache_bytes"],"cached_segments":info["cached_segments"],"wall_ms":start.elapsed().as_millis(),"media_s":total,"step_s":step,"window_s":window,"frames":frames,"samples":samples,"flashes":flashes.len(),"pulses":pulses.len(),"max_av_us":max_gap,"segments":count,"pcr_count":(!dash).then_some(expected_segments*clocks_per_segment),"program_switches":switch.then_some(expected_segments*changes),"repaired_packets":backup.then_some(expected_segments),"end_list":info["end_list"]})
    );
    ensure!(
        count as u64 == expected_segments
            && info["end_list"] == true
            && info["cached_segments"].as_u64().unwrap_or(9) <= 8,
        "Fin de liste, nombre de segments ou cache incorrect"
    );
    ensure!(
        frames as u64 == total * 25 && samples == total * 48000,
        "Longueur incorrecte"
    );
    ensure!(
        flashes.len() == pulses.len()
            && flashes.len() as u64 == 2 * total / period
            && max_gap <= 25,
        "Dérive audio ou vidéo"
    );
    Ok(())
}
