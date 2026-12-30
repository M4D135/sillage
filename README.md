# [Sillage Rust](GUIDE.md) vs [VLC](TIERS.md)

## [Comparatif](LECTURE-4K.md)

**Mac M5 · fenêtre et son · 12 lectures par lecteur.** La coche verte indique le meilleur résultat. Les égalités et les mesures indisponibles (—) restent neutres.

[![Comparatif global de Sillage Rust et VLC. La version texte suit le tableau.](mesures/comparatif-20.svg)](mesures/comparatif-20.svg)

<details>
<summary>Lire le tableau en texte</summary>

| Statistique | Sillage Rust | VLC 3.0.24 | Rust face à VLC |
|---|---:|---:|---:|
| **Performance globale** | | | |
| CPU stabilisé cumulé | 66,90 s | 🟢 **64,21 s** | 4,2 % de plus |
| CPU total cumulé | 🟢 **87,73 s** | 109,39 s | 19,8 % de moins |
| Démarrage médian | 🟢 **0,78 s** | 9,56 s | 91,8 % de moins |
| Durée médiane par lecture | 🟢 **8,86 s** | 19,70 s | 55,0 % de moins |
| Pic mémoire médian | 🟢 **411,5 Mio** | 448,2 Mio | 8,2 % de moins |
| **Fluidité, son et qualité d’image** | | | |
| Lectures sans incident signalé | 🟢 **12/12  ·  100 %** | 11/12  ·  91,7 % | +8,3 points |
| Sauts ou pertes vidéo déclarés | 0 | 0 | Égalité |
| Lectures avec incident audio | 🟢 **0/12** | 1/12 | 1 de moins |
| Images remises au rendu | 2 400 / 2 400 | — | — |
| Retard vidéo maximal | 1,001 ms | — | — |
| Images identiques à FFmpeg¹ | 1 472 / 1 472 | — | — |
| **CPU stabilisé par film** | | | |
| H.264 1080p | 2,68 s | 🟢 **2,15 s** | 24,7 % de plus |
| H.264 4K | 11,01 s | 🟢 **9,19 s** | 19,8 % de plus |
| HEVC 1080p | 🟢 **1,77 s** | 2,47 s | 28,3 % de moins |
| HEVC 4K | 🟢 **6,57 s** | 8,02 s | 18,1 % de moins |
| **Pic mémoire par film** | | | |
| H.264 1080p | 🟢 **250,0 Mio** | 260,5 Mio | 4,0 % de moins |
| H.264 4K | 680,5 Mio | 🟢 **611,8 Mio** | 11,2 % de plus |
| HEVC 1080p | 🟢 **225,1 Mio** | 269,9 Mio | 16,6 % de moins |
| HEVC 4K | 🟢 **587,8 Mio** | 731,1 Mio | 19,6 % de moins |

</details>

Les [12 lectures](mesures/fenetre-20.jsonl) couvrent quatre films de 8 s, trois fois chacun. Les écarts sont calculés avant arrondi, avec VLC comme référence. Les chiffres par film sont des médianes. VLC a signalé dix tampons audio perdus sur une seule lecture. Ses rappels vidéo ne permettent pas de compter les images distinctes présentées.

¹ [Contrôle séparé des décodeurs](LECTURE-4K.md#validation-des-décodeurs) sur 1 472 images comparées octet par octet à FFmpeg. La qualité d’image de VLC n’a pas été mesurée sur ce test.

## Détail des mesures

**Sillage / VLC** dans chaque case. Le point vert signale le plus grand nombre de victoires. Dans les tableaux par film, le coût ou le délai le plus bas est en gras. Les scores comptent les duels gagnés sur la métrique indiquée, indépendamment des pertes. Un tiret indique une mesure absente. Films de 8 s à 25 images/s, décodage logiciel, 30 décembre 2026.

| Victoires sur 12 · Rust / VLC | CPU stabilisé | CPU total | Pic mémoire | Démarrage | Temps écoulé |
|---|---:|---:|---:|---:|---:|
| Mac M5 · mémoire | 2 / 🟢 **10** | 🟢 **10** / 2 | 🟢 **12** / 0 | 🟢 **12** / 0 | 🟢 **12** / 0 |
| Mac M5 · fenêtre et son | 6 / 6 | 🟢 **11** / 1 | 🟢 **9** / 3 | 🟢 **12** / 0 | 🟢 **12** / 0 |

Médianes de trois lectures, sauf en 4K sur Apple TV où il y a un passage par lecteur. Les échauffements Mac sont exclus. Un écart négatif favorise Rust. Les images et incidents cumulés couvrent tous les passages mesurés. Les compteurs de VLC ne garantissent pas des images distinctes. Le démarrage correspond au premier rappel vidéo en mémoire et au signal de lecture en fenêtre. Les pourcentages CPU sont rapportés à un cœur et peuvent dépasser 100 %.

### Mac M5 · mémoire

[Sillage et libVLC 3.0.24](mesures/perf-20.jsonl) en RGB, sans son. CPU et cadence entre les rappels 10 et 185. Sillage a livré 2 400 images sur 2 400, dont 266 avec au moins 40 ms de retard, toutes en HEVC 1080p. VLC a émis 2 391 rappels.

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 1,89 / **1,42** | 2,34 / **1,61** | 7,06 / **4,06** | **6,12** / 7,08 |
| Écart CPU Rust | +33,1 % | +45,3 % | +73,9 % | −13,6 % |
| CPU total (s) | **2,36** / 4,53 | **2,75** / 5,38 | 8,50 / **7,38** | **7,74** / 11,92 |
| Pic mémoire (Mio) | **154,4** / 221,7 | **138,1** / 255,7 | **490,6** / 637,1 | **371,7** / 771,7 |
| Démarrage (ms) | **205,8** / 4 841,2 | **397,2** / 4 385,2 | **307,3** / 1 991,5 | **168,9** / 1 640,0 |
| Temps écoulé (s) | **8,19** / 14,29 | **8,38** / 14,86 | **8,29** / 11,12 | **8,14** / 11,65 |
| Cadence centrale (i/s) | 25,01 / 25,00 | 25,02 / 25,01 | 25,00 / 25,01 | 25,00 / 25,01 |
| Images ou rappels cumulés | 600 / 599 | 600 / 597 | 600 / 597 | 600 / 598 |
| Retard maximal (ms) | 23,41 / — | 3 506,21 / — | 23,71 / — | 21,43 / — |
| Retards ≥ 40 ms | 0 / — | 266 / — | 0 / — | 0 / — |
| Duels CPU stabilisé | 0 / **3** | 0 / **3** | 0 / **3** | **2** / 1 |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 27,0 / 20,3 | 30,0 / 23,0 | 100,8 / 58,0 | 87,4 / 101,1 |
| CPU moyen (% d’un cœur) | 28,7 / 31,7 | 31,4 / 36,2 | 102,4 / 65,4 | 90,9 / 79,9 |
| CPU utilisateur (s) | 2,298 / 4,139 | 2,650 / 4,937 | 8,273 / 6,996 | 7,605 / 11,234 |
| CPU système (s) | 0,066 / 0,391 | 0,097 / 0,479 | 0,213 / 0,386 | 0,133 / 0,687 |
| Écart CPU total Rust | −47,9 % | −49,0 % | +15,1 % | −35,1 % |
| Écart mémoire Rust | −30,3 % | −46,0 % | −23,0 % | −51,8 % |
| Écart démarrage Rust | −95,7 % | −90,9 % | −84,6 % | −89,7 % |
| Images ou rappels par lecture | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Compteur interne vidéo | 200 / 401 | 200 / 401 | 200 / 401 | 200 / 401 |
| Tampons libérés | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Cadence globale avec démarrage (i/s) | 24,43 / 13,93 | 23,88 / 13,39 | 24,14 / 17,90 | 24,56 / 17,07 |
| Charge Mac au début | 11,52 / 12,20 | 19,92 / 17,56 | 19,89 / 18,61 | 11,45 / 11,33 |
| Charge Mac à la fin | 10,51 / 12,20 | 20,46 / 17,56 | 18,61 / 15,83 | 11,33 / 11,36 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Cadence (i/s) |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 1,77 / **1,25** | **2,20** / 4,11 | 162 / 223 | 206 / 1 560 | 200 / 199 | 25,01 / 25,02 |
| H.264 1080p | 2 | 2,00 / **1,59** | **2,46** / 4,72 | 154 / 196 | 204 / 14 989 | 200 / 201 | 25,01 / 25,00 |
| H.264 1080p | 3 | 1,89 / **1,42** | **2,36** / 4,53 | 144 / 222 | 235 / 4 841 | 200 / 199 | 25,01 / 25,00 |
| HEVC 1080p | 1 | 2,34 / **1,49** | **2,75** / 5,68 | 152 / 255 | 397 / 2 301 | 200 / 199 | 25,27 / 25,02 |
| HEVC 1080p | 2 | 2,63 / **1,61** | **3,01** / 5,06 | 102 / 256 | 419 / 12 295 | 200 / 199 | 19,79 / 25,01 |
| HEVC 1080p | 3 | 2,10 / **1,64** | **2,59** / 5,38 | 138 / 256 | 253 / 4 385 | 200 / 199 | 25,02 / 25,00 |
| H.264 4K | 1 | 7,06 / **5,39** | **8,50** / 9,69 | 499 / 636 | 322 / 1 992 | 200 / 199 | 24,99 / 25,01 |
| H.264 4K | 2 | 7,13 / **4,06** | 8,52 / **7,38** | 491 / 637 | 307 / 3 476 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 3 | 5,52 / **3,48** | 6,86 / **6,66** | 483 / 638 | 303 / 1 482 | 200 / 199 | 25,00 / 25,00 |
| HEVC 4K | 1 | 4,77 / **3,53** | **5,76** / 6,79 | 359 / 772 | 169 / 1 183 | 200 / 200 | 25,02 / 25,01 |
| HEVC 4K | 2 | **7,00** / 7,08 | **8,16** / 11,92 | 372 / 773 | 164 / 1 640 | 200 / 199 | 25,00 / 25,00 |
| HEVC 4K | 3 | **6,12** / 7,95 | **7,74** / 14,01 | 398 / 770 | 534 / 7 851 | 200 / 199 | 24,99 / 25,02 |

</details>

### Mac M5 · fenêtre et son

[Sillage et libVLC 3.0.24](mesures/fenetre-20.jsonl) sur une surface de 1 920 × 1 080, son stéréo actif. CPU stabilisé entre 0,6 et 7,4 s. Sillage a présenté 2 400 images sur 2 400. Aucun saut ni manque de données audio côté Rust. VLC déclare zéro perte vidéo et dix tampons audio perdus. [Restitution conforme pour les deux lecteurs dans 11 des 12 duels](mesures/bilan-av-20.md).

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 2,68 / **2,15** | **1,77** / 2,47 | 11,01 / **9,19** | **6,57** / 8,02 |
| Écart CPU Rust | +24,7 % | −28,3 % | +19,8 % | −18,1 % |
| CPU total (s) | **3,67** / 6,59 | **2,59** / 5,51 | **13,97** / 14,06 | **8,63** / 11,12 |
| Pic mémoire (Mio) | **250,0** / 260,5 | **225,1** / 269,9 | 680,5 / **611,8** | **587,8** / 731,1 |
| Démarrage (ms) | **657,7** / 6 361,9 | **686,1** / 6 122,4 | **1 006,7** / 14 976,3 | **861,0** / 12 761,3 |
| Temps écoulé (s) | **8,73** / 16,24 | **8,76** / 15,71 | **9,10** / 25,53 | **8,94** / 23,11 |
| Images ou rappels cumulés | 600 / 502 | 600 / 501 | 600 / 504 | 600 / 501 |
| Retard maximal (ms) | 0,59 / — | 0,60 / — | 1,00 / — | 0,59 / — |
| Sauts Rust / pertes VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Sous-alimentations Rust / tampons perdus VLC | 0 / 10 | 0 / 0 | 0 / 0 | 0 / 0 |
| Duels CPU stabilisé | 0 / **3** | **3** / 0 | 0 / **3** | **3** / 0 |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 39,4 / 31,7 | 26,0 / 36,3 | 161,9 / 135,1 | 96,7 / 117,9 |
| CPU moyen (% d’un cœur) | 42,2 / 37,8 | 28,6 / 37,5 | 152,1 / 47,9 | 96,2 / 47,8 |
| CPU utilisateur (s) | 3,500 / 5,951 | 2,453 / 4,998 | 13,434 / 13,286 | 8,356 / 10,533 |
| CPU système (s) | 0,169 / 0,616 | 0,138 / 0,575 | 0,560 / 0,776 | 0,279 / 0,672 |
| Écart CPU total Rust | −44,3 % | −52,9 % | −0,7 % | −22,3 % |
| Écart mémoire Rust | −4,0 % | −16,6 % | +11,2 % | −19,6 % |
| Écart démarrage Rust | −89,7 % | −88,8 % | −93,3 % | −93,3 % |
| Images ou rappels par lecture | 200 / 167 | 200 / 167 | 200 / 168 | 200 / 167 |
| Compteur interne vidéo | — / 401 | — / 401 | — / 401 | — / 401 |
| Images remises au rendu | 200 / — | 200 / — | 200 / — | 200 / — |
| Images en surface partagée | 200 / — | 200 / — | 200 / — | 200 / — |
| Durée média (ms) | 8 004,9 / 7 834,0 | 8 003,4 / 7 928,0 | 8 003,5 / 7 931,0 | 8 003,6 / 7 934,0 |
| Fréquence audio (Hz) | 48 000 / — | 48 000 / — | 48 000 / — | 48 000 / — |
| Trames audio envoyées | 384 000 / — | 384 000 / — | 384 000 / — | 384 000 / — |
| Compteur interne audio | — / 751 | — / 751 | — / 751 | — / 751 |
| Tampons audio joués | — / 375 | — / 375 | — / 375 | — / 375 |
| Horodatages perdus | 0 / — | 0 / — | 0 / — | 0 / — |
| Annulations | 0 / — | 0 / — | 0 / — | 0 / — |
| Début mesure CPU (s) | 0,607 / 0,608 | 0,606 / 0,606 | 0,616 / 0,608 | 0,612 / 0,607 |
| Fin mesure CPU (s) | 7,408 / 7,407 | 7,414 / 7,411 | 7,417 / 7,406 | 7,404 / 7,406 |
| Charge Mac au début | 12,99 / 12,84 | 16,37 / 15,98 | 13,72 / 13,97 | 18,94 / 21,83 |
| Charge Mac à la fin | 12,97 / 12,84 | 17,41 / 16,36 | 13,97 / 14,66 | 17,59 / 18,94 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Sauts / pertes |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 2,57 / **2,15** | **3,59** / 6,59 | 250 / 261 | 658 / 6 362 | 200 / 167 | 0 / 0 |
| H.264 1080p | 2 | 2,90 / **2,84** | **3,91** / 6,62 | 254 / 258 | 691 / 16 749 | 200 / 168 | 0 / 0 |
| H.264 1080p | 3 | 2,68 / **1,97** | **3,67** / 5,89 | 243 / 261 | 625 / 5 975 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 1 | **1,77** / 2,47 | **2,59** / 6,15 | 256 / 267 | 994 / 6 122 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 2 | **1,72** / 2,51 | **2,48** / 5,44 | 225 / 270 | 590 / 15 546 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 3 | **1,86** / 1,93 | **2,73** / 5,51 | 225 / 286 | 686 / 5 246 | 200 / 167 | 0 / 0 |
| H.264 4K | 1 | 11,01 / **10,05** | **14,09** / 14,29 | 667 / 615 | 1 217 / 18 347 | 200 / 169 | 0 / 0 |
| H.264 4K | 2 | 10,99 / **9,19** | **13,85** / 14,06 | 689 / 612 | 1 007 / 6 288 | 200 / 168 | 0 / 0 |
| H.264 4K | 3 | 11,10 / **7,71** | 13,97 / **10,68** | 680 / 610 | 985 / 14 976 | 200 / 167 | 0 / 0 |
| HEVC 4K | 1 | **7,51** / 8,66 | **9,79** / 11,98 | 592 / 731 | 861 / 15 845 | 200 / 167 | 0 / 0 |
| HEVC 4K | 2 | **6,57** / 6,71 | **8,63** / 11,12 | 588 / 729 | 892 / 4 397 | 200 / 167 | 0 / 0 |
| HEVC 4K | 3 | **6,22** / 8,02 | **8,43** / 11,05 | 567 / 749 | 699 / 12 761 | 200 / 167 | 0 / 0 |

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
