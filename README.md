# Sillage

Lecteur multimédia en Rust pour Windows, macOS et Linux. Ce dépôt réunit le lecteur autonome, la bibliothèque utilisée par Dock Player et les outils de mesure.

[Téléchargements et versions](https://github.com/M4D135/sillage/releases) · [Premiers pas](GUIDE.md#essayer) · [Guide du lecteur](GUIDE.md) · [Bibliothèque Rust](lecteur/README.md) · [Licences](TIERS.md)

## Télécharger le lecteur

| Système | Paquet autonome | Après extraction |
| --- | --- | --- |
| Windows x64 | [ZIP Windows](https://github.com/M4D135/sillage/releases/latest/download/Sillage-Windows-x64.zip) | Lancer `.\sillage-verifier.exe` dans PowerShell |
| macOS sur puce Apple | [ZIP macOS](https://github.com/M4D135/sillage/releases/latest/download/Sillage-macOS-arm64.zip) | Lancer `./sillage-verifier` dans le terminal |
| Linux x64 | [ZIP Linux x64](https://github.com/M4D135/sillage/releases/latest/download/Sillage-Linux-x64.zip) | Lancer `./sillage-verifier` |
| Linux ARM64 | [ZIP Linux ARM64](https://github.com/M4D135/sillage/releases/latest/download/Sillage-Linux-arm64.zip) | Lancer `./sillage-verifier` |

Chaque ZIP inclut le lecteur, cinq contrôles hors ligne avec leurs mires et les notices. Conserver le dossier extrait. Les versions Linux sont construites sur Ubuntu 24.04. La signature macOS est locale, sans notarisation. Les [empreintes SHA-256](https://github.com/M4D135/sillage/releases/latest/download/SHA256SUMS.txt) permettent de vérifier les téléchargements.

## Utiliser Sillage

- **Lire un fichier** · Depuis les sources, lancer `cargo run --release --locked --bin sillage -- film.mp4` avec les prérequis du [guide](GUIDE.md).
- **Intégrer le moteur** · Le paquet `sillage-lecteur` fournit les images, le son et les commandes de lecture à une autre application. Son [guide d’intégration](lecteur/README.md) décrit les formats et la réserve mémoire facultative.
- **Comparer les versions** · Les [mesures 4K](LECTURE-4K.md) et les [résultats par plateforme](PLATEFORMES.md) identifient les révisions, les conditions et les limites de chaque série.

## Résultats du 1ᵉʳ janvier 2027

### Lecteur autonome · [version 0.16.0](https://github.com/M4D135/sillage/releases/tag/v0.16.0)

**20 contrôles réussis sur 20** après extraction des quatre archives, à raison de cinq mires par système. Les [tests automatisés](https://github.com/M4D135/sillage/actions/runs/53137412507) vérifient H.264, HEVC, HLS et DASH. Les cinq mires passent aussi sur le PC Windows et le Mac physiques.

Sur les quatre films de huit secondes, **4 800 images décodées sur 4 800 attendues**. Les empreintes des pixels et des dates concordent sur les deux machines pour les trois passages de chaque film.

| Vidéo | Windows x64 · durée | Windows x64 · CPU | Mac M5 · durée | Mac M5 · CPU | CRC32 RVB |
| --- | ---: | ---: | ---: | ---: | --- |
| H.264 1080p | 1143 ms | 1438 ms | 726 ms | 903 ms | `e739b1f4` |
| HEVC 1080p | 1211 ms | 1484 ms | 844 ms | 1029 ms | `5e214772` |
| H.264 4K | 1810 ms | 6250 ms | 2688 ms | 3434 ms | `51eaedc6` |
| HEVC 4K | 2539 ms | 6672 ms | 3116 ms | 3884 ms | `f9945b5a` |

Médianes de trois exécutions de `sillage check film.mp4` sur Intel Core Ultra 5 325 et Apple M5, avec les exécutables publiés. Chaque processus décode 200 images à cadence libre et calcule les empreintes, ouverture comprise, sans fenêtre ni son. Le CPU additionne le travail des fils. La durée mesure le temps écoulé. Sous Windows, la mesure directe de fin du processus remplace un premier chronométrage arrondi par l’attente PowerShell. Les deux méthodes donnent les mêmes empreintes.

[Mesures, machines et empreintes des fichiers](mesures/lecture-0.16.0.json) · [Méthode et limites](PLATEFORMES.md)

### Bibliothèque Sillage dans Dock Player

Le [ZIP Windows x64 de Dock Player 0.3.1](https://github.com/M4D135/Dock-Player/releases/tag/v0.3.1) intègre `sillage-lecteur` de Sillage 0.16.0 avec la réserve mémoire, sans profil privé de compilation. **Quatre duels gagnés sur quatre, aucune image perdue.** Les deux moteurs reçoivent les mêmes films muets sur le même PC. L’ordre est Sillage, VLC, VLC puis Sillage, sur 175 images chronométrées par passage.

| Temps CPU face à VLC 3.0.21 | H.264 1080p | H.264 4K | HEVC 1080p | HEVC 4K |
| --- | ---: | ---: | ---: | ---: |
| **Dock Player 0.3.1 · Windows x64** | −34,7 % | −22,8 % | −28,9 % | −27,8 % |
| [Candidat précédent `87262d0`](https://github.com/M4D135/Dock-Player/commit/87262d008f54bc331467bdc184baf30c7cc74f3e) | −27,4 % | −21,5 % | −29,9 % | −15,8 % |

Les [données des essais](mesures/lecture-0.16.0.json) incluent les empreintes du ZIP et du programme testé, ainsi que les temps CPU de chaque passage de la version publiée. Les écarts sont calculés avant arrondi.

Des essais distincts avec optimisation guidée par profil ont gagné **12 duels 4K sur 12** sans perte. Sur le PC Windows, les trois duels H.264 cumulent 28,4 % de CPU en moins et les trois HEVC 26,9 % de moins. Sous Linux x86-64-v3 en machine virtuelle, les six duels HEVC cumulent 12,3 % de moins. Le moteur a aussi remis les 1 000 images d’une boucle de 40 s. Ces chiffres concernent les configurations expérimentales et ne préjugent pas des performances sur un PC Linux physique.

## Sillage et VLC · campagnes antérieures du lecteur autonome

| CPU stabilisé cumulé, séries de référence | Sillage | VLC | Sillage face à VLC | Duels gagnés | Sillage mesuré |
|---|---:|---:|---:|---:|---|
| [Spark Linux ARM64](#spark-linux-arm64) · mémoire | 🟢 **32,39 s** | 53,51 s | 39,5 % de moins | 12/12 | [série blocs 16](mesures/spark-blocs-perf-16.jsonl) |
| [Mac M5](LECTURE-4K.md#série-32) · fenêtre et son | 🟢 **22,89 s** | 35,25 s | −35,1 % | 12/12 | `2d19b5e` |
| [Mac M5](LECTURE-4K.md#série-31) · mémoire · 200 images | 🟢 **22,44 s** | 31,10 s | −27,8 % | 9/9 | `fe0f42a` |
| [Mac M5](LECTURE-4K.md#série-31) · mémoire · tous les duels | 26,62 s | 36,06 s | −26,2 % | 12/12 | `fe0f42a` |
| [Windows x64](#windows-x64) · mémoire · 200 images | 🟢 **11,59 s** | 12,47 s | −7,0 % | 4/4 | `fe0f42a` |

En mémoire sur Mac, VLC livre 199 images dans trois lectures sur douze. La ligne « 200 images » retient les neuf duels complets. La ligne suivante donne les douze mesures, y compris ces trois duels. Sous Windows, 4 duels sur 12 livrent exactement 200 images de chaque côté. Le [détail par film](#windows-x64) précise les exclusions.

**[Série 32 avec fenêtre et son](LECTURE-4K.md#série-32)** · Le pic mémoire médian de Sillage est inférieur à celui de VLC sur les quatre films. L’écart va de 4,3 % en H.264 1080p à 34,9 % en HEVC 4K. Les deux lecteurs présentent les 2 400 images attendues. La série 31 ci-dessous reste le point de comparaison historique.

## [Mac M5 · série 31](LECTURE-4K.md#série-31)

**Avec fenêtre et son, Sillage utilise 39,1 % de temps CPU en moins que VLC.** Il gagne les douze duels en décodage logiciel. En mémoire sans son, le gain atteint 27,8 % sur les neuf duels complets et 26,2 % sur l’ensemble des douze. Ces mesures concernent le lecteur autonome.

**Le pic mémoire dépend du film.** En fenêtre, VLC occupe moins de mémoire sur les deux films 1080p et sur le H.264 4K. Sillage utilise moins de mémoire sur le HEVC 4K et sur les quatre films sans fenêtre. Les comparaisons par film portent sur les médianes de trois lectures.

[![Mac M5, série 31. Temps CPU, pics mémoire et régularité des deux lecteurs. Les chiffres sont repris ci-dessous.](mesures/comparatif-31.svg)](mesures/comparatif-31.svg)

<details>
<summary>Lire les résultats de la série 31 en texte</summary>

Chaque paire donne **Sillage / VLC**. Les écarts comparent Sillage à VLC avant arrondi. Les temps CPU stabilisés couvrent les rappels 10 à 185 en mémoire et l’intervalle de 0,6 à 7,4 s après le signal de lecture en fenêtre. Les deux modes utilisent des extraits de huit secondes à 25 images/s.

| Sortie | CPU stabilisé (s) | CPU total (s) | Démarrage (ms) | Pic mémoire (Mio) |
|---|---:|---:|---:|---:|
| Fenêtre et son | 28,75 / 47,24 | 37,25 / 76,62 | 335,8 / 758,5 | 446,3 / 468,0 |
| En mémoire | 26,62 / 36,06 | 31,43 / 60,83 | 160,9 / 757,4 | 250,2 / 444,8 |

Chaque ligne couvre douze duels. Les durées CPU sont cumulées. Le démarrage et le pic mémoire sont les médianes des douze lectures.

| Sortie | Film | CPU stabilisé (s) | Écart CPU | Pic mémoire (Mio) | Écart mémoire |
|---|---|---:|---:|---:|---:|
| Fenêtre et son | H.264 1080p | 1,49 / 2,26 | −34,1 % | 332,2 / 261,4 | +27,1 % |
| Fenêtre et son | H.264 4K | 2,90 / 5,25 | −44,8 % | 688,2 / 646,0 | +6,5 % |
| Fenêtre et son | HEVC 1080p | 2,00 / 2,87 | −30,3 % | 335,0 / 291,5 | +14,9 % |
| Fenêtre et son | HEVC 4K | 3,27 / 5,42 | −39,7 % | 565,4 / 771,0 | −26,7 % |
| En mémoire | H.264 1080p | 1,27 / 1,61 | −21,1 % | 175,6 / 223,4 | −21,4 % |
| En mémoire | H.264 4K | 2,87 / 3,92 | −26,8 % | 351,9 / 635,3 | −44,6 % |
| En mémoire | HEVC 1080p | 1,44 / 1,74 | −17,2 % | 169,9 / 255,3 | −33,4 % |
| En mémoire | HEVC 4K | 3,27 / 4,65 | −29,7 % | 325,5 / 770,3 | −57,7 % |

**Fluidité sur les lectures instrumentées**

| Sortie | Lecteur | Images distinctes | Absentes | Répétitions | Retards ≥ 40 ms | P95 à 25 i/s | Maximum à 25 i/s |
|---|---|---:|---:|---:|---:|---:|---:|
| Fenêtre et son | Sillage | 2 400 | 0 | 0 | 0 | 4,897 ms | 5,382 ms |
| Fenêtre et son | VLC | 2 400 | 0 | 12 | 0 | 14,260 ms | 19,374 ms |
| En mémoire | Sillage | 2 400 | 0 | 0 | 0 | 3,079 ms | 3,945 ms |
| En mémoire | VLC | 2 399 | 1 | 0 | 0 | 15,732 ms | 20,008 ms |

Le P95 et le maximum mesurent l’écart absolu à la cadence fixe. La colonne des retards suit l’échéance de chaque lecteur. Les sondes de fluidité s’exécutent lors de lectures distinctes.

</details>

[Mesures par passage et méthode](LECTURE-4K.md#série-31) · [Exécutables et provenance](mesures/provenance-31.json) · [Générateur du tableau](tools/comparatif-31.py)

## Détail des mesures

<details>
<summary>Archives du Mac M5 · série 26 · révision <code>538cb9a</code></summary>

**Comparatif historique sous charge variable.** La [série 26](LECTURE-4K.md#série-26) compare Sillage `538cb9a` à libVLC 3.0.24. Les lectures en mémoire ont coïncidé avec d’autres compilations. Les [mesures précédentes](LECTURE-4K.md#série-25) et le [contrôle de la version suivante](LECTURE-4K.md#contrôle-de-la-version-suivante) restent séparés.

**CPU stabilisé.** Sillage gagne **2/12 en mémoire** et **9/12 avec fenêtre et son**. Par rapport à VLC, Sillage consomme **22,5 % de plus** en mémoire et **6,2 % de moins** en fenêtre avec son. Sur la lecture complète, démarrage inclus, il consomme respectivement **19,7 % de moins** et **33,2 % de moins**.

**Pendant les lectures CPU**, Sillage a enregistré 416 retards d’au moins 40 ms en mémoire et aucune image sautée en fenêtre. [Détail des incidents et de la charge](LECTURE-4K.md#incidents-pendant-les-mesures-cpu)

**Fluidité à 25 images/s sur les lectures séparées avec horodatage commun.** Sur 4 800 images, Sillage en livre **4 800 à temps** et VLC **4 796**. Le pire écart de Sillage à la cadence fixe représente **44,4 % de moins** en mémoire et **48,3 % de moins** en fenêtre.

**H.264 4K en mémoire.** Le temps CPU stabilisé médian est de **7,88 s pour Sillage** et **7,35 s pour VLC**. Sillage utilise **7,2 % de plus** de CPU sur ce film.

**H.264 et HEVC en 1080p et en 4K · 25 images/s.** Chaque lecteur passe trois fois sur chacun des quatre films dans chaque mode. Le vert indique la meilleure mesure comparable. Les égalités restent neutres.

[![CPU, mémoire, retards et qualité de Sillage et VLC. La version texte suit le tableau.](mesures/comparatif-26.svg)](mesures/comparatif-26.svg)

<details>
<summary>Lire le tableau en texte</summary>

| Statistique | Sillage Rust | VLC 3.0.24 | Rust face à VLC |
|---|---:|---:|---:|
| **Performances · fenêtre et son** | | | |
| CPU stabilisé cumulé | 🟢 **31,31 s** | 33,39 s | 6,2 % de moins |
| CPU total cumulé | 🟢 **42,75 s** | 63,97 s | 33,2 % de moins |
| Démarrage médian | 🟢 **0,482 s** | 0,809 s | 40,5 % de moins |
| Durée médiane par lecture | 🟢 **8,54 s** | 9,65 s | 11,5 % de moins |
| Pic mémoire médian | 🟢 **437,7 Mio** | 468,0 Mio | 6,5 % de moins |
| **Performances · mémoire sans son** | | | |
| CPU stabilisé cumulé | 66,02 s | 🟢 **53,89 s** | 22,5 % de plus |
| CPU total cumulé | 🟢 **85,97 s** | 107,05 s | 19,7 % de moins |
| Démarrage médian | 🟢 **0,558 s** | 2,836 s | 80,3 % de moins |
| Durée médiane par lecture | 🟢 **8,54 s** | 12,84 s | 33,5 % de moins |
| Pic mémoire médian | 🟢 **249,0 Mio** | 445,6 Mio | 44,1 % de moins |
| **Fluidité · fenêtre et son** | | | |
| Images distinctes | 2 400 / 2 400 | 2 400 / 2 400 | Égalité |
| Images à temps (< 40 ms) | 2 400 / 2 400 | 2 400 / 2 400 | Égalité |
| Images manquantes | 0 | 0 | Égalité |
| Présentations répétées | 🟢 **0** | 11 | 11 de moins |
| Retard médian | 🟢 **0,471 ms** | 1,599 ms | 70,5 % de moins |
| Retard au 95ᵉ percentile | 🟢 **1,470 ms** | 4,947 ms | 70,3 % de moins |
| Retard maximal | 🟢 **9,668 ms** | 18,354 ms | 47,3 % de moins |
| Retards ≥ 40 ms | 0 | 0 | Égalité |
| Retard max. à 25 i/s | 🟢 **2,406 ms** | 18,690 ms | 87,1 % de moins |
| Écart absolu médian à 25 i/s | 🟢 **1,058 ms** | 7,642 ms | 86,2 % de moins |
| Écart absolu P95 à 25 i/s | 🟢 **9,220 ms** | 13,126 ms | 29,8 % de moins |
| Écart absolu max. à 25 i/s | 🟢 **9,659 ms** | 18,690 ms | 48,3 % de moins |
| Lectures avec alerte audio | 0/12 | 0/12 | Égalité |
| Fréquence audio | 48 000 Hz | 48 000 Hz | Égalité |
| Trames audio par lecture | 384 000 | 383 980 | Compteurs distincts |
| **Fluidité · mémoire sans son** | | | |
| Images distinctes | 🟢 **2 400 / 2 400** | 2 396 / 2 400 | 4 de plus |
| Images à temps (< 40 ms) | 🟢 **2 400 / 2 400** | 2 396 / 2 400 | 4 de plus |
| Images manquantes | 🟢 **0** | 4 | 4 de moins |
| Présentations répétées | 0 | 0 | Égalité |
| Retard médian | 🟢 **0,092 ms** | 1,810 ms | 94,9 % de moins |
| Retard au 95ᵉ percentile | 🟢 **2,918 ms** | 6,138 ms | 52,5 % de moins |
| Retard maximal | 🟢 **10,413 ms** | 18,322 ms | 43,2 % de moins |
| Retards ≥ 40 ms | 0 | 0 | Égalité |
| Retard max. à 25 i/s | 🟢 **10,413 ms** | 18,739 ms | 44,4 % de moins |
| Écart absolu médian à 25 i/s | 🟢 **0,092 ms** | 8,052 ms | 98,9 % de moins |
| Écart absolu P95 à 25 i/s | 🟢 **2,918 ms** | 13,292 ms | 78,0 % de moins |
| Écart absolu max. à 25 i/s | 🟢 **10,413 ms** | 18,739 ms | 44,4 % de moins |
| **Qualité des images · contrôle séparé** | | | |
| Images identiques à FFmpeg | 1 472 / 1 472 | 1 472 / 1 472 | Égalité |
| **CPU stabilisé par film · fenêtre et son** | | | |
| H.264 1080p | 🟢 **1,16 s** | 1,29 s | 10,1 % de moins |
| H.264 4K | 🟢 **3,85 s** | 4,43 s | 13,1 % de moins |
| HEVC 1080p | 🟢 **1,01 s** | 1,29 s | 21,7 % de moins |
| HEVC 4K | 4,03 s | 🟢 **4,00 s** | 0,8 % de plus |
| **Pic mémoire par film · fenêtre et son** | | | |
| H.264 1080p | 🟢 **251,8 Mio** | 261,9 Mio | 3,8 % de moins |
| H.264 4K | 🟢 **627,1 Mio** | 645,1 Mio | 2,8 % de moins |
| HEVC 1080p | 🟢 **247,5 Mio** | 291,4 Mio | 15,1 % de moins |
| HEVC 4K | 🟢 **650,1 Mio** | 772,0 Mio | 15,8 % de moins |
| **CPU stabilisé par film · mémoire** | | | |
| H.264 1080p | 1,96 s | 🟢 **1,57 s** | 24,8 % de plus |
| H.264 4K | 7,88 s | 🟢 **7,35 s** | 7,2 % de plus |
| HEVC 1080p | 1,71 s | 🟢 **1,43 s** | 19,6 % de plus |
| HEVC 4K | 10,06 s | 🟢 **7,40 s** | 35,9 % de plus |
| **Pic mémoire par film · mémoire** | | | |
| H.264 1080p | 🟢 **144,2 Mio** | 223,0 Mio | 35,3 % de moins |
| H.264 4K | 878,9 Mio | 🟢 **638,2 Mio** | 37,7 % de plus |
| HEVC 1080p | 🟢 **142,0 Mio** | 255,4 Mio | 44,4 % de moins |
| HEVC 4K | 🟢 **407,2 Mio** | 772,2 Mio | 47,3 % de moins |

</details>

Le **CPU stabilisé** mesure le temps de calcul au milieu du film. Un pourcentage en moins signifie que le lecteur demande moins de CPU pour lire les mêmes images. La vitesse demandée reste la même.

Le **retard** mesure le dépassement de l’échéance du lecteur. **À 25 i/s**, les deux lecteurs ont la même grille, une image toutes les 40 ms à partir de la première. L’écart absolu inclut les avances et les retards. Seule la première apparition de chaque image compte. Les absences et répétitions sont séparées. La mesure s’arrête à la remise au rendu. L’écran peut encore ajouter un délai.

Le **P95** est le seuil sous lequel se situent 95 % des observations. Sur la grille fixe, Sillage gagne **12/12** duels en mémoire et **10/12** en fenêtre au P95 de l’écart absolu. Pour le pire écart de chaque lecture, il en gagne **11/12** en mémoire et **12/12** en fenêtre.

Les deux modes utilisent la session ouverte. La [série 26](LECTURE-4K.md#série-26) sépare les 48 lectures de performance après échauffement des [48 lectures instrumentées](mesures/retards-26.jsonl) pour la fluidité. Les lignes marquées ² viennent des lectures instrumentées. Les compteurs de trames audio se situent à deux endroits différents. Leur écart ne suffit pas à établir une coupure. Le [contrôle des pixels](mesures/controle-26.jsonl) compare les plans YUV à FFmpeg avant conversion pour l’écran. Les [essais H.264 sous charge](LECTURE-4K.md#charge-de-la-série-26) comparent deux versions de Sillage hors classement.

### Détail de la série 26

**Sillage / VLC** dans chaque case. Les victoires comptent les duels gagnés sur la métrique indiquée. Les égalités ne rapportent aucun point. Les écarts sont calculés avant arrondi, avec VLC comme référence. Les chiffres par film sont les médianes de trois lectures sauf pour les cumuls, les maxima et les percentiles. Les pourcentages CPU sont rapportés à un cœur. Les données Apple TV proviennent des campagnes précédentes.

| Victoires sur 12 · Rust / VLC | CPU stabilisé | CPU total | Pic mémoire | Démarrage | Temps écoulé |
|---|---:|---:|---:|---:|---:|
| Mac M5 · mémoire | 2 / 🟢 **10** | 🟢 **11** / 1 | 🟢 **9** / 3 | 🟢 **12** / 0 | 🟢 **12** / 0 |
| Mac M5 · fenêtre et son | 🟢 **9** / 3 | 🟢 **12** / 0 | 🟢 **11** / 1 | 🟢 **10** / 2 | 🟢 **12** / 0 |

### Mac M5 · mémoire

[CPU stabilisé](mesures/perf-26.jsonl) · Sortie RGB sans son, entre les rappels 10 et 185. Sur les douze passages, Sillage cumule **66,02 s** de calcul et VLC **53,89 s** (+22,5 %). [Bilan](mesures/bilan-26.md)

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 1,96 / 🟢 **1,57** | 1,71 / 🟢 **1,43** | 7,88 / 🟢 **7,35** | 10,06 / 🟢 **7,40** |
| Écart CPU Rust | +24,8 % | +19,6 % | +7,2 % | +35,9 % |
| CPU total (s) | 🟢 **2,40** / 5,37 | 🟢 **2,16** / 4,51 | 🟢 **12,92** / 13,46 | 🟢 **11,71** / 13,10 |
| Pic mémoire (Mio) | 🟢 **144,2** / 223,0 | 🟢 **142,0** / 255,4 | 878,9 / 🟢 **638,2** | 🟢 **407,2** / 772,2 |
| Démarrage (ms) | 🟢 **190,1** / 3 613,7 | 🟢 **213,5** / 1 847,7 | 🟢 **1 542,0** / 8 333,9 | 🟢 **733,1** / 2 058,9 |
| Temps écoulé (s) | 🟢 **8,18** / 13,23 | 🟢 **8,19** / 11,34 | 🟢 **9,54** / 19,67 | 🟢 **8,72** / 12,45 |
| Cadence centrale (i/s) | 25,00 / 25,01 | 25,00 / 25,01 | 25,00 / 25,01 | 25,18 / 25,00 |
| Images Rust ou compteur VLC cumulés | 600 / 598 | 600 / 597 | 600 / 598 | 600 / 598 |
| Images distinctes ² | 🟢 **600** / 598 | 🟢 **600** / 599 | 600 / 600 | 🟢 **600** / 599 |
| Images manquantes ² | 🟢 **0** / 2 | 🟢 **0** / 1 | 0 / 0 | 🟢 **0** / 1 |
| Répétitions ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retard médian (ms) ² | 🟢 **0,027** / 1,534 | 🟢 **0,471** / 1,782 | 🟢 **0,035** / 2,039 | 🟢 **0,535** / 1,941 |
| Retard au 95ᵉ percentile (ms) ² | 🟢 **2,630** / 5,265 | 🟢 **2,663** / 6,656 | 🟢 **3,049** / 5,331 | 🟢 **3,080** / 6,719 |
| Retard maximal (ms) ² | 🟢 **2,696** / 10,017 | 🟢 **2,789** / 12,919 | 🟢 **10,413** / 18,322 | 🟢 **4,886** / 10,018 |
| Retards ≥ 40 ms ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retard maximal à 25 i/s (ms) ² | 🟢 **2,696** / 18,006 | 🟢 **2,789** / 18,739 | 🟢 **10,413** / 14,214 | 🟢 **4,886** / 15,769 |
| Écart absolu médian à 25 i/s (ms) ² | 🟢 **0,027** / 9,005 | 🟢 **0,471** / 10,402 | 🟢 **0,035** / 5,988 | 🟢 **0,535** / 6,793 |
| Écart absolu au 95ᵉ percentile à 25 i/s (ms) ² | 🟢 **2,630** / 13,242 | 🟢 **2,663** / 14,949 | 🟢 **3,049** / 8,634 | 🟢 **3,080** / 12,104 |
| Écart absolu maximal à 25 i/s (ms) ² | 🟢 **2,696** / 18,006 | 🟢 **2,789** / 18,739 | 🟢 **10,413** / 14,214 | 🟢 **4,886** / 15,769 |
| Avances ≥ 40 ms à 25 i/s ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retards ≥ 40 ms à 25 i/s ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Duels CPU stabilisé | 0 / 🟢 **3** | 1 / 🟢 **2** | 1 / 🟢 **2** | 0 / 🟢 **3** |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 28,0 / 22,4 | 24,4 / 20,4 | 112,6 / 105,0 | 153,5 / 105,7 |
| CPU moyen (% d’un cœur) | 29,4 / 32,0 | 26,4 / 40,7 | 131,7 / 72,9 | 132,7 / 108,4 |
| CPU utilisateur (s) | 2,325 / 4,864 | 2,126 / 4,132 | 12,205 / 12,464 | 11,415 / 12,245 |
| CPU système (s) | 0,078 / 0,501 | 0,035 / 0,374 | 0,640 / 0,996 | 0,299 / 0,807 |
| Écart CPU total Rust | −55,3 % | −52,0 % | −4,0 % | −10,5 % |
| Écart mémoire Rust | −35,3 % | −44,4 % | +37,7 % | −47,3 % |
| Écart démarrage Rust | −94,7 % | −88,4 % | −81,5 % | −64,4 % |
| Images Rust ou compteur VLC par lecture | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Tampons libérés | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Cadence globale avec démarrage (i/s) | 24,44 / 15,04 | 24,41 / 17,55 | 20,96 / 10,12 | 22,94 / 16,06 |
| Charge Mac au début | 9,42 / 13,71 | 18,67 / 20,86 | 13,20 / 12,62 | 16,99 / 15,98 |
| Charge Mac à la fin | 13,71 / 15,67 | 18,67 / 18,49 | 13,20 / 12,64 | 16,14 / 17,22 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Cadence (i/s) |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 1,63 / 🟢 **1,30** | 🟢 **1,96** / 3,01 | 173 / 223 | 146 / 714 | 200 / 199 | 25,00 / 25,01 |
| H.264 1080p | 2 | 1,96 / 🟢 **1,57** | 🟢 **2,40** / 5,37 | 136 / 222 | 190 / 3 614 | 200 / 199 | 25,00 / 25,01 |
| H.264 1080p | 3 | 2,02 / 🟢 **1,64** | 🟢 **2,52** / 5,39 | 144 / 224 | 426 / 7 025 | 200 / 200 | 25,02 / 25,01 |
| HEVC 1080p | 1 | 1,71 / 🟢 **1,65** | 🟢 **2,16** / 5,32 | 141 / 256 | 214 / 1 848 | 200 / 199 | 25,01 / 25,01 |
| HEVC 1080p | 2 | 2,10 / 🟢 **1,43** | 🟢 **2,51** / 4,51 | 155 / 255 | 193 / 6 140 | 200 / 199 | 25,00 / 25,01 |
| HEVC 1080p | 3 | 🟢 **1,33** / 1,38 | 🟢 **1,83** / 4,29 | 142 / 255 | 242 / 1 041 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 1 | 8,95 / 🟢 **6,89** | 12,92 / 🟢 **11,49** | 847 / 638 | 1 536 / 1 757 | 200 / 200 | 25,00 / 25,00 |
| H.264 4K | 2 | 7,47 / 🟢 **7,35** | 🟢 **11,37** / 13,46 | 879 / 635 | 1 542 / 9 085 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 3 | 🟢 **7,88** / 8,65 | 🟢 **13,13** / 14,34 | 1 008 / 639 | 1 964 / 8 334 | 200 / 199 | 25,00 / 25,01 |
| HEVC 4K | 1 | 10,86 / 🟢 **7,40** | 🟢 **12,15** / 12,84 | 407 / 772 | 689 / 1 413 | 200 / 199 | 25,00 / 25,00 |
| HEVC 4K | 2 | 10,06 / 🟢 **7,80** | 🟢 **11,29** / 13,92 | 408 / 773 | 733 / 2 059 | 200 / 200 | 25,18 / 24,99 |
| HEVC 4K | 3 | 10,05 / 🟢 **6,83** | 🟢 **11,71** / 13,10 | 325 / 772 | 824 / 7 267 | 200 / 199 | 26,73 / 25,01 |

</details>


### Mac M5 · fenêtre et son

[CPU stabilisé](mesures/fenetre-26.jsonl) · Surface de 1 920 × 1 080 avec son stéréo, entre 0,6 et 7,4 s après le signal de lecture. Sur les douze passages, Sillage cumule **31,31 s** de calcul et VLC **33,39 s** (−6,2 %). [Bilan](mesures/bilan-av-26.md)

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 🟢 **1,16** / 1,29 | 🟢 **1,01** / 1,29 | 🟢 **3,85** / 4,43 | 4,03 / 🟢 **4,00** |
| Écart CPU Rust | −10,1 % | −21,7 % | −13,1 % | +0,8 % |
| CPU total (s) | 🟢 **1,61** / 3,08 | 🟢 **1,47** / 3,15 | 🟢 **5,18** / 8,54 | 🟢 **5,33** / 7,07 |
| Pic mémoire (Mio) | 🟢 **251,8** / 261,9 | 🟢 **247,5** / 291,4 | 🟢 **627,1** / 645,1 | 🟢 **650,1** / 772,0 |
| Démarrage (ms) | 🟢 **323,8** / 795,3 | 🟢 **329,5** / 803,3 | 🟢 **816,7** / 1 356,5 | 932,8 / 🟢 **814,9** |
| Temps écoulé (s) | 🟢 **8,38** / 9,56 | 🟢 **8,38** / 9,61 | 🟢 **8,87** / 10,36 | 🟢 **8,99** / 9,76 |
| Images Rust ou compteur VLC cumulés | 600 / 501 | 600 / 501 | 600 / 501 | 600 / 501 |
| Images distinctes ² | 600 / 600 | 600 / 600 | 600 / 600 | 600 / 600 |
| Images manquantes ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Répétitions ² | 🟢 **0** / 3 | 🟢 **0** / 2 | 🟢 **0** / 3 | 🟢 **0** / 3 |
| Retard médian (ms) ² | 🟢 **0,456** / 1,510 | 🟢 **0,528** / 1,657 | 🟢 **0,469** / 1,696 | 🟢 **0,514** / 1,522 |
| Retard au 95ᵉ percentile (ms) ² | 🟢 **1,459** / 5,295 | 🟢 **1,479** / 5,376 | 🟢 **1,415** / 4,437 | 🟢 **1,472** / 4,812 |
| Retard maximal (ms) ² | 🟢 **6,389** / 10,020 | 🟢 **3,007** / 10,039 | 🟢 **6,812** / 16,528 | 🟢 **9,668** / 18,354 |
| Retards ≥ 40 ms ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retard maximal à 25 i/s (ms) ² | 🟢 **1,803** / 18,690 | 🟢 **2,406** / 18,482 | 🟢 **1,499** / 18,062 | 🟢 **1,091** / 12,066 |
| Écart absolu médian à 25 i/s (ms) ² | 🟢 **1,377** / 9,373 | 🟢 **0,348** / 10,245 | 🟢 **1,815** / 2,304 | 8,581 / 🟢 **6,455** |
| Écart absolu au 95ᵉ percentile à 25 i/s (ms) ² | 🟢 **6,229** / 13,880 | 🟢 **0,904** / 13,946 | 6,606 / 🟢 **4,897** | 9,507 / 🟢 **8,531** |
| Écart absolu maximal à 25 i/s (ms) ² | 🟢 **6,459** / 18,690 | 🟢 **2,406** / 18,482 | 🟢 **6,790** / 18,062 | 🟢 **9,659** / 12,066 |
| Avances ≥ 40 ms à 25 i/s ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retards ≥ 40 ms à 25 i/s ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Sauts Rust / pertes VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Sous-alimentations Rust / tampons perdus VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Duels CPU stabilisé | 🟢 **3** / 0 | 🟢 **3** / 0 | 🟢 **2** / 1 | 1 / 🟢 **2** |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 17,1 / 19,0 | 14,9 / 19,0 | 56,6 / 65,2 | 59,2 / 58,8 |
| CPU moyen (% d’un cœur) | 19,3 / 32,2 | 17,5 / 32,3 | 58,1 / 74,5 | 59,8 / 72,4 |
| CPU utilisateur (s) | 1,530 / 2,829 | 1,399 / 2,905 | 5,027 / 8,036 | 5,146 / 6,729 |
| CPU système (s) | 0,089 / 0,255 | 0,068 / 0,241 | 0,152 / 0,455 | 0,188 / 0,340 |
| Écart CPU total Rust | −47,6 % | −53,4 % | −39,4 % | −24,5 % |
| Écart mémoire Rust | −3,8 % | −15,1 % | −2,8 % | −15,8 % |
| Écart démarrage Rust | −59,3 % | −59,0 % | −39,8 % | +14,5 % |
| Images Rust ou compteur VLC par lecture | 200 / 167 | 200 / 167 | 200 / 167 | 200 / 167 |
| Durée média (ms) | 8 005,6 / 7 939,0 | 8 007,4 / 7 870,0 | 8 004,0 / 7 943,0 | 8 004,9 / 7 939,0 |
| Fréquence audio (Hz) ² | 48 000 / 48 000 | 48 000 / 48 000 | 48 000 / 48 000 | 48 000 / 48 000 |
| Trames audio envoyées ² | 384 000 / 383 980 | 384 000 / 383 980 | 384 000 / 383 980 | 384 000 / 383 980 |
| Début mesure CPU (s) | 0,607 / 0,607 | 0,611 / 0,611 | 0,606 / 0,607 | 0,605 / 0,609 |
| Fin mesure CPU (s) | 7,407 / 7,403 | 7,411 / 7,410 | 7,407 / 7,407 | 7,406 / 7,406 |
| Charge Mac au début | 6,35 / 5,52 | 4,46 / 4,28 | 4,03 / 4,49 | 3,55 / 3,65 |
| Charge Mac à la fin | 5,52 / 5,29 | 4,28 / 4,18 | 4,40 / 4,49 | 3,49 / 3,55 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Sauts / pertes |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 🟢 **1,12** / 1,35 | 🟢 **1,59** / 3,14 | 261 / 262 | 330 / 794 | 200 / 167 | 0 / 0 |
| H.264 1080p | 2 | 🟢 **1,18** / 1,29 | 🟢 **1,64** / 3,08 | 250 / 262 | 324 / 795 | 200 / 167 | 0 / 0 |
| H.264 1080p | 3 | 🟢 **1,16** / 1,27 | 🟢 **1,61** / 3,06 | 252 / 262 | 322 / 798 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 1 | 🟢 **1,01** / 1,14 | 🟢 **1,47** / 3,35 | 248 / 292 | 335 / 3 256 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 2 | 🟢 **1,10** / 1,29 | 🟢 **1,54** / 3,10 | 247 / 291 | 301 / 798 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 3 | 🟢 **0,90** / 1,36 | 🟢 **1,31** / 3,15 | 250 / 291 | 329 / 803 | 200 / 167 | 0 / 0 |
| H.264 4K | 1 | 🟢 **3,85** / 5,46 | 🟢 **5,18** / 8,74 | 627 / 645 | 852 / 2 857 | 200 / 167 | 0 / 0 |
| H.264 4K | 2 | 🟢 **3,53** / 3,81 | 🟢 **4,82** / 6,60 | 614 / 644 | 817 / 830 | 200 / 167 | 0 / 0 |
| H.264 4K | 3 | 5,64 / 🟢 **4,43** | 🟢 **6,95** / 8,54 | 746 / 646 | 669 / 1 356 | 200 / 167 | 0 / 0 |
| HEVC 4K | 1 | 4,03 / 🟢 **3,98** | 🟢 **5,19** / 6,91 | 626 / 772 | 628 / 804 | 200 / 167 | 0 / 0 |
| HEVC 4K | 2 | 4,24 / 🟢 **4,00** | 🟢 **6,11** / 7,24 | 676 / 771 | 933 / 831 | 200 / 167 | 0 / 0 |
| HEVC 4K | 3 | 🟢 **3,55** / 4,01 | 🟢 **5,33** / 7,07 | 650 / 773 | 949 / 815 | 200 / 167 | 0 / 0 |

</details>

</details>

### Windows x64

#### Série 31 · lecteur autonome

Le 1er janvier 2027, la variante finale `fe0f42a` compilée pour x86-64-v3 a lu les quatre films à 25 images/s face à libVLC 3.0.21. Les deux lecteurs décodent en logiciel, sans fenêtre ni son. Les résultats concernent le lecteur autonome. Dock Player utilise une révision et un banc distincts.

Le temps CPU cumulé couvre les images 10 à 185. Les mesures comparent les mêmes films aux mêmes numéros de passage, après exclusion du tour accéléré et de toute paire dont un lecteur ne livre pas exactement 200 images.

| Film | Sillage | VLC | Écart CPU | Victoires Sillage / duels retenus |
|---|---:|---:|---:|---:|
| H.264 1080p | 🟢 **3,47 s** | 3,97 s | −12,6 % | 2/2 |
| HEVC 1080p | 🟢 **1,72 s** | 1,75 s | −1,8 % | 1/1 |
| H.264 4K | 🟢 **6,41 s** | 6,75 s | −5,1 % | 1/1 |
| HEVC 4K | — | — | — | 0/0 |
| **Total** | 🟢 **11,59 s** | 12,47 s | −7,0 % | 4/4 |

| Duel exclu | Essai | Images Sillage | Images VLC |
|---|---:|---:|---:|
| H.264 1080p | 3 | 200 | 199 |
| HEVC 1080p | 2 | 200 | 201 |
| HEVC 1080p | 3 | 200 | 199 |
| H.264 4K | 2 | 200 | 199 |
| H.264 4K | 3 | 200 | 201 |
| HEVC 4K | 1 | 200 | 199 |
| HEVC 4K | 2 | 200 | 199 |
| HEVC 4K | 3 | 200 | 199 |

La charge CPU du PC au début des passages mesurés varie de 3 à 76 %. Sur 2 400 images, Sillage signale un retard de 45,7 ms pendant la deuxième lecture HEVC 4K. Aucun des trois passages de ce film ne permet de classer le coût CPU.

Les 24 lectures de fluidité se déroulent séparément. Chaque lecteur doit livrer 2 400 images distinctes. Le seuil de retard est de 40 ms. Une compilation concurrente a commencé pendant les dernières traces 4K.

| Lecteur | Images distinctes | Manquantes | Répétitions | Retards |
|---|---:|---:|---:|
| Sillage | 2400 | 0 | 0 | 0 |
| VLC | 2397 | 3 | 1 | 0 |

#### Archives · série 16

Mesures de la révision [ccd7496](https://github.com/M4D135/sillage/commit/ccd7496), antérieure au décodage par blocs.

**VLC gagne les 12 passages en CPU stabilisé.** Sillage x86-64-v3 utilise **85,2 % de CPU en plus**, contre 143,5 % lors de la campagne précédente. Sur les **7 duels à 200 images de chaque côté**, le surcoût est de **81,2 %**. Le temps CPU de Sillage baisse de **7,9 %** entre les deux séries. La charge du PC et le temps de VLC ont aussi changé.

**Images et retards.** Les lectures CPU de Sillage livrent 2 400 images sans retard de 40 ms. Dans les lectures séparées à 25 images/s, Sillage livre 2 400 images distinctes et VLC 2 392. VLC en manque huit et en répète trois. Aucun des deux lecteurs n’accumule 40 ms de retard sur les images livrées.

| CPU stabilisé cumulé | Sillage | VLC 3.0.21 | Sillage face à VLC | Victoires / duels à 200 images |
|---|---:|---:|---:|---:|
| H.264 1080p | 12,78 s | 🟢 **5,38 s** | 137,8 % de plus | 0/3 |
| HEVC 1080p | 9,19 s | 7,08 s | 29,8 % de plus | 0/1 |
| H.264 4K | 54,25 s | 23,81 s | 127,8 % de plus | 0/1 |
| HEVC 4K | 38,44 s | 25,64 s | 49,9 % de plus | 0/2 |
| **Total** | 114,66 s | 61,91 s | 85,2 % de plus | 0/7 |
| Dont duels à 200 images | 60,08 s | 🟢 **33,16 s** | 81,2 % de plus | 0/7 |

| Autres mesures en mémoire | Sillage | VLC 3.0.21 | Sillage face à VLC |
|---|---:|---:|---:|
| CPU total, démarrage inclus | 130,98 s | 80,09 s | 63,5 % de plus |
| Première image, médiane | 🟢 **365,3 ms** | 415,9 ms | 12,2 % de moins |
| Pic de mémoire jusqu’à l’image 185 | 🟢 **401,2 Mio** | 703,5 Mio | 43,0 % de moins |
| Lectures CPU avec un compte différent de 200 | 🟢 **0** | 5 | 100,0 % de moins |
| Images hors délai ou absentes à 25 images/s | 🟢 **0** | 8 | 100,0 % de moins |
| Images manquantes | 🟢 **0** | 8 | 100,0 % de moins |
| Images répétées | 🟢 **0** | 3 | 100,0 % de moins |
| Retards ≥ 40 ms sur l’horloge du lecteur | 0 | 0 | égalité |
| Retards ≥ 40 ms à 25 images/s | 0 | 0 | égalité |
| Avances ≥ 40 ms à 25 images/s | 0 | 0 | égalité |
| Retard maximal sur l’horloge du lecteur | 22,078 ms | 🟢 **10,000 ms** | 120,8 % de plus |
| Écart absolu à 25 images/s, médiane | 🟢 **0,348 ms** | 6,000 ms | 94,2 % de moins |
| Écart absolu à 25 images/s, 95ᵉ percentile | 🟢 **0,770 ms** | 14,000 ms | 94,5 % de moins |
| Écart absolu maximal à 25 images/s | 22,076 ms | 🟢 **19,000 ms** | 16,2 % de plus |

Sillage · charge du PC avant lancement (12/12), médiane 9,0 %, extrêmes 1 à 76 %.

libVLC · charge du PC avant lancement (12/12), médiane 6,5 %, extrêmes 1 à 40 %.

[Conditions](PLATEFORMES.md#nouvelle-série-cpu-sur-spark-et-windows-x86-64-v3) · [CPU](mesures/windows-perf-v3-16.jsonl) · [Retards](mesures/windows-retards-v3-16.jsonl) · [Pixels et dates](mesures/windows-pixels-v3-16.jsonl)

<details>
<summary>Série précédente sur Windows x64</summary>

**VLC consomme moins de CPU sur les 12 passages.** Sur les six duels à 200 images de chaque côté, Sillage utilise **148,2 % de CPU en plus**. Les six autres duels sont indicatifs. VLC y a livré quatre fois 199 images et deux fois 201. Le vert sur le CPU est réservé aux duels à compte égal.

**À 25 images/s**, Sillage livre **2 400 images à temps sur 2 400** et VLC **2 394**. Sur les six lectures incomplètes de cette série distincte, le dernier rappel de VLC manque. Aucun des deux lecteurs n’a présenté d’image avec 40 ms de retard ou plus.

| CPU stabilisé cumulé | Sillage | VLC 3.0.21 | Sillage face à VLC | Victoires / duels à 200 images |
|---|---:|---:|---:|---:|
| H.264 1080p | 12,56 s | 5,11 s | 145,9 % de plus | 0/2 |
| HEVC 1080p | 10,73 s | 5,42 s | 98,0 % de plus | 0/2 |
| H.264 4K | 54,73 s | 20,19 s | 171,1 % de plus | 0/1 |
| HEVC 4K | 46,48 s | 20,42 s | 127,6 % de plus | 0/1 |
| **Total** | 124,52 s | 51,14 s | 143,5 % de plus | 0/6 |
| Dont duels à 200 images | 49,17 s | 🟢 **19,81 s** | 148,2 % de plus | 0/6 |

| Autres mesures en mémoire | Sillage | VLC 3.0.21 | Sillage face à VLC |
|---|---:|---:|---:|
| CPU total, démarrage inclus | 140,62 s | 66,58 s | 111,2 % de plus |
| Première image, médiane | 321,1 ms | 🟢 **254,7 ms** | 26,1 % de plus |
| Pic de mémoire jusqu’à l’image 185 | 🟢 **403,9 Mio** | 703,9 Mio | 42,6 % de moins |
| Lectures CPU avec un compte différent de 200 | 🟢 **0** | 6 | 100,0 % de moins |
| Images hors délai ou absentes à 25 images/s | 🟢 **0** | 6 | 100,0 % de moins |
| Images manquantes | 🟢 **0** | 6 | 100,0 % de moins |
| Images répétées | 0 | 0 | égalité |
| Retards ≥ 40 ms sur l’horloge du lecteur | 0 | 0 | égalité |
| Retards ≥ 40 ms à 25 images/s | 0 | 0 | égalité |
| Avances ≥ 40 ms à 25 images/s | 0 | 0 | égalité |
| Retard maximal sur l’horloge du lecteur | 🟢 **3,584 ms** | 10,000 ms | 64,2 % de moins |
| Écart absolu à 25 images/s, médiane | 🟢 **0,407 ms** | 7,000 ms | 94,2 % de moins |
| Écart absolu à 25 images/s, 95ᵉ percentile | 🟢 **0,677 ms** | 13,000 ms | 94,8 % de moins |
| Écart absolu maximal à 25 images/s | 🟢 **3,583 ms** | 15,000 ms | 76,1 % de moins |

Les deux lecteurs décodent en logiciel sur le même PC sous Windows 11, sans fenêtre ni son. [Méthode et contrôles](PLATEFORMES.md#essais-sur-pc) · [Temps CPU](mesures/windows-perf-16.jsonl) · [Fluidité mesurée séparément](mesures/windows-retards-16.jsonl) · [Contrôles des pixels de Sillage](mesures/windows-pixels-16.jsonl).

</details>

### Spark Linux ARM64

**Sillage gagne les 12 duels et consomme 39,5 % de CPU en moins que VLC.** En H.264 4K, il en utilise **26,8 % de moins**, contre 11,9 % de plus lors de la campagne précédente. Les trois lecteurs livrent chacun 2 400 images. Les deux versions de Sillage n’ont aucun retard de 40 ms.

VLC est lui aussi plus rapide dans cette série, 53,51 s contre 63,11 s. À conditions égales, le nouveau Sillage dépense **29,0 % de CPU en moins** que le précédent, recompilé et lu en alternance avec lui.

| CPU stabilisé cumulé | Sillage | Sillage précédent | VLC 3.0.20 | Sillage face à VLC | Duels gagnés face à VLC |
|---|---:|---:|---:|---:|---:|
| H.264 1080p | 🟢 **2,83 s** | 4,31 s | 4,84 s | 41,5 % de moins | 3/3 |
| HEVC 1080p | 🟢 **3,27 s** | 4,27 s | 7,87 s | 58,4 % de moins | 3/3 |
| H.264 4K | 🟢 **11,87 s** | 18,40 s | 16,22 s | 26,8 % de moins | 3/3 |
| HEVC 4K | 🟢 **14,42 s** | 18,61 s | 24,58 s | 41,3 % de moins | 3/3 |
| **Total** | 🟢 **32,39 s** | 45,59 s | 53,51 s | 39,5 % de moins | 12/12 |

**Fluidité et démarrage, lectures séparées.** Chaque lecteur présente 2 400 images distinctes, toutes à l’heure. Le plus grand écart de Sillage à la cadence de 25 images/s est de **1,2 ms**, contre 9,9 ms pour VLC.

| Autres mesures en mémoire | Sillage | VLC 3.0.20 | Sillage face à VLC |
|---|---:|---:|---:|
| CPU total, démarrage inclus | 🟢 **38,89 s** | 75,54 s | 48,5 % de moins |
| Première image, médiane | 🟢 **123,1 ms** | 256,8 ms | 52,0 % de moins |
| Pic de mémoire sur les 12 lectures | 🟢 **384,0 Mio** | 765,4 Mio | 49,8 % de moins |
| Images manquantes | 0 | 0 | égalité |
| Images répétées | 0 | 0 | égalité |
| Retards ≥ 40 ms sur l’horloge du lecteur | 0 | 0 | égalité |
| Retards ≥ 40 ms à 25 images/s | 0 | 0 | égalité |
| Avances ≥ 40 ms à 25 images/s | 0 | 0 | égalité |
| Retard maximal sur l’horloge du lecteur | 1,182 ms | 🟢 **1,120 ms** | 5,5 % de plus |
| Écart absolu à 25 images/s, médiane | 🟢 **0,179 ms** | 6,495 ms | 97,2 % de moins |
| Écart absolu à 25 images/s, 95ᵉ percentile | 🟢 **0,523 ms** | 9,293 ms | 94,4 % de moins |
| Écart absolu maximal à 25 images/s | 🟢 **1,182 ms** | 9,903 ms | 88,1 % de moins |

| H.264 4K | Sillage | Sillage précédent | VLC 3.0.20 |
|---|---:|---:|---:|
| Première image médiane | 🟢 **113,1 ms** | 176,4 ms | 287,1 ms |
| Pic de mémoire | 🟢 **234,0 Mio** | 280,1 Mio | 623,0 Mio |

[Mesures CPU des trois lecteurs](mesures/spark-blocs-perf-16.jsonl) · [Horodatages](mesures/spark-blocs-retards-16.jsonl) · [Conditions et méthode](PLATEFORMES.md#décodage-par-blocs-série-sur-le-spark)

<details>
<summary>Campagne précédente, 9 duels sur 12</summary>

**Sillage gagne 9 duels sur 12 et consomme 8,8 % de CPU en moins que VLC.** En H.264 4K, il coûte encore **11,9 % de plus**, contre 19,5 % lors de la campagne précédente. Il gagne un des trois passages sur ce film. Les trois lecteurs livrent chacun 2 400 images. Les deux versions Rust n’ont aucun retard de 40 ms. Le retard de VLC n’est pas mesuré dans cette série CPU.

| CPU stabilisé cumulé | Sillage | Sillage CABAC précédent | VLC 3.0.20 | Sillage face à VLC | Duels gagnés face à VLC |
|---|---:|---:|---:|---:|---:|
| H.264 1080p | 5,42 s | 🟢 **5,27 s** | 5,29 s | 2,5 % de plus | 2/3 |
| HEVC 1080p | 5,18 s | 🟢 **5,09 s** | 8,57 s | 39,6 % de moins | 3/3 |
| H.264 4K | 21,86 s | 22,95 s | 🟢 **19,53 s** | 11,9 % de plus | 1/3 |
| HEVC 4K | 25,09 s | 🟢 **24,95 s** | 29,72 s | 15,6 % de moins | 3/3 |
| **Total** | 🟢 **57,55 s** | 58,26 s | 63,11 s | 8,8 % de moins | 9/12 |

| H.264 4K | Sillage | Sillage CABAC précédent | VLC 3.0.20 |
|---|---:|---:|---:|
| Première image médiane | 🟢 **199,7 ms** | 274,7 ms | 295,8 ms |
| Pic de mémoire | 🟢 **284,0 Mio** | 319,3 Mio | 624,9 Mio |

[Mesures des trois lecteurs](mesures/spark-file-16.jsonl) · [Conditions et méthode](PLATEFORMES.md#nouvelle-série-cpu-sur-spark-et-windows-x86-64-v3)

</details>

<details>
<summary>Série précédente avec et sans correctif CABAC</summary>

**Comparatif précédent en mémoire.** La variante Rust avec [correctif CABAC](PLATEFORMES.md#variante-cabac-du-spark) gagne **8 duels sur 12** et consomme **8,7 % de CPU en moins** que VLC sur l’ensemble des quatre films. Le correctif réduit le CPU de Sillage de **2,8 % en H.264 4K**. Sur ce film, Sillage utilise encore **19,5 % de plus que VLC**. [H.264 4K](mesures/spark-cabac-16.jsonl) · [Trois autres films](mesures/spark-cabac-suite-16.jsonl).

| CPU stabilisé cumulé | Sillage avec correctif | Sillage sans correctif | VLC 3.0.20 | Avec correctif face à VLC | Duels gagnés face à VLC |
|---|---:|---:|---:|---:|---:|
| H.264 1080p | 5,41 s | 5,68 s | 🟢 **5,35 s** | 1,1 % de plus | 2/3 |
| HEVC 1080p | 🟢 **5,30 s** | 5,44 s | 9,01 s | 41,2 % de moins | 3/3 |
| H.264 4K | 23,70 s | 24,38 s | 🟢 **19,84 s** | 19,5 % de plus | 0/3 |
| HEVC 4K | 22,90 s | 🟢 **22,75 s** | 28,55 s | 19,8 % de moins | 3/3 |
| **Total** | 🟢 **57,31 s** | 58,25 s | 62,75 s | 8,7 % de moins | 8/12 |

| H.264 4K | Sillage avec correctif | Sillage sans correctif | VLC 3.0.20 |
|---|---:|---:|---:|
| Première image médiane | 🟢 **285,0 ms** | 288,9 ms | 332,8 ms |
| Pic de mémoire | 320,2 Mio | 🟢 **319,8 Mio** | 623,6 Mio |

Les trois lecteurs ont livré 2 400 images chacun. Les deux versions de Sillage n’ont enregistré aucun retard de 40 ms ou plus. Le retard de VLC n’est pas mesuré dans cette série. Le correctif concerne le H.264. Les différences en HEVC reflètent la variabilité des mesures.

</details>

<details>
<summary>Premières séries, 6 et 8 duels sur 12</summary>

**Série compilée avec profilage.** Une vérification ultérieure montre que [le profil n’avait pas d’effet](PLATEFORMES.md#profil-de-compilation). Sillage gagne **6 duels sur 12** et fait jeu égal sur un autre. Les douze lectures utilisent 59,73 s de CPU contre 63,03 s pour VLC, soit 5,2 % de moins. En H.264 4K, Sillage utilise **23,7 % de plus** (25,27 s contre 20,43 s). [Relevé des 12 duels](mesures/spark-pgo-16.jsonl). Les tableaux suivants concernent la version sans profilage.

**Sans profilage, Sillage 0.16.0 utilise 9,7 % de CPU en moins que VLC et gagne 8 duels sur 12.** Le H.264 4K lui coûte encore 20,1 % de CPU en plus. Les deux lecteurs ont livré les 2 400 images attendues pendant les mesures CPU.

| CPU stabilisé cumulé | Sillage | VLC 3.0.20 | Sillage face à VLC | Duels gagnés par Sillage |
|---|---:|---:|---:|---:|
| H.264 1080p | 🟢 **5,26 s** | 5,30 s | 0,8 % de moins | 2/3 |
| HEVC 1080p | 🟢 **4,89 s** | 8,63 s | 43,3 % de moins | 3/3 |
| H.264 4K | 22,89 s | 🟢 **19,06 s** | 20,1 % de plus | 0/3 |
| HEVC 4K | 🟢 **21,71 s** | 27,61 s | 21,4 % de moins | 3/3 |
| **Total** | 🟢 **54,75 s** | 60,60 s | 9,7 % de moins | 8/12 |

| Autres mesures en mémoire | Sillage | VLC 3.0.20 | Sillage face à VLC |
|---|---:|---:|---:|
| CPU total, démarrage inclus | 🟢 **65,92 s** | 84,22 s | 21,7 % de moins |
| Première image, médiane | 🟢 **202,1 ms** | 248,9 ms | 18,8 % de moins |
| Pic de mémoire sur les 12 lectures | 🟢 **387,4 Mio** | 763,7 Mio | 49,3 % de moins |
| Images manquantes | 0 | 0 | égalité |
| Images répétées | 0 | 0 | égalité |
| Retards ≥ 40 ms sur l’horloge du lecteur | 0 | 0 | égalité |
| Retards ≥ 40 ms à 25 images/s | 0 | 0 | égalité |
| Avances ≥ 40 ms à 25 images/s | 0 | 0 | égalité |
| Retard maximal sur l’horloge du lecteur | 8,958 ms | 🟢 **0,823 ms** | 988,5 % de plus |
| Écart absolu à 25 images/s, médiane | 🟢 **0,178 ms** | 4,854 ms | 96,3 % de moins |
| Écart absolu à 25 images/s, 95ᵉ percentile | 🟢 **0,499 ms** | 16,151 ms | 96,9 % de moins |
| Écart absolu maximal à 25 images/s | 🟢 **8,957 ms** | 16,301 ms | 45,1 % de moins |

Même Spark, quatre films, trois passages par film. La fluidité est mesurée séparément sur 2 400 images par lecteur. Les essais en fenêtre virtuelle sur Linux concernent uniquement Sillage. [Protocole](PLATEFORMES.md#essais-sur-le-spark) · [CPU](mesures/spark-perf-16.jsonl) · [Horodatages](mesures/spark-retards-16.jsonl) · [Calcul du tableau](tools/retards/bilan-linux.py)

</details>

### Apple TV HD · Chambre

[Sillage](mesures/tvos-demarrage-18.jsonl) et [libVLC 3.0.23](mesures/tvos-chambre-16.jsonl) sur A8, vidéo en mémoire. CPU et cadence entre les images 10 et 185. Les mesures proviennent de campagnes distinctes. En H.264 4K, VLC s’est arrêté à 142 rappels. Aucun score de duel sur cette plateforme.

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 9,20 / **5,99** | **9,38** / 9,54 | 44,50 / — | 34,67 / **18,47** |
| Écart CPU Rust | +53,6 % | −1,7 % | — | +87,7 % |
| CPU total (s) | 11,35 / **7,22** | 11,17 / **11,09** | 51,42 / — | 40,50 / **23,34** |
| Pic mémoire (Mio) | **139,2** / 160,8 | **153,1** / 170,1 | 216,5 / — | **262,1** / 438,2 |
| Démarrage (ms) | 1 056,4 / **528,7** | 831,5 / **830,6** | 1 662,6 / — | **664,5** / 1 383,6 |
| Temps écoulé (s) | 9,02 / **8,52** | **8,79** / 8,83 | 31,25 / — | 22,27 / **15,93** |
| Cadence centrale (i/s) | 25,00 / 25,32 | 25,00 / 23,93 | 6,55 / — | 9,34 / 14,18 |
| Images Rust ou compteur VLC cumulé | 600 / 602 | 600 / 579 | 200 / 142 | 200 / 206 |
| Retard maximal (ms) | 1,37 / — | 1,36 / — | 21 708,27 / — | 13 695,58 / — |
| Retards ≥ 40 ms | 0 / — | 0 / — | 199 / — | 199 / — |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 131,5 / 86,7 | 134,0 / 130,1 | 166,6 / — | 184,9 / 149,7 |
| CPU moyen (% d’un cœur) | 125,6 / 84,9 | 126,6 / 125,4 | 164,6 / — | 181,9 / 146,5 |
| Écart CPU total Rust | +57,2 % | +0,7 % | — | +73,5 % |
| Écart mémoire Rust | −13,4 % | −10,0 % | — | −40,2 % |
| Écart démarrage Rust | +99,8 % | +0,1 % | — | −52,0 % |
| Images Rust ou compteur VLC par lecture | 200 / 200 | 200 / 192 | 200 / 142 | 200 / 206 |
| Compteur interne vidéo | — / 401 | — / 361 | — | — / 215 |
| Tampons libérés | — / 200 | — / 192 | — / 142 | — / 206 |
| Cadence globale avec démarrage (i/s) | 22,18 / 23,50 | 22,74 / 21,71 | 6,40 / — | 8,98 / 12,93 |
| Pertes déclarées | — / 0 | — / 0 | — | — / 0 |
| Retard de décodage maximal (ms) | 0,000 / — | 0,000 / — | 21 708,272 / — | 13 695,581 / — |
| Retard de réveil maximal (ms) | 1,371 / — | 1,360 / — | 0,000 / — | 0,000 / — |
| Première image tardive | — | — | 2 / — | 2 / — |
| Image la plus tardive | 198 / — | 193 / — | 197 / — | 198 / — |

</details>


<details>
<summary>8 passages par lecteur, campagnes distinctes</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Cadence (i/s) |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 9,20 / **6,01** | 11,35 / **7,22** | 140 / 161 | 1 273 / 529 | 200 / 200 | 25,00 / 25,32 |
| H.264 1080p | 2 | 9,20 / **5,99** | 11,33 / **7,25** | 139 / 161 | 1 056 / 529 | 200 / 202 | 25,00 / 25,32 |
| H.264 1080p | 3 | 9,24 / **5,98** | 11,37 / **7,16** | 139 / 161 | 1 056 / 543 | 200 / 200 | 25,00 / 25,05 |
| HEVC 1080p | 1 | **9,32** / 9,65 | **11,17** / 11,24 | 153 / 170 | 911 / 860 | 200 / 199 | 25,00 / 24,93 |
| HEVC 1080p | 2 | **9,41** / 9,54 | 11,17 / **11,02** | 152 / 168 | 831 / 810 | 200 / 188 | 25,00 / 23,44 |
| HEVC 1080p | 3 | **9,38** / 9,52 | 11,09 / 11,09 | 153 / 172 | 798 / 831 | 200 / 192 | 25,00 / 23,93 |
| H.264 4K | 1 | 44,50 / — | 51,42 / — | 217 / — | 1 663 / — | 200 / 142 | 6,55 / — |
| HEVC 4K | 1 | 34,67 / **18,47** | 40,50 / **23,34** | 262 / 438 | 665 / 1 384 | 200 / 206 | 9,34 / 14,18 |

</details>
