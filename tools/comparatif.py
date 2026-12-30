"""Rapport autonome, après validation des fichiers bruts par bilan et bilan_av."""
from collections import defaultdict
import json
from pathlib import Path
from statistics import median

mesures = Path(__file__).resolve().parents[1] / "mesures"
print("""<!doctype html><html lang="fr"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Sillage et libVLC • Comparatif CPU</title>
<style>
*{box-sizing:border-box}body{max-width:970px;margin:auto;padding:3vw;background:#f6f7f5;
color:#152435;font:16px/1.45 system-ui;font-variant-numeric:tabular-nums}
h1,h2,h3,p{margin:.5em 0}h1{font-size:clamp(28px,5vw,47px);letter-spacing:-.04em}
h2{margin-top:1.55em}article{padding:1em 1.2em;margin:1em 0;background:white;
border:1px solid #dfe5e7;border-radius:12px;break-inside:avoid}
nav a{display:inline-block;margin:.5em 1em .2em 0;color:#006554}
.small,summary{font-size:.87rem;color:#42546a}summary{cursor:pointer}
.line{display:grid;grid-template-columns: minmax(78px,17%) 1fr 106px;gap:10px;
align-items:center;margin:.55em 0}.meter{height:12px;border-radius:3px;background:#eef0f4}
i{display:block;height:100%;border-radius:3px}.vlc{background:#d36b1c}.rust{background:#098573}
.old{background:#93a5b6}.ok{color:#006554}.loss{color:#a6361e}strong{text-align:right}
details{border-top:1px solid #e6eaee;padding:.45em 0;overflow:auto}
table{width:100%;white-space:nowrap;font-size:.86rem}th,td{text-align:right;padding:.22em .4em}
th:first-child,td:first-child{text-align:left}td{border-top:1px solid #eee}
@media(max-width:570px){article{padding:.75em}.line{grid-template-columns:75px 1fr 93px;font-size:.88rem}}
@media print{body{padding:0}i{print-color-adjust:exact}nav{display:none}}
</style>
<header><div class="small">MACBOOK AIR M5　 /　 ARM64　 /　 29 DÉCEMBRE 2026</div>
<h1>Sillage Rust et libVLC 3.0.24</h1>
<p>Temps CPU médian pendant la lecture stabilisée. Une barre courte indique une consommation plus faible.
Chaque ligne regroupe trois lectures à vitesse normale, après chauffe. Le gain compare les deux médianes.</p>
<nav><a href="#films">Images filmées · 0.15</a><a href="#mires">Mires · 0.14</a><a href="#methode">Méthode</a></nav></header>""")


def fr(n, digits=2):
    return f"{n:.{digits}f}".replace(".", ",")


def result(v, av):
    path = mesures / (("fenetre-" if av else "perf-") + str(v) + ".jsonl")
    data = defaultdict(dict)
    for line in path.read_text().splitlines():
        r = json.loads(line)
        if r["trial"]:
            key = (r["player"], r["trial"])
            assert key not in data[r["media"]]
            data[r["media"]][key] = r
    readers = [("libVLC", "libVLC*", "vlc"), ("Sillage", f"Rust 0.{v}", "rust")]
    if not av:
        readers.append((f"Sillage{v-1}", f"Rust 0.{v-1}", "old"))
    cpu = "cpu_s" if av else "cpu_10_185_s"
    cases = []
    for media, records in sorted(data.items(), key=lambda p: (int(p[0][4:-4]), p[0])):
        assert len(records) == 3 * len(readers)
        assert len({r["sha256"] for r in records.values()}) == 1
        series = [[records[player, t] for t in (1, 2, 3)] for player, _, _ in readers]
        values = [median(r[cpu] for r in s) for s in series]
        wins = sum(r[cpu] < b[cpu] for r, b in zip(series[1], series[0]))
        cases.append((media, series, values, wins))
    assert len(cases) == 4
    peak = max(max(row[2]) for row in cases)
    mode = "Fenêtre et son" if av else "En mémoire"
    wins = sum(c[3] for c in cases)
    rust = [r for c in cases for r in c[1][1]]
    frames = sum(r["frames"] for r in rust)
    print(f'<article><h3>{mode} · Rust gagne {wins}/12 passages CPU</h3>')
    print(f'<p class="small">{frames:,} / 2 400 images Rust · Retard maximal {fr(max(r["max_late_us"] for r in rust)/1000)} ms'.replace(",", " ", 1))
    if av:
        print(f' · {sum(r["underruns"] for r in rust)} sous-alimentation(s) audio')
    print("</p>")
    for media, series, values, wins in cases:
        codec, height = media[:-4].split("-")
        gain = 100 * (1 - values[1] / values[0])
        color = "ok" if gain > 0 else "loss"
        direction = "de moins" if gain > 0 else "de plus" if gain < 0 else "d’écart"
        title = "HEVC" if codec == "265" else "H.264"
        size = "4K UHD" if height == "2160" else height + "p"
        print(f'<h3>{title} {size}　<span class="{color}">{fr(abs(gain), 1)} % {direction}</span></h3>')
        for (_, name, css), n in zip(readers, values):
            print(f'<div class="line">{name}<div class="meter"><i class="{css}" style="width:{100*n/peak:.4f}%"></i></div><strong>{fr(n)} s</strong></div>')
        print(f'<details><summary>Rust gagne {wins}/3 passages · Voir les relevés</summary>')
        print('<table><tr><th>Lecteur</th><th>Tour 1 (s)</th><th>Tour 2 (s)</th><th>Tour 3 (s)</th><th>Pic RSS médian (Mio)</th></tr>')
        for (_, name, _), runs in zip(readers, series):
            print(f'<tr><td>{name}</td>', *(f'<td>{fr(r[cpu])}</td>' for r in runs),
                  f'<td>{fr(median(r["rss_bytes"] for r in runs)/2**20, 1)}</td></tr>')
        print("</table></details>")
    print(f'<div class="small">Relevés · {path.name}</div></article>')


for version, anchor, title in ((15, "films", "Images filmées"), (14, "mires", "Mires synthétiques")):
    print(f'<h2 id="{anchor}">{title} · Sillage 0.{version}</h2>')
    for sound in (False, True):
        result(version, sound)
print("""<footer id="methode"><h2>Comment lire les chiffres</h2>
<p>* Le témoin est le moteur officiel libVLC piloté par le banc de test. Les deux lecteurs décodent par logiciel.
Chaque vidéo dure 8 s, à 25 images/s. Le CPU cumule les fils du processus, hors coût du compositeur système.
Il est relevé de l’image 10 à l’image 185 en mémoire et de 0,6 à 7,4 s avec fenêtre et son.
Une égalité ne vaut pas victoire. Les deux séries ont été mesurées séparément.</p>
<p>Les quatre fichiers filmés reprennent le même montage de deux plans. Piste de test AAC synthétique en fenêtre.
Les compteurs mesurent la remise au système, sans mesure optique de l’écran.
Ce test ne couvre ni le décodage matériel ni toutes les fonctions de VLC.</p>
<p class="small">Images adaptées de <a href="https://commons.wikimedia.org/wiki/File:Aerial_view_of_snowy_landscape.webm">Mecha.Me · CC0</a>
et <a href="https://commons.wikimedia.org/wiki/File:Chicago_Day_and_Night.webm">eli noto</a> ·
<a href="https://creativecommons.org/licenses/by/3.0/">CC BY 3.0</a>.
Extraits, montage, changement de cadence, réduction en 1080p et réencodage.</p></footer></html>""")
