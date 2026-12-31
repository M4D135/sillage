"""Contrôle du duel à trois sur le Spark, temps CPU au centième de seconde."""

import argparse
import json
from pathlib import Path
from statistics import median

from analyser import require
from bilan import advantage, films, fr

data = Path(__file__).resolve().parents[2] / "mesures"
video = json.loads((data / "pixels-film-15.json").read_text())
parser = argparse.ArgumentParser(description=__doc__)
choice = parser.add_mutually_exclusive_group()
choice.add_argument("--file-courte", action="store_true", help="Comparer au précédent lecteur CABAC")
choice.add_argument("--blocs", action="store_true", help="Comparer au lecteur de la série --file-courte")
args = parser.parse_args()
if args.blocs:
    paths, witness = ("spark-blocs-perf-16.jsonl",), "Rust-avant"
    columns, delta = "Sillage | Sillage précédent", "Sillage face à VLC"
elif args.file_courte:
    paths, witness = ("spark-file-16.jsonl",), "Rust-CABAC"
    columns, delta = "Sillage | Sillage CABAC précédent", "Sillage face à VLC"
else:
    paths, witness = ("spark-cabac-16.jsonl", "spark-cabac-suite-16.jsonl"), "Rust-public"
    columns, delta = "Sillage avec correctif | Sillage sans correctif", "Avec correctif face à VLC"
players = ("Sillage", witness, "libVLC")


def ticks_valid(seconds):
    return isinstance(seconds, (int, float)) and 0 < seconds < float("inf")


groups = {}
for path in paths:
    for row in map(json.loads, (data / path).read_text().splitlines()):
        f, t, p = row["media"], row["trial"], row["player"]
        require(f in films and p in players and t in range(4), "Passage inconnu")
        require(row["sha256"] == video[f]["sha256"], "Source incorrecte")
        group = groups.setdefault((f, t), {})
        require(p not in group, "Mesure en double")
        group[p] = row
        if t:
            require(row["rate"] == 1 and row["frames"] == row["unlocked"] == 200,
                    "Lecture incomplète")
            require(ticks_valid(row["cpu_10_185_s"]), "Compteur CPU absent ou incohérent")
        elif p == players[0]:
            require(row["video"] == video[f]["apres"], "Pixels ou PTS différents")

rotation = (players[0], players[2], players[1])
for film in films:
    for t in range(4):
        order = tuple(groups.get((film, t), {}))
        n = t % 3
        require(order == rotation[n:] + rotation[:n], "Ordre ou composition du trio incorrects")


def ticks(row):
    return round(row["cpu_10_185_s"] * 100)


def cells(values, suffix, digits):
    return " | ".join(
        (f"🟢 **{fr(v, digits)}{suffix}**" if v == min(values) and values.count(v) == 1
         else fr(v, digits) + suffix)
        for v in values
    )


print(f"| CPU stabilisé cumulé | {columns} | VLC 3.0.20 | {delta} | Duels gagnés face à VLC |")
print("|---|---:|---:|---:|---:|---:|")
for film, label in [*films.items(), (None, "**Total**")]:
    runs = [g for (f, t), g in groups.items() if t and film in (None, f)]
    times = [sum(ticks(g[p]) for g in runs) / 100 for p in players]
    wins = sum(ticks(g[players[0]]) < ticks(g["libVLC"]) for g in runs)
    print(f"| {label} | {cells(times, ' s', 2)} | {advantage(times[0], times[2])} | {wins}/{len(runs)} |")

print(f"\n| H.264 4K | {columns} | VLC 3.0.20 |")
print("|---|---:|---:|---:|")
uhd = [groups["264-2160.mp4", t] for t in range(1, 4)]
starts = [median(g[p]["first_us"] for g in uhd) / 1000 for p in players]
peaks = [max(g[p]["rss_bytes"] for g in uhd) / 2**20 for p in players]
print(f"| Première image médiane | {cells(starts, ' ms', 1)} |")
print(f"| Pic de mémoire | {cells(peaks, ' Mio', 1)} |")
