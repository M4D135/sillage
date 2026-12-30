"""Contrôle des mesures de démarrage et de cadence, hors ligne."""
import argparse
import json
from collections import Counter, defaultdict
from statistics import median

from avc import LONG, continuous
from verifier import ROOT, check, require

BUILDS = ("base", "court", "rapide", "long18")
SHORT = ("264-1080.mp4", "265-1080.mp4", "264-2160.mp4", "265-2160.mp4")


def validate(rows):
    expected = Counter()
    for build in BUILDS:
        for name in SHORT:
            expected[build, name, "paced"] = 3 if "1080" in name else 1
            if build != "base":
                expected[build, name, "verify"] = 1
    expected["long18", LONG, "paced"] = 1
    groups = defaultdict(list)
    for row in rows:
        build, name, mode = row["build"], row["media"], row["mode"]
        key = build, name, mode
        require(key in expected, f"Passage inattendu {key}")
        group = groups[key]
        require(row["trial"] == len(group) + 1, f"Numéro incorrect {key}")
        visible = mode == "paced" or "2160" in name
        require(row["variant"] == build + ("-visible" if visible else ""), "Variante")
        if name == LONG:
            continuous(row)
        else:
            check(row)
        if mode == "paced":
            require(row["interactive_qos"] is True, "Priorité refusée")
            first = row["first_late_frame"]
            require(first is None if row["late_frames"] == 0 else
                    1 <= first <= row["worst_frame"] <= row["frames"], "Premier retard")
            require(row["first_us"] < row["wall_s"] * 1e6, "Démarrage hors lecture")
        group.append(row)
    require({k: len(v) for k, v in groups.items()} == dict(expected), "Série incomplète")
    return groups


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exiger-25", action="store_true")
    args = parser.parse_args()
    data = ROOT / "tvos-demarrage-18.jsonl"
    groups = validate(map(json.loads, data.read_text().splitlines()))
    print("Banc     Film                Début ms   CPU s    i/s    Retards / images")
    ok = True
    for (build, name, mode), rows in groups.items():
        if mode != "paced":
            continue
        def mid(field):
            return median(row[field] for row in rows)
        late = sum(row["late_frames"] for row in rows)
        frames = sum(row["frames"] for row in rows)
        print(f"{build:8} {name:20} {mid('first_us') / 1000:7.1f} "
              f"{mid('cpu_10_185_s'):7.2f} {mid('fps_10_185'):6.2f} {late:7} / {frames}")
        if build == BUILDS[-1]:
            ok &= late == 0 and all(abs(row["fps_10_185"] - 25) <= 0.1 for row in rows)
    if args.exiger_25 and not ok:
        raise SystemExit("Le candidat ne tient pas 25 images/s sur tous les films.")


if __name__ == "__main__":
    main()
