"""Recalculer les deux tableaux du Spark avec les lectures appariées à vitesse normale."""
import json
from pathlib import Path
from statistics import median

from analyser import group, require, stats


def read(name):
    path = Path(__file__).resolve().parents[2] / "mesures" / f"spark-{name}-16.jsonl"
    return list(map(json.loads, path.read_text().splitlines()))


def fr(value, digits):
    return f"{value:,.{digits}f}".replace(",", " ").replace(".", ",")


def advantage(a, b):
    if a == b:
        return "égalité"
    if b == 0:
        return f"+{a}"
    return fr(abs(a / b - 1) * 100, 1) + (" % de moins" if a < b else " % de plus")


def row(label, a, b, suffix="", digits=0, extra=None):
    def cell(x, y):
        value = fr(x, digits) + suffix
        return f"🟢 **{value}**" if x < y else value
    print(f"| {label} | {cell(a,b)} | {cell(b,a)} | {advantage(a,b)} |" +
          (f" {extra} |" if extra is not None else ""))


films = {"264-1080.mp4": "H.264 1080p", "265-1080.mp4": "HEVC 1080p",
         "264-2160.mp4": "H.264 4K", "265-2160.mp4": "HEVC 4K"}
keys = [(f, i) for f in films for i in range(1, 4)]
bench = [r for r in read("perf") if r["trial"]]
timing = read("retards")
require(len(bench) == len(timing) == 24, "Nombre de mesures incorrect")
for r in timing:
    require(r["mode"] == "video" and stats(r["events"]).items() <= r.items(), "Trace incohérente")


def pairs(rows, names):
    return [[next(r for r in rows if (r["media"], r["trial"], r["player"]) == (f, t, p))
             for f, t in keys] for p in names]


cpu = pairs(bench, ("Sillage", "libVLC"))
traces = pairs(timing, ("Rust", "VLC"))
for a, b, c, d in zip(*cpu, *traces):
    require(len({x["sha256"] for x in (a, b, c, d)}) == 1, "Sources différentes")
    require(a["rate"] == b["rate"] == 1 and a["frames"] == b["frames"] == 200,
            "Lecture CPU incomplète")

print("| CPU stabilisé cumulé | Sillage | VLC 3.0.20 | Sillage face à VLC | Duels gagnés par Sillage |")
print("|---|---:|---:|---:|---:|")
for name, label in [*films.items(), (None, "**Total**")]:
    a, b = [[round(r["cpu_10_185_s"] * 1000) for r in player if name in (None, r["media"])]
            for player in cpu]
    wins = sum(x < y for x, y in zip(a, b))
    row(label, sum(a)/1000, sum(b)/1000, " s", 2, f"{wins}/{len(a)}")

print("\n| Autres mesures en mémoire | Sillage | VLC 3.0.20 | Sillage face à VLC |")
print("|---|---:|---:|---:|")
row("CPU total, démarrage inclus", *(sum(x["user_s"]+x["sys_s"] for x in p) for p in cpu), " s", 2)
row("Première image, médiane", *(median(x["first_us"] for x in p)/1000 for p in cpu), " ms", 1)
row("Pic de mémoire sur les 12 lectures", *(max(x["rss_bytes"] for x in p)/2**20 for p in cpu), " Mio", 1)
a, b = map(group, traces)
for label, field in [("Images manquantes", "missing"), ("Images répétées", "repeats"),
                     ("Retards ≥ 40 ms sur l’horloge du lecteur", "late"),
                     ("Retards ≥ 40 ms à 25 images/s", "fixed_late"),
                     ("Avances ≥ 40 ms à 25 images/s", "fixed_early")]:
    row(label, a[field], b[field])
for label, field in [("Retard maximal sur l’horloge du lecteur", "max_us"),
                     ("Écart absolu à 25 images/s, médiane", "fixed_abs_median_us"),
                     ("Écart absolu à 25 images/s, 95ᵉ percentile", "fixed_abs_p95_us"),
                     ("Écart absolu maximal à 25 images/s", "fixed_abs_max_us")]:
    row(label, a[field]/1000, b[field]/1000, " ms", 3)
