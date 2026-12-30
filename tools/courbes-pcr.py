"""Comparer les erreurs d'horloge mesurées pendant le banc de cinq minutes."""
import json
import sys
from pathlib import Path

run = json.loads(Path(sys.argv[1]).read_text())
target = 25
trace = run["progression"] + [run["reception"]]
if "source" in run:
    assert run["source"]["media_s"] == 300
    assert abs(run["source"]["clock"]["drift_ppm"] - target) < .01
panels = [("Pente brute cumulée", "drift_ppm", "#a14b1d"),
          ("Médiane des pentes sur quatre minutes", "robust_ppm", "#007669")]
if "envelope_ppm" in trace[-1]:
    panels.append(("Enveloppe sur quatre minutes", "envelope_ppm", "#3852ab"))
height = 180+245*len(panels)


def label(x, y, value, size=17, color="#19314e", anchor="start", bold=400):
    print(f'<text x="{x}" y="{y}" text-anchor="{anchor}" font-size="{size}" '
          f'font-weight="{bold}" fill="{color}">{value}</text>')


def signed(value):
    return f"{value:+.2f}".replace(".", ",").replace("-", "−")


print(f'''<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="{height}"
 viewBox="0 0 1080 {height}" font-family="Helvetica, Arial, sans-serif">
<title>Écart de mesure PCR pendant cinq minutes, en parties par million</title>
<rect width="1080" height="{height}" fill="#ffffff"/>''')
label(50, 48, "Dérive PCR sur cinq minutes de transport MPEG-TS", 31, bold=700)
label(50, 83, "Écart à la cible de +25 ppm à la réception sur le Mac. Chaque échelle verticale est ajustée au maximum observé.", 17)
for index, (name,key,color) in enumerate(panels):
    y = 232 + index*245
    points = [(r["receipt_ns"]/1e9, r[key]-target) for r in trace if r[key] is not None]
    peak = max(abs(error) for _,error in points)
    cap = next(m * 10**k for k in range(-1, 10) for m in (1, 2, 5) if m * 10**k >= peak)
    label(50, y-101, name, 21, color, bold=700)
    label(1020, y-101, f"Écart final  {signed(points[-1][1])} ppm", 19, color, "end", 600)
    for t in (60, 120, 180, 240, 300):
        x = 120 + 3*t
        print(f'<path d="M{x} {y-78}v156" stroke="#e1e9f1"/>')
    for sign in (-1, 0, 1):
        row = y-sign*78
        label(101, row+6, f"{sign*cap:+g}".replace(".", ",") if sign else "0", 17, anchor="end")
        stroke = "#63788f" if not sign else "#e1e9f1"
        print(f'<path d="M120 {row}H1020" stroke="{stroke}"/>')
    xy = [(120+3*sec,y-78*err/cap) for sec,err in points]
    path = " ".join(f"{x:.2f},{v:.2f}" for x,v in xy)
    print(f'<polyline points="{path}" fill="none" stroke="{color}" stroke-width="3" stroke-linejoin="round"/>')
    for (x,v), (sec,err) in zip(xy,points):
        print(f'<circle cx="{x:.2f}" cy="{v:.2f}" r="3.3" fill="{color}">'
              f'<title>{sec:.1f} s, écart de {signed(err)} ppm</title></circle>')
for minute in range(6):
    label(120 + 180*minute, height-83, f"{minute} min", 17, anchor="middle")
label(50, height-33, "Chaque point représente un relevé du moniteur. Aucune pente n’est publiée avant une minute.", 17)
print("</svg>")
