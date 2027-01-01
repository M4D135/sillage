//! Source synthétique, sans service ni réseau. Les PCR sont codées dans
//! de vrais paquets d'adaptation et la référence de temps est indépendante.
use anyhow::{Result, ensure};
use vibe_lib_core::PcrMonitor;
use std::time::{Duration, Instant};
const WRAP: u64 = (1 << 33) * 300;

fn packet(ticks: u64) -> [u8; 188] {
    let mut p = [255; 188];
    p[..6].copy_from_slice(&[0x47, 1, 44, 32, 183, 16]);
    let v = ((ticks / 300) << 15) | 0x7e00 | (ticks % 300);
    p[6..12].copy_from_slice(&v.to_be_bytes()[2..]);
    p
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let secs = args
        .next()
        .unwrap_or_else(|| "100800".into())
        .parse::<u64>()?;
    let mode = args.next();
    let paced = match mode.as_deref() {
        Some("variable") => return variable(secs),
        Some("reel") => true,
        None => false,
        _ => anyhow::bail!("Mode de mesure inconnu"),
    };
    ensure!((60..=604800).contains(&secs), "Durée de 60 s à sept jours");
    let rates = [-35i64, 0, 25, 100];
    let mut monitors: Vec<_> = rates
        .iter()
        .map(|_| PcrMonitor::new(300))
        .collect::<Result<_>>()?;
    let start = Instant::now();
    let steps = secs * 25;
    for i in 0..=steps {
        let nominal = i * 40_000_000;
        let rx = if paced {
            std::thread::sleep(Duration::from_nanos(nominal).saturating_sub(start.elapsed()));
            start.elapsed().as_nanos() as u64
        } else {
            // Origine absolue élevée, gigue alternée de cinq millisecondes.
            let jitter = if i == 0 || i == steps {
                0
            } else if i % 2 == 0 {
                5_000_000
            } else {
                -5_000_000
            };
            1_700_000_000_000_000_000 + nominal.wrapping_add_signed(jitter)
        };
        for (sensor, ppm) in monitors.iter_mut().zip(rates) {
            let hz = (27_000_000 + 27 * ppm) as u64;
            let tick = (WRAP - 27_000_000 * 30 + i * hz / 25) % WRAP;
            sensor.push(&packet(tick), rx)?;
        }
    }
    let mut valid = true;
    for (m, ppm) in monitors.iter().zip(rates) {
        let mut r = m.report();
        r["target_ppm"] = ppm.into();
        r["paced"] = paced.into();
        r["wall_ms"] = serde_json::json!(start.elapsed().as_millis());
        r["media_s"] = secs.into();

        let measured = r["drift_ppm"]
            .as_f64()
            .ok_or_else(|| anyhow::anyhow!("Pas de pente"))?;
        let limit = if paced {
            25.0
        } else if secs >= 3600 {
            0.2
        } else {
            10.0
        };
        let raw_ok = (measured - ppm as f64).abs() <= limit;
        r["raw_ok"] = raw_ok.into();
        let robust_ok = secs < 62
            || r["robust_ppm"]
                .as_f64()
                .is_some_and(|value| (value - ppm as f64).abs() <= limit);
        r["robust_ok"] = if secs < 62 {
            serde_json::Value::Null
        } else {
            robust_ok.into()
        };
        println!("{r}");
        valid &= raw_ok && robust_ok;
        ensure!(
            r["samples"] == steps + 1 && r["wraps"].as_u64().unwrap() >= 1,
            "PCR incomplètes"
        );
        if !paced && secs >= 3600 {
            ensure!(
                m.corrected_elapsed_ns()
                    .unwrap()
                    .abs_diff(secs * 1_000_000_000)
                    < 500_000,
                "Correction hors tolérance"
            );
        }
    }
    ensure!(valid, "Dérive inattendue");
    Ok(())
}

// Une seule horloge, quatre vitesses successives, aucune discontinuité.
// Les pertes et les retards sont injectés après la génération du compteur.
fn variable(secs: u64) -> Result<()> {
    ensure!(
        (2400..=604800).contains(&secs) && secs.is_multiple_of(240),
        "Durée variable attendue en multiples de quatre minutes, de 40 min à 7 jours"
    );
    let start = Instant::now();
    let mut m = PcrMonitor::new(300)?;
    let period = secs / 4 * 25;
    let mut ticks = WRAP - 30 * 27_000_000;
    let mut last_rx = 0;
    let mut lost = 0;
    let mut phases = vec![];
    m.push(&packet(ticks), 0)?;
    for (phase, ppm) in [100i64, -35, 25, 0].into_iter().enumerate() {
        let hz = (27_000_000 + 27 * ppm) as u64;
        let mut settle = None;
        let mut transient = vec![];
        let mut max_err = 0.0f64;
        let mut checks = 0;
        for j in 1..=period {
            let i = phase as u64 * period + j;
            let tick = (ticks + j * hz / 25) % WRAP;
            // Une perte isolée sur dix et une rafale de deux secondes toutes les deux minutes.
            if i % 10 == 3 || (1000..1050).contains(&(i % 3000)) {
                lost += 1;
                continue;
            }
            // De 0 à 4 ms de gigue et une file retardée de 120 ms pendant
            // les vingt dernières secondes de chaque cycle de cinq minutes.
            let delay = i % 5 * 1_000_000 + if i % 7500 >= 7000 { 120_000_000 } else { 0 };
            last_rx = last_rx.max(i * 40_000_000 + delay);
            m.push(&packet(tick), last_rx)?;
            if j % 1500 != 0 {
                continue;
            }
            let r = m.report();
            let elapsed = j / 25;
            let observed = r["robust_ppm"].as_f64();
            if elapsed <= 240 {
                transient.push(observed);
            }
            let good = observed.is_some_and(|p| (p - ppm as f64).abs() <= 1.0);
            if good {
                settle.get_or_insert(elapsed);
            } else {
                settle = None;
            }
            if elapsed >= 240 {
                let err = (observed.ok_or_else(|| anyhow::anyhow!("Médiane absente"))?
                    - ppm as f64)
                    .abs();
                max_err = max_err.max(err);
                checks += 1;
            }
        }
        ticks = (ticks + period * hz / 25) % WRAP;
        phases.push(
            serde_json::json!({"target_ppm":ppm, "first_four_minutes_ppm":transient,
            "stable_by_s":settle, "checks_after_warmup":checks, "max_error_ppm":max_err}),
        );
        ensure!(
            max_err <= 1.0 && settle.is_some_and(|s| s <= 240),
            "Échec du suivi PCR pour {ppm} ppm, écart maximal {max_err}"
        );
    }
    let report = m.report();
    ensure!(
        report["samples"] == secs * 25 + 1 - lost && report["discontinuities"] == 0,
        "Nombre d'observations incorrect"
    );
    println!(
        "{}",
        serde_json::json!({"media_s":secs,"wall_ms":start.elapsed().as_millis(),
        "dropped":lost,"phases":phases,"clock":report})
    );
    Ok(())
}
