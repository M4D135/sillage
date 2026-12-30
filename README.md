# [Sillage Rust](GUIDE.md) vs [VLC](TIERS.md)

## [Comparatif sur Mac M5](LECTURE-4K.md)

**CPU en lecture stabilisée.** Par rapport à VLC, Sillage consomme **10,4 % de moins** en mémoire et **19,8 % de moins** en fenêtre avec son. Sur la lecture complète, démarrage inclus, il consomme respectivement **37,0 % de moins** et **39,3 % de moins**.

**Fluidité à 25 images/s.** Sillage livre les **4 800 images à temps**, VLC **4 788**. Aucun des deux ne dépasse 40 ms de retard. Les [12 images absentes côté VLC](LECTURE-4K.md#dernière-image-en-mémoire) correspondent à la dernière image de chaque lecture en mémoire. Sur la grille fixe, le pire écart de Sillage est inférieur de **99,0 % en mémoire** et de **83,0 % en fenêtre**.

**CPU stabilisé par film.** Sillage gagne 7 des 8 comparaisons de médianes. VLC garde l’avantage sur le H.264 4K en mémoire avec **3,83 s contre 3,91 s** pour Sillage.

**H.264 et HEVC en 1080p et en 4K · 25 images/s.** Chaque lecteur passe trois fois sur chacun des quatre films dans chaque mode. Le vert indique la meilleure mesure comparable. Les égalités restent neutres.

[![CPU, mémoire, retards et qualité de Sillage et VLC. La version texte suit le tableau.](mesures/comparatif-25.svg)](mesures/comparatif-25.svg)

<details>
<summary>Lire le tableau en texte</summary>

| Statistique | Sillage Rust | VLC 3.0.24 | Rust face à VLC |
|---|---:|---:|---:|
| **Performances · fenêtre et son** | | | |
| CPU stabilisé cumulé | 🟢 **29,49 s** | 36,78 s | 19,8 % de moins |
| CPU total cumulé | 🟢 **39,74 s** | 65,45 s | 39,3 % de moins |
| Démarrage médian | 🟢 **0,403 s** | 0,798 s | 49,4 % de moins |
| Durée médiane par lecture | 🟢 **8,47 s** | 9,61 s | 11,8 % de moins |
| Pic mémoire médian | 🟢 **422,3 Mio** | 471,5 Mio | 10,4 % de moins |
| **Performances · mémoire sans son** | | | |
| CPU stabilisé cumulé | 🟢 **32,18 s** | 35,91 s | 10,4 % de moins |
| CPU total cumulé | 🟢 **38,43 s** | 61,00 s | 37,0 % de moins |
| Démarrage médian | 🟢 **0,180 s** | 0,791 s | 77,2 % de moins |
| Durée médiane par lecture | 🟢 **8,15 s** | 9,39 s | 13,2 % de moins |
| Pic mémoire médian | 🟢 **244,9 Mio** | 444,8 Mio | 44,9 % de moins |
| **Fluidité · fenêtre et son** | | | |
| Images distinctes | 2 400 / 2 400 | 2 400 / 2 400 | Égalité |
| Images à temps (< 40 ms) | 2 400 / 2 400 | 2 400 / 2 400 | Égalité |
| Images manquantes | 0 | 0 | Égalité |
| Présentations répétées | 🟢 **0** | 12 | 12 de moins |
| Retard médian | 🟢 **0,452 ms** | 1,096 ms | 58,8 % de moins |
| Retard au 95ᵉ percentile | 🟢 **0,557 ms** | 3,692 ms | 84,9 % de moins |
| Retard maximal | 🟢 **5,239 ms** | 7,617 ms | 31,2 % de moins |
| Retards ≥ 40 ms | 0 | 0 | Égalité |
| Retard max. à 25 i/s | 🟢 **1,670 ms** | 30,772 ms | 94,6 % de moins |
| Écart absolu médian à 25 i/s | 🟢 **0,274 ms** | 8,779 ms | 96,9 % de moins |
| Écart absolu P95 à 25 i/s | 🟢 **4,739 ms** | 26,503 ms | 82,1 % de moins |
| Écart absolu max. à 25 i/s | 🟢 **5,224 ms** | 30,772 ms | 83,0 % de moins |
| Lectures avec alerte audio | 0/12 | 0/12 | Égalité |
| Fréquence audio | 48 000 Hz | 48 000 Hz | Égalité |
| Trames audio par lecture | 384 000 | 383 980 | Compteurs distincts |
| **Fluidité · mémoire sans son** | | | |
| Images distinctes | 🟢 **2 400 / 2 400** | 2 388 / 2 400 | 12 de plus |
| Images à temps (< 40 ms) | 🟢 **2 400 / 2 400** | 2 388 / 2 400 | 12 de plus |
| Images manquantes | 🟢 **0** | 12 | 12 de moins |
| Présentations répétées | 0 | 0 | Égalité |
| Retard médian | 🟢 **0,027 ms** | 1,307 ms | 97,9 % de moins |
| Retard au 95ᵉ percentile | 🟢 **0,040 ms** | 4,174 ms | 99,0 % de moins |
| Retard maximal | 🟢 **0,176 ms** | 7,325 ms | 97,6 % de moins |
| Retards ≥ 40 ms | 0 | 0 | Égalité |
| Retard max. à 25 i/s | 🟢 **0,176 ms** | 17,312 ms | 99,0 % de moins |
| Écart absolu médian à 25 i/s | 🟢 **0,027 ms** | 8,915 ms | 99,7 % de moins |
| Écart absolu P95 à 25 i/s | 🟢 **0,040 ms** | 13,141 ms | 99,7 % de moins |
| Écart absolu max. à 25 i/s | 🟢 **0,176 ms** | 17,312 ms | 99,0 % de moins |
| **Qualité des images · contrôle séparé** | | | |
| Images identiques à FFmpeg | 1 472 / 1 472 | 1 472 / 1 472 | Égalité |
| **CPU stabilisé par film · fenêtre et son** | | | |
| H.264 1080p | 🟢 **1,30 s** | 1,96 s | 33,7 % de moins |
| H.264 4K | 🟢 **3,74 s** | 4,23 s | 11,6 % de moins |
| HEVC 1080p | 🟢 **1,43 s** | 1,92 s | 25,5 % de moins |
| HEVC 4K | 🟢 **3,53 s** | 4,39 s | 19,6 % de moins |
| **Pic mémoire par film · fenêtre et son** | | | |
| H.264 1080p | 🟢 **254,0 Mio** | 265,0 Mio | 4,1 % de moins |
| H.264 4K | 🟢 **629,9 Mio** | 647,7 Mio | 2,7 % de moins |
| HEVC 1080p | 🟢 **291,4 Mio** | 295,7 Mio | 1,4 % de moins |
| HEVC 4K | 🟢 **555,2 Mio** | 774,2 Mio | 28,3 % de moins |
| **CPU stabilisé par film · mémoire** | | | |
| H.264 1080p | 🟢 **1,56 s** | 1,84 s | 15,2 % de moins |
| H.264 4K | 3,91 s | 🟢 **3,83 s** | 2,1 % de plus |
| HEVC 1080p | 🟢 **1,56 s** | 1,86 s | 16,1 % de moins |
| HEVC 4K | 🟢 **3,68 s** | 4,55 s | 19,1 % de moins |
| **Pic mémoire par film · mémoire** | | | |
| H.264 1080p | 🟢 **157,0 Mio** | 223,1 Mio | 29,6 % de moins |
| H.264 4K | 🟢 **389,1 Mio** | 634,9 Mio | 38,7 % de moins |
| HEVC 1080p | 🟢 **142,0 Mio** | 255,4 Mio | 44,4 % de moins |
| HEVC 4K | 🟢 **321,8 Mio** | 770,8 Mio | 58,2 % de moins |

</details>

Le **CPU stabilisé** mesure le temps de calcul au milieu du film. Un pourcentage en moins signifie que le lecteur demande moins de CPU pour lire les mêmes images. La vitesse demandée reste la même.

Le **retard** mesure le dépassement de l’échéance du lecteur. **À 25 i/s**, les deux lecteurs ont la même grille, une image toutes les 40 ms à partir de la première. L’écart absolu inclut les avances et les retards. Seule la première apparition de chaque image compte. Les absences et répétitions sont séparées. La mesure s’arrête à la remise au rendu. L’écran peut encore ajouter un délai.

Le **P95** est le seuil sous lequel se situent 95 % des observations. Sur la grille fixe, Sillage gagne **12/12** duels en mémoire et **12/12** en fenêtre au P95 de l’écart absolu. Pour le pire écart de chaque lecture, il en gagne **12/12** en mémoire et **12/12** en fenêtre.

Le tableau utilise les lectures avec session ouverte. Le [premier essai en mémoire](LECTURE-4K.md#session-du-mac), commencé avec la session verrouillée, est conservé séparément. La [série 25](LECTURE-4K.md#série-25) sépare les 48 lectures de performance après échauffement des [48 lectures instrumentées](mesures/retards-25.jsonl) pour la fluidité. Les lignes marquées ² viennent des lectures instrumentées. Les compteurs de trames audio se situent à deux endroits différents. Leur écart ne suffit pas à établir une coupure. Le [contrôle des pixels](mesures/controle-25.jsonl) compare les plans YUV à FFmpeg avant conversion pour l’écran. Les [essais H.264 sous charge](LECTURE-4K.md#h264-4k-sous-charge) comparent deux versions de Sillage hors classement.

## Détail des mesures

**Sillage / VLC** dans chaque case. Les victoires comptent les duels gagnés sur la métrique indiquée. Les égalités ne rapportent aucun point. Les écarts sont calculés avant arrondi, avec VLC comme référence. Les chiffres par film sont les médianes de trois lectures sauf pour les cumuls, les maxima et les percentiles. Les pourcentages CPU sont rapportés à un cœur. Les données Apple TV proviennent des campagnes précédentes.

| Victoires sur 12 · Rust / VLC | CPU stabilisé | CPU total | Pic mémoire | Démarrage | Temps écoulé |
|---|---:|---:|---:|---:|---:|
| Mac M5 · mémoire | 🟢 **9** / 3 | 🟢 **12** / 0 | 🟢 **12** / 0 | 🟢 **12** / 0 | 🟢 **12** / 0 |
| Mac M5 · fenêtre et son | 🟢 **11** / 1 | 🟢 **12** / 0 | 🟢 **11** / 1 | 🟢 **12** / 0 | 🟢 **12** / 0 |

### Mac M5 · mémoire

[CPU stabilisé](mesures/perf-25.jsonl) · Sortie RGB sans son, entre les rappels 10 et 185. Sur les douze passages, Sillage cumule **32,18 s** de calcul et VLC **35,91 s** (−10,4 %). [Bilan](mesures/bilan-25.md)

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 🟢 **1,56** / 1,84 | 🟢 **1,56** / 1,86 | 3,91 / 🟢 **3,83** | 🟢 **3,68** / 4,55 |
| Écart CPU Rust | −15,2 % | −16,1 % | +2,1 % | −19,1 % |
| CPU total (s) | 🟢 **1,82** / 3,48 | 🟢 **1,81** / 3,55 | 🟢 **4,78** / 6,18 | 🟢 **4,39** / 7,12 |
| Pic mémoire (Mio) | 🟢 **157,0** / 223,1 | 🟢 **142,0** / 255,4 | 🟢 **389,1** / 634,9 | 🟢 **321,8** / 770,8 |
| Démarrage (ms) | 🟢 **103,2** / 733,4 | 🟢 **93,3** / 754,9 | 🟢 **419,2** / 785,8 | 🟢 **254,6** / 820,8 |
| Temps écoulé (s) | 🟢 **8,07** / 9,33 | 🟢 **8,06** / 9,55 | 🟢 **8,40** / 9,38 | 🟢 **8,23** / 9,40 |
| Cadence centrale (i/s) | 25,00 / 25,01 | 25,00 / 25,01 | 25,00 / 25,01 | 25,00 / 25,00 |
| Images Rust ou compteur VLC cumulés | 600 / 597 | 600 / 597 | 600 / 597 | 600 / 597 |
| Images distinctes ² | 🟢 **600** / 597 | 🟢 **600** / 597 | 🟢 **600** / 597 | 🟢 **600** / 597 |
| Images manquantes ² | 🟢 **0** / 3 | 🟢 **0** / 3 | 🟢 **0** / 3 | 🟢 **0** / 3 |
| Répétitions ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retard médian (ms) ² | 🟢 **0,026** / 1,259 | 🟢 **0,028** / 1,362 | 🟢 **0,028** / 1,288 | 🟢 **0,027** / 1,304 |
| Retard au 95ᵉ percentile (ms) ² | 🟢 **0,036** / 4,379 | 🟢 **0,051** / 4,432 | 🟢 **0,036** / 3,888 | 🟢 **0,039** / 4,051 |
| Retard maximal (ms) ² | 🟢 **0,086** / 5,024 | 🟢 **0,079** / 7,325 | 🟢 **0,071** / 5,013 | 🟢 **0,176** / 5,017 |
| Retards ≥ 40 ms ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retard maximal à 25 i/s (ms) ² | 🟢 **0,086** / 13,684 | 🟢 **0,079** / 17,312 | 🟢 **0,071** / 9,607 | 🟢 **0,176** / 10,763 |
| Écart absolu médian à 25 i/s (ms) ² | 🟢 **0,026** / 9,861 | 🟢 **0,028** / 11,442 | 🟢 **0,028** / 5,581 | 🟢 **0,027** / 6,778 |
| Écart absolu au 95ᵉ percentile à 25 i/s (ms) ² | 🟢 **0,036** / 12,972 | 🟢 **0,051** / 14,505 | 🟢 **0,036** / 8,184 | 🟢 **0,039** / 9,624 |
| Écart absolu maximal à 25 i/s (ms) ² | 🟢 **0,086** / 13,684 | 🟢 **0,079** / 17,312 | 🟢 **0,071** / 9,607 | 🟢 **0,176** / 10,763 |
| Avances ≥ 40 ms à 25 i/s ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retards ≥ 40 ms à 25 i/s ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Duels CPU stabilisé | 🟢 **3** / 0 | 🟢 **3** / 0 | 0 / 🟢 **3** | 🟢 **3** / 0 |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 22,3 / 26,3 | 22,3 / 26,6 | 55,9 / 54,7 | 52,6 / 65,0 |
| CPU moyen (% d’un cœur) | 22,5 / 34,9 | 22,4 / 37,9 | 56,9 / 65,9 | 53,3 / 75,7 |
| CPU utilisateur (s) | 1,768 / 3,282 | 1,783 / 3,352 | 4,678 / 5,927 | 4,337 / 6,863 |
| CPU système (s) | 0,052 / 0,201 | 0,027 / 0,239 | 0,101 / 0,247 | 0,053 / 0,252 |
| Écart CPU total Rust | −47,7 % | −49,0 % | −22,7 % | −38,3 % |
| Écart mémoire Rust | −29,6 % | −44,4 % | −38,7 % | −58,2 % |
| Écart démarrage Rust | −85,9 % | −87,6 % | −46,7 % | −69,0 % |
| Images Rust ou compteur VLC par lecture | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Tampons libérés | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Cadence globale avec démarrage (i/s) | 24,77 / 21,34 | 24,80 / 20,84 | 23,82 / 21,22 | 24,30 / 21,17 |
| Charge Mac au début | 1,75 / 1,88 | 1,42 / 1,59 | 2,02 / 2,02 | 1,66 / 1,78 |
| Charge Mac à la fin | 1,74 / 1,75 | 1,39 / 1,70 | 1,93 / 2,03 | 1,66 / 1,72 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Cadence (i/s) |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 🟢 **1,41** / 1,61 | 🟢 **1,66** / 3,25 | 168 / 223 | 103 / 733 | 200 / 199 | 25,00 / 25,01 |
| H.264 1080p | 2 | 🟢 **1,56** / 1,91 | 🟢 **1,82** / 3,58 | 152 / 222 | 107 / 2 483 | 200 / 199 | 25,00 / 25,01 |
| H.264 1080p | 3 | 🟢 **1,71** / 1,84 | 🟢 **1,98** / 3,48 | 157 / 223 | 103 / 731 | 200 / 199 | 25,00 / 25,01 |
| HEVC 1080p | 1 | 🟢 **1,50** / 1,86 | 🟢 **1,74** / 3,54 | 130 / 255 | 93 / 735 | 200 / 199 | 25,00 / 25,01 |
| HEVC 1080p | 2 | 🟢 **1,56** / 1,68 | 🟢 **1,81** / 3,55 | 142 / 255 | 101 / 755 | 200 / 199 | 25,00 / 25,00 |
| HEVC 1080p | 3 | 🟢 **1,66** / 2,02 | 🟢 **1,90** / 3,87 | 142 / 256 | 93 / 974 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 1 | 3,90 / 🟢 **3,83** | 🟢 **4,76** / 6,14 | 409 / 635 | 419 / 785 | 200 / 199 | 25,00 / 25,00 |
| H.264 4K | 2 | 3,92 / 🟢 **3,81** | 🟢 **4,80** / 6,18 | 389 / 634 | 429 / 797 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 3 | 3,91 / 🟢 **3,84** | 🟢 **4,78** / 6,22 | 389 / 636 | 416 / 786 | 200 / 199 | 25,00 / 25,01 |
| HEVC 4K | 1 | 🟢 **3,68** / 4,39 | 🟢 **4,39** / 6,91 | 322 / 769 | 255 / 815 | 200 / 199 | 25,00 / 25,00 |
| HEVC 4K | 2 | 🟢 **3,68** / 4,57 | 🟢 **4,40** / 7,16 | 322 / 771 | 272 / 821 | 200 / 199 | 25,00 / 25,01 |
| HEVC 4K | 3 | 🟢 **3,69** / 4,55 | 🟢 **4,39** / 7,12 | 322 / 772 | 254 / 827 | 200 / 199 | 25,00 / 25,00 |

</details>


### Mac M5 · fenêtre et son

[CPU stabilisé](mesures/fenetre-25.jsonl) · Surface de 1 920 × 1 080 avec son stéréo, entre 0,6 et 7,4 s après le signal de lecture. Sur les douze passages, Sillage cumule **29,49 s** de calcul et VLC **36,78 s** (−19,8 %). [Bilan](mesures/bilan-av-25.md)

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 🟢 **1,30** / 1,96 | 🟢 **1,43** / 1,92 | 🟢 **3,74** / 4,23 | 🟢 **3,53** / 4,39 |
| Écart CPU Rust | −33,7 % | −25,5 % | −11,6 % | −19,6 % |
| CPU total (s) | 🟢 **1,83** / 3,77 | 🟢 **1,91** / 3,81 | 🟢 **5,07** / 6,96 | 🟢 **4,65** / 7,32 |
| Pic mémoire (Mio) | 🟢 **254,0** / 265,0 | 🟢 **291,4** / 295,7 | 🟢 **629,9** / 647,7 | 🟢 **555,2** / 774,2 |
| Démarrage (ms) | 🟢 **331,4** / 805,6 | 🟢 **306,2** / 796,3 | 🟢 **627,7** / 787,5 | 🟢 **489,7** / 798,7 |
| Temps écoulé (s) | 🟢 **8,40** / 9,55 | 🟢 **8,36** / 9,57 | 🟢 **8,70** / 9,61 | 🟢 **8,56** / 9,64 |
| Images Rust ou compteur VLC cumulés | 600 / 501 | 600 / 501 | 600 / 501 | 600 / 501 |
| Images distinctes ² | 600 / 600 | 600 / 600 | 600 / 600 | 600 / 600 |
| Images manquantes ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Répétitions ² | 🟢 **0** / 3 | 🟢 **0** / 3 | 🟢 **0** / 3 | 🟢 **0** / 3 |
| Retard médian (ms) ² | 🟢 **0,458** / 1,192 | 🟢 **0,466** / 1,258 | 🟢 **0,442** / 0,928 | 🟢 **0,445** / 0,991 |
| Retard au 95ᵉ percentile (ms) ² | 🟢 **0,574** / 4,195 | 🟢 **0,570** / 3,986 | 🟢 **0,542** / 3,243 | 🟢 **0,531** / 3,310 |
| Retard maximal (ms) ² | 5,239 / 🟢 **5,014** | 🟢 **0,643** / 5,009 | 🟢 **0,705** / 7,617 | 🟢 **0,623** / 5,086 |
| Retards ≥ 40 ms ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retard maximal à 25 i/s (ms) ² | 🟢 **1,670** / 30,772 | 🟢 **0,572** / 14,505 | 🟢 **0,598** / 11,760 | 🟢 **0,476** / 10,221 |
| Écart absolu médian à 25 i/s (ms) ² | 🟢 **0,413** / 10,791 | 🟢 **0,394** / 10,697 | 🟢 **0,202** / 4,965 | 🟢 **0,238** / 5,663 |
| Écart absolu au 95ᵉ percentile à 25 i/s (ms) ² | 🟢 **4,888** / 28,485 | 🟢 **0,536** / 13,368 | 🟢 **0,522** / 7,273 | 🟢 **0,393** / 8,173 |
| Écart absolu maximal à 25 i/s (ms) ² | 🟢 **5,224** / 30,772 | 🟢 **0,624** / 14,505 | 🟢 **0,661** / 11,760 | 🟢 **0,476** / 10,221 |
| Avances ≥ 40 ms à 25 i/s ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retards ≥ 40 ms à 25 i/s ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Sauts Rust / pertes VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Sous-alimentations Rust / tampons perdus VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Duels CPU stabilisé | 🟢 **3** / 0 | 🟢 **3** / 0 | 🟢 **2** / 1 | 🟢 **3** / 0 |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 19,1 / 28,8 | 21,0 / 28,3 | 55,0 / 62,2 | 51,9 / 64,5 |
| CPU moyen (% d’un cœur) | 21,7 / 39,5 | 22,8 / 33,8 | 58,3 / 72,5 | 54,3 / 74,8 |
| CPU utilisateur (s) | 1,686 / 3,486 | 1,808 / 3,531 | 4,883 / 6,631 | 4,512 / 6,998 |
| CPU système (s) | 0,117 / 0,288 | 0,083 / 0,269 | 0,190 / 0,334 | 0,136 / 0,326 |
| Écart CPU total Rust | −51,6 % | −49,8 % | −27,2 % | −36,5 % |
| Écart mémoire Rust | −4,1 % | −1,4 % | −2,7 % | −28,3 % |
| Écart démarrage Rust | −58,9 % | −61,6 % | −20,3 % | −38,7 % |
| Images Rust ou compteur VLC par lecture | 200 / 167 | 200 / 167 | 200 / 167 | 200 / 167 |
| Durée média (ms) | 8 002,9 / 7 836,0 | 8 003,9 / 7 836,0 | 8 005,1 / 7 943,0 | 8 004,0 / 7 941,0 |
| Fréquence audio (Hz) ² | 48 000 / 48 000 | 48 000 / 48 000 | 48 000 / 48 000 | 48 000 / 48 000 |
| Trames audio envoyées ² | 384 000 / 383 980 | 384 000 / 383 980 | 384 000 / 383 980 | 384 000 / 383 980 |
| Début mesure CPU (s) | 0,604 / 0,608 | 0,606 / 0,608 | 0,607 / 0,607 | 0,606 / 0,607 |
| Fin mesure CPU (s) | 7,409 / 7,409 | 7,406 / 7,406 | 7,407 / 7,408 | 7,407 / 7,408 |
| Charge Mac au début | 1,97 / 2,45 | 6,91 / 6,14 | 4,25 / 4,57 | 3,30 / 3,66 |
| Charge Mac à la fin | 2,45 / 2,54 | 6,14 / 5,42 | 4,15 / 4,25 | 3,31 / 3,17 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Sauts / pertes |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 🟢 **1,28** / 2,27 | 🟢 **1,77** / 4,18 | 254 / 264 | 331 / 813 | 200 / 167 | 0 / 0 |
| H.264 1080p | 2 | 🟢 **1,42** / 1,73 | 🟢 **1,91** / 3,52 | 242 / 265 | 330 / 806 | 200 / 167 | 0 / 0 |
| H.264 1080p | 3 | 🟢 **1,30** / 1,96 | 🟢 **1,83** / 3,77 | 265 / 265 | 349 / 802 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 1 | 🟢 **0,85** / 1,36 | 🟢 **1,26** / 3,13 | 247 / 296 | 306 / 796 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 2 | 🟢 **1,43** / 1,92 | 🟢 **1,91** / 3,81 | 291 / 295 | 312 / 2 483 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 3 | 🟢 **1,56** / 2,12 | 🟢 **2,02** / 4,00 | 291 / 297 | 289 / 787 | 200 / 167 | 0 / 0 |
| H.264 4K | 1 | 🟢 **3,72** / 4,23 | 🟢 **5,07** / 6,97 | 630 / 646 | 628 / 790 | 200 / 167 | 0 / 0 |
| H.264 4K | 2 | 🟢 **3,74** / 4,26 | 🟢 **5,06** / 6,96 | 631 / 649 | 630 / 784 | 200 / 167 | 0 / 0 |
| H.264 4K | 3 | 3,79 / 🟢 **3,71** | 🟢 **5,11** / 6,48 | 630 / 648 | 623 / 788 | 200 / 167 | 0 / 0 |
| HEVC 4K | 1 | 🟢 **3,33** / 4,52 | 🟢 **4,48** / 8,09 | 569 / 774 | 621 / 2 999 | 200 / 167 | 0 / 0 |
| HEVC 4K | 2 | 🟢 **3,53** / 4,39 | 🟢 **4,65** / 7,32 | 553 / 774 | 490 / 799 | 200 / 167 | 0 / 0 |
| HEVC 4K | 3 | 🟢 **3,54** / 4,31 | 🟢 **4,68** / 7,21 | 555 / 775 | 458 / 793 | 200 / 167 | 0 / 0 |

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
