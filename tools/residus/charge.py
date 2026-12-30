"""Rejouer le HEVC 1080p à vitesse réelle avec dix décodages logiciels concurrents."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import hashlib
import json
import os
import subprocess
import sys
import threading
import time

lab, mires, before, after = map(Path, sys.argv[1:])
movie = mires / "265-1080.mp4"
worker = lab / "265-0.14-M5"
stream = lab / "265-1080.hevc"
root = Path(__file__).resolve().parents[2]
ref = json.loads((root / "mesures/pixels-09.json").read_text())[movie.name]
sha = hashlib.sha256(movie.read_bytes()).hexdigest()
if sha != ref["sha256"]:
    raise ValueError("Mire HEVC inattendue")

stop = threading.Event()
ready = threading.Barrier(11)
counts = [0] * 10
env = dict(os.environ, SILLAGE_LAB_THREADS="1")


def background(index):
    try:
        # Toutes les tâches doivent avoir effectué un décodage complet avant le banc.
        while not stop.is_set():
            result = subprocess.check_output([worker, stream], env=env)
            if result != b"200 00000000\n":
                raise ValueError("Décodage concurrent incomplet")
            counts[index] += 1
            if counts[index] == 1:
                ready.wait()
    except BaseException:
        ready.abort()
        stop.set()
        raise


def present(trial, version, player):
    start = os.getloadavg()[0]
    completed = counts.copy()
    t = time.monotonic()
    report = subprocess.check_output([player, movie, "1080", "1"], text=True)
    wall = time.monotonic() - t
    elapsed = [a - b for a, b in zip(counts, completed)]
    if min(elapsed) < 1 or stop.is_set():
        raise ValueError("Charge concurrente incomplète")
    events = {line.split()[0]: list(map(int, line.split()[1:])) for line in report.splitlines()}
    if events["fin"] != [200, 200, 200]:
        raise ValueError("Restitution incomplète")
    late, worst = events["retards"]
    if (late > 0) != (worst >= 40000):
        raise ValueError("Retard incohérent")
    print(json.dumps(dict(trial=trial, version=version, sha256=sha, rate=1,
                          executable=hashlib.sha256(player.read_bytes()).hexdigest(),
                          frames=events["fin"][0], first_us=events["1"][0],
                          fps=round(175e6 / (events["185"][0] - events["10"][0]), 3),
                          late_frames=late, max_late_us=worst, wall_s=round(wall, 4),
                          load_start=round(start, 2), load_end=round(os.getloadavg()[0], 2),
                          background_passes=elapsed)), flush=True)


with ThreadPoolExecutor(max_workers=10) as pool:
    jobs = [pool.submit(background, i) for i in range(10)]
    try:
        ready.wait()
        players = [("0.13", before), ("0.14", after)]
        for trial, pair in enumerate(players + players[::-1], 1):
            present(trial, *pair)
    finally:
        stop.set()
        ready.abort()
        for job in jobs:
            job.result()
