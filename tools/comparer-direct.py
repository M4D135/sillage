#!/usr/bin/env python3
"""Comparer les relevés de direct-audio.py. Le temps de départ est propre à chaque horloge."""
import json
import sys
from pathlib import Path


def phase_60(playback, target_ppm):
    """Variation de retard dans la dernière minute de relevés, indépendante du servo."""
    trace = playback.get("trace") or []
    if not trace or target_ppm is None:
        return None, None
    b = trace[-1]
    a = next(t for t in trace if t["dac_us"] >= b["dac_us"] - 60_000_000)
    ddac = b["dac_us"] - a["dac_us"]
    dmed = b["media_us"] - a["media_us"]
    if ddac <= 0:
        return None, None
    # Une source à +120 ppm livre 1 000 120 µs de média en 1 000 000 µs locales.
    retard = ddac * (1 + target_ppm / 1e6) - dmed
    return round(retard), round(retard / ddac * 1e6, 1)


def row(name, report):
    p = report["playback"]
    late = report.get("late_wakes_us")
    wakes = None if late is None else len(late)
    late_max = max((value for _, value in late or []), default=None)
    phase, slope = phase_60(p, report.get("target_ppm"))
    return [name, report.get("target_ppm"), wakes, late_max, p.get("max_loop_us"),
            p.get("first_skip_us"), p.get("first_skip_loop_us"), p.get("underruns"),
            p.get("video_empty_episodes"), p.get("loop_gaps_40ms"), p.get("max_stamp_age_us"),
            phase, slope, p.get("skipped")]


def test():
    for ppm in (-180, 0, 120):
        p = {"trace": [{"dac_us": 0, "media_us": 0},
                       {"dac_us": 60_000_000, "media_us": 60_000_000+60*ppm}]}
        assert phase_60(p, ppm) == (0, 0)
        p["trace"][-1]["media_us"] += 10_000
        assert phase_60(p, ppm) == (-10_000, -166.7)
    assert phase_60({}, 120) == (None, None)
    assert row("ancien", {"playback": {}})[2:5] == [None, None, None]
    r = {"playback": {}, "late_wakes_us": [[10, 55_000], [30, 25_000]]}
    assert row("essai", r)[2:5] == [2, 55_000, None]


def main(paths):
    print("| Relevé | Cible ppm | Réveils source | Retard source max | Boucle max | Premier saut PTS | Boucle au saut | Tampon audio vide | Attentes vidéo | Boucles ≥ 40 ms | Âge audio max | Variation retard | Dérive résiduelle ppm | Sauts |")
    print("|---|" + "---:|" * 13)
    for path in map(Path, paths):
        values = row(path.name, json.loads(path.read_text()))
        print("| " + " | ".join("—" if v is None else str(v) for v in values) + " |")
    print()
    print("Durées en µs. Les réveils source comptent les retards relevés à partir de 20 ms, "
          "hors rattrapage des pauses injectées. Un tiret indique une valeur indisponible ou sans objet. "
          "La variation du retard se mesure entre le premier et le dernier point disponibles "
          "dans les 60 dernières secondes de la trace. Une valeur positive indique que le retard augmente.")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit("usage: comparer-direct.py rapport1.json [rapport2.json ...]")
    test()
    main(sys.argv[1:])
