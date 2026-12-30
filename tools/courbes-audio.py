"""Écart audio contre la cadence imposée au producteur. La pente estimée n’intervient pas."""
import json
from pathlib import Path
import sys
from xml.sax.saxutils import escape


def label(x, y, text, size=16, color="#183448", anchor="start", weight=400):
    print(f'<text x="{x}" y="{y}" text-anchor="{anchor}" font-size="{size}" '
          f'font-weight="{weight}" fill="{color}">{escape(text)}</text>')


def signed(value):
    return f"{value:+.2f}".replace(".", ",").replace("-", "−")


def panel(run, mid):
    target = run["target_ppm"]
    duration = run["seconds"]
    points = [(p["dac_us"]/1e6, (p["dac_us"]*(1+target/1e6)-p["media_us"])/1000, p["locked"])
              for p in run["playback"]["trace"]]
    scale = max(12, int(max(abs(d) for t,d,k in points)) + 1)
    color = "#006c68" if target > 0 else "#3052a0"
    x = lambda t: 120+896*t/duration
    label(45, mid-104, f"{duration//60} min   ·   {target:+d} ppm", 21, color, weight=700)
    label(1016, mid-104, f"Dernier relevé à {points[-1][0]:.0f} s     {signed(points[-1][1])} ms", 17,
          color, "end", 600)
    if run["load_frames"]:
        a = duration//2
        b = a + run["load_target_s"]
        print(f'<rect x="{x(a)}" y="{mid-78}" width="{x(b)-x(a)}" height="156" fill="#e0eaf8"/>')
    if "pcr_gap_s" in run:
        a,b = run["pcr_gap_s"]
        print(f'<rect x="{x(a)}" y="{mid-78}" width="{x(b)-x(a)}" height="156" fill="#ffddba"/>')
    for minute in range(duration//60+1):
        col = x(minute*60)
        print(f'<path d="M{col} {mid-78}v156" stroke="#d7dee2"/>')
        label(col,mid+99,f"{minute} min",15,anchor="middle")
    for sign in (-1,0,1):
        y = mid-78*sign
        label(99,y+5,f"{scale*sign:+d} ms" if sign else "0",15,anchor="end")
        stroke = "#71869b" if sign==0 else "#d7dee2"
        print(f'<path d="M120 {y}H1016" stroke="{stroke}"/>')
    curve = [(x(t),mid-d*78/scale) for t,d,locked in points]
    xy = " ".join(f"{a:.2f},{b:.2f}" for a,b in curve)
    print(f'<polyline points="{xy}" stroke="{color}" stroke-width="2.8" fill="none"/>')
    for (a,b),(t,d,locked) in zip(curve,points):
        fill = color if locked else "#ffffff"
        print(f'<circle cx="{a:.2f}" cy="{b:.2f}" r="3.1" stroke="{color}" fill="{fill}" '
              f'stroke-width="1.7"><title>{t:.1f} s, {signed(d)} ms</title></circle>')


runs = [json.loads(Path(f).read_text()) for f in sys.argv[1:]]
height = 215+265*len(runs)
print(f'<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="{height}" '
      f'viewBox="0 0 1080 {height}" font-family="Helvetica, Arial, sans-serif">')
print('<title>Écart du curseur audio à la cadence imposée au producteur</title>')
print(f'<rect width="1080" height="{height}" fill="white"/>')
label(45,50,"Écart audio par rapport à la source synthétique",32,weight=700)
label(45,84,"Un écart positif indique un retard du contenu audio. Le premier bloc joué fixe l’origine de chaque mesure.",17)
for n,run in enumerate(runs):
    panel(run,233+265*n)
label(45,height-57,"Points pleins quand la correction PCR est active. Chaque mesure utilise la date de sortie annoncée par CoreAudio.")
label(45,height-28,"La bande bleue indique la charge des trois décodeurs. La bande orange indique le retrait des PCR à la source.")
print("</svg>")
