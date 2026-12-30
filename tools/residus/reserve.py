"""Tester une pause unique du décodeur après la remise du premier lot."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

movie = Path(sys.argv[1]).resolve()
sha = hashlib.sha256(movie.read_bytes()).hexdigest()
ref = json.loads(Path("mesures/pixels-09.json").read_text())["265-1080.mp4"]
if sha != ref["sha256"]:
    raise ValueError("Mire HEVC inattendue")

src = Path("src").resolve()
text = (src / "lib.rs").read_text()
limit = "let mut limit = if reuse { 7 } else { 1 };"
sent = "(limit, due) = next;"
if text.count(limit) != 1 or text.count(sent) != 2:
    raise ValueError("Revoir les points de mesure du producteur vidéo")
# Même algorithme, mêmes délais et mêmes limites, seul le premier lot change.
text = text.replace(limit, """
    let mut limit = std::env::var("SILLAGE_LAB_RESERVE").unwrap().parse::<usize>().unwrap();
    assert!(reuse && matches!(limit, 1 | 7));
    let mut first_send = true;
""").replace(sent, sent + """
    if first_send {
        first_send = false;
        let begin = std::time::Instant::now();
        std::thread::sleep(std::time::Duration::from_millis(200));
        eprintln!("pause_us {}", begin.elapsed().as_micros());
    }
""")

# Réutiliser les dépendances arm64 de Cargo. L'instrumentation et son exécutable
# existent uniquement dans le dossier temporaire, hors des artefacts du lecteur.
target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
log = subprocess.check_output(["cargo", "build", "--release", "--lib", "--locked", "--offline",
                               "--message-format", "json"], text=True)
libs = {}
for entry in map(json.loads, log.splitlines()):
    if entry["reason"] != "compiler-artifact":
        continue
    name = entry["target"]["name"]
    if name in ("objc2", "objc2_foundation") and not entry["package_id"].endswith(("@0.6.5", "@0.3.2")):
        continue
    for filename in entry["filenames"]:
        if filename.endswith(".rlib"):
            libs[name] = filename

with tempfile.TemporaryDirectory(dir=target, prefix="reserve-") as tmp:
    lab = Path(tmp)
    for module in src.iterdir():
        if module.name != "lib.rs":
            (lab / module.name).symlink_to(module)
    (lab / "lib.rs").write_text(text)
    rustc = ["rustc", "--edition", "2024", "-O", "-C", "codegen-units=1", "-L",
             f"dependency={target / 'release/deps'}", "--extern", f"anyhow={libs['anyhow']}"]
    args = []
    for name in ("bytemuck cpal crc32fast font8x8 hound m3u8_rs objc2 objc2_foundation "
                 "objc2_io_surface objc2_quartz_core roxmltree rtrb rust_h264 rust_h265 "
                 "serde_json softbuffer symphonia tempfile ureq url winit").split():
        args.extend(["--extern", f"{name}={libs[name]}"])
    lib = lab / "libsillage.rlib"
    exe = lab / "retard"
    subprocess.run([*rustc, "--crate-name", "sillage", "--crate-type", "rlib", "--cfg",
                    'feature="desktop"', *args, lab / "lib.rs", "-o", lib], check=True)
    subprocess.run([*rustc, *args, "--extern", f"sillage={lib}", "examples/perf.rs", "-o", exe], check=True)
    for trial, reserve in enumerate([7, 1, 1, 7], 1):
        run = subprocess.run([exe, movie, "1080", "1"], text=True, capture_output=True,
                             env=dict(os.environ, SILLAGE_LAB_RESERVE=str(reserve)), check=True)
        pause, = [int(s.split()[1]) for s in run.stderr.splitlines() if s.startswith("pause_us ")]
        events = {line.split()[0]: list(map(int, line.split()[1:])) for line in run.stdout.splitlines()}
        if pause < 200000 or events["fin"] != [200, 200, 200]:
            raise ValueError("Mesure incomplète")
        late, worst = events["retards"]
        print(json.dumps(dict(trial=trial, sha256=sha, first_batch=reserve, pause_us=pause,
                              first_us=events["1"][0], frames=200, late_frames=late,
                              max_late_us=worst)), flush=True)
