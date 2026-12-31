"""Contrôle des 12 paires Windows en mémoire avec l'analyseur commun."""

import json
from pathlib import Path
import sys

from analyser import decode, require


def analyse(frames, traces):
    ref = {r["media"]: r for r in map(json.loads, frames)}
    require(len(ref) == 4, "Quatre index attendus")
    pending = {(f, t, p) for f in ref for t in (1, 2, 3) for p in ("Rust", "VLC")}
    rows = []
    for m in map(json.loads, traces):
        key = m["media"], m["trial"], m["player"]
        require(key in pending and m["mode"] == "video", "Passage en double ou inconnu")
        pending.remove(key)
        film = ref[m["media"]]
        index = film["images"]
        require(film["sha256"] == m["sha256"], "Film différent de la référence")
        require(sorted(x[0] for x in index.values()) == list(range(200)), "Index incomplet")
        lines = m.pop("lines")
        row = decode(m, lines, index)
        if m["player"] == "VLC":
            waits = [line.split() for line in lines if line.startswith("drain ")]
            require(len(waits) == 1, "Signal de fin absent ou répété")
            at_end, after = map(int, waits[0][1:])
            require(0 <= at_end <= after <= len(row["events"]), "Fin incohérente")
            row.update(frames_at_end=at_end, frames_after_wait=after)
        rows.append(row)
    require(not pending, "Campagne incomplète")
    return rows


if __name__ == "__main__":
    with (
        Path(sys.argv[1]).open(encoding="utf-8-sig") as frames,
        Path(sys.argv[2]).open(encoding="utf-8-sig") as traces,
    ):
        for row in analyse(frames, traces):
            print(json.dumps(row, separators=(",", ":")))
