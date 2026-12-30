"""Lecture des sondes. PTS en µs, origine locale à la première remise observée."""
import json
from pathlib import Path
import sys
from statistics import median

PERIOD = 40_000
COUNT = 200


def require(ok, message):
    if not ok:
        raise ValueError(message)


def stats(events):
    seen = set()
    delays, drift = [], []
    repeated = backwards = 0
    last = -1
    for i, t, due in events:
        require(0 <= i < COUNT and t >= last, "Image ou heure invalide")
        last = t
        if i in seen:
            repeated += 1
            continue
        if seen and i < max(seen):
            backwards += 1
        seen.add(i)
        delays.append(max(0, t - due))
        drift.append(t - (i - events[0][0]) * PERIOD)
    require(seen and events[0][1] == 0, "Aucune origine")
    return dict(unique=len(seen), missing=sorted(set(range(COUNT))-seen), repeats=repeated,
                backwards=backwards, late=sum(d >= PERIOD for d in delays),
                max_us=max(delays), median_us=median(delays), p95_us=percentile(delays, 95),
                **fixed_stats(drift))


def fixed_stats(drift):
    # Le maximum positif de la série 23 reste inchangé. Mesurer aussi
    # les écarts dans les deux sens, sans annuler une avance par un retard.
    absolute = list(map(abs, drift))
    return dict(fixed_max_us=max(drift), fixed_late=sum(t >= PERIOD for t in drift),
                fixed_early=sum(t <= -PERIOD for t in drift),
                fixed_abs_median_us=median(absolute), fixed_abs_p95_us=percentile(absolute, 95),
                fixed_abs_max_us=max(absolute))


def percentile(items, p):
    return sorted(items)[(len(items)*p+99)//100 - 1]


def decode(meta, lines, index):
    rust, av = meta["player"] == "Rust", meta["mode"] == "son"
    h = int(meta["media"].split("-")[1].split(".")[0])
    pending = None
    stamps, samples, rates, endpoints, windows, ends = [], [], [], [], [], []
    for line in lines:
        if not line.strip():
            continue
        key, *z = line.split()
        if key == "@i":
            require(not rust and pending is None and z[1] in index, f"Empreinte invalide {z}")
            require(z[2:] == ["I420", str(h*16//9), str(h)], "Format inattendu")
            pending = (index[z[1]][0], int(z[0]))
        elif key in ("@v", "@m"):
            require(not rust and pending is not None, "Sortie sans image")
            i, due = pending
            require(key == ("@v" if av else "@m"), "Sortie incorrecte")
            if av:
                require(due == int(z[0]) and int(z[1]) <= int(z[2]), "Date de sortie incorrecte")
            stamps.append((i, int(z[int(av)]), due))
            pending = None
        elif key == "@s":
            pts, due, at = map(int, z)
            require(rust and pts % PERIOD == 0, "PTS invalide")
            stamps.append((pts//PERIOD, at, due))
        elif key == "@a":
            samples.append(int(z[1]))
        elif key == "@hz":
            rates.append(list(map(int, z)))
        elif key == "@out":
            endpoints.append(z)
        elif key == "window":
            windows.append(list(map(int, z)))
        elif key == "fin":
            ends.append(list(map(int, z)))
    require(pending is None and stamps and len(ends) == 1, "Trace incomplète")
    origin = stamps[0][1]
    events = [[i, t-origin, due-origin] for i, t, due in stamps]
    result = dict(meta, **stats(events), events=events)
    end, = ends
    if av:
        require(windows == [[1920, 1080]], "Fenêtre différente")
        if rust:
            frames, skipped, _, count, hz, gaps, lost, mute, cancel, _, draws, shared = end
            require(frames == draws == len(events) and frames + skipped == COUNT, "Rendu incohérent")
            require(mute == cancel == 0, "Lecture interrompue")
            result.update(hz=hz, audio_frames=count, audio_alerts=gaps, lost_stamps=lost,
                          declared_video_losses=skipped, shared=shared)
        else:
            frames, _, losses, _, played, gaps, visible, mute, _ = end
            require(visible == 1 and mute == 0 and samples and rates == [[48000, 2]], "Sortie audio invalide")
            require(endpoints == [["caopengllayer", "I420"]], "Sortie macOS absente")
            result.update(hz=rates[0][0], audio_frames=sum(samples), audio_alerts=gaps,
                          declared_video_losses=losses, displayed_counter=frames,
                          audio_blocks=len(samples), played_counter=played)
        require(result["hz"] == 48000, "Fréquence inattendue")
    else:
        require(len(events) == end[0] == end[1] and not samples, "Compteur mémoire invalide")
    return result


def group(items):
    delays, drift = [], []
    for r in items:
        seen = set()
        for i, at, due in r['events']:
            if i not in seen:
                seen.add(i)
                drift.append(at - (i - r["events"][0][0]) * PERIOD)
                delays.append(max(0, at-due))
    return dict(n=len(items), count=len(delays), missing=COUNT*len(items)-len(delays),
                repeats=sum(r["repeats"] for r in items), late=sum(d >= PERIOD for d in delays),
                median_us=median(delays), p95_us=percentile(delays, 95), max_us=max(delays),
                **fixed_stats(drift))


def collect(folder, partial=False, *, memory_only=False):
    modes = ("video",) if memory_only else ("son", "video")
    ref = {r["media"]: r["images"] for r in map(json.loads, (folder/"frames.jsonl").read_text().splitlines())}
    rows = []
    for f in sorted(folder.glob("*-*-*-*-*.json")):
        m = json.loads(f.read_text())
        if memory_only and m["mode"] == "son":
            continue
        rows.append(decode(m, f.with_suffix(".log").read_text().splitlines(), ref[m["media"]]))
    if not partial:
        require(len(rows) == 24 * len(modes) and len(ref) == 4, "Campagne incomplète")
        for mode in modes:
            for name in ref:
                for n in range(1, 4):
                    pair = [r for r in rows if (r["mode"], r["media"], r["trial"]) == (mode, name, n)]
                    require(sorted(r["player"] for r in pair) == ["Rust", "VLC"] and
                            len({r["sha256"] for r in pair}) == 1, "Duel non apparié")
    return rows


if __name__ == "__main__":
    partial = "--suivi" in sys.argv
    for item in collect(Path(sys.argv[1]), partial, memory_only="--memoire" in sys.argv):
        if partial:
            print(item["mode"], item["media"][:8], item["trial"], item["player"],
                  item["unique"], item["repeats"], item["late"], item["max_us"], item.get("audio_frames"))
        else:
            print(json.dumps(item, separators=(",", ":")))
