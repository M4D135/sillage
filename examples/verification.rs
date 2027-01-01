//! Contrôle hors ligne du lecteur installé à côté de cet exécutable.
//! Depuis Cargo, passer le dossier du lecteur et celui des mires en arguments.
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{env, path::PathBuf, process::Command};

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let mut bin = env::current_exe()?;
    bin.pop();
    if let Some(dir) = args.next() {
        bin = PathBuf::from(dir);
    }
    let tests = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| bin.join("tests"));
    ensure!(
        args.next().is_none(),
        "Usage : verification [dossier du lecteur] [dossier des mires]"
    );
    let player = bin.join(format!("vibe-lib{}", env::consts::EXE_SUFFIX));
    let version = Command::new(&player)
        .arg("--version")
        .output()
        .context("Lancement du lecteur")?;
    let title = String::from_utf8(version.stdout)?;
    let expected = format!(
        "Vibe Lib {} · {} {}",
        env!("CARGO_PKG_VERSION"),
        env::consts::OS,
        env::consts::ARCH
    );
    ensure!(
        version.status.success() && title.trim() == expected,
        "Version attendue {expected}"
    );
    println!("{expected}");

    for (name, frames, rgb, pts, audio) in [
        ("media/avc.mp4", 50, "466310cc", "c1357791", 96000),
        ("media/hevc.mp4", 50, "466310cc", "c1357791", 96000),
        ("flux/master.m3u8", 100, "c0284831", "95104ce3", 192000),
        ("segments/double.mpd", 300, "3830a638", "d9df5ad0", 576000),
        ("segments/texte-mp4.mpd", 150, "c2fd75cb", "4eace32d", 0),
    ] {
        let run = Command::new(&player)
            .arg("check")
            .arg(tests.join(name))
            .output()?;
        ensure!(
            run.status.success(),
            "{name} : {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let report: Value = serde_json::from_slice(&run.stdout).context("Rapport de lecture")?;
        let video = &report["video"];
        ensure!(
            video["frames"] == frames && video["rgb_crc32"] == rgb && video["pts_crc32"] == pts,
            "{name} : vidéo inattendue {video}"
        );
        let sound = &report["audio"];
        if audio == 0 {
            ensure!(sound.is_null(), "{name} : audio inattendu");
        } else {
            ensure!(
                sound["frames"] == audio && sound["hz"] == 48000,
                "{name} : audio inattendu {sound}"
            );
        }
        println!("OK  {name}  {frames} images  RVB {rgb}  PTS {pts}  {audio} trames audio");
    }
    Ok(())
}
