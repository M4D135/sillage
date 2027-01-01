"""Recalculer les tableaux du Mac (31 et 32) et le SVG de la série 31, sans lancer les lecteurs.

Depuis la racine du dépôt, python3 -B tools/comparatif-31.py --check
vérifie la publication locale. Omettre --check pour la régénérer.
"""
import argparse
import hashlib
import json
import sys
from decimal import Decimal
from html import escape
from pathlib import Path
from statistics import median

FILMS = {"264-1080.mp4": "H.264 1080p", "264-2160.mp4": "H.264 4K",
         "265-1080.mp4": "HEVC 1080p", "265-2160.mp4": "HEVC 4K"}
MODES = {"son": "Fenêtre et son", "video": "En mémoire"}
# Le commentaire des résultats et les conditions décrites se rapportent à cette campagne.
EMPREINTES = {
    "perf": "a0e887c53950c7c49a0a8a0b656a08ff8d2bbc1bc6a64b47df666f7a30c8e2db",
    "fenetre": "8589dce9acf999e5fd667c72f70438f6035cc95487a9187be02803dfc4203d2a",
    "retards": "4d63706455d3af07ad9b52c56958a6f94a91bfa2d6386a903fbc51f7562d5636",
}


def lire(racine, mesures, serie=31):
    sys.path.insert(0, str(racine / "tools/retards"))
    from analyser import group, require, stats
    require(serie in (31, 32), "Série inconnue")
    if serie == 32:
        provenance = json.loads((mesures / "provenance-32.json").read_text(encoding="utf-8"))
        require(provenance["revision"] == "2d19b5e5b645afd3511e938cca22090c0b03aa13", "Révision inattendue")

    def journal(nom):
        fichier = mesures / f"{nom}-{serie}.jsonl"
        brut = fichier.read_bytes().replace(b"\r\n", b"\n")
        attendu = EMPREINTES[nom] if serie == 31 else provenance["releves"][fichier.name]
        require(hashlib.sha256(brut).hexdigest() == attendu, f"Journal différent : {fichier.name}")
        return [json.loads(ligne, parse_float=Decimal) for ligne in brut.splitlines()]

    def index(lignes, lecteurs):
        table = {(r["media"], r["trial"], r["player"]): r for r in lignes}
        attendu = {(f, t, p) for f in FILMS for t in (1, 2, 3) for p in lecteurs}
        require(set(table) == attendu and len(lignes) == len(table), "Duels non appariés")
        return [(table[f, t, lecteurs[0]], table[f, t, lecteurs[1]]) for f in FILMS for t in (1, 2, 3)]

    pixels = json.loads((racine / "mesures/pixels-film-15.json").read_text(encoding="utf-8"))
    sons = json.loads((racine / "mesures/film-av-15.json").read_text(encoding="utf-8"))
    traces = journal("retards")
    essais, fluidite = {}, {}
    if serie == 32:
        require(len(traces) == 24 and all(r["mode"] == "son" for r in traces), "Traces AV attendues")
    for mode in (MODES if serie == 31 else ("son",)):
        av = mode == "son"
        brut = journal("fenetre" if av else "perf")
        if serie == 32:
            ordre = [(f, t, p) for i, f in enumerate(FILMS) for t in range(4)
                     for p in (("libVLC", "Sillage") if (t + i) % 2 else ("Sillage", "libVLC"))]
            require([(r["media"], r["trial"], r["player"]) for r in brut] == ordre, "Ordre AV incorrect")
        for r in brut:
            f = r["media"]
            require(r["sha256"] == (sons[f] if av else pixels[f]["sha256"]), "Film inattendu")
            if r["trial"] == 0 and r["player"] == "Sillage":
                require(r["video"] == pixels[f]["apres"], "Image ou horodatage différent")
        cpu = [r for r in brut if r["trial"] and r["player"] in ("Sillage", "libVLC")]
        essais[mode] = index(cpu, ("Sillage", "libVLC"))
        dates = index([r for r in traces if r["mode"] == mode], ("Rust", "VLC"))
        for (s, v), (a, b) in zip(essais[mode], dates):
            require(len({x["sha256"] for x in (s, v, a, b)}) == 1, "Films différents")
            if av:
                require(s["surface"] == v["surface"] == [1920, 1080] and v["visible"]
                        and not (s["mute"] or v["mute"] or s["cancelled"]), "Sortie invalide")
                require(a["hz"] == b["hz"] == 48000, "Son inattendu")
            else:
                require(s["rate"] == v["rate"] == 1, "Cadence incorrecte")
            for r in (s, v):
                r["cpu"] = r["cpu_s" if av else "cpu_10_185_s"]
                r["total"] = r["sys_s"] + r["user_s"]
                r["mio"] = Decimal(r["rss_bytes"]) / 2**20
                r["debut"] = r["ready_s"] if av else Decimal(r["first_us"]) / 10**6
            for r in (a, b):
                require(stats(r["events"]).items() <= r.items(), "Trace incohérente")
        fluidite[mode] = [dict(group(lignes), alertes=sum(bool(r.get("audio_alerts")) for r in lignes))
                          for lignes in zip(*dates)]
    return essais, fluidite


def fr(n, precision=2):
    return f"{n:,.{precision}f}".replace(",", " ").replace(".", ",")


def ecart(a, b):
    return f"{100 * (a / b - 1):+.1f} %".replace(".", ",").replace("-", "−")


def comparer(paires, cle="cpu", calcul=sum):
    return tuple(calcul(r[cle] for r in lignes) for lignes in zip(*paires))


def score(paires):
    return f'{sum(s["cpu"] < v["cpu"] for s, v in paires)}/{len(paires)}'


def classement(essais):
    complets = [(s, v) for s, v in essais["video"] if s["frames"] == v["frames"] == 200]
    return [("Fenêtre et son", essais["son"]), ("Mémoire · 200 images", complets),
            ("Mémoire · tous les duels", essais["video"])]


def par_film(paires):
    for nom, titre in FILMS.items():
        lectures = [(s, v) for s, v in paires if s["media"] == nom]
        yield titre, lectures, comparer(lectures, "cpu", median), comparer(lectures, "mio", median)


def texte(essais, fluidite):
    lignes = ["| Sortie | CPU stabilisé (s) | CPU total (s) | Démarrage (ms) | Pic mémoire (Mio) |",
              "|---|---:|---:|---:|---:|"]
    for mode, titre in MODES.items():
        paires = essais[mode]
        cellules = []
        for cle, calcul, n in [("cpu", sum, 2), ("total", sum, 2), ("debut", median, 1), ("mio", median, 1)]:
            valeurs = comparer(paires, cle, calcul)
            cellules.append(" / ".join(fr(x * (1000 if cle == "debut" else 1), n) for x in valeurs))
        lignes.append(f"| {titre} | " + " | ".join(cellules) + " |")
    lignes += ["", "Chaque ligne couvre douze duels. Les durées CPU sont cumulées. Le démarrage et le pic mémoire sont les médianes des douze lectures.", "",
               "| Sortie | Film | CPU stabilisé (s) | Écart CPU | Pic mémoire (Mio) | Écart mémoire |",
               "|---|---|---:|---:|---:|---:|"]
    for mode, titre in MODES.items():
        for film, _, (s, v), (a, b) in par_film(essais[mode]):
            lignes.append(f"| {titre} | {film} | {fr(s)} / {fr(v)} | {ecart(s, v)} | "
                          f"{fr(a, 1)} / {fr(b, 1)} | {ecart(a, b)} |")
    return "\n".join(lignes) + "\n\n**Fluidité sur les lectures instrumentées**\n\n" + regularite(fluidite)


def regularite(fluidite):
    lignes = ["| Sortie | Lecteur | Images distinctes | Absentes | Répétitions | Retards ≥ 40 ms | P95 à 25 i/s | Maximum à 25 i/s |",
              "|---|---|---:|---:|---:|---:|---:|---:|"]
    for mode in fluidite:
        titre = MODES[mode]
        for nom, g in zip(("Sillage", "VLC"), fluidite[mode]):
            lignes.append(f'| {titre} | {nom} | {fr(g["count"], 0)} | {g["missing"]} | {g["repeats"]} | '
                          f'{g["late"]} | {fr(g["fixed_abs_p95_us"]/1000, 3)} ms | '
                          f'{fr(g["fixed_abs_max_us"]/1000, 3)} ms |')
    return "\n".join(lignes)


def serie32(avant, paires, fluidite):
    s, v = comparer(paires)
    a_s, a_v = (g["alertes"] for g in fluidite["son"])
    son = (f"Lectures avec alerte audio à 48 kHz · Sillage {a_s}/12, VLC {a_v}/12."
           if a_s or a_v else "Aucun des deux lecteurs ne signale d’alerte audio à 48 kHz.")
    titre = f"🟢 **{fr(s)} s**" if s < v else f"{fr(s)} s"
    resume = (f"| [Mac M5](LECTURE-4K.md#série-32) · fenêtre et son | {titre} | {fr(v)} s | "
              f"{ecart(s, v)} | {score(paires)} | `2d19b5e` |")
    lignes = ["| Film | CPU Sillage / VLC (s) | Écart CPU | Duels gagnés | Sillage 31 (Mio) | Sillage 32 (Mio) | VLC 32 (Mio) | Écart mémoire face à VLC |",
              "|---|---:|---:|---:|---:|---:|---:|---:|"]
    anciens = {nom: rss[0] for nom, _, _, rss in par_film(avant)}
    for film, essais, (x, y), (a, b) in par_film(paires):
        lignes.append(f"| {film} | {fr(x)} / {fr(y)} | {ecart(x, y)} | {score(essais)} | "
                      f"{fr(anciens[film], 1)} | {fr(a, 1)} | {fr(b, 1)} | {ecart(a, b)} |")
    details = f"""## Série 32

Le 1ᵉʳ janvier 2027, le lecteur autonome [`2d19b5e`](mesures/provenance-32.json) et libVLC 3.0.24 arm64 ont lu les quatre mêmes films sur le Mac M5 en décodage logiciel. Cette série mesure le changement de gestion de la première image en fenêtre, avec son. Le banc sans fenêtre reste celui de la série 31.

Sur les douze duels, Sillage cumule **{fr(s)} s** de CPU stabilisé contre **{fr(v)} s** pour VLC ({ecart(s, v)}). Le [banc](tools/fenetre.py) alterne les deux lecteurs sur une surface de 1 920 × 1 080 avec les haut-parleurs internes. Il attend deux relevés de charge sous 5,5 et de CPU cumulé sous 180 % avant chaque duel. La charge peut évoluer pendant la lecture. Le calcul couvre les secondes 0,6 à 7,4 de chaque passage après exclusion des huit échauffements.

Le tableau donne les médianes de trois [lectures par film et par lecteur](mesures/fenetre-32.jsonl). Les pics sont les maxima de mémoire résidente. La colonne 31 fournit le repère historique. Seuls les deux lecteurs de la série 32 servent au calcul des écarts.

{chr(10).join(lignes)}

Les [24 lectures instrumentées](mesures/retards-32.jsonl) comptent séparément les présentations au rendu. Le retard suit l’échéance de chaque lecteur. Le P95 et le maximum mesurent l’écart absolu à la cadence fixe. {son}

{regularite(fluidite)}

La commande `python3 -B tools/comparatif-31.py --check` vérifie les deux séries et le visuel historique.
"""
    return resume, details


def accueil(ancien, essais, fluidite, resume):
    debut = ancien.index("| [Mac M5]")
    windows = next(x for x in ancien.splitlines() if x.startswith("| [Windows x64]"))
    archive = "<summary>Archives du Mac M5 · série 26 · révision <code>538cb9a</code></summary>"
    if archive in ancien:
        suite = ancien[ancien.index(archive):]
    else:
        suite = archive + "\n\n" + ancien[ancien.index("**Dernier comparatif complet,"):]
        suite = suite.replace("**Dernier comparatif complet, sous charge variable.**", "**Comparatif historique sous charge variable.**", 1)
        suite = suite.replace("## Détail des mesures", "### Détail de la série 26", 1)
        suite = suite.replace("### Windows x64", "</details>\n\n### Windows x64", 1)
    lignes = [resume]
    for i, (titre, paires) in enumerate(classement(essais)[1:], 1):
        s, v = comparer(paires)
        a = f"🟢 **{fr(s)} s**" if i != 2 and s < v else f"{fr(s)} s"
        lignes.append(f"| [Mac M5](LECTURE-4K.md#série-31) · {titre.lower()} | {a} | {fr(v)} s | "
                      f"{ecart(s, v)} | {score(paires)} | `fe0f42a` |")
    return ancien[:debut] + "\n".join(lignes) + f"""
{windows}

En mémoire sur Mac, VLC livre 199 images dans trois lectures sur douze. La ligne « 200 images » retient les neuf duels complets. La ligne suivante donne les douze mesures, y compris ces trois duels. Sous Windows, 4 duels sur 12 livrent exactement 200 images de chaque côté. Le [détail par film](#windows-x64) précise les exclusions.

**[Série 32 avec fenêtre et son](LECTURE-4K.md#série-32)** · Le pic mémoire médian de Sillage est inférieur à celui de VLC sur les quatre films. L’écart va de 4,3 % en H.264 1080p à 34,9 % en HEVC 4K. Les deux lecteurs présentent les 2 400 images attendues. La série 31 ci-dessous reste le point de comparaison historique.

## [Mac M5 · série 31](LECTURE-4K.md#série-31)

**Avec fenêtre et son, Sillage utilise 39,1 % de temps CPU en moins que VLC.** Il gagne les douze duels en décodage logiciel. En mémoire sans son, le gain atteint 27,8 % sur les neuf duels complets et 26,2 % sur l’ensemble des douze. Ces mesures concernent le lecteur autonome.

**Le pic mémoire dépend du film.** En fenêtre, VLC occupe moins de mémoire sur les deux films 1080p et sur le H.264 4K. Sillage utilise moins de mémoire sur le HEVC 4K et sur les quatre films sans fenêtre. Les comparaisons par film portent sur les médianes de trois lectures.

[![Mac M5, série 31. Temps CPU, pics mémoire et régularité des deux lecteurs. Les chiffres sont repris ci-dessous.](mesures/comparatif-31.svg)](mesures/comparatif-31.svg)

<details>
<summary>Lire les résultats de la série 31 en texte</summary>

Chaque paire donne **Sillage / VLC**. Les écarts comparent Sillage à VLC avant arrondi. Les temps CPU stabilisés couvrent les rappels 10 à 185 en mémoire et l’intervalle de 0,6 à 7,4 s après le signal de lecture en fenêtre. Les deux modes utilisent des extraits de huit secondes à 25 images/s.

{texte(essais, fluidite)}

Le P95 et le maximum mesurent l’écart absolu à la cadence fixe. La colonne des retards suit l’échéance de chaque lecteur. Les sondes de fluidité s’exécutent lors de lectures distinctes.

</details>

[Mesures par passage et méthode](LECTURE-4K.md#série-31) · [Exécutables et provenance](mesures/provenance-31.json) · [Générateur du tableau](tools/comparatif-31.py)

## Détail des mesures

<details>
""" + suite


def lecture(ancien, essais, fluidite, details):
    suite = ancien[ancien.index("## Contrôle de la version suivante"):]
    lignes = ["| Sortie | Film | Passage 1 | Passage 2 | Passage 3 | Écart des médianes | Charge au départ |",
              "|---|---|---:|---:|---:|---:|---:|"]
    for mode, titre in MODES.items():
        for film, paires, cpu, _ in par_film(essais[mode]):
            charges = [r["load_start"] for paire in paires for r in paire]
            valeurs = [f'{fr(s["cpu"])} / {fr(v["cpu"])}' +
                       (" †" if mode == "video" and v["frames"] != 200 else "") for s, v in paires]
            lignes.append(f"| {titre} | {film} | " + " | ".join(valeurs) +
                          f" | {ecart(*cpu)} | {fr(min(charges))} à {fr(max(charges))} |")
    return ancien.split("\n", 1)[0] + f"""

{details}
## Série 31

Le MacBook Air M5 a lu quatre extraits de huit secondes à 25 images/s, le 31 décembre 2026 en mémoire et le 1ᵉʳ janvier 2027 avec fenêtre et son. Sillage et libVLC 3.0.24 arm64 décodent en logiciel. Le journal de compilation indique `3f5d757`. Le code du lecteur Mac est celui de `fe0f42a`. La série 31 précède les changements de gestion de la première image. Elle concerne le lecteur autonome. Sillage utilise le [profil de compilation M5](PLATEFORMES.md#profil-de-compilation). Les résultats s’appliquent aux [exécutables mesurés](mesures/provenance-31.json).

**Avec fenêtre et son**, Sillage gagne 12 duels sur 12 et cumule 28,75 s de CPU stabilisé contre 47,24 s pour VLC (−39,1 %). **En mémoire**, Sillage gagne les 9 duels à 200 images de chaque côté, avec 22,44 s contre 31,10 s (−27,8 %). Sur les 12 duels, les temps sont de 26,62 s et 36,06 s (−26,2 %).

### Temps CPU par passage

Chaque paire donne **Sillage / VLC**, en secondes de calcul tous cœurs confondus. Les médianes incluent les trois passages de chaque film. La dernière colonne indique la plage de charge moyenne sur une minute au départ des six processus.

{chr(10).join(lignes)}

† VLC a livré 199 rappels RV32 et Sillage 200. Ces trois duels restent visibles dans les résultats d’ensemble. Le classement à 200 images les exclut des deux côtés.

- [En mémoire](mesures/perf-31.jsonl), le [banc sans son](tools/comparer-perf.py) relève le CPU entre les rappels RV32 10 et 185. L’ordre tourne entre Sillage, VLC et un témoin antérieur (`Rust-avant`). Le témoin et le tour 0 à vitesse accélérée sont hors classement.
- [Avec fenêtre et son](mesures/fenetre-31.jsonl), le [banc audiovisuel](tools/fenetre.py) mesure de 0,6 à 7,4 s après le signal de lecture. Les lecteurs alternent sur la même surface de 1 920 × 1 080 pixels, avec l’écran interne et les haut-parleurs du Mac. Le tour 0 sert à l’échauffement.
- Avant chaque tour, le [contrôle de charge](tools/retards/repos.py) attend deux relevés consécutifs sous les deux seuils (charge de 5,5 et CPU cumulé de 180 %). La charge peut évoluer ensuite. Les écarts comparent les deux lecteurs dans une même série. Trois répétitions par film donnent une indication sur ce Mac.

### Temps de calcul, mémoire et fluidité

Les temps CPU totaux incluent le démarrage et la fermeture. Le démarrage correspond au signal de lecture en fenêtre et au premier rappel vidéo en mémoire. Le pic mémoire est le maximum résident de chaque processus. Les valeurs par film sont les médianes des trois passages, dans l’ordre Sillage / VLC.

{texte(essais, fluidite)}

**Mémoire occupée.** En fenêtre, le pic médian de Sillage calculé sur les douze passages est plus bas. Sur trois films sur quatre, VLC garde pourtant l’avantage. Le HEVC 4K fait exception avec 565,4 Mio pour Sillage et 771,0 Mio pour VLC. En mémoire sans son, Sillage utilise moins de mémoire sur les quatre films.

**Images et son.** Le compteur interne de VLC indique 167 ou 168 images en fenêtre pendant les essais CPU. Les [48 lectures instrumentées](mesures/retards-31.jsonl), effectuées séparément, permettent de compter les présentations des deux lecteurs au même stade. En fenêtre, chaque lecteur remet les 2 400 images distinctes au rendu, avec 12 présentations supplémentaires pour VLC. Aucun des deux ne signale d’alerte audio à 48 kHz. Les compteurs de trames audio sont placés à des étapes différentes. Pendant les lectures CPU, Sillage ne signale aucun saut en fenêtre ni retard de 40 ms en mémoire.

Le retard suit l’échéance de chaque lecteur. Le P95 (95ᵉ percentile) et le maximum indiquent l’écart absolu à une grille de 40 ms à partir de la première présentation. Seule la première apparition de chaque image compte. Les sondes mesurent la remise au rendu. L’écran peut encore ajouter un délai.

Pour vérifier les tableaux et le [visuel](mesures/comparatif-31.svg) à partir des trois journaux, exécuter `python3 -B tools/comparatif-31.py --check` à la racine du dépôt. Le [générateur](tools/comparatif-31.py) vérifie les empreintes des films et des journaux, les paires et les horodatages. Les contrôles et campagnes antérieurs suivent.

""" + suite


def visuel(essais, fluidite):
    encre, doux, vert, clair = "#132b41", "#435d70", "#006646", "#e0f6ec"
    svg = ['<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="1328" viewBox="0 0 1000 1328" role="img" aria-labelledby="titre description">',
           '<title id="titre">Sillage et VLC sur MacBook Air M5, série 31</title>',
           '<desc id="description">Le vert indique la plus petite valeur comparable. Les médianes par film incluent les trois passages. Le tableau en texte figure dans HISTORIQUE.md.</desc>',
           '<style>text{font-family:Arial,Helvetica,sans-serif;font-variant-numeric:tabular-nums}</style>']

    def zone(x, y, largeur, hauteur, fond, rayon=0):
        svg.append(f'<rect x="{x}" y="{y}" width="{largeur}" height="{hauteur}" rx="{rayon}" fill="{fond}"/>')

    def mot(x, y, texte, taille=20, couleur=encre, gras=400, ancre="start"):
        svg.append(f'<text x="{x}" y="{y}" font-size="{taille}" fill="{couleur}" '
                   f'font-weight="{gras}" text-anchor="{ancre}">{escape(texte)}</text>')

    def chiffres(x, y, a, b, decimales, largeur=100, marquer=True):
        for centre, n, rival in [(x, a, b), (x + largeur, b, a)]:
            meilleur = marquer and n < rival
            if meilleur:
                zone(centre - largeur // 2 + 5, y - 24, largeur - 10, 32, clair, 5)
            mot(centre, y, fr(n, decimales), 21, vert if meilleur else encre, 700 if meilleur else 400, "middle")

    def titres(y, cases):
        for x, nom in cases:
            mot(x, y, nom, 17, doux, 700, "start" if x == 32 else "middle")

    def fond(y, rang):
        if rang % 2 == 0:
            zone(16, y - 30, 968, 44, "#f3f6f9")

    zone(0, 0, 1000, 1328, "#ffffff")
    zone(0, 0, 1000, 114, encre)
    mot(32, 37, "MACBOOK AIR M5     /     SÉRIE 31", 17, "#9fe6d1", 700)
    mot(32, 85, "Sillage et VLC en décodage logiciel", 37, "#ffffff", 700)
    mot(968, 36, "fe0f42a    /    libVLC 3.0.24", 17, "#d5e1ec", 400, "end")

    mot(32, 159, "Temps CPU stabilisé cumulé", 25, encre, 700)
    mot(968, 157, "En vert, la valeur la plus basse", 18, vert, 700, "end")
    titres(196, [(32, "Sortie"), (427, "Sillage (s)"), (567, "VLC (s)"), (722, "Écart"), (891, "Duels gagnés")])
    for i, (titre, paires) in enumerate(classement(essais)):
        y = 238 + 44*i
        fond(y, i)
        mot(32, y, titre)
        a, b = comparer(paires)
        chiffres(427, y, a, b, 2, 140, i != 2)
        mot(722, y, ecart(a, b), 21, encre, 700, "middle")
        mot(891, y, score(paires), 21, encre, 700, "middle")
    mot(32, 371, "Trois duels en mémoire comptent 199 images côté VLC. La dernière ligne les inclut.", 18, doux)
    mot(32, 397, "Les tableaux par film donnent les médianes des trois passages, avec VLC comme référence.", 18, doux)

    for i, (mode, titre) in enumerate(MODES.items()):
        y = 425 + i * 286
        zone(0, y, 1000, 48, "#e5edf3")
        mot(32, y + 32, titre, 23, encre, 700)
        mot(374, y + 31, "CPU stabilisé (s)", 20, encre, 700, "middle")
        mot(768, y + 31, "Pic mémoire (Mio)", 20, encre, 700, "middle")
        titres(y + 79, [(32, "Film"), (248, "Sillage"), (368, "VLC"), (506, "Écart"),
                        (640, "Sillage"), (760, "VLC"), (898, "Écart")])
        for j, (film, _, cpu, ram) in enumerate(par_film(essais[mode])):
            ligne = y + 120 + 44*j
            fond(ligne, j)
            mot(32, ligne, film)
            for x, valeurs, n in [(248, cpu, 2), (640, ram, 1)]:
                chiffres(x, ligne, *valeurs, n, 120)
                mot(x + 258, ligne, ecart(*valeurs), 20, encre, 400, "middle")
        zone(574, y + 58, 1, 202, "#c8d6e0")

    zone(0, 997, 1000, 48, "#e5edf3")
    mot(32, 1029, "Fluidité à 25 images/s", 23, encre, 700)
    mot(968, 1028, "Sillage / VLC    ·    2 400 images attendues par lecteur", 18, doux, 400, "end")
    titres(1078, [(32, "Sortie"), (294, "Absentes"), (445, "Répétitions"), (640, "P95 (ms)"), (865, "Maximum (ms)")])
    for i, (mode, titre) in enumerate(MODES.items()):
        y = 1120 + i * 44
        fond(y, i)
        mot(32, y, titre)
        for x, cle, n, largeur in [(294, "missing", 0, 60), (445, "repeats", 0, 60),
                                   (640, "fixed_abs_p95_us", 3, 104), (865, "fixed_abs_max_us", 3, 104)]:
            valeurs = [g[cle] / (1000 if n else 1) for g in fluidite[mode]]
            chiffres(x - largeur // 2, y, *valeurs, n, largeur)
            mot(x, y, "/", 18, doux, 400, "middle")
    mot(32, 1214, "Le P95 et le maximum mesurent l’écart absolu à la cadence de 40 ms entre deux images.", 18, doux)
    mot(32, 1241, "Les sondes comptent les présentations au rendu sur 48 lectures séparées des mesures CPU.", 18, doux)
    zone(0, 1270, 1000, 58, encre)
    mot(32, 1306, "31 décembre 2026 et 1ᵉʳ janvier 2027", 18, "#ffffff")
    mot(968, 1306, "H.264 et HEVC    /    1080p et 4K", 18, "#ffffff", 700, "end")
    return "\n".join(svg + ["</svg>", ""])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--racine", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--mesures", type=Path)
    parser.add_argument("--sortie", type=Path)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    base = args.racine
    sortie = args.sortie or base
    mesures = args.mesures or base / "mesures"
    essais, fluidite = lire(base, mesures)
    nouveaux, traces = lire(base, mesures, 32)
    resume, details = serie32(essais["son"], nouveaux["son"], traces)
    fichiers = {"mesures/comparatif-31.svg": visuel(essais, fluidite)}
    for nom, produire, ajout in [("HISTORIQUE.md", accueil, resume), ("LECTURE-4K.md", lecture, details)]:
        fichiers[nom] = produire((base / nom).read_text(encoding="utf-8"), essais, fluidite, ajout)
    for nom, contenu in fichiers.items():
        cible = sortie / nom
        if args.check:
            if cible.read_text(encoding="utf-8") != contenu:
                raise SystemExit(f"Document différent : {nom}")
        else:
            cible.parent.mkdir(parents=True, exist_ok=True)
            cible.write_text(contenu, encoding="utf-8")
        print(nom)


if __name__ == "__main__":
    main()
