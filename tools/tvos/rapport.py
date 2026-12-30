"""Générer le comparatif local avec python3 tools/tvos/rapport.py > CHAMBRE.html."""
from html import escape
from statistics import median

import avc
import verifier as v

data = v.read(v.ROOT / "tvos-chambre-16.jsonl")
v.validate(data)
data.update(avc.series(avc.load("tvos-avc-17.jsonl")))
version = escape(data["264-720.mp4", "libVLC", "paced"][0]["version"])


def fr(value, places=2):
    return f"{value:.{places}f}".replace(".", ",")


def label(name):
    return ("H.264" if name.startswith("264") else "HEVC") + " · " + name[4:-4] + "p"


def med(rows, key):
    return median(r[key] for r in rows)


def bar(title, value, max_value, style, unit):
    print(f'<div class="bar"><span>{title}</span><div class="track">'
          f'<i class="{style}" style="width:{100 * value / max_value:.2f}%"></i></div>'
          f'<b>{fr(value)} {unit}</b></div>')


def duel(name, rust, vlc):
    if name == "265-1080.mp4" and rust == "mach-visible":
        rust = "unitaire-visible"
    if name == avc.SHORT and rust == "mach-visible":
        rust = "priorite-visible"
    if name == avc.UHD and rust == "reserve":
        rust = "fifo-visible"
    a = data[name, rust, "paced"]
    b = data[name, vlc, "paced"]
    ontime = sum(v.realtime(r) for r in a)
    n = len(a)
    ready = not any(r.get("incomplete") for r in b)
    print(f'<article><h3>{label(name)}</h3><p class="{"good" if ontime == n else "bad"}">'
          f'Sillage tient la cadence sur {ontime}/{n} passage{"s" if n > 1 else ""}</p>')
    for title, field, unit in (("Cadence · plus haut est préférable", "fps_10_185", "i/s"),
                               ("CPU · plus bas est préférable", "cpu_10_185_s", "s")):
        print(f'<h4>{title}</h4>')
        scale = max(med(a, field), med(b, field) if ready else 0, 25 if field.startswith("fps") else 0.1)
        bar("Sillage", med(a, field), scale, "rust", unit)
        if ready:
            bar("libVLC", med(b, field), scale, "vlc", unit)
        else:
            print('<div class="bar"><span>libVLC</span><span>Mesure incomplète</span><b>—</b></div>')
    print(f'<p>Retards Rust ≥ 40 ms &nbsp; <b>{sum(r["late_frames"] for r in a)} / {n * 200}</b><br>'
          f'Premier rappel Rust &nbsp; <b>{fr(med(a, "first_us") / 1000, 0)} ms</b></p>')
    if not all(map(v.complete, b)):
        counts = " · ".join(str(r["frames"]) for r in b)
        print(f'<p class="bad">Rappels libVLC sur 200 attendus &nbsp; <b>{counts}</b><br>'
              'Le CPU disponible est indicatif. Aucun duel validé sur cette série.</p>')
    print('<details><summary>Voir les mesures par passage</summary><div class="scroll"><table><thead><tr>'
          '<th>Lecteur</th><th>Essai</th><th>Rappels</th><th>i/s</th><th>CPU 10–185</th>'
          '<th>CPU total¹</th><th>RSS Mio</th></tr></thead><tbody>')
    for title, group in (("Rust", a), ("libVLC", b)):
        for r in group:
            if r.get("incomplete"):
                print(f'<tr><td>{title}</td><td>{r["trial"]}</td><td>{r["frames"]}</td>'
                      '<td colspan="4">Essai incomplet</td></tr>')
                continue
            print(f'<tr><td>{title}</td><td>{r["trial"]}</td><td>{r["frames"]}</td>'
                  f'<td>{fr(r["fps_10_185"])}</td><td>{fr(r["cpu_10_185_s"])} s</td>'
                  f'<td>{fr(r["cpu_s"])} s</td><td>{fr(r["rss_bytes"] / 2**20, 1)}</td></tr>')
    print('</tbody></table></div></details></article>')


print("""<!doctype html><html lang="fr"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Sillage sur Chambre · Comparatif de décodage</title>
<style>
*{box-sizing:border-box}body{max-width:1070px;margin:auto;padding:3vw;background:#f5f6f3;
color:#152435;font:16px/1.48 system-ui;font-variant-numeric:tabular-nums}
header{margin-bottom:2em}h1{font-size:clamp(31px,5vw,53px);letter-spacing:-.05em;line-height:1.04}
h1,h3,p{margin:.5em 0}h2{letter-spacing:-.03em;margin:1.7em 0 .45em}
h3{font-size:1.35rem}h4{font-size:.87rem;font-weight:600;margin:1.4em 0 .5em;color:#435368}
small{font-weight:600;color:#426054;letter-spacing:.08em}p{max-width:81ch}
a,summary,.good{color:#006554}a{margin-right:1em}.bad{color:#99311c}summary{cursor:pointer}
section{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(375px,100%),1fr));gap:15px}
article{min-width:0;background:#fff;border:1px solid #dfe5e7;border-radius:13px;
padding:.7em 1.15em 1.1em;break-inside:avoid}
.bar{display:grid;grid-template-columns:62px 1fr 83px;gap:8px;align-items:center;margin:.25em 0}
.track{height:12px;border-radius:4px;background:#eef0f4}i{display:block;height:100%;border-radius:4px}
.rust{background:#087e6e}.vlc{background:#d36b1c}.bar b{text-align:right}
details{margin-top:1em;border-top:1px solid #e6eaee;padding-top:.7em;font-size:.88rem}
.scroll{overflow:auto}table{width:100%;border-collapse:collapse;white-space:nowrap;margin-top:1em}
td,th{border-bottom:1px solid #dae1e2;padding:.4em .6em;text-align:right}td:first-child,th:first-child{text-align:left}
footer{padding:1em 0 3em;font-size:.91rem}nav{margin:1em 0}
@media print{body{padding:0;font-size:11px}nav{display:none}section{grid-template-columns:repeat(2,1fr)}}
</style><header><small>CHAMBRE &nbsp; / &nbsp; APPLE TV HD · A8 &nbsp; / &nbsp; 30 DÉCEMBRE 2026</small>
<h1>Sillage et libVLC sur Apple TV</h1>
<p>Deux plans filmés, huit secondes à 25 images/s. Les six contrôles de Sillage retrouvent les
empreintes des 1 200 images, les dates et le son de référence du Mac. La cadence est mesurée séparément.</p>
<p><b>25 images/s sur les douze passages 720p et 1080p au premier plan.</b>
En H.264 1080p, les deux essais de deux minutes livrent aussi leurs 6 000 images sans retard de 40 ms.
Les deux films 4K restent sous la cible. Le CPU H.264 1080p reste supérieur à celui de libVLC.</p>
<nav><a href="#continu">Deux minutes en H.264</a><a href="#hd">720p</a><a href="#fhd">1080p</a><a href="#uhd">4K</a>
<a href="#fond">Arrière-plan</a><a href="#mac">Mac M5</a><a href="#methode">Méthode</a></nav></header>
<h2 id="continu">Deux minutes de H.264 en 1080p</h2>
<p>Le même montage de huit secondes se répète quinze fois dans un seul MP4.
L’horloge ne redémarre jamais. La durée théorique entre la première et la dernière image est de 119,96 s.</p>
<div class="scroll"><table><thead><tr><th>Changement cumulé</th><th>Essai</th><th>Démarrage</th>
<th>Durée après démarrage</th><th>Images en retard</th><th>Écart maximal</th></tr></thead><tbody>""")
for variant, change in [("continu", "Réserve de 24 images"), ("actif", "Maintien en activité"),
                        ("amorcage", "Délai de préparation étendu"), ("priorite", "Priorité de présentation")]:
    for r in data[avc.LONG, variant + "-visible", "paced"]:
        first = r["first_us"] / 1e6
        style = "bad" if r["late_frames"] else "good"
        print(f'<tr><td>{change}</td><td>{r["trial"]}</td><td>{fr(first)} s</td>'
              f'<td>{fr(r["wall_s"] - first, 3)} s</td><td class="{style}">{r["late_frames"]} / 3 000</td>'
              f'<td>{fr(r["max_late_us"] / 1000)} ms</td></tr>')
print("</tbody></table></div>")
for anchor, title, size, a, b in [
    ("hd", "720p au premier plan", 720, "mach-visible", "libVLC-visible"),
    ("fhd", "1080p au premier plan · réglages retenus", 1080, "mach-visible", "libVLC-visible"),
    ("uhd", "4K au premier plan", 2160, "reserve", "libVLC"),
    ("fond", "720p en arrière-plan", 720, "mach", "libVLC"),
    ("fond1080", "1080p en arrière-plan", 1080, "mach", "libVLC"),
]:
    print(f'<h2 id="{anchor}">{title}</h2><section>')
    for codec in [264, 265]:
        duel(f"{codec}-{size}.mp4", a, b)
    print("</section>")
print("""<h2>Réserve de démarrage en 1080p</h2>
<p>Essai distinct au premier plan sur les mêmes films. Une réserve plus longue peut déplacer une partie du
travail avant le dixième rappel. Le tableau indique le CPU vidéo total de Sillage, démarrage inclus. En 1080p, les deux codecs préparent jusqu’à 24 images, puis les livrent une à une.</p>
<div class="scroll"><table><thead><tr><th>Vidéo</th><th>Réserve initiale</th><th>Premier rappel</th>
<th>Retards ≥ 40 ms</th><th>Pic RSS</th><th>CPU vidéo</th></tr></thead><tbody>""")
for codec in (264, 265):
    name = f"{codec}-1080.mp4"
    variants = [("mach-visible", 7), ("tampon-visible", 24)]
    if codec == 265:
        variants.extend([("hevc28-visible", 28), ("hevc6-visible", 24), ("unitaire-visible", 24)])
    else:
        variants.extend([("lignes-visible", 7), ("fifo-visible", 24),
                         ("amorcage-visible", 24), ("priorite-visible", 24)])
    for variant, limit in variants:
        group = data[name, variant, "paced"]
        queue = {"mach-visible": "", "tampon-visible": " · 5 lots",
                 "lignes-visible": " · par ligne", "fifo-visible": " · unitaire",
                 "amorcage-visible": " · délai étendu", "priorite-visible": " · priorité",
                 "hevc28-visible": " · 5 lots", "hevc6-visible": " · 6 lots", "unitaire-visible": " · unitaire"}[variant]
        print(f'<tr><td>{label(name)}</td><td>≤ {limit} images{queue}</td>'
              f'<td>{fr(med(group, "first_us") / 1000, 0)} ms</td>'
              f'<td>{sum(r["late_frames"] for r in group)} / {200 * len(group)}</td>'
              f'<td>{fr(med(group, "rss_bytes") / 2**20, 1)} Mio</td>'
              f'<td>{fr(med(group, "cpu_s"))} s</td></tr>')
print("</tbody></table></div>")
print("""<h2>Impact du deuxième fil</h2>
<p>Débit sans attente des dates de présentation. Médianes de trois lectures avant modification de la réserve.</p>
<div class="scroll"><table><thead><tr><th>Vidéo</th><th>Un fil</th><th>Deux fils</th>
<th>Écart de débit</th><th>CPU un fil</th><th>CPU deux fils</th></tr></thead><tbody>""")
for size in [720, 1080]:
    for codec in [264, 265]:
        name = f"{codec}-{size}.mp4"
        a, b = [data[name, variant, "speed"] for variant in ["initial", "parallele"]]
        ma, mb = med(a, "fps"), med(b, "fps")
        print(f'<tr><td>{label(name)}</td><td>{fr(ma)} i/s</td><td>{fr(mb)} i/s</td>'
              f'<td>+{fr((mb / ma - 1) * 100, 1)} %</td>'
              f'<td>{fr(med(a, "cpu_s"))} s</td><td>{fr(med(b, "cpu_s"))} s</td></tr>')
print("""</tbody></table></div><h2 id="mac">Mac M5 · CPU en mémoire</h2>
<p>Dernière série, sur les versions Mac de Sillage et libVLC 3.0.24. Trois lectures par vidéo.
Les colonnes CPU donnent la médiane des secondes cumulées par les fils. Les deux dernières
colonnes comptent les passages où Sillage consomme moins de CPU.</p>
<div class="scroll"><table><thead><tr><th>Vidéo</th><th>Sillage 10–185</th><th>libVLC 10–185</th>
<th>Gains 10–185</th><th>Gains CPU total</th></tr></thead><tbody>""")
mac = avc.load("perf-mac-17.jsonl")
for name in sorted(v.FILMS, key=lambda f: (int(f[4:-4]), f)):
    if "720" in name:
        continue
    a, b = [[r for r in mac if r["player"] == player and r["media"] == name and r["trial"]]
            for player in ("Sillage", "libVLC")]
    v.require(all([r["trial"] for r in group] == [1, 2, 3] for group in (a, b)), "Série Mac")
    cpu = "cpu_10_185_s"
    central = sum(x[cpu] < y[cpu] for x, y in zip(a, b))
    total = sum(x["user_s"] + x["sys_s"] < y["user_s"] + y["sys_s"] for x, y in zip(a, b))
    print(f'<tr><td>{label(name)}</td><td>{fr(med(a, cpu))} s</td><td>{fr(med(b, cpu))} s</td>'
          f'<td>{central} / 3</td><td>{total} / 3</td></tr>')
print(f"""</tbody></table></div>
<p><a href="mesures/bilan-mac-17.md">Résultats Mac</a><a href="mesures/perf-mac-17.jsonl">Mesures Mac</a>
<a href="mesures/bilan-17.md">Série précédente</a></p><footer><h2 id="methode">Comment lire ces résultats</h2>
<p>Sortie RV32 en mémoire. La fenêtre du banc affiche un compteur. Ni diffusion du film sur HDMI ni
lecture du son pendant la mesure CPU. Les deux programmes utilisent le décodage logiciel. Une cadence médiane de 25 i/s peut masquer des retards individuels. Le témoin
est libVLC {version} du kit TVVLCKit 3.7.3. La comparaison porte sur ces deux exécutables de test.</p>
<p>Cadence et CPU utilisateur + système sont mesurés entre les rappels 10 et 185. Les valeurs sont
des médianes de trois lectures par cas, une en 4K. Les échelles s’adaptent à chaque paire. Si la cadence
chute ou si le nombre de sorties diffère, un temps CPU plus bas ne suffit pas pour conclure.</p>
<p>Un retard Rust vaut au moins 40 ms par rapport au PTS, à partir de la première image prête.
Le témoin ne fournit pas le PTS individuel des rappels RV32. Les mesures H.264 au premier plan en 1080p et 4K utilisent le nouveau décodeur. Les autres cas et les témoins viennent de la campagne précédente. ¹ Le CPU total inclut l’initialisation de libVLC dans le témoin et commence
après la sélection des pistes dans Sillage. Seule la fenêtre 10–185 sert à comparer le CPU.</p>
<p><a href="mesures/tvos-chambre-16.jsonl">Mesures</a><a href="mesures/tvos-banc-16.json">Provenance</a>
<a href="mesures/tvos-avc-17.jsonl">Mesures AVC</a><a href="AVC-CHAMBRE.md">Détails AVC et Mac</a>
<a href="COMPARATIF.html">Mac 0.15</a></p></footer></html>""")
