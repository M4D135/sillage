//! Contrôle indépendant de la série 0.12–0.14 à un fil.
#![forbid(unsafe_code)]
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::io::{self, BufRead};

fn main() -> Result<()> {
    let mut lines = io::stdin().lock().lines();
    let mut gains = 0;
    println!(
        "| Mire | 0.12 (s) | 0.13 (s) | 0.14 (s) | Écart face à 0.12 | Écart face à 0.13 | CRC32 YUV |"
    );
    println!("|---|---:|---:|---:|---:|---:|---|");
    for (codec, height, crc) in [
        (264, 720, "090dfea7"),
        (264, 1080, "3994242e"),
        (265, 720, "3975daf9"),
        (265, 1080, "de6be7cb"),
    ] {
        let mut times = [[0_f64; 12]; 3];
        for trial in 1..=12 {
            let mut order = [0, 1, 2];
            order.rotate_left(trial % 3);
            if trial % 6 >= 3 {
                order.reverse();
            }
            for i in order {
                let r: Value = serde_json::from_str(&lines.next().context("Série tronquée")??)?;
                ensure!(
                    r["version"] == ["0.12-M5", "0.13-M5", "0.14-M5"][i]
                        && r["trial"] == trial
                        && r["codec"] == codec
                        && r["height"] == height,
                    "Ordre incorrect à H.{codec} {height}p, tour {trial}"
                );
                ensure!(
                    r["yuv_crc32"] == crc && r["frames"] == 200 && r["threads"] == 1,
                    "Décodage non conforme"
                );
                let t = r["cpu_s"].as_f64().context("Temps CPU absent")?;
                ensure!(t.is_finite() && t > 0.0, "Temps CPU invalide");
                times[i][trial - 1] = t;
            }
        }
        let [a, b, c] = times.map(|mut t| {
            t.sort_by(f64::total_cmp);
            (t[5] + t[6]) * 0.5
        });
        let delta = |ref_cpu| 100.0 * (c / ref_cpu - 1.0);
        println!(
            "| H.{codec} {height}p | {a:.5} | {b:.5} | {c:.5} | {:+.2} % | {:+.2} % | {crc} |",
            delta(a),
            delta(b)
        );
        gains += usize::from(codec == 265 && c < a.min(b));
    }
    ensure!(lines.next().is_none(), "Résultats supplémentaires");
    if std::env::args().any(|a| a == "--exiger-hevc") {
        ensure!(
            gains == 2,
            "Gain HEVC requis face aux deux versions dans les deux définitions"
        );
    }
    Ok(())
}
