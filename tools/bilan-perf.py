"""Vérifie les essais croisés et reproduit le tableau de performances sur macOS."""
import json
from pathlib import Path
from statistics import median
import sys


def summary(path):
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    names = {r["media"] for r in rows}
    assert names and len(rows) == 8 * len(names)
    assert names <= {f"{c}-{h}.mp4" for c in (264, 265) for h in (720, 1080)}
    stable = True
    print("| Mire | CPU Sillage | CPU libVLC | Ratio CPU | RSS Sillage | RSS libVLC | Gain RSS |")
    print("|---|---:|---:|---:|---:|---:|---:|")
    for height in (720, 1080):
        for codec in (264, 265):
            media = f"{codec}-{height}.mp4"
            if media not in names:
                continue
            sample = [r for r in rows if r["media"] == media]
            assert len({r["sha256"] for r in sample}) == 1
            cpu, rss = [], []
            for player in ("Sillage", "libVLC"):
                runs = [r for r in sample if r["player"] == player]
                assert [(r["trial"], r["rate"]) for r in runs] == [(0, 32), (1, 1), (2, 1), (3, 1)]
                measured = runs[1:]
                for r in measured:
                    assert r["frames"] >= 185 and r["cpu_10_185_s"] > 0
                    assert r["rss_bytes"] > 0
                    if not 24 <= r["fps_10_185"] <= 26:
                        print(f"Cadence hors plage 24–26 i/s, {media}, {player}, "
                              f"essai {r['trial']}, {r['fps_10_185']} i/s", file=sys.stderr)
                        stable = False
                cpu.append(median(r["cpu_10_185_s"] for r in measured))
                rss.append(median(r["rss_bytes"] for r in measured) / 2**20)
            line = (f"| H.{codec} {height}p | {cpu[0]:.2f} s | {cpu[1]:.2f} s | {cpu[0]/cpu[1]:.2f} × "
                    f"| {rss[0]:.1f} Mio | {rss[1]:.1f} Mio | {100*(1-rss[0]/rss[1]):.1f} % |")
            print(line.replace(".", ",").replace("H,", "H."))
    return stable


if __name__ == "__main__":
    if not summary(Path(sys.argv[1])):
        sys.exit(1)
