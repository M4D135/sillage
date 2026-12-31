"""Lecture locale à vitesse normale avec fenêtre Retina et sortie audio native sur Mac."""
from pathlib import Path
import hashlib
import json
import os
import resource
import subprocess
import sys
import time

app, folder, sillage = map(Path, sys.argv[1:4])
release = Path(os.environ.get("CARGO_TARGET_DIR","target")) / "release"
bins = {"Sillage": sillage, "libVLC": release / "fenetre-vlc"}
env = dict(os.environ, VLC_PLUGIN_PATH=str(app.resolve()/"Contents/MacOS/plugins"),
           SILLAGE_MESURE_AV="1")
resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
film = os.environ.get("SILLAGE_FILM") == "1"
manifest = "pixels-film-15.json" if film else "pixels-09.json"
references = json.loads((Path(__file__).resolve().parents[1]/"mesures"/manifest).read_text())


def guard():
    status = subprocess.check_output(["system_profiler", "SPAudioDataType", "SPDisplaysDataType"], text=True)
    devices = ("Haut-parleurs MacBook Air:", "MacBook Air Speakers:")
    if not any(d+"\n\n          Default Output Device: Yes" in status for d in devices):
        raise RuntimeError("Haut-parleurs intégrés du MacBook Air requis")
    if status.count("Resolution:") != 1 or "Connection Type: Internal" not in status:
        raise RuntimeError("Écran interne seul requis")


def measure(name, path, height):
    guard()
    argv = [sillage, "play", path] if name == "Sillage" else [bins[name], path, str(height)]
    load = os.getloadavg()[0]
    start = time.monotonic()
    p = subprocess.Popen(argv, env=env, text=True, stdout=subprocess.PIPE)
    clocks, stamps = [], []
    report = {}
    for line in p.stdout:
        event, *args = line.split()
        if event == "start":
            origin = time.monotonic()
            report["ready_s"] = round(origin-start, 5)
            for target in (0.6, 7.4):
                time.sleep(max(0., origin+target-time.monotonic()))
                ts = time.monotonic()
                raw = subprocess.check_output(["ps", "-p", str(p.pid), "-o", "time="], text=True)
                stamps.append(round((ts+time.monotonic())/2-origin, 5))
                mins, secs = raw.strip().split(":")
                clocks.append(int(mins)*60+float(secs))
        elif event == "window":
            report["surface"] = list(map(int, args))
        elif event == "fin":
            if name == "Sillage":
                keys = "frames skipped max_late_us dac_frames hz underruns lost_stamps mute cancelled media_us draws shared"
            else:
                keys = "frames internal lost_pictures decoded_audio played_buffers lost_buffers visible mute last_ms"
            report.update(zip(keys.split(), map(int, args), strict=True))
    _, status, usage = os.wait4(p.pid, 0)
    p.returncode = os.waitstatus_to_exitcode(status)
    if p.returncode or len(clocks) != 2 or 'frames' not in report:
        raise RuntimeError((name, path.name, p.returncode, report))
    return dict(player=name, media=path.name, cpu_s=round(clocks[1]-clocks[0], 3),
                stamps_s=stamps, wall_s=round(time.monotonic()-start, 4),
                load_start=round(load,2), load_end=round(os.getloadavg()[0],2),
                user_s=round(usage.ru_utime, 6), sys_s=round(usage.ru_stime, 6),
                rss_bytes=usage.ru_maxrss, **report)


for i, (media, reference) in enumerate(sorted(references.items())):
    if sys.argv[4:] and media not in sys.argv[4:]:
        continue
    path = (folder/media).resolve()
    sha = hashlib.sha256(path.read_bytes()).hexdigest()
    result = json.loads(subprocess.check_output([sillage, "check", path], env=env))
    if result["video"] != reference["apres"] or result["audio"]["frames"] != 384000:
        raise RuntimeError(("Piste invalide", media))
    height = result["video"]["size"][1]
    for trial in range(4):
        if os.environ.get("SILLAGE_CALME") == "1":
            subprocess.run([sys.executable, Path(__file__).resolve().parent / "retards" / "repos.py"], check=True)
        order = list(bins)
        if (trial+i) % 2:
            order.reverse()
        for name in order:
            report = measure(name, path, height)
            if name == "Sillage" and trial == 0:
                report.update(video=result["video"], audio=result["audio"])
            print(json.dumps(dict(trial=trial, sha256=sha, **report)), flush=True)
