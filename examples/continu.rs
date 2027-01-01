//! Chronologie unique, sans réinitialisation de la PCR ni des décodeurs.
//! On ajuste les compteurs TS et les temps de la mire locale de quatre secondes.
#[path = "../tests/support/timestamps.rs"]
mod timestamps;
use anyhow::{Context, Result, ensure};
use vibe_lib_core::{Media, PcrMonitor, micros};
use std::io::{BufWriter, Write};
use std::time::{Duration, Instant};
use symphonia::core::formats::TrackType::{Audio, Video};

const CYCLE: &[u8] = include_bytes!("../tests/flux/avc.ts");
fn main() -> Result<()> {
    let secs = std::env::args()
        .nth(1)
        .context("Secondes attendues")?
        .parse::<u64>()?;
    ensure!(
        (64..=86400).contains(&secs) && secs.is_multiple_of(4),
        "Durée invalide"
    );
    let live = std::env::args().nth(2);
    let export = live.as_deref() == Some("export");
    ensure!(
        export || live.as_deref().is_none_or(|v| v == "reel"),
        "Mode inconnu"
    );
    let mut pipe = live
        .filter(|_| !export)
        .map(|_| BufWriter::new(std::io::stdout().lock()));
    let mut transmitted = PcrMonitor::new(256)?;
    let start = Instant::now();
    let tmp = tempfile::Builder::new().suffix(".ts").tempfile()?;
    let mut dst = BufWriter::new(tmp.as_file());
    let mut clock = PcrMonitor::new(256)?;
    let mut cc = [0u8; 8192];
    let mut pcr_count = 0u64;
    let mut pulse_positions = Vec::new();
    for cycle in 0..secs / 4 {
        let mut bytes = CYCLE.to_vec();
        // Départ à 30 s du retour de compteur, sans rupture à la jonction.
        timestamps::shift_transport(&mut bytes, (1 << 33) - 30 * 90_000 + cycle * 360_000);
        for b in bytes.chunks_exact_mut(188) {
            let pid = usize::from(u16::from_be_bytes([b[1] & 31, b[2]]));
            b[3] = (b[3] & 0xf0) | cc[pid];
            if b[3] & 16 != 0 {
                cc[pid] = (cc[pid] + 1) & 15;
            }
            if pid == 256 && b[3] & 32 != 0 && b[4] >= 7 && b[5] & 16 != 0 {
                // Référence de réception indépendante des octets PCR. La mire
                // fournit un PCR toutes les deux images, plus celui des IDR.
                let base = match pcr_count % 26 {
                    i @ 0..=12 => i * 80,
                    13 => 1000,
                    i => (i - 1) * 80,
                };
                let ms = pcr_count / 26 * 2000 + base;
                let ns = ms * 1_000_000 * 40_000 / 40_001;
                let packet = (&*b).try_into()?;
                clock.push(packet, ns)?;
                if let Some(tx) = &mut pipe {
                    // Les paquets précédents accompagnent la PCR sur le tube.
                    // Le fichier temporaire garde les mêmes octets pour le
                    // contrôle vidéo et audio après la transmission.
                    std::thread::sleep(Duration::from_nanos(ns).saturating_sub(start.elapsed()));
                    transmitted.push(packet, start.elapsed().as_nanos() as u64)?;
                    tx.write_all(b)?;
                    tx.flush()?;
                }
                pcr_count += 1;
            } else if let Some(tx) = &mut pipe {
                tx.write_all(b)?;
            }
        }
        if export {
            std::io::stdout().lock().write_all(&bytes)?;
        } else {
            dst.write_all(&bytes)?;
        }
    }
    if export {
        return Ok(());
    }
    if let Some(mut tx) = pipe.take() {
        tx.flush()?;
    }
    dst.flush()?;
    let media = Media::new(tmp.path(), None)?;
    let mut frames = 0;
    let mut flashes = Vec::new();
    media.select(Video, None, 0)?.context("Vidéo")?.video(|f| {
        ensure!(
            f.pts == 21_334 + frames * 40_000,
            "PTS à l'image {frames} = {}",
            f.pts
        );
        if f.pixels.iter().all(|p| p & 0xe0e0e0 == 0xe0e0e0) {
            flashes.push(f.pts);
        }
        frames += 1;
        Ok(true)
    })?;
    let mut samples = 0;
    media
        .select(Audio, None, 0)?
        .context("Audio")?
        .audio(|hz, pcm| {
            for s in pcm {
                let at = micros(samples, hz);
                if s[0].abs() >= 0.25
                    && pulse_positions
                        .last()
                        .is_none_or(|&prev| at - prev > 100_000)
                {
                    pulse_positions.push(at);
                }
                samples += 1;
            }
            Ok(true)
        })?;
    let r = media.report()?;
    let t = &r["transport"][0];
    let meter = clock.report();
    let error = flashes
        .iter()
        .zip(&pulse_positions)
        .map(|(f, p)| (f - p).abs())
        .max()
        .context("Repères")?;
    let mut result = serde_json::json!({"frames":frames,"samples":samples,"flashes":flashes.len(),
        "pulses":pulse_positions.len(),"max_av_us":error,"media_s":secs,"wall_ms":start.elapsed().as_millis(),
        "wraps":t["wraps"],"discontinuities":t["discontinuities"],"pcr_count":t["pcr_count"],
        "continuity_gaps":t["continuity_gaps"],"clock":meter});
    let emission = transmitted.report();
    if emission["samples"] != 0 {
        result["emission"] = emission;
        eprintln!("{result}");
    } else {
        println!("{result}");
    }
    ensure!(
        frames as u64 == secs * 25 && samples == secs * 48_000 + 1536,
        "Longueur incorrecte"
    );
    ensure!(
        flashes.len() == pulse_positions.len() && flashes.len() as u64 == secs / 2 && error <= 25,
        "Synchronisation"
    );
    ensure!(
        t["continuity_gaps"] == 0
            && t["discontinuities"] == 0
            && t["wraps"] == 1
            && t["pcr_count"] == pcr_count,
        "Transport"
    );
    ensure!(
        (meter["drift_ppm"].as_f64().context("Pente")? - 25.).abs() < 0.01,
        "Mesure PCR"
    );
    Ok(())
}
