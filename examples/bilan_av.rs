//! Vérifie les deux sorties natives et les 12 paires à vitesse réelle.
#![forbid(unsafe_code)]
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::io::{self, BufRead};

fn number(row: &Value, key: &str) -> Result<f64> {
    row[key]
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.)
        .with_context(|| format!("Mesure incorrecte {key}"))
}

fn cpu(r: &Value) -> Result<(f64, f64)> {
    let a = r["stamps_s"][0]
        .as_f64()
        .context("Début de mesure absent")?;
    let b = r["stamps_s"][1].as_f64().context("Fin de mesure absente")?;
    ensure!(
        (a - 0.6).abs() <= 0.05 && (b - 7.4).abs() <= 0.05 && (b - a - 6.8).abs() <= 0.05,
        "Mesure décalée"
    );
    let stable = number(r, "cpu_s")?;
    let total = number(r, "user_s")? + number(r, "sys_s")?;
    ensure!(stable > 0. && total + 0.01 >= stable, "CPU incompatible");
    Ok((stable, total))
}

fn main() -> Result<()> {
    let rows = io::stdin()
        .lock()
        .lines()
        .map(|line| Ok(serde_json::from_str::<Value>(&line?)?))
        .collect::<Result<Vec<_>>>()?;
    let film = std::env::args().any(|a| a == "--film");
    let hashes: Value = serde_json::from_str(if film {
        include_str!("../mesures/film-av-15.json")
    } else {
        include_str!("../mesures/mires-av-12.json")
    })?;
    let reference: Value = serde_json::from_str(if film {
        include_str!("../mesures/pixels-film-15.json")
    } else {
        include_str!("../mesures/pixels-09.json")
    })?;
    ensure!(
        rows.len() == 32,
        "32 lectures requises, échauffements inclus"
    );
    let mut pairs = 0;
    let mut totals = 0;
    let mut ok = 0;
    let source = if film { "Vidéo" } else { "Mire" };
    println!(
        "| {source} | Tour | CPU Sillage (s) | CPU libVLC (s) | Total Sillage (s) | Total libVLC (s) | Images Rust | Retard maximal Rust (ms) |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|");
    for (i, (file, sha)) in hashes
        .as_object()
        .context("Empreintes absentes")?
        .iter()
        .enumerate()
    {
        let expected = &reference[file]["apres"];
        let surface = if film {
            serde_json::json!([1920, 1080])
        } else {
            expected["size"].clone()
        };
        for trial in 0..4 {
            let at = i * 8 + trial * 2;
            let order = (i + trial) % 2;
            let (a, b) = (&rows[at + order], &rows[at + 1 - order]);
            ensure!(
                a["player"] == "Sillage" && b["player"] == "libVLC",
                "Ordre non alterné"
            );
            for r in [a, b] {
                ensure!(
                    r["media"] == *file && r["sha256"] == *sha && r["trial"] == trial,
                    "Paire incorrecte"
                );
                ensure!(
                    r["surface"] == surface && r["mute"] == 0,
                    "Sortie vidéo ou son incorrect"
                );
            }
            if trial == 0 {
                ensure!(
                    a["video"] == *expected
                        && a["audio"]["frames"] == 384000
                        && a["audio"]["hz"] == 48000
                        && a["audio"]["crc32"] == "3950ca79"
                        && number(&a["audio"], "peak")? > 0.,
                    "Pistes modifiées"
                );
                continue;
            }
            let (sa, ta) = cpu(a)?;
            let (sb, tb) = cpu(b)?;
            let late = number(a, "max_late_us")?;
            let valid = a["frames"] == 200
                && a["draws"] == 200
                && a["skipped"] == 0
                && late < 40000.
                && a["cancelled"] == 0
                && a["underruns"] == 0
                && a["lost_stamps"] == 0
                && a["dac_frames"] == 384000
                && a["hz"] == 48000
                && number(a, "shared")? <= 200.
                && (8_000_000.0..8_100_000.0).contains(&number(a, "media_us")?)
                && b["visible"] == 1
                && number(b, "last_ms")? >= 7400.
                && number(b, "frames")? > 0.
                && number(b, "internal")? >= 200.
                && number(b, "played_buffers")? > 0.
                && b["lost_buffers"] == 0
                && b["lost_pictures"] == 0;
            ok += usize::from(valid);
            pairs += usize::from(sa < sb);
            totals += usize::from(ta < tb);
            println!(
                "| {file} | {trial} | {sa:.2} | {sb:.2} | {ta:.3} | {tb:.3} | {} | {:.2} |",
                a["draws"],
                late / 1000.
            );
        }
    }
    println!(
        "\nCPU inférieur sur {pairs}/12 en lecture stabilisée et {totals}/12 sur le processus entier. Contrôles de restitution réussis sur {ok}/12."
    );
    if std::env::args().any(|a| a == "--exiger-restitution") {
        ensure!(ok == 12, "Restitution vidéo ou audio incomplète");
    }
    if std::env::args().any(|a| a == "--exiger-12") {
        ensure!(
            (pairs, totals, ok) == (12, 12, 12),
            "Douze passages gagnants et valides requis"
        );
    }
    Ok(())
}
