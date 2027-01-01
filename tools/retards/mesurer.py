"""Trois duels par film à vitesse normale. Traces enregistrées hors du dépôt."""
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import time

base = Path(__file__).resolve().parent
release, media, lab = map(lambda x: Path(x).resolve(), sys.argv[1:4])
linux = sys.platform.startswith("linux")
modes = sys.argv[4:] or (["video"] if linux else ["son", "video"])
if linux and modes != ["video"]:
    raise SystemExit("Banc Linux disponible uniquement en mémoire")

manifest = json.loads((base.parent.parent / "mesures/film-av-15.json").read_text())
ref = {r["media"]: r for r in map(json.loads, (lab / "frames.jsonl").read_text().splitlines())}
plugins = os.environ.get("VLC_PLUGIN_PATH", "") if linux else release / "all"
paths = [release / "sondes"]
if plugins:
    paths.append(plugins)
env = dict(os.environ, VLC_PLUGIN_PATH=os.pathsep.join(map(str, paths)),
           SILLAGE_MESURE_AV="1", SILLAGE_DATES="1")
resource.setrlimit(resource.RLIMIT_CORE, (0, 0))


def guard():
    subprocess.run([sys.executable, base / "session.py"], check=True, stdout=subprocess.DEVNULL)
    status = subprocess.check_output(["system_profiler", "SPAudioDataType", "SPDisplaysDataType"], text=True)
    devices = ("Haut-parleurs MacBook Air:", "MacBook Air Speakers:")
    if not any(d+"\n\n          Default Output Device: Yes" in status for d in devices):
        raise RuntimeError("Haut-parleurs internes requis")
    if status.count("Resolution:") != 1 or "Connection Type: Internal" not in status:
        raise RuntimeError("Écran interne seul requis")


def run(clip, mode, player, trial):
    tag = f"{mode}-{clip.stem}-{trial}-{player}"
    if (lab / f"{tag}.json").exists():
        return
    sha = hashlib.sha256(clip.read_bytes()).hexdigest()
    if sha != (manifest[clip.name] if mode == "son" else ref[clip.name]["sha256"]):
        raise ValueError(f"Film inattendu {clip.name}")
    height = clip.stem.split("-")[1]
    if mode == "son":
        guard()
        cmd = [release/"vibe-lib", "play", clip] if player == "Rust" else [release/"fenetre-chrono", clip, height]
    else:
        cmd = [release/("examples/perf" if player == "Rust" else "perf-chrono"), clip, height, "1"]
    load = round(os.getloadavg()[0], 2)
    start = time.monotonic()
    p = subprocess.Popen(cmd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    log = []
    first = None
    for line in p.stdout:
        if first is None and line.startswith((b"@s ", b"@v ", b"@m ")):
            first = round(1e6 * (time.monotonic() - start))
        log.append(line)
    _, status, usage = os.wait4(p.pid, 0)
    p.returncode = os.waitstatus_to_exitcode(status)
    elapsed = time.monotonic() - start
    (lab / f"{tag}.log").write_bytes(b"".join(log))
    if p.returncode or first is None or not any(r.startswith(b"fin ") for r in log):
        raise RuntimeError((tag, p.returncode, first))
    item = dict(media=clip.name, sha256=sha, mode=mode, player=player, trial=trial,
                ready_us=first, wall_s=round(elapsed, 6), load_start=load,
                load_end=round(os.getloadavg()[0], 2), user_s=round(usage.ru_utime, 6),
                sys_s=round(usage.ru_stime, 6), rss_bytes=usage.ru_maxrss * (1024 if linux else 1))
    (lab / f"{tag}.json").write_text(json.dumps(item))
    print(tag, load, round(elapsed, 2), first, sum(r.startswith((b"@s ", b"@v ", b"@m ")) for r in log), flush=True)


for trial in (1, 2, 3):
    for i, name in enumerate(sorted(manifest)):
        for mode in modes:
            if mode not in ("son", "video"):
                raise ValueError(mode)
            if os.environ.get("SILLAGE_CALME") == "1":
                subprocess.run([sys.executable, base / "repos.py"], check=True)
            order = ["Rust", "VLC"]
            if (trial + i + int(mode == "video")) % 2:
                order.reverse()
            for player in order:
                run(media / mode / name, mode, player, trial)
