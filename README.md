# [Sillage Rust](GUIDE.md) vs [VLC](TIERS.md)

## [Comparatif](LECTURE-4K.md)

**Mac M5 · fenêtre et son · 12 lectures par lecteur.** La coche verte indique le meilleur résultat. Les égalités et les mesures indisponibles (—) restent neutres.

[![Comparatif global de Sillage Rust et VLC. La version texte suit le tableau.](mesures/comparatif-22.svg)](mesures/comparatif-22.svg)

<details>
<summary>Lire le tableau en texte</summary>

| Statistique | Sillage Rust | VLC 3.0.24 | Rust face à VLC |
|---|---:|---:|---:|
| **Performance globale** | | | |
| CPU stabilisé cumulé | 🟢 **46,79 s** | 48,86 s | 4,2 % de moins |
| CPU total cumulé | 🟢 **62,00 s** | 90,96 s | 31,8 % de moins |
| Démarrage médian | 🟢 **0,41 s** | 0,83 s | 50,7 % de moins |
| Durée médiane par lecture | 🟢 **8,50 s** | 9,82 s | 13,4 % de moins |
| Pic mémoire médian | 🟢 **439,6 Mio** | 468,2 Mio | 6,1 % de moins |
| **Fluidité, son et qualité d’image** | | | |
| Lectures sans incident signalé | 12/12  ·  100 % | 12/12  ·  100 % | Égalité |
| Sauts ou pertes vidéo déclarés | 0 | 0 | Égalité |
| Lectures avec incident audio | 0/12 | 0/12 | Égalité |
| Images remises au rendu | 2 400 / 2 400 | — | — |
| Retard vidéo maximal | 1,699 ms | — | — |
| Images identiques à FFmpeg¹ | 1 472 / 1 472 | — | — |
| **CPU stabilisé par film** | | | |
| H.264 1080p | 2,47 s | 🟢 **2,21 s** | 11,8 % de plus |
| H.264 4K | 🟢 **5,71 s** | 7,28 s | 21,6 % de moins |
| HEVC 1080p | 2,45 s | 🟢 **2,21 s** | 10,9 % de plus |
| HEVC 4K | 🟢 **4,02 s** | 4,45 s | 9,7 % de moins |
| **Pic mémoire par film** | | | |
| H.264 1080p | 273,9 Mio | 🟢 **261,8 Mio** | 4,6 % de plus |
| H.264 4K | 703,8 Mio | 🟢 **646,0 Mio** | 8,9 % de plus |
| HEVC 1080p | 338,5 Mio | 🟢 **290,5 Mio** | 16,5 % de plus |
| HEVC 4K | 🟢 **550,6 Mio** | 770,3 Mio | 28,5 % de moins |

</details>

Les [12 lectures](mesures/fenetre-22.jsonl) couvrent quatre films de 8 s, trois fois chacun. Les écarts sont calculés avant arrondi, avec VLC comme référence. Les chiffres par film sont des médianes. Les rappels vidéo de VLC ne permettent pas de compter les images distinctes présentées.

¹ [Contrôle séparé des décodeurs](LECTURE-4K.md#contrôle-des-pixels) sur 1 472 images comparées octet par octet à FFmpeg. La qualité d’image de VLC n’a pas été mesurée sur ce test.

## Détail des mesures

**Sillage / VLC** dans chaque case. Le point vert signale le plus grand nombre de victoires. Dans les tableaux par film, le coût ou le délai le plus bas est en gras. Les scores comptent les duels gagnés sur la métrique indiquée, indépendamment des pertes. Un tiret indique une mesure absente. Films de 8 s à 25 images/s, décodage logiciel, 30 décembre 2026.

| Victoires sur 12 · Rust / VLC | CPU stabilisé | CPU total | Pic mémoire | Démarrage | Temps écoulé |
|---|---:|---:|---:|---:|---:|
| Mac M5 · mémoire | 0 / 🟢 **12** | 🟢 **12** / 0 | 🟢 **12** / 0 | 🟢 **12** / 0 | 🟢 **12** / 0 |
| Mac M5 · fenêtre et son | 6 / 6 | 🟢 **12** / 0 | 3 / 🟢 **9** | 🟢 **12** / 0 | 🟢 **12** / 0 |

Médianes de trois lectures, sauf en 4K sur Apple TV où il y a un passage par lecteur. Les échauffements Mac sont exclus. Un écart négatif favorise Rust. Les images et incidents cumulés couvrent tous les passages mesurés. Les compteurs de VLC ne garantissent pas des images distinctes. Le démarrage correspond au premier rappel vidéo en mémoire et au signal de lecture en fenêtre. Les pourcentages CPU sont rapportés à un cœur et peuvent dépasser 100 %.

### Mac M5 · mémoire

[Sillage et libVLC 3.0.24](mesures/perf-22.jsonl) en RGB, sans son. CPU et cadence entre les rappels 10 et 185. Sillage a livré les 2 400 images. Les retards de 40 ms ou plus passent de [266](mesures/perf-20.jsonl) à **0**. Le CPU stabilisé cumulé reste **18,5 % plus élevé** que celui de VLC. VLC a émis 2 388 rappels.

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 1,93 / **1,75** | 2,03 / **1,68** | 4,69 / **3,96** | 4,85 / **4,06** |
| Écart CPU Rust | +10,3 % | +20,8 % | +18,4 % | +19,5 % |
| CPU total (s) | **2,20** / 3,48 | **2,34** / 3,57 | **5,54** / 6,32 | **5,59** / 6,79 |
| Pic mémoire (Mio) | **201,9** / 222,7 | **209,4** / 255,2 | **462,8** / 635,7 | **396,5** / 772,2 |
| Démarrage (ms) | **57,8** / 890,8 | **65,4** / 810,2 | **148,3** / 782,1 | **131,6** / 847,8 |
| Temps écoulé (s) | **8,03** / 9,62 | **8,04** / 9,55 | **8,13** / 9,39 | **8,11** / 9,51 |
| Cadence centrale (i/s) | 25,01 / 25,00 | 25,00 / 25,00 | 25,00 / 25,01 | 25,00 / 25,01 |
| Images ou rappels cumulés | 600 / 597 | 600 / 597 | 600 / 597 | 600 / 597 |
| Retard maximal (ms) | 19,82 / — | 14,83 / — | 5,04 / — | 5,81 / — |
| Retards ≥ 40 ms | 0 / — | 0 / — | 0 / — | 0 / — |
| Duels CPU stabilisé | 0 / **3** | 0 / **3** | 0 / **3** | 0 / **3** |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 27,6 / 25,0 | 29,0 / 24,0 | 67,0 / 56,6 | 69,3 / 58,0 |
| CPU moyen (% d’un cœur) | 27,4 / 36,6 | 29,0 / 37,4 | 68,1 / 67,6 | 69,0 / 71,4 |
| CPU utilisateur (s) | 2,095 / 3,244 | 2,273 / 3,360 | 5,364 / 6,087 | 5,500 / 6,529 |
| CPU système (s) | 0,106 / 0,262 | 0,065 / 0,213 | 0,176 / 0,244 | 0,086 / 0,258 |
| Écart CPU total Rust | −36,8 % | −34,6 % | −12,4 % | −17,6 % |
| Écart mémoire Rust | −9,3 % | −18,0 % | −27,2 % | −48,7 % |
| Écart démarrage Rust | −93,5 % | −91,9 % | −81,0 % | −84,5 % |
| Images ou rappels par lecture | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Compteur interne vidéo | 200 / 401 | 200 / 401 | 200 / 401 | 200 / 401 |
| Tampons libérés | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Cadence globale avec démarrage (i/s) | 24,91 / 20,70 | 24,87 / 20,83 | 24,59 / 21,20 | 24,66 / 20,93 |
| Charge Mac au début | 3,75 / 3,40 | 4,89 / 4,63 | 4,23 / 4,05 | 3,43 / 3,73 |
| Charge Mac à la fin | 3,75 / 3,28 | 4,76 / 4,89 | 4,05 / 3,88 | 3,88 / 3,43 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Cadence (i/s) |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 1,86 / **1,76** | **2,16** / 3,45 | 205 / 223 | 58 / 699 | 200 / 199 | 25,02 / 24,99 |
| H.264 1080p | 2 | 1,93 / **1,56** | **2,20** / 3,48 | 202 / 223 | 54 / 891 | 200 / 199 | 25,01 / 25,00 |
| H.264 1080p | 3 | 2,16 / **1,75** | **2,57** / 4,01 | 189 / 223 | 87 / 925 | 200 / 199 | 25,00 / 25,00 |
| HEVC 1080p | 1 | 2,03 / **1,65** | **2,32** / 3,57 | 209 / 256 | 65 / 906 | 200 / 199 | 24,99 / 25,00 |
| HEVC 1080p | 2 | 2,09 / **1,69** | **2,39** / 3,42 | 205 / 255 | 63 / 810 | 200 / 199 | 25,00 / 25,01 |
| HEVC 1080p | 3 | 1,99 / **1,68** | **2,34** / 3,60 | 211 / 255 | 78 / 804 | 200 / 199 | 25,00 / 25,00 |
| H.264 4K | 1 | 4,72 / **3,96** | **5,54** / 6,32 | 447 / 635 | 148 / 777 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 2 | 4,69 / **3,96** | **5,54** / 6,37 | 476 / 636 | 158 / 815 | 200 / 199 | 25,00 / 25,02 |
| H.264 4K | 3 | 4,67 / **3,74** | **5,48** / 6,13 | 463 / 637 | 148 / 782 | 200 / 199 | 25,00 / 25,00 |
| HEVC 4K | 1 | 4,29 / **3,93** | **5,06** / 6,79 | 335 / 772 | 133 / 848 | 200 / 199 | 25,00 / 25,01 |
| HEVC 4K | 2 | 4,85 / **4,28** | **5,59** / 7,42 | 397 / 773 | 129 / 1 028 | 200 / 199 | 24,99 / 25,00 |
| HEVC 4K | 3 | 5,04 / **4,06** | **5,81** / 6,61 | 413 / 772 | 132 / 816 | 200 / 199 | 25,00 / 25,01 |

</details>

### Mac M5 · fenêtre et son

[Sillage et libVLC 3.0.24](mesures/fenetre-22.jsonl) sur une surface de 1 920 × 1 080, son stéréo actif. CPU stabilisé entre 0,6 et 7,4 s. Sillage a présenté 2 400 images sur 2 400. Aucun saut ni manque de données audio côté Rust. VLC ne signale aucune perte vidéo ou audio. [Bilan des 12 duels](mesures/bilan-av-22.md).

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 2,47 / **2,21** | 2,45 / **2,21** | **5,71** / 7,28 | **4,02** / 4,45 |
| Écart CPU Rust | +11,8 % | +10,9 % | −21,6 % | −9,7 % |
| CPU total (s) | **3,60** / 6,63 | **3,05** / 4,36 | **8,02** / 13,17 | **5,22** / 7,36 |
| Pic mémoire (Mio) | 273,9 / **261,8** | 338,5 / **290,5** | 703,8 / **646,0** | **550,6** / 770,3 |
| Démarrage (ms) | **514,4** / 1 712,4 | **220,4** / 789,4 | **811,9** / 1 776,5 | **319,6** / 750,5 |
| Temps écoulé (s) | **8,59** / 11,92 | **8,31** / 9,75 | **8,91** / 12,11 | **8,42** / 9,66 |
| Images ou rappels cumulés | 600 / 501 | 600 / 501 | 600 / 502 | 600 / 501 |
| Retard maximal (ms) | 1,57 / — | 1,65 / — | 1,56 / — | 1,70 / — |
| Sauts Rust / pertes VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Sous-alimentations Rust / tampons perdus VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Duels CPU stabilisé | 0 / **3** | 1 / **2** | **2** / 1 | **3** / 0 |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 36,4 / 32,5 | 36,0 / 32,5 | 83,9 / 107,0 | 59,1 / 65,5 |
| CPU moyen (% d’un cœur) | 41,5 / 55,6 | 36,8 / 44,3 | 90,0 / 91,0 | 62,0 / 76,2 |
| CPU utilisateur (s) | 3,388 / 6,031 | 2,892 / 4,068 | 7,698 / 12,437 | 5,082 / 7,076 |
| CPU système (s) | 0,215 / 0,600 | 0,160 / 0,284 | 0,317 / 0,729 | 0,134 / 0,279 |
| Écart CPU total Rust | −45,7 % | −29,9 % | −39,1 % | −29,1 % |
| Écart mémoire Rust | +4,6 % | +16,5 % | +8,9 % | −28,5 % |
| Écart démarrage Rust | −70,0 % | −72,1 % | −54,3 % | −57,4 % |
| Images ou rappels par lecture | 200 / 167 | 200 / 167 | 200 / 167 | 200 / 167 |
| Compteur interne vidéo | — / 401 | — / 401 | — / 401 | — / 401 |
| Images remises au rendu | 200 / — | 200 / — | 200 / — | 200 / — |
| Images en surface partagée | 200 / — | 200 / — | 200 / — | 200 / — |
| Durée média (ms) | 8 006,6 / 7 835,0 | 8 000,2 / 7 946,0 | 8 007,4 / 7 967,0 | 8 008,0 / 7 984,0 |
| Fréquence audio (Hz) | 48 000 / — | 48 000 / — | 48 000 / — | 48 000 / — |
| Trames audio envoyées | 384 000 / — | 384 000 / — | 384 000 / — | 384 000 / — |
| Compteur interne audio | — / 751 | — / 751 | — / 751 | — / 751 |
| Tampons audio joués | — / 375 | — / 375 | — / 375 | — / 375 |
| Horodatages perdus | 0 / — | 0 / — | 0 / — | 0 / — |
| Annulations | 0 / — | 0 / — | 0 / — | 0 / — |
| Début mesure CPU (s) | 0,605 / 0,607 | 0,612 / 0,613 | 0,612 / 0,608 | 0,610 / 0,604 |
| Fin mesure CPU (s) | 7,404 / 7,411 | 7,414 / 7,406 | 7,412 / 7,413 | 7,409 / 7,405 |
| Charge Mac au début | 14,61 / 14,35 | 6,68 / 6,43 | 12,77 / 12,17 | 4,64 / 4,26 |
| Charge Mac à la fin | 14,35 / 12,40 | 6,43 / 5,98 | 11,83 / 12,49 | 4,52 / 4,30 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Sauts / pertes |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 2,02 / **1,73** | **3,02** / 5,53 | 271 / 262 | 480 / 1 712 | 200 / 167 | 0 / 0 |
| H.264 1080p | 2 | 2,47 / **2,21** | **3,60** / 6,63 | 295 / 262 | 608 / 1 711 | 200 / 167 | 0 / 0 |
| H.264 1080p | 3 | 2,96 / **2,28** | **4,04** / 6,92 | 274 / 262 | 514 / 1 842 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 1 | 2,45 / **2,16** | **3,20** / 4,19 | 338 / 290 | 331 / 789 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 2 | 2,46 / **2,21** | **3,05** / 4,36 | 330 / 290 | 203 / 729 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 3 | **2,11** / 2,42 | **2,67** / 4,42 | 341 / 291 | 220 / 880 | 200 / 167 | 0 / 0 |
| H.264 4K | 1 | 9,62 / **9,44** | **12,51** / 14,69 | 704 / 646 | 976 / 1 777 | 200 / 167 | 0 / 0 |
| H.264 4K | 2 | **5,71** / 7,28 | **8,02** / 13,17 | 736 / 646 | 812 / 5 292 | 200 / 168 | 0 / 0 |
| H.264 4K | 3 | **4,90** / 5,77 | **6,10** / 8,91 | 681 / 645 | 342 / 784 | 200 / 167 | 0 / 0 |
| HEVC 4K | 1 | **4,02** / 4,47 | **5,41** / 7,36 | 592 / 771 | 566 / 744 | 200 / 167 | 0 / 0 |
| HEVC 4K | 2 | **4,01** / 4,44 | **5,16** / 7,46 | 538 / 770 | 320 / 784 | 200 / 167 | 0 / 0 |
| HEVC 4K | 3 | **4,06** / 4,45 | **5,22** / 7,34 | 551 / 770 | 314 / 750 | 200 / 167 | 0 / 0 |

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
| Images ou rappels cumulés | 600 / 602 | 600 / 579 | 200 / 142 | 200 / 206 |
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
| Images ou rappels par lecture | 200 / 200 | 200 / 192 | 200 / 142 | 200 / 206 |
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
