"""Tester les bilans stricts en altérant un critère à la fois sur des copies en mémoire."""
import json
import os
from pathlib import Path
import subprocess

examples = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "release/examples"


def records(name):
    return [json.loads(line) for line in Path("mesures", name + "-14.jsonl").read_text().splitlines()]


def check(program, rows, valid, case):
    flags = ["--exiger-hevc"] if program == "bilan_codec" else ["--exiger-12"]
    result = subprocess.run([examples / program, *flags], text=True, capture_output=True,
                            input="".join(json.dumps(r) + "\n" for r in rows))
    if result.returncode != (0 if valid else 1):
        raise RuntimeError((program, case, result.returncode, result.stderr))
    print(program, case, "accepté" if valid else "rejeté")


for mode, filename, metric in [("bilan", "perf", "cpu_10_185_s"), ("bilan_av", "fenetre", "cpu_s")]:
    rows = records(filename)
    check(mode, rows, True, "relevé complet")
    own = next(r for r in rows if r["player"] == "Sillage" and r["trial"] == 1)
    other = next(r for r in rows if r["player"] == "libVLC" and r["media"] == own["media"]
                 and r["trial"] == own["trial"])
    # Ramener le temps stabilisé du témoin à égalité sans dépasser son temps total.
    check(mode, [dict(r, **{metric: own[metric]}) if r is other else r for r in rows],
          False, "temps CPU identique")
    cases = {"user_s": other["user_s"] + other["sys_s"] + 1, "sha256": "0"*64,
             "frames": 199, "max_late_us": 40000}
    if mode == "bilan_av":
        cases.update(draws=199, dac_frames=383999, mute=1, underruns=1, stamps_s=[.58, 7.19])
    else:
        cases.update(fps_10_185=23., late_frames=1)
    for key, value in cases.items():
        bad = [dict(r, **{key: value}) if r is own else r for r in rows]
        check(mode, bad, False, key)
    check(mode, [rows[1], rows[0], *rows[2:]], False, "ordre modifié")
    check(mode, rows[:-1], False, "relevé tronqué")

rows = records("decodeurs")
check("bilan_codec", rows, True, "relevé complet")
for key, value in {"frames": 199, "threads": 2, "trial": 0, "version": "0.9",
                   "height": 1, "codec": 268, "yuv_crc32": "fausse", "cpu_s": 0}.items():
    check("bilan_codec", [dict(rows[0], **{key: value}), *rows[1:]], False, key)
check("bilan_codec", rows[:-1], False, "relevé tronqué")
check("bilan_codec", rows + rows[:1], False, "ajout")
check("bilan_codec", [rows[1], rows[0], *rows[2:]], False, "ordre modifié")
for height in (720, 1080):
    for version in ("0.12-M5", "0.13-M5"):
        ref = {r["trial"]: r["cpu_s"] for r in rows if r["codec"] == 265
               and r["height"] == height and r["version"] == version}
        for factor in (1, 2):
            bad = [dict(r, cpu_s=factor * ref[r["trial"]]) if r["codec"] == 265
                   and r["height"] == height and r["version"] == "0.14-M5" else r for r in rows]
            check("bilan_codec", bad, False, f"HEVC {height}p CPU {version} × {factor}")
