"""Rejoue les contrôles AVC sur les fichiers de mesures, sans appareil."""
import argparse
import json
import math
from statistics import median
import zlib

from verifier import ROOT, check, read, realtime, require

SHORT = "264-1080.mp4"
UHD = "264-2160.mp4"
LONG = "264-1080-long.mp4"
LONG_SHA = "5359a80635deca4f76af82d34b10101522b3f816d44213ede7e0c0f4cff96396"
PLAN = {
    (SHORT, "lignes-visible", "paced"): ("rows", 3),
    (SHORT, "lignes", "verify"): ("rows", 1),
    (SHORT, "fifo-visible", "paced"): ("reserve", 3),
    (SHORT, "fifo", "verify"): ("reserve", 1),
    (UHD, "fifo-visible", "paced"): ("reserve", 1),
    (UHD, "fifo-visible", "verify"): ("reserve", 1),
    (SHORT, "continu-visible", "speed"): ("long1", 1),
    (LONG, "continu-visible", "paced"): ("long1", 1),
    (LONG, "actif-visible", "paced"): ("long2", 2),
    (LONG, "amorcage-visible", "paced"): ("long3", 2),
    (SHORT, "amorcage-visible", "paced"): ("long3", 3),
    (SHORT, "amorcage", "verify"): ("long3", 1),
    (LONG, "priorite-visible", "paced"): ("long4", 2),
    (SHORT, "priorite-visible", "paced"): ("long4", 3),
    (SHORT, "priorite", "verify"): ("long4", 1),
}


def continuous(row):
    pts = b"".join((i * 40000).to_bytes(8, "little") for i in range(3000))
    require(row["media"] == LONG and row["sha256"] == LONG_SHA and row["frames"] == 3000
            and row["size"] == [1920, 1080] and row["player"] == "Sillage"
            and row["screen"] == "visible" and row["platform"] == "tvos"
            and row["mode"] == "paced" and row["audio"] is None and row["rgb_crc32"] is None
            and row["pts_crc32"] == f"{zlib.crc32(pts):08x}", "Film continu ou PTS")
    require(math.isclose(row["fps"] * row["wall_s"], 3000) and row["rss_bytes"] > 0
            and 0 < row["cpu_10_185_s"] <= row["cpu_s"]
            and 0 < 175 / row["fps_10_185"] <= row["wall_s"], "Bornes des mesures")
    points = row["checkpoints"]
    require(len(points) == 15 and row["first_us"] > 0, "Nombre de relevés")
    cpu = wall = late = worst = 0
    for i, p in enumerate(points, 1):
        n = i * 200
        require(p["frames"] == n and cpu < p["cpu_s"] <= row["cpu_s"]
                and wall < p["wall_s"] <= row["wall_s"]
                and late <= p["late_frames"] <= late + 200
                and worst <= p["max_late_us"]
                and (p["late_frames"] == 0) == (p["max_late_us"] < 40000),
                f"Compteurs incohérents au point {i}")
        cpu, wall, late, worst = p["cpu_s"], p["wall_s"], p["late_frames"], p["max_late_us"]
        offset = wall * 1e6 - row["first_us"] - (n - 1) * 40000
        require(-1000 <= offset <= worst + 10000, f"Rupture d’horloge au point {i}")
    if row["build"] != "long1":
        first = row["first_late_frame"]
        require(first is None if late == 0 else 1 <= first <= 3000, "Premier retard")
    require(late == row["late_frames"] and worst == row["max_late_us"], "Bilan des retards")


def series(rows):
    groups = {}
    for r in rows:
        key = r["media"], r["variant"], r["mode"]
        group = groups.setdefault(key, [])
        require(key in PLAN and r["build"] == PLAN[key][0] and r["trial"] == len(group) + 1,
                f"Série ou passage inconnu {key}")
        if r["build"] == "long4" and r["mode"] == "paced":
            require(r["interactive_qos"] is True, "Priorité refusée")
        if r["media"] == LONG:
            continuous(r)
        else:
            check(r)
        group.append(r)
    require({k: len(v) for k, v in groups.items()} == {k: v[1] for k, v in PLAN.items()},
            "Séries manquantes ou surnuméraires")
    return groups


def host(rows):
    results = {}
    order = ("base", "rows", "rows", "base") * 2
    require(len(rows) == 16, "Nombre de mesures Mac")
    for start, h, crc in [(0, 1080, "6bd7172f"), (8, 2160, "695d827b")]:
        for i, v in enumerate(order):
            r = rows[start + i]
            require((r["height"], r["variant"], r["trial"]) == (h, v, i // 2 + 1)
                    and r["threads"] == 2 and r["frames"] == 200 and r["yuv_crc32"] == crc
                    and 0 < r["cpu_s"] < math.inf and r["wall_s"] > 0
                    and math.isclose(r["wall_s"] * r["fps"], 200), "Contrôle Mac")
            results.setdefault((h, v), []).append(r)
    return results


def show(label, rows):
    cpu = median(r["cpu_10_185_s"] for r in rows)
    total = median(r["cpu_s"] for r in rows)
    speed = median(r["fps_10_185"] for r in rows)
    late = sum(r.get("late_frames", 0) for r in rows)
    detail = f"{late} retards" if "late_frames" in rows[0] else "rappels " + str([r["frames"] for r in rows])
    print(f"{label:21} {speed:5.2f} i/s  CPU {cpu:5.2f} s  total {total:5.2f} s  {detail}")


def load(name):
    return [json.loads(line) for line in (ROOT / name).read_text().splitlines()]


def on_time_1080(groups):
    short = groups[SHORT, "priorite-visible", "paced"]
    active = groups[LONG, "priorite-visible", "paced"]
    return all(map(realtime, short)) and all(
        r["late_frames"] == 0
        and abs(r["wall_s"] - r["first_us"] * 1e-6 - 119.96) < 0.04
        for r in active
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exiger-1080", action="store_true",
                        help="Contrôler les cinq passages H.264 1080p du réglage retenu.")
    parser.add_argument("--exiger-25", action="store_true",
                        help="Contrôler la cadence des versions retenues, y compris en 4K.")
    args = parser.parse_args()
    base = read(ROOT / "tvos-chambre-16.jsonl")
    groups = series(load("tvos-avc-17.jsonl"))
    mac = host(load("avc-mac-17.jsonl"))
    planes = load("plans-avc-17.jsonl")
    require(planes == [r for r in load("plans-15.jsonl") if r["flux"].startswith("264-")]
            and sum(r["images"] for r in planes) == 544, "Écart YUV")
    print(f"{sum(r['octets_identiques'] for r in planes)} octets YUV contrôlés")
    for h in (1080, 2160):
        for v in ("base", "rows"):
            rows = mac[h, v]
            cpu, wall = [median(r[k] for r in rows) for k in ("cpu_s", "wall_s")]
            print(f"Mac {h}p {v:4}   CPU {cpu:.3f} s, temps {wall:.3f} s")
    show("Témoin libVLC 1080p", base[SHORT, "libVLC-visible", "paced"])
    show("Rust initial 1080p", base[SHORT, "mach-visible", "paced"])
    show("Lignes 1080p", groups[SHORT, "lignes-visible", "paced"])
    show("Avec réserve 1080p", groups[SHORT, "fifo-visible", "paced"])
    show("Amorçage 1080p", groups[SHORT, "amorcage-visible", "paced"])
    current = groups[SHORT, "priorite-visible", "paced"]
    show("Priorité 1080p", current)
    show("Rust initial 2160p", base[UHD, "reserve", "paced"])
    uhd = groups[UHD, "fifo-visible", "paced"]
    show("Lignes 2160p", uhd)
    speed = groups[SHORT, "continu-visible", "speed"][0]
    print(f"1080p sans attente, démarrage inclus, {speed['fps']:.2f} i/s")
    for (name, variant, _), runs in groups.items():
        if name != LONG:
            continue
        for r in runs:
            elapsed = r["wall_s"] - r["first_us"] * 1e-6
            print(f"{variant} n°{r['trial']}   {r['frames']} images en {elapsed:.3f} s "
                  f"après amorçage, images en retard {r['late_frames']}, maximum {r['max_late_us']/1000:.2f} ms")
    if (args.exiger_1080 or args.exiger_25) and not on_time_1080(groups):
        parser.exit(1, "Cadence H.264 1080p insuffisante.\n")
    if args.exiger_25 and not all(map(realtime, uhd)):
        parser.exit(1, "Cadence H.264 2160p insuffisante.\n")


if __name__ == "__main__":
    main()
