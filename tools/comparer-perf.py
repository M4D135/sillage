"""Comparer sur Mac ou Linux les sorties RV32 en mémoire, sans audio ni écran."""
from pathlib import Path
import hashlib
import json
import os
import resource
import subprocess
import sys
import time

app, folder = map(Path, sys.argv[1:3])
linux = sys.platform.startswith("linux")
plugins = app.resolve() if linux else app.resolve() / "Contents/MacOS/plugins"
os.environ["VLC_PLUGIN_PATH"] = str(plugins)
resource.setrlimit(resource.RLIMIT_CORE, (0,0))
release = Path(os.environ.get("CARGO_TARGET_DIR","target")) / "release"
bins = {'Sillage':Path(os.environ.get("SILLAGE_PERF", release/"examples/perf")),'libVLC':release/"perf-vlc"}
if baseline := os.environ.get("SILLAGE_BASELINE"):
    bins[os.environ.get("SILLAGE_TEMOIN", "Sillage09")] = Path(baseline)


def cpu(pid):
    if linux:
        # /proc/PID/stat, champs 14 et 15. Le nom entre parenthèses
        # peut contenir des espaces, voire une parenthèse fermante.
        tail = Path(f"/proc/{pid}/stat").read_bytes().rpartition(b") ")[2].split()
        return (int(tail[11]) + int(tail[12])) / os.sysconf("SC_CLK_TCK")
    raw = subprocess.check_output(['ps','-p',str(pid),'-o','time='],text=True).strip()
    mins,secs=raw.split(':')
    return int(mins)*60+float(secs)


def run(name, media, rate):
    load = os.getloadavg()[0]
    start = time.monotonic()
    p = subprocess.Popen([bins[name], media.resolve(),media.stem.split('-')[1],str(rate)],
                         text=True,stdout=subprocess.PIPE)
    clocks={}
    deadlines={}
    t={}
    for line in p.stdout:
        event,*data = line.split()
        if event=='retards':
            missed, worst = map(int,data)
            deadlines = dict(late_frames=missed,max_late_us=worst)
        elif event=='fin':
            frames, delivered, decoded = map(int,data)
        else:
            t[int(event)]=int(data[0])
            if rate==1 and event in ('10','185'):
                clocks[int(event)]=cpu(p.pid)
    _,status,r=os.wait4(p.pid,0)
    p.returncode=os.waitstatus_to_exitcode(status)
    if p.returncode:
        raise RuntimeError((name,media,p.returncode))
    assert rate!=1 or (10 in t and 185 in t)
    elapsed=time.monotonic()-start
    return dict(player=name,media=media.name,rate=rate,frames=frames,unlocked=delivered,
                internal=decoded,wall_s=round(elapsed,4),first_us=t.get(1),
                load_start=round(load,2),load_end=round(os.getloadavg()[0],2),
                fps_10_185=round(175e6/(t[185]-t[10]),2) if 185 in t else None,
                cpu_10_185_s=round(clocks[185]-clocks[10],3) if clocks else None,
                user_s=round(r.ru_utime,4),sys_s=round(r.ru_stime,4),rss_bytes=r.ru_maxrss * (1024 if linux else 1),**deadlines)


film = os.environ.get("SILLAGE_FILM") == "1"
manifest = "pixels-film-15.json" if film else "pixels-09.json"
for height in ((1080, 2160) if film else (720, 1080)):
    for codec in ('264','265'):
        media=folder/f'{codec}-{height}.mp4'
        if sys.argv[3:] and media.name not in sys.argv[3:]:
            continue
        sha=hashlib.sha256(media.read_bytes()).hexdigest()
        # Contrôle de fidélité hors chronométrage sur le même binaire de livraison.
        verified = {}
        if checker := os.environ.get("SILLAGE_CHECK"):
            ref = json.loads((Path(__file__).resolve().parents[1]/"mesures"/manifest).read_text())[media.name]
            if sha != ref["sha256"]:
                raise RuntimeError(f"Mire modifiée {media.name}")
            result = json.loads(subprocess.check_output([checker, "check", media.resolve()]))["video"]
            if result != ref["apres"]:
                raise RuntimeError(f"Pixels ou horodatages différents {media.name} {result}")
            verified = {"video": result}
        for i in range(4):
            if os.environ.get("SILLAGE_CALME") == "1":
                subprocess.run([sys.executable, Path(__file__).resolve().parent / "retards" / "repos.py"], check=True)
            order = list(bins)
            pos = i % len(order)
            for name in order[pos:] + order[:pos]:
                report=run(name,media,32 if i==0 else 1)
                if name == "Sillage" and i == 0:
                    report.update(verified)
                print(json.dumps(dict(trial=i,sha256=sha,**report)),flush=True)
