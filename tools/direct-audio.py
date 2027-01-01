"""Lecture TS sur la sortie intégrée muette. Charge facultative de trois décodeurs locaux."""
import argparse
import os
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys
import time

def verify(report):
    """Conserver tous les motifs d’échec, même si une image manque déjà."""
    p, clock = report["playback"], report["pcr"]
    seconds = report["seconds"]
    gap = report.get("removed_pcr", 0)
    checks = {
        "nombre de PCR": clock["samples"] == seconds * 13 - gap,
        "retour du compteur": clock["wraps"] == 1,
        "lecture complète": p["bench"] and not p["cancelled"],
        "total vidéo": p["frames"] + p["skipped"] == seconds * 25,
        "images sautées": p["skipped"] == 0,
        "verrouillage PCR": p["locks"] > 0,
        "tampon audio": p["underruns"] == 0,
        "dates de sortie": p["lost_stamps"] == 0,
        "champ pairs absent": p.get("pairs") is not None,
        "paires de repères": p.get("pulses") == p.get("flashes") == p.get("pairs") == seconds // 2,
        "99e centile A/V": p.get("av_p99_us") is not None and p["av_p99_us"] < 20_000,
        "maximum A/V": p.get("max_av_us") is not None and p["max_av_us"] < 40_000,
    }
    if seconds >= 240:
        ppm = clock["envelope_ppm"]
        checks["pente"] = ppm is not None and abs(ppm - report["target_ppm"]) < 25
        checks["phase finale"] = abs(p["last_phase_us"]) < 5_000
    if gap:
        checks["injection de la perte PCR"] = gap == 14*13 and report["pcr_gap_s"] == [96, 110]
        checks["perte du verrouillage"] = any(
             99_000_000 <= t["dac_us"] < 108_000_000 and not t["locked"] for t in p["trace"])
        checks["reprise du verrouillage"] = p["locks"] >= 2 and any(
             t["dac_us"] >= 120_000_000 and t["locked"] for t in p["trace"])
    return [name for name, passed in checks.items() if not passed]


if sys.argv[1:2] == ["--verifier"] and sys.argv[2:]:
    failures = 0
    for name in sys.argv[2:]:
        errors = verify(json.loads(Path(name).read_text()))
        print(Path(name).name, "·", ", ".join(errors) if errors else "OK")
        failures += bool(errors)
    sys.exit(1 if failures else 0)


parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("seconds",type=int)
parser.add_argument("ppm",type=int)
parser.add_argument("--charge",type=Path,help="Dossier contenant les mires de mires-perf.py")
parser.add_argument("--trou-pcr", action="store_true",
                    help="Retirer les PCR de la seconde 96 à la seconde 110, en gardant les PES")
args=parser.parse_args()
assert 64<=args.seconds<=3600 and args.seconds%4==0 and abs(args.ppm)<=400
release=Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "release"
data=subprocess.check_output([release/"examples/continu",str(args.seconds),"export"])
pcr=[i+188 for i in range(0,len(data),188)
     if data[i+1]&31==1 and data[i+2]==0 and data[i+3]&32 and data[i+4]>=7 and data[i+5]&16]
assert len(pcr)==args.seconds*13
missing=0
if args.trou_pcr:
    assert args.seconds>=160
    # Conserver les échéances et les paquets. Seuls les six octets de
    # l'horloge deviennent du bourrage dans le champ d'adaptation.
    data=bytearray(data)
    for end in pcr[96*13:110*13]:
        offset=end-188
        assert data[offset+5] in (0x10,0x50)
        data[offset+5]&=~0x10
        data[offset+6:offset+12]=bytes([0xff])*6
        missing+=1
if args.charge:
    assert all((args.charge/f"{c}-720.mp4").is_file() for c in (264,265))


def load(codec, end):
    frames=0
    while time.monotonic()<end:
        result=subprocess.check_output([release/"examples/perf",args.charge/f"{codec}-720.mp4","720","32"])
        assert b"fin 200 200 200" in result
        frames+=200
    return frames


jobs=[]
stalls=[]
progress=[]
late_wakes=[]
start=time.monotonic_ns()
with ThreadPoolExecutor(max_workers=3) as pool, subprocess.Popen(
    [release/"vibe-lib","direct","-","256","--banc-local"],
    stdin=subprocess.PIPE,stdout=subprocess.PIPE,bufsize=0
) as player:
    pos=0
    try:
        for index,end in enumerate(pcr):
            # La mire AVC a 26 PCR toutes les deux secondes, dont une à l'IDR.
            j=index%26
            ms=(index//26)*2000+(1000 if j==13 else 80*(j-int(j>13)))
            due=start+ms*10**12//(1_000_000+args.ppm)
            if args.charge and ms==args.seconds*500:
                until=time.monotonic()+min(120,args.seconds//4)
                jobs=[pool.submit(load,codec,until) for codec in (264,265,264)]
                print("Trois décodeurs en charge",file=sys.stderr,flush=True)
            if ms>=90000 and ms%45000==0:
                stalls.append(ms)
                due+=450_000_000
            time.sleep(max(0,(due-time.monotonic_ns())/1e9))
            wake_us=(time.monotonic_ns()-due)//1000
            if ms%10000==0:
                progress.append((ms,wake_us))
            # Ne pas confondre la reprise en rafale après un retard injecté
            # avec une nouvelle suspension du producteur par le système.
            if wake_us>=20_000 and (not stalls or ms==stalls[-1] or ms-stalls[-1]>=500):
                late_wakes.append((ms,wake_us))
            if player.stdin.write(data[pos:end]) != end-pos:
                raise IOError("Écriture incomplète du lot TS")
            pos=end
        if player.stdin.write(data[pos:]) != len(data)-pos:
            raise IOError("Fin du flux TS incomplète")
    finally:
        player.stdin.close()
    raw=player.stdout.read()
    if player.wait() != 0:
        raise RuntimeError("Échec du lecteur")
    report=json.loads(raw)
    report.update(seconds=args.seconds, target_ppm=args.ppm,stalls_450ms_at_ms=stalls,
                  source_lateness_us=progress, late_wakes_us=late_wakes, load_frames=[job.result() for job in jobs],
                  load_target_s=min(120,args.seconds//4) if jobs else 0)
    if missing:
        report.update(pcr_gap_s=[96,110], removed_pcr=missing)
    print(json.dumps(report,indent=2),flush=True)

errors = verify(report)
if errors:
    sys.exit("Échec · " + ", ".join(errors))
