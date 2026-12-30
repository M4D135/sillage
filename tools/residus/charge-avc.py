"""Comparer deux exécutables chambre sur le film AVC UHD à cadence réelle.

Les deux versions reçoivent la même concurrence de décodage. Le binaire
témoin sert à toutes les tâches de fond, même quand on mesure le candidat.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import subprocess
from threading import Barrier, Event


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def play(exe, movie, mode):
    raw = subprocess.check_output([exe, movie, mode], text=True)
    stats = json.loads(raw.splitlines()[-1].removeprefix("SILLAGE "))
    if stats["frames"] != 200 or stats["pts_crc32"] != "8e483309":
        raise RuntimeError(f"Les 200 PTS sont requis pour {movie.name}")
    return stats


def compare(before, after, folder, count):
    reports = Path(__file__).resolve().parents[2] / "mesures"
    expected = json.loads((reports / "pixels-film-15.json").read_text())
    muxed = json.loads((reports / "film-av-15.json").read_text())
    hd, uhd = (folder / "video" / f"264-{size}.mp4" for size in (1080, 2160))
    for clip in (hd, uhd):
        if digest(clip) != expected[clip.name]["sha256"]:
            raise ValueError(f"Film inattendu {clip.name}")
    # Le mode de contrôle intégral de chambre exige la version avec son.
    av = folder / "son" / uhd.name
    if digest(av) != muxed[av.name]:
        raise ValueError(f"Film inattendu {av.name}")
    warm = [play(player, av, "verify") for player in (before, after)]
    if any(w["rgb_crc32"] != expected[uhd.name]["apres"]["rgb_crc32"] for w in warm):
        raise RuntimeError("Les sorties RVB diffèrent")

    ready = Barrier(count + 1)
    stop = Event()
    loops = [0] * count

    def background(index):
        try:
            while not stop.is_set():
                play(before, hd, "speed")
                loops[index] += 1
                if loops[index] == 1:
                    ready.wait()
        except BaseException:
            ready.abort()
            stop.set()
            raise

    with ThreadPoolExecutor(max_workers=max(1, count)) as pool:
        jobs = [pool.submit(background, i) for i in range(count)]
        try:
            ready.wait()
            for trial, tag in enumerate("ABBA", 1):
                player = before if tag == "A" else after
                base = loops.copy()
                load = round(os.getloadavg()[0], 2)
                r = play(player, uhd, "paced")
                completed = [a - b for a, b in zip(loops, base)]
                if stop.is_set() or any(n == 0 for n in completed):
                    raise RuntimeError("Décodage de fond incomplet")
                r.update(trial=trial, version=tag, executable=digest(player),
                         sha256=expected[uhd.name]["sha256"], load_start=load,
                         load_end=round(os.getloadavg()[0], 2),
                         background_passes=completed, verified_rgb_crc32=warm[0]["rgb_crc32"])
                print(json.dumps(r), flush=True)
        finally:
            stop.set()
            ready.abort()
            for job in jobs:
                job.result()


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("before", type=Path)
    args.add_argument("after", type=Path)
    args.add_argument("folder", type=Path)
    args.add_argument("--workers", type=int, default=2, choices=range(11))
    options = args.parse_args()
    compare(options.before.resolve(), options.after.resolve(), options.folder, options.workers)
