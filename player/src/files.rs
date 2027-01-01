use anyhow::{Context, Result, bail, ensure};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

fn list(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("m3u") || e.eq_ignore_ascii_case("m3u8"))
}

pub fn expand(paths: Vec<PathBuf>) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for path in paths {
        if !list(&path) {
            files.push(path);
            continue;
        }
        let mut text = String::new();
        const LIMIT: u64 = 2 * 1024 * 1024;
        ensure!(path.is_file(), "Liste introuvable");
        std::fs::File::open(&path)?
            .take(LIMIT + 1)
            .read_to_string(&mut text)
            .context("Liste UTF-8 illisible")?;
        ensure!(text.len() <= LIMIT as usize, "Liste de plus de 2 Mo");
        let dir = path.parent().unwrap_or(Path::new("."));
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            ensure!(
                !line.starts_with("#EXT-X-"),
                "Flux HLS détecté. Utilisez Vibe Player pour le réseau."
            );
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let entry = if line.starts_with("file:") {
                let url = url::Url::parse(line)?;
                ensure!(
                    url.host_str().is_none(),
                    "Seuls les fichiers locaux sont acceptés"
                );
                url.to_file_path()
                    .map_err(|_| anyhow::anyhow!("Adresse de fichier incorrecte"))?
            } else {
                ensure!(
                    !line.contains("://"),
                    "Liste réseau. Ouvrez-la dans Vibe Player."
                );
                PathBuf::from(line)
            };
            let name = entry.to_string_lossy();
            ensure!(
                !name.starts_with(['/', '\\']) || !name[1..].starts_with(['/', '\\']),
                "Chemin réseau non pris en charge"
            );
            ensure!(
                !list(&entry),
                "Les listes imbriquées ne sont pas prises en charge"
            );
            ensure!(files.len() < 10_000, "Liste de plus de 10 000 vidéos");
            files.push(dir.join(entry));
        }
    }
    ensure!(!files.is_empty(), "La liste est vide");
    Ok(files)
}

pub fn pick() -> Result<Vec<PathBuf>> {
    #[cfg(target_os="macos")]
    let output=Command::new("/usr/bin/osascript").args(["-e",r#"try
set chosen to choose file with prompt "Ouvrir des vidéos ou une playlist" with multiple selections allowed
set resultText to ""
repeat with f in chosen
set resultText to resultText & POSIX path of f & linefeed
end repeat
return resultText
on error number -128
return ""
end try"#]).output();
    #[cfg(windows)]
    let output = {
        use std::os::windows::process::CommandExt;
        Command::new("powershell.exe")
            .creation_flags(0x08000000)
            .args([
                "-NoProfile",
                "-STA",
                "-Command",
                r#"
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.Windows.Forms
$d = New-Object System.Windows.Forms.OpenFileDialog
$d.Multiselect = $true
$d.Filter = 'Videos et playlists|*.mp4;*.m4v;*.mov;*.mkv;*.avi;*.m3u;*.m3u8|Tous les fichiers|*.*'
if ($d.ShowDialog() -eq 'OK') { $d.FileNames }
$d.Dispose()"#,
            ])
            .output()
    };
    #[cfg(target_os = "linux")]
    let output = Command::new("zenity")
        .args(["--file-selection", "--multiple", "--separator=\n"])
        .output()
        .or_else(|_| {
            Command::new("kdialog")
                .args([
                    "--getopenfilename",
                    ".",
                    "*",
                    "--multiple",
                    "--separate-output",
                ])
                .output()
        });
    let out = output.context("Déposez un fichier ici ou installez un sélecteur de fichiers")?;
    if out.status.code() == Some(1) {
        return Ok(vec![]);
    }
    if !out.status.success() {
        bail!("Sélection indisponible. Glissez vos fichiers dans la fenêtre.")
    }
    Ok(std::str::from_utf8(&out.stdout)?
        .lines()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_utf8_queue_in_order() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("ma liste.M3U8");
        let load = |s: &str| {
            std::fs::write(&path, s).unwrap();
            expand(vec![path.clone()])
        };
        let files = load("\u{feff}#EXTM3U\r\n#EXTINF:5,Test\r\nété 1.mp4\r\nb.mkv\n")?;
        assert_eq!(
            files,
            [dir.path().join("été 1.mp4"), dir.path().join("b.mkv")]
        );
        for bad in [
            "#EXTM3U",
            "#EXT-X-TARGETDURATION:8\na.ts",
            "https://example.invalid/a.mp4",
            "a.m3u",
            r"\\server\movie.mp4",
        ] {
            assert!(load(bad).is_err());
        }
        Ok(())
    }
}
