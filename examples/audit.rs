//! Contrôle du graphe réellement compilé pour le binaire macOS.
//! cargo build --release --locked --bin vibe-lib --message-format json | target/release/examples/audit
#![forbid(unsafe_code)]
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::{self, BufRead};
use std::path::Path;
use std::process::Command;

fn main() -> Result<()> {
    let mut names = BTreeSet::new();
    let mut linked = BTreeSet::new();
    let mut exe = None;
    let mut done = false;
    for line in io::stdin().lock().lines() {
        let v: Value = serde_json::from_str(&line?)?;
        let target = &v["target"];
        match v["reason"].as_str() {
            Some("compiler-artifact") => {
                let name = target["name"].as_str().context("Cible Cargo sans nom")?;
                let src = target["src_path"].as_str().context("Cible sans source")?;
                ensure!(src.ends_with(".rs"), "Source étrangère {name}");
                ensure!(
                    !matches!(
                        name,
                        "cc" | "cmake" | "minifb" | "vlc" | "vlc_sys" | "ffmpeg_sys_next"
                    ),
                    "Cible inattendue {name}"
                );
                names.insert(name.to_owned());
                if name == "vibe-lib" && target["kind"][0] == "bin" {
                    exe = v["executable"].as_str().map(String::from);
                }
            }
            Some("build-script-executed") => {
                for lib in v["linked_libs"]
                    .as_array()
                    .context("Liste de bibliothèques absente")?
                {
                    let name = lib.as_str().context("Liaison inconnue")?;
                    ensure!(
                        !name.starts_with("static"),
                        "Liaison statique à examiner {name}"
                    );
                    linked.insert(name.to_owned());
                }
                let dir = Path::new(
                    v["out_dir"]
                        .as_str()
                        .context("Dossier de construction absent")?,
                );
                if dir.is_dir() {
                    check_outputs(dir)?;
                }
            }
            Some("build-finished") => done = v["success"] == true,
            _ => {}
        }
    }
    ensure!(done, "Construction incomplète");
    let file = exe.context("Aucun exécutable vibe-lib")?;
    let list = Command::new("otool").args(["-L", &file]).output()?;
    ensure!(list.status.success(), "Échec otool");
    let raw = String::from_utf8(list.stdout)?;
    println!("{} noms de cibles Rust distincts", names.len());
    println!("{}", names.into_iter().collect::<Vec<_>>().join(", "));
    println!("Liaisons déclarées par les scripts Cargo");
    for name in linked {
        println!("{name}");
    }
    println!("Liaisons dynamiques directes de vibe-lib");
    let mut count = 0;
    for line in raw.lines().skip(1) {
        let line = line.trim();
        ensure!(
            line.starts_with("/System/Library/") || line.starts_with("/usr/lib/"),
            "Dépendance hors système {line}"
        );
        println!("{line}");
        count += 1;
    }
    ensure!(count > 0, "Aucune liaison contrôlée");
    println!("{count} liaisons directes, toutes système");
    Ok(())
}

fn check_outputs(dir: &Path) -> Result<()> {
    for entry in dir.read_dir()? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            check_outputs(&path)?;
        } else {
            ensure!(
                !matches!(
                    path.extension().and_then(|s| s.to_str()),
                    Some("a" | "o" | "dylib" | "so" | "obj" | "lib")
                ),
                "Objet natif à contrôler {}",
                path.display()
            );
        }
    }
    Ok(())
}
