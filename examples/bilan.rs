//! Lit les lignes JSON du banc croisé. --exiger-gain échoue si un critère manque.
#![forbid(unsafe_code)]
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::io::{self, BufRead};

fn stats(rows: &[&Value], name: &str) -> Result<[f64; 3]> {
    let mut v = [0.; 3];
    for (out, r) in v.iter_mut().zip(rows) {
        *out = r[name].as_f64().context("Mesure absente")?;
        ensure!(*out > 0.0 && out.is_finite(), "Valeur invalide pour {name}");
    }
    v.sort_by(f64::total_cmp);
    Ok(v)
}

fn main() -> Result<()> {
    let rows = io::stdin()
        .lock()
        .lines()
        .map(|line| Ok(serde_json::from_str::<Value>(&line?)?))
        .collect::<Result<Vec<_>>>()?;
    let film = std::env::args().any(|a| a == "--film");
    let duel = std::env::args().any(|a| a == "--duel");
    ensure!(!duel || film, "Le mode --duel exige --film");
    let players = if duel { 2 } else { 3 };
    ensure!(
        rows.len() == 16 * players,
        "Banc incomplet, {} passages attendus",
        16 * players
    );
    let (baseline, previous, current) = if duel {
        ("", "", "Sillage")
    } else if film {
        ("Sillage14", "0.14", "0.15")
    } else if rows.iter().any(|r| r["player"] == "Sillage13") {
        ("Sillage13", "0.13", "0.14")
    } else if rows.iter().any(|r| r["player"] == "Sillage12") {
        ("Sillage12", "0.12", "0.13")
    } else if rows.iter().any(|r| r["player"] == "Sillage11") {
        ("Sillage11", "0.11", "0.12")
    } else if rows.iter().any(|r| r["player"] == "Sillage10") {
        ("Sillage10", "0.10", "0.11")
    } else if rows.iter().any(|r| r["player"] == "Sillage09") {
        ("Sillage09", "0.9", "0.10")
    } else {
        ("Sillage08", "0.8", "0.9")
    };
    let reference: Value = serde_json::from_str(if film {
        include_str!("../mesures/pixels-film-15.json")
    } else {
        include_str!("../mesures/pixels-09.json")
    })?;
    let mut deadlines = Vec::new();
    let mut gains = 0;
    let mut cpu_wins = 0;
    let mut pairs = 0;
    let mut total_pairs = 0;
    let strict = std::env::args().any(|a| a == "--exiger-12");
    let restitution = strict || std::env::args().any(|a| a == "--exiger-restitution");
    let source = if film { "Vidéo" } else { "Mire" };
    let sources = if film { "vidéos" } else { "mires" };
    let mut memory_wins = 0;
    let mut on_time = 0;
    println!(
        "| {source} | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |"
    );
    println!("|---|---|---:|---:|---:|---:|---:|");
    for h in if film { [1080, 2160] } else { [720, 1080] } {
        for c in [264, 265] {
            let file = format!("{c}-{h}.mp4");
            let media: Vec<_> = rows.iter().filter(|r| r["media"] == file).collect();
            ensure!(
                media.len() == 4 * players
                    && media[0]["sha256"].as_str().is_some_and(|s| s.len() == 64)
                    && media.iter().all(|r| r["sha256"] == media[0]["sha256"]),
                "Fichiers incohérents pour {file}"
            );
            ensure!(
                media[0]["sha256"] == reference[&file]["sha256"],
                "Mire inattendue {file}"
            );
            if baseline != "Sillage08" {
                ensure!(
                    media.iter().any(|r| r["trial"] == 0
                        && r["player"] == "Sillage"
                        && r["video"] == reference[&file]["apres"]),
                    "Aucune preuve de fidélité pour {file}"
                );
            }
            if duel
                || matches!(
                    baseline,
                    "Sillage11" | "Sillage12" | "Sillage13" | "Sillage14"
                )
            {
                let order = ["Sillage", "libVLC", baseline];
                for (i, row) in media.iter().enumerate() {
                    let trial = i / players;
                    ensure!(
                        row["trial"] == trial && row["player"] == order[(i + trial) % players],
                        "Rotation incorrecte pour {file}"
                    );
                }
            }
            let mut measures = vec![];
            let mut stable = true;
            let mut cadence = true;
            for (name, label) in [
                (baseline, previous),
                ("Sillage", current),
                ("libVLC", "libVLC"),
            ]
            .into_iter()
            .skip(usize::from(duel))
            {
                let runs: Vec<_> = media
                    .iter()
                    .copied()
                    .filter(|r| r["player"] == name)
                    .collect();
                ensure!(
                    runs.len() == 4
                        && runs
                            .iter()
                            .enumerate()
                            .all(|(i, r)| r["trial"] == i
                                && r["rate"] == if i == 0 { 32 } else { 1 }),
                    "Ordre ou vitesse incorrects"
                );
                let runs = &runs[1..];
                let cpu = stats(runs, "cpu_10_185_s")?[1];
                let rss = stats(runs, "rss_bytes")?[1] / 1048576.;
                let first = stats(runs, "first_us")?[1] / 1000.;
                let [min, _, max] = stats(runs, "fps_10_185")?;
                let [low, _, high] = stats(runs, "frames")?;
                ensure!(low >= 185., "Trop peu de présentations");
                if film && name == "libVLC" {
                    ensure!(
                        runs.iter()
                            .all(|r| r["internal"].as_u64().is_some_and(|n| n >= 200)
                                && r["unlocked"].as_u64().is_some_and(|n| n >= 185)),
                        "Décodage témoin incomplet"
                    );
                }
                if name == "Sillage" {
                    if runs.iter().any(|r| r.get("max_late_us").is_some()) {
                        let mut worst = 0;
                        let mut delayed = 0;
                        for row in runs {
                            let late = row["late_frames"].as_u64().context("Retards absents")?;
                            let peak = row["max_late_us"].as_u64().context("Délai absent")?;
                            ensure!(
                                late <= 200 && (late > 0) == (peak >= 40000),
                                "Retards incohérents"
                            );
                            worst = worst.max(peak);
                            delayed += late;
                        }
                        deadlines.push((file.clone(), delayed, worst));
                    }
                    stable &= low == 200.
                        && high == 200.
                        && runs
                            .iter()
                            .all(|r| r["unlocked"] == 200 && r["internal"] == 200);
                }
                if name != baseline {
                    cadence &= min >= 24. && max <= 26.;
                }
                println!(
                    "| H.{c} {h}p | {label} | {cpu:.2} | {rss:.1} | {first:.1} | {min:.2}–{max:.2} | {low}–{high} |"
                );
                if name != baseline {
                    measures.push((cpu, rss));
                }
            }
            for trial in 1..=3 {
                let find = |name| {
                    media
                        .iter()
                        .copied()
                        .find(|r| r["player"] == name && r["trial"] == trial)
                        .context("Paire incomplète")
                };
                let ours = find("Sillage")?;
                let vlc = find("libVLC")?;
                let cpu = |r: &Value| r["cpu_10_185_s"].as_f64().context("CPU manquant");
                let total = |r: &Value| -> Result<f64> {
                    let u = r["user_s"].as_f64().context("CPU utilisateur manquant")?;
                    let s = r["sys_s"].as_f64().context("CPU système manquant")?;
                    ensure!(u > 0. && s >= 0., "CPU total invalide");
                    ensure!(u + s + 0.01 >= cpu(r)?, "CPU de lecture supérieur au total");
                    Ok(u + s)
                };
                pairs += usize::from(cpu(ours)? < cpu(vlc)?);
                total_pairs += usize::from(total(ours)? < total(vlc)?);
                if restitution {
                    ensure!(
                        ours["late_frames"] == 0
                            && ours["max_late_us"].as_u64().is_some_and(|v| v < 40_000),
                        "Retard ou mesure absente {file} tour {trial}"
                    );
                }
            }
            let lower_cpu = measures[0].0 < measures[1].0;
            let lower_rss = measures[0].1 < measures[1].1;
            cpu_wins += usize::from(lower_cpu);
            memory_wins += usize::from(lower_rss);
            on_time += usize::from(cadence && stable);
            gains += usize::from(stable && cadence && lower_cpu && lower_rss);
        }
    }
    if !deadlines.is_empty() {
        ensure!(deadlines.len() == 4, "Retards incomplets");
        println!(
            "\n| {source} | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |"
        );
        println!("|---|---:|---:|");
        for (name, delayed, peak) in deadlines {
            println!("| {name} | {delayed} | {:.3} |", peak as f64 / 1000.);
        }
    }
    if baseline != "Sillage08" {
        println!(
            "\nCPU médian inférieur sur {cpu_wins}/4 {sources}. Pic mémoire médian inférieur sur {memory_wins}/4."
        );
        println!(
            "Cadence des deux lecteurs et restitution Rust complète sur {on_time}/4 {sources}."
        );
    }
    println!("\nSupériorité CPU et mémoire avec cadence tenue sur {gains}/4 {sources}.");
    if strict
        || duel
        || matches!(
            baseline,
            "Sillage11" | "Sillage12" | "Sillage13" | "Sillage14"
        )
    {
        println!(
            "CPU inférieur sur {pairs}/12 passages en lecture stabilisée et {total_pairs}/12 sur le processus entier."
        );
    }
    if restitution {
        ensure!(
            on_time == 4,
            "Restitution incomplète ou cadence hors tolérance"
        );
    }
    if strict {
        ensure!(
            on_time == 4 && pairs == 12 && total_pairs == 12,
            "Douze gains CPU sans retard requis"
        );
    }
    if std::env::args().any(|a| a == "--exiger-gain") {
        ensure!(gains == 4, "Objectif de performance incomplet");
    }
    Ok(())
}
