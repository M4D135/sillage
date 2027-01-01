"""Recalculer les quatre duels de chaque machine dans le README."""
import argparse
import json
from pathlib import Path

FILMS = {
    "264-1080": "H.264 1080p",
    "264-2160": "H.264 4K",
    "265-1080": "HEVC 1080p",
    "265-2160": "HEVC 4K",
}
START = "<!-- duels-dock -->"
END = "<!-- fin-duels-dock -->"


def seconds(value):
    return f"{value:.2f} s".replace(".", ",")


def difference(value):
    return f"{value:+.1f} %".replace(".", ",").replace("-", "−") if value else "0,0 %"


def result(values):
    s1, v1, v2, s2 = values["cpu_s"]
    s, v = s1 + s2, v1 + v2
    lost = values["pertes"]
    a, b = lost[0] + lost[3], lost[1] + lost[2]
    delta = values["ecart_pct"]
    # Each time is printed to 0.01 s. The player computes the percentage
    # before rounding these times and writes it to 0.1 percentage points.
    if len(lost) != 4 or any(type(n) is not int or n < 0 for n in lost):
        raise ValueError("Compteurs de pertes invalides")
    if min(s1, s2, v1, v2) <= 0 or v <= 0.01:
        raise ValueError("Durées CPU invalides")
    if not (100 * ((s - 0.01) / (v + 0.01) - 1) - 0.051 <= delta
            <= 100 * ((s + 0.01) / (v - 0.01) - 1) + 0.051):
        raise ValueError("Écart incohérent avec les durées CPU")
    if a or b:
        verdict = "🔴 Pertes"
    elif delta == 0:
        verdict = "🟠 Égalité"
    elif delta > 0:
        verdict = "🔴 VLC"
    else:
        verdict = "🟢 Vibe Lib"
    return f"{seconds(s)} | {seconds(v)} | {difference(delta)} | {a} / {b} | {verdict}"


def tables(data):
    lines = []
    for machine in data["machines"]:
        modes = [("", machine)]
        if "logiciel" in machine:
            modes = [("Auto", machine), ("Logiciel", machine["logiciel"])]
        heading = machine["nom"]
        descriptions = []
        rows = []
        for mode, trial in modes:
            series = trial["films"]
            if set(series) != set(FILMS):
                raise ValueError("Quatre vidéos requises pour chaque mode")
            wins = sum("🟢" in result(row) for row in series.values())
            heading += f" · {mode + ' ' if mode else ''}{wins}/4"
            descriptions.append(trial["conditions"])
            for key, title in FILMS.items():
                label = f"{mode} · {title}" if mode else title
                rows.append(f"| {label} | {result(series[key])} |")
        lines.extend([
            f"### {heading}", "",
            " ".join(descriptions), "",
            "| Vidéo | CPU Vibe Lib | CPU VLC | Écart CPU | Pertes Vibe Lib / VLC | Verdict |",
            "| --- | ---: | ---: | ---: | ---: | --- |",
            *rows,
        ])
        lines.append("")
        if "complement" in machine:
            lines.extend([machine["complement"], ""])
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    base = Path(__file__).resolve().parents[1]
    path = base / "README.md"
    data = json.loads((base / "mesures/duels-dock.json").read_text(encoding="utf-8"))
    before = path.read_text(encoding="utf-8")
    top, rest = before.split(START)
    _, bottom = rest.split(END)
    after = top + START + "\n\n" + tables(data) + "\n" + END + bottom
    if args.check:
        if before != after:
            raise SystemExit("Les tableaux de Dock diffèrent des mesures.")
    else:
        path.write_text(after, encoding="utf-8")


if __name__ == "__main__":
    main()
