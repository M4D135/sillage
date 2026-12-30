"""Contrôle hors ligne des relevés Chambre. N'installe et ne lance aucune app."""
import argparse
import json
import math
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[2] / "mesures"
FILMS = json.loads((ROOT / "film-av-15.json").read_text())
RGB = {m: v["apres"]["rgb_crc32"]
       for m, v in json.loads((ROOT / "pixels-film-15.json").read_text()).items()}
FILMS.update({
    "264-720.mp4": "d2c76914907b2b7eef73c73cb952d41d48fcf3e841698fda0df34dd871671919",
    "265-720.mp4": "23179c1a892d8a94dc770750c952926eb705aba3af1e970ee3bc9f64b96c1a97",
})
RGB.update({"264-720.mp4": "ea4fd329", "265-720.mp4": "9f185ab7"})
AUDIO = {"hz": 48000, "frames": 384000, "crc32": "3950ca79"}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def check(row):
    name = row["media"]
    tv = row["variant"] != "Mac"
    vlc = row["variant"].startswith("libVLC")
    require(name in FILMS and row["sha256"] == FILMS[name], "Mauvais média")
    height = int(name[4:-4])
    require(row["size"] == [height * 16 // 9, height], "Dimensions")
    require(row["platform"] == ("tvos" if tv else "macos"), "Plateforme")
    display = "visible" if height == 2160 or row["variant"].endswith("-visible") else "background"
    require(row["screen"] == (display if tv else "local"), "Mode d'exécution")
    if vlc:
        require(row["mode"] == "paced" and row["player"] == "libVLC"
                and row["version"] == "3.0.23 Vetinari", "Témoin")
        if row.get("incomplete"):
            require(row["state"] in (6, 7) and 0 <= row["frames"] <= row["unlocked"]
                    and "cpu_10_185_s" not in row and "fps_10_185" not in row,
                    "Un échec ne doit pas recevoir un score")
            return
    for field in ("wall_s", "cpu_s", "rss_bytes", "first_us"):
        require(math.isfinite(row[field]) and row[field] > 0, field)
    if row["mode"] == "paced":
        cpu, fps = row["cpu_10_185_s"], row["fps_10_185"]
        require(0 < cpu <= row["cpu_s"] and 0 < 175 / fps <= row["wall_s"], "Bornes CPU ou temps")
    if vlc:
        require(185 <= row["frames"] <= row["unlocked"], "Rappels vidéo insuffisants")
        return
    require(row.get("player", "Sillage") == "Sillage", "Programme Rust")
    require(row["frames"] == 200 and row["pts_crc32"] == "8e483309", "Images ou dates")
    require(math.isclose(row["fps"] * row["wall_s"], 200), "Débit incohérent")
    if row["mode"] == "verify":
        require(row["rgb_crc32"] == RGB[name], "Pixels différents du Mac")
        require(row["audio"] == AUDIO, "Son différent du Mac")
    else:
        require(row["rgb_crc32"] is None and row["audio"] is None, "CPU avec calcul de contrôle")
    if row["mode"] == "paced":
        require(0 <= row["late_frames"] <= 200 and row["max_late_us"] >= 0
                and (row["late_frames"] == 0) == (row["max_late_us"] < 40000), "Retards incohérents")


def read(path):
    records = {}
    for number, line in enumerate(path.read_text().splitlines(), 1):
        try:
            row = json.loads(line)
            check(row)
            key = row["media"], row["variant"], row["mode"]
            series = records.setdefault(key, [])
            require(row["trial"] == len(series) + 1, "Numéro de passage")
            series.append(row)
        except (ValueError, KeyError, TypeError, ArithmeticError) as error:
            raise ValueError(f"{path}, ligne {number} — {error}") from error
    return records


def expected():
    for name in FILMS:
        yield (name, "Mac", "verify"), 1
        if "2160" in name:
            for mode in ("verify", "paced"):
                yield (name, "reserve", mode), 1
            yield (name, "libVLC", "paced"), 1
            continue
        for variant in ("initial", "parallele"):
            yield (name, variant, "verify"), 1
            yield (name, variant, "speed"), 3
        yield (name, "parallele", "paced"), 1
        if "1080" in name:
            yield (name, "tampon-visible", "paced"), 3
            yield (name, "tampon", "verify"), 1
        if name == "265-1080.mp4":
            yield (name, "hevc28-visible", "paced"), 3
            yield (name, "hevc28", "verify"), 1
            yield (name, "hevc6-visible", "paced"), 3
            yield (name, "hevc6", "verify"), 1
            yield (name, "unitaire-visible", "paced"), 3
            yield (name, "unitaire", "verify"), 1
        if "720" in name:
            yield (name, "reserve", "verify"), 1
            yield (name, "reserve", "paced"), 1
        yield (name, "mach-visible", "paced"), 3
        yield (name, "libVLC-visible", "paced"), 3
        yield (name, "mach", "verify"), 1
        yield (name, "mach", "paced"), 3
        yield (name, "libVLC", "paced"), 3


def validate(records):
    plan = dict(expected())
    require(records.keys() == plan.keys(), f"Séries manquantes ou inattendues {records.keys() ^ plan.keys()}")
    for key, count in plan.items():
        require(len(records[key]) == count, f"Effectif incorrect {key}")
    return sum(plan.values())


def realtime(row):
    # La dérive entre les deux repères ne doit pas atteindre une période.
    return (row["frames"] == 200 and row["late_frames"] == 0
            and abs(175 / row["fps_10_185"] - 7) < 0.04)


def complete(row):
    return (not row.get("incomplete") and row["frames"] == row["unlocked"] == 200
            and row["lost_pictures"] == 0)


def compare(records, name, foreground=False):
    suffix = "-visible" if foreground else ""
    variant = "reserve" if "2160" in name else "mach" + suffix
    if foreground and name == "265-1080.mp4":
        variant = "unitaire-visible"
    rust = records[name, variant, "paced"]
    vlc = records[name, "libVLC" + suffix, "paced"]
    def score(key):
        if any(r.get("incomplete") for r in vlc):
            return "     —"
        return f"{median(r[key] for r in vlc):6.2f}"
    print(f"{name:15} {len(rust):2}   "
          f"{median(r['cpu_10_185_s'] for r in rust):6.2f} {score('cpu_10_185_s')}   "
          f"{median(r['fps_10_185'] for r in rust):6.2f} {score('fps_10_185')}   "
          f"{sum(r['late_frames'] for r in rust):4}   "
          f"{sum(map(complete, vlc))}/{len(vlc)}")
    return all(map(realtime, rust))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("data", nargs="?", type=Path, default=ROOT / "tvos-chambre-16.jsonl")
    parser.add_argument("--exiger-25", action="store_true")
    args = parser.parse_args()
    try:
        records = read(args.data)
        failed = sum(bool(r.get("incomplete")) for group in records.values() for r in group)
        print(f"{validate(records)} relevés vérifiés, dont {failed} essais témoins incomplets")
        print("Campagne initiale sans activation en 720p et 1080p, au premier plan en 4K")
        print("Média            n    CPU R  CPU V     i/s R  i/s V   tard   rappels V")
        results = [compare(records, f) for f in sorted(FILMS, key=lambda x: (int(x[4:-4]), x))]
        print("Contrôle 720p et 1080p au premier plan, réglages retenus")
        front = [compare(records, f, True) for f in FILMS if "2160" not in f]
        extra = []
        for f in FILMS:
            if "1080" in f:
                series = records[f, "tampon-visible", "paced"]
                extra.extend(map(realtime, series))
                print(f"Réserve 1080p, {f} — {sum(map(realtime, series))}/{len(series)} à 25 i/s")
        last = records["265-1080.mp4", "hevc28-visible", "paced"]
        extra.extend(map(realtime, last))
        print(f"Réserve 28 images HEVC, 1080p — {sum(map(realtime, last))}/{len(last)} à 25 i/s")
        retained = records["265-1080.mp4", "hevc6-visible", "paced"]
        extra.extend(map(realtime, retained))
        print(f"Réserve 24 images, six lots HEVC, 1080p — {sum(map(realtime, retained))}/3 à 25 i/s")
        single = records["265-1080.mp4", "unitaire-visible", "paced"]
        extra.extend(map(realtime, single))
        print(f"Livraison unitaire HEVC, 1080p — {sum(map(realtime, single))}/3 à 25 i/s")
        if args.exiger_25 and not all(results + front + extra):
            raise SystemExit(1)
    except ValueError as error:
        parser.error(str(error))
