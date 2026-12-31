"""Recalcul des duels Windows génériques ou de la compilation x86-64-v3."""

import argparse
from statistics import median

from analyser import require
from bilan import fr, read, report

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--v3", action="store_true", help="Vérifier la série x86-64-v3")
v3 = parser.parse_args().v3
series = "v3-16" if v3 else "16"
if v3:
    bench = read("windows", "perf", series)
    require(len(bench) == 32, "Série Windows incomplète")
    for row in bench:
        require(row["vlc_version"].replace(",", ".").startswith("3.0.21."), "Version de VLC")
    for i in range(0, len(bench), 2):
        a, b = bench[i:i + 2]
        n = i // 2 % 4
        order = ["Sillage", "libVLC"]
        require([a["player"], b["player"]] == (order[::-1] if n % 2 else order),
                "Ordre des lecteurs")
        require(a["trial"] == b["trial"] == n and a["media"] == b["media"], "Duel non apparié")
report("windows", series, "3.0.21", windows=True)
if v3:
    for name in ("Sillage", "libVLC"):
        rows = [r for r in bench if r["trial"] and r["player"] == name]
        loads = [r["load_start_pct"] for r in rows if r.get("load_start_pct") is not None]
        require(all(0 <= load <= 100 for load in loads), "Charge initiale invalide")
        if loads:
            print(f"\n{name} · charge du PC avant lancement ({len(loads)}/12), médiane "
                  f"{fr(median(loads), 1)} %, extrêmes {fr(min(loads), 0)} à {fr(max(loads), 0)} %.")
