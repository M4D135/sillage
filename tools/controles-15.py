"""Contrôler la restitution indépendamment du score CPU sur les prises de vues."""
import json
import os
from pathlib import Path
import subprocess

examples = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "release/examples"


def control(mode, data, valid, case):
    cmd = [examples / mode, "--film", "--exiger-restitution"]
    raw = "".join(json.dumps(r) + "\n" for r in data)
    result = subprocess.run(cmd, input=raw, text=True, capture_output=True)
    if (result.returncode == 0) != valid or result.returncode not in (0, 1):
        raise SystemExit(f"{mode} / {case} : résultat inattendu {result.stderr}")
    print(mode, "accepté" if valid else "rejeté", case)


for mode, stem in [("bilan", "perf"), ("bilan_av", "fenetre")]:
    path = Path("mesures", stem + "-15.jsonl")
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    control(mode, rows, True, "relevé complet")
    own, other = (next(r for r in rows if r["player"] == player
                       and r["trial"] == 2 and r["media"] == "264-2160.mp4")
                  for player in ("Sillage", "libVLC"))
    warmup = next(r for r in rows if r["player"] == "Sillage" and r["trial"] == 0)
    cases = {"sha256": "0"*64, "frames": 199, "max_late_us": 40000,
             "trial": 1, "media": "264-1080.mp4"}
    reference = {"internal": 199}
    if mode == "bilan_av":
        cases.update(draws=199, skipped=1, dac_frames=383999, mute=1, underruns=1,
                     stamps_s=[.58, 7.19], surface=[3840, 2160], cancelled=1)
        reference.update(lost_pictures=1, played_buffers=0, lost_buffers=1, visible=0)
    else:
        cases.update(fps_10_185=23., late_frames=1, unlocked=199, rate=32)
        reference.update(unlocked=184)
    for player, errors in [(own, cases), (other, reference),
                           (warmup, {"video": dict(warmup["video"], rgb_crc32="ffffffff")})]:
        for key, value in errors.items():
            bad = [dict(r, **{key: value}) if r is player else r for r in rows]
            control(mode, bad, False, player["player"] + " " + key)
    control(mode, rows[:-1], False, "relevé tronqué")
    control(mode, [rows[1], rows[0], *rows[2:]], False, "ordre modifié")
