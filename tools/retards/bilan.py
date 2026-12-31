"""Recalculer les tableaux en mémoire avec les lectures appariées à vitesse normale."""
import json
from pathlib import Path
from statistics import median

from analyser import group, require, stats


def read(prefix, name, suffix):
    path = Path(__file__).resolve().parents[2] / "mesures" / f"{prefix}-{name}-{suffix}.jsonl"
    return list(map(json.loads, path.read_text().splitlines()))


def fr(value, digits):
    return f"{value:,.{digits}f}".replace(",", " ").replace(".", ",")


def advantage(a, b):
    if a == b:
        return "égalité"
    if b == 0:
        return f"+{a}"
    return fr(abs(a / b - 1) * 100, 1) + (" % de moins" if a < b else " % de plus")


def row(label, a, b, suffix="", digits=0, extra=None, *, comparable=True):
    def cell(x, y):
        value = fr(x, digits) + suffix
        return f"🟢 **{value}**" if comparable and x < y else value
    print(f"| {label} | {cell(a,b)} | {cell(b,a)} | {advantage(a,b)} |" +
          (f" {extra} |" if extra is not None else ""))


films = {"264-1080.mp4": "H.264 1080p", "265-1080.mp4": "HEVC 1080p",
         "264-2160.mp4": "H.264 4K", "265-2160.mp4": "HEVC 4K"}
keys = [(f, i) for f in films for i in range(1, 4)]


def report(prefix, suffix, version, *, windows=False):
    # Un témoin Rust peut s'ajouter aux deux lecteurs dans la série CPU
    bench = [r for r in read(prefix, "perf", suffix) if r["trial"] and r["player"] in ("Sillage", "libVLC")]
    timing = read(prefix, "retards", suffix)
    require(len(bench) == len(timing) == 24, "Nombre de mesures incorrect")
    for r in timing:
        require(r["mode"] == "video" and stats(r["events"]).items() <= r.items(), "Trace incohérente")

    def pairs(rows, names):
        index = {(r["media"], r["trial"], r["player"]): r for r in rows}
        require(set(index) == {(f, t, p) for f, t in keys for p in names}, "Paires incomplètes")
        return [[index[f, t, p] for f, t in keys] for p in names]

    cpu = pairs(bench, ("Sillage", "libVLC"))
    traces = pairs(timing, ("Rust", "VLC"))
    for a, b, c, d in zip(*cpu, *traces):
        if windows:
            require(a["frames"] == a["unlocked"] and b["frames"] == b["unlocked"]
                    and b["frames_at_end"] <= b["frames_after_wait"] <= b["frames"],
                    "Comptage des rappels incorrect")
        require(len({x["sha256"] for x in (a, b, c, d)}) == 1, "Sources différentes")
        require(a["rate"] == b["rate"] == 1 and a["frames"] == 200 and (windows or b["frames"] == 200),
                "Lecture CPU incomplète")

    def ticks(r):
        seconds = r["cpu_10_185_s"]
        return seconds if windows else round(seconds * 1000)

    heading = "Victoires / duels à 200 images" if windows else "Duels gagnés par Sillage"
    print(f"| CPU stabilisé cumulé | Sillage | VLC {version} | Sillage face à VLC | {heading} |")
    print("|---|---:|---:|---:|---:|")
    for name, label in [*films.items(), (None, "**Total**")]:
        a, b = [[ticks(r) for r in player if name in (None, r["media"])] for player in cpu]
        eligible = [r["frames"] == 200 for r in cpu[1] if name in (None, r["media"])]
        wins = sum(x < y and ok for x, y, ok in zip(a, b, eligible))
        divisor = 1 if windows else 1000
        score = f"{wins}/{sum(eligible)}" if any(eligible) else "Aucun duel complet"
        row(label, sum(a)/divisor, sum(b)/divisor, " s", 2, score, comparable=all(eligible))
        if windows and name is None and any(eligible) and not all(eligible):
            def valid(times):
                return sum(t for t, ok in zip(times, eligible) if ok)
            row("Dont duels à 200 images", valid(a), valid(b), " s", 2, score)

    print(f"\n| Autres mesures en mémoire | Sillage | VLC {version} | Sillage face à VLC |")
    print("|---|---:|---:|---:|")
    row("CPU total, démarrage inclus", *(sum(x["user_s"]+x["sys_s"] for x in p) for p in cpu), " s", 2,
        comparable=all(r["frames"] == 200 for r in cpu[1]))
    row("Première image, médiane", *(median(x["first_us"] for x in p)/1000 for p in cpu), " ms", 1)
    if windows:
        row("Pic de mémoire jusqu’à l’image 185", *(max(x["peak_working_set_bytes_185"] for x in p)/2**20 for p in cpu), " Mio", 1)
        row("Lectures CPU avec un compte différent de 200", *(sum(x["frames"] != 200 for x in p) for p in cpu))
    else:
        row("Pic de mémoire sur les 12 lectures", *(max(x["rss_bytes"] for x in p)/2**20 for p in cpu), " Mio", 1)
    a, b = map(group, traces)
    if windows:
        row("Images hors délai ou absentes à 25 images/s",
            *(x["fixed_late"] + x["missing"] for x in (a, b)))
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
