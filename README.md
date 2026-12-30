# [Sillage Rust](GUIDE.md) vs [VLC](TIERS.md)

## Comparatif

**Sillage / VLC** dans chaque case. En gras, le coût ou le délai le plus bas, ou le plus grand nombre de victoires. Les scores comptent les duels gagnés sur la métrique indiquée, indépendamment des pertes. Un tiret indique une mesure absente. Films de 8 s à 25 images/s, décodage logiciel, 30 décembre 2026.

| Victoires sur 12 · Rust / VLC | CPU stabilisé | CPU total | Pic mémoire | Démarrage | Temps écoulé |
|---|---:|---:|---:|---:|---:|
| Mac M5 · mémoire | 3 / **9** | **11** / 1 | **12** / 0 | **12** / 0 | **12** / 0 |
| Mac M5 · fenêtre et son | 4 / **8** | **8** / 4 | **11** / 1 | **12** / 0 | **11** / 1 |

Médianes de trois lectures, sauf en 4K sur Apple TV où il y a un passage par lecteur. Les échauffements Mac sont exclus. Un écart négatif favorise Rust. Les images et incidents cumulés couvrent tous les passages mesurés. Les compteurs de VLC ne garantissent pas des images distinctes. Le démarrage correspond au premier rappel vidéo en mémoire et au signal de lecture en fenêtre. Les pourcentages CPU sont rapportés à un cœur et peuvent dépasser 100 %.

### Mac M5 · mémoire

[Sillage et libVLC 3.0.24](mesures/perf-18.jsonl) en RGB, sans son. CPU et cadence entre les rappels 10 et 185. Sillage a livré 2 400 images, dont 2 en retard. VLC a émis 2 388 rappels.

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 1,66 / **1,41** | **1,04** / 1,58 | 4,76 / **3,89** | 6,94 / **4,58** |
| Écart CPU Rust | +17,7 % | −34,2 % | +22,4 % | +51,5 % |
| CPU total (s) | **2,03** / 3,71 | **1,32** / 3,17 | **5,54** / 6,20 | **8,11** / 8,27 |
| Pic mémoire (Mio) | **142,8** / 222,6 | **138,0** / 255,0 | **370,2** / 635,5 | **405,2** / 772,3 |
| Démarrage (ms) | **170,9** / 2 395,7 | **113,6** / 839,8 | **247,2** / 764,1 | **250,5** / 1 484,1 |
| Temps écoulé (s) | **8,16** / 12,36 | **8,08** / 9,39 | **8,22** / 9,37 | **8,23** / 10,54 |
| Cadence centrale (i/s) | 25,00 / 25,01 | 25,00 / 25,01 | 25,00 / 25,01 | 25,01 / 25,01 |
| Images ou rappels cumulés | 600 / 597 | 600 / 597 | 600 / 597 | 600 / 597 |
| Retard maximal (ms) | 32,86 / — | 94,55 / — | 5,76 / — | 12,15 / — |
| Retards ≥ 40 ms | 0 / — | 2 / — | 0 / — | 0 / — |
| Duels CPU stabilisé | 1 / **2** | **2** / 1 | 0 / **3** | 0 / **3** |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 23,7 / 20,1 | 14,9 / 22,6 | 68,0 / 55,6 | 99,2 / 65,4 |
| CPU moyen (% d’un cœur) | 24,9 / 35,7 | 16,3 / 30,5 | 67,3 / 66,2 | 99,2 / 75,9 |
| CPU utilisateur (s) | 1,981 / 3,428 | 1,304 / 2,999 | 5,388 / 5,951 | 7,845 / 7,794 |
| CPU système (s) | 0,052 / 0,285 | 0,018 / 0,176 | 0,153 / 0,247 | 0,221 / 0,501 |
| Écart CPU total Rust | −45,2 % | −58,4 % | −10,6 % | −1,9 % |
| Écart mémoire Rust | −35,9 % | −45,9 % | −41,7 % | −47,5 % |
| Écart démarrage Rust | −92,9 % | −86,5 % | −67,6 % | −83,1 % |
| Images ou rappels par lecture | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Compteur interne vidéo | 200 / 401 | 200 / 401 | 200 / 401 | 200 / 401 |
| Tampons libérés | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Cadence globale avec démarrage (i/s) | 24,52 / 16,10 | 24,74 / 21,20 | 24,32 / 21,24 | 24,30 / 18,89 |
| Charge Mac au début | 8,47 / 9,12 | 9,69 / 9,24 | 5,12 / 4,87 | 7,57 / 9,47 |
| Charge Mac à la fin | 7,77 / 10,87 | 9,24 / 8,43 | 4,87 / 4,74 | 9,47 / 9,63 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Cadence (i/s) |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 1,66 / **1,43** | **2,03** / 3,44 | 139 / 221 | 171 / 906 | 200 / 199 | 25,00 / 25,01 |
| H.264 1080p | 2 | **1,33** / 1,41 | **1,66** / 3,71 | 143 / 223 | 137 / 2 396 | 200 / 199 | 25,00 / 25,00 |
| H.264 1080p | 3 | 2,01 / **1,40** | **2,35** / 4,74 | 160 / 223 | 275 / 2 750 | 200 / 199 | 25,01 / 25,01 |
| HEVC 1080p | 1 | 0,96 / **0,87** | **1,22** / 2,57 | 117 / 255 | 114 / 840 | 200 / 199 | 25,00 / 25,02 |
| HEVC 1080p | 2 | **1,04** / 1,74 | **1,32** / 3,54 | 146 / 255 | 115 / 3 053 | 200 / 199 | 25,00 / 25,01 |
| HEVC 1080p | 3 | **1,25** / 1,58 | **1,52** / 3,17 | 138 / 255 | 107 / 723 | 200 / 199 | 25,01 / 25,01 |
| H.264 4K | 1 | 4,83 / **3,89** | **5,55** / 6,20 | 306 / 637 | 225 / 759 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 2 | 4,67 / **3,36** | **5,45** / 5,96 | 383 / 635 | 247 / 850 | 200 / 199 | 24,99 / 25,00 |
| H.264 4K | 3 | 4,76 / **4,03** | **5,54** / 6,32 | 370 / 634 | 270 / 764 | 200 / 199 | 25,00 / 25,01 |
| HEVC 4K | 1 | 6,94 / **4,25** | 8,11 / **7,99** | 398 / 772 | 195 / 1 484 | 200 / 199 | 25,02 / 25,01 |
| HEVC 4K | 2 | 7,22 / **4,91** | **8,42** / 9,14 | 405 / 774 | 276 / 5 698 | 200 / 199 | 25,01 / 25,01 |
| HEVC 4K | 3 | 5,64 / **4,58** | **6,80** / 8,27 | 415 / 771 | 251 / 1 445 | 200 / 199 | 25,00 / 25,00 |

</details>

### Mac M5 · fenêtre et son

[Sillage et libVLC 3.0.24](mesures/fenetre-18.jsonl) sur une surface de 1 920 × 1 080, son stéréo actif. CPU stabilisé entre 0,6 et 7,4 s. Les 153 sauts de Sillage concernent deux lectures H.264 4K. VLC déclare 167 images affichées par lecture et zéro perte.

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 1,53 / **1,49** | **1,74** / 1,81 | 6,41 / **4,16** | 6,00 / **4,42** |
| Écart CPU Rust | +2,7 % | −3,9 % | +54,1 % | +35,7 % |
| CPU total (s) | **2,03** / 3,44 | **2,50** / 5,47 | 9,51 / **7,24** | 8,15 / **7,51** |
| Pic mémoire (Mio) | **246,2** / 264,8 | **275,5** / 294,2 | **544,3** / 654,0 | **599,9** / 772,4 |
| Démarrage (ms) | **291,5** / 910,2 | **605,4** / 1 826,1 | **708,5** / 858,9 | **571,8** / 805,1 |
| Temps écoulé (s) | **8,36** / 9,67 | **8,70** / 11,75 | **9,27** / 9,89 | **8,64** / 9,68 |
| Images ou rappels cumulés | 600 / 501 | 600 / 501 | 447 / 501 | 600 / 501 |
| Retard maximal (ms) | 0,61 / — | 22,94 / — | 1 494,28 / — | 0,62 / — |
| Sauts Rust / pertes VLC | 0 / 0 | 0 / 0 | 153 / 0 | 0 / 0 |
| Sous-alimentations Rust / tampons perdus VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Duels CPU stabilisé | **2** / 1 | **2** / 1 | 0 / **3** | 0 / **3** |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 22,5 / 21,9 | 25,6 / 26,6 | 94,2 / 61,2 | 88,3 / 65,0 |
| CPU moyen (% d’un cœur) | 24,3 / 35,6 | 29,1 / 44,1 | 95,6 / 73,2 | 94,2 / 77,8 |
| CPU utilisateur (s) | 1,938 / 3,172 | 2,368 / 4,934 | 9,162 / 6,891 | 7,806 / 7,180 |
| CPU système (s) | 0,094 / 0,275 | 0,128 / 0,537 | 0,329 / 0,356 | 0,341 / 0,350 |
| Écart CPU total Rust | −41,0 % | −54,4 % | +31,3 % | +8,6 % |
| Écart mémoire Rust | −7,0 % | −6,4 % | −16,8 % | −22,3 % |
| Écart démarrage Rust | −68,0 % | −66,8 % | −17,5 % | −29,0 % |
| Images ou rappels par lecture | 200 / 167 | 200 / 167 | 137 / 167 | 200 / 167 |
| Compteur interne vidéo | — / 401 | — / 401 | — / 401 | — / 401 |
| Images remises au rendu | 200 / — | 200 / — | 137 / — | 200 / — |
| Images en surface partagée | 200 / — | 200 / — | 137 / — | 200 / — |
| Durée média (ms) | 8 005,3 / 7 939,0 | 8 004,9 / 7 836,0 | 8 186,1 / 7 845,0 | 8 004,6 / 7 952,0 |
| Fréquence audio (Hz) | 48 000 / — | 48 000 / — | 48 000 / — | 48 000 / — |
| Trames audio envoyées | 384 000 / — | 384 000 / — | 384 000 / — | 384 000 / — |
| Compteur interne audio | — / 751 | — / 751 | — / 751 | — / 751 |
| Tampons audio joués | — / 375 | — / 375 | — / 375 | — / 375 |
| Horodatages perdus | 0 / — | 0 / — | 0 / — | 0 / — |
| Annulations | 0 / — | 0 / — | 0 / — | 0 / — |
| Début mesure CPU (s) | 0,607 / 0,606 | 0,607 / 0,606 | 0,606 / 0,603 | 0,607 / 0,606 |
| Fin mesure CPU (s) | 7,409 / 7,408 | 7,408 / 7,407 | 7,407 / 7,406 | 7,407 / 7,407 |
| Charge Mac au début | 6,58 / 6,18 | 16,57 / 15,46 | 7,70 / 4,14 | 8,67 / 9,41 |
| Charge Mac à la fin | 6,37 / 5,93 | 15,46 / 14,07 | 17,51 / 4,28 | 8,18 / 8,67 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Sauts / pertes |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 1,53 / **1,49** | **2,03** / 3,44 | 262 / 262 | 286 / 917 | 200 / 167 | 0 / 0 |
| H.264 1080p | 2 | **1,16** / 1,22 | **1,65** / 3,34 | 231 / 274 | 292 / 910 | 200 / 167 | 0 / 0 |
| H.264 1080p | 3 | **1,66** / 2,06 | **2,21** / 3,91 | 246 / 265 | 294 / 778 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 1 | 1,74 / **1,63** | **2,50** / 4,67 | 255 / 294 | 508 / 1 235 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 2 | **1,75** / 1,81 | **2,59** / 5,47 | 291 / 294 | 605 / 5 469 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 3 | **1,41** / 2,17 | **2,38** / 6,21 | 276 / 294 | 671 / 1 826 | 200 / 167 | 0 / 0 |
| H.264 4K | 1 | 4,99 / **3,82** | **6,19** / 6,73 | 587 / 652 | 418 / 821 | 200 / 167 | 0 / 0 |
| H.264 4K | 2 | 6,41 / **4,16** | 9,51 / **7,24** | 544 / 654 | 767 / 859 | 137 / 167 | 63 / 0 |
| H.264 4K | 3 | 7,66 / **4,91** | 9,90 / **8,89** | 468 / 662 | 708 / 1 292 | 110 / 167 | 90 / 0 |
| HEVC 4K | 1 | 6,00 / **3,64** | 8,15 / **6,91** | 600 / 772 | 578 / 2 892 | 200 / 167 | 0 / 0 |
| HEVC 4K | 2 | 4,81 / **4,42** | **6,01** / 7,53 | 578 / 775 | 322 / 805 | 200 / 167 | 0 / 0 |
| HEVC 4K | 3 | 6,73 / **4,43** | 8,87 / **7,51** | 618 / 772 | 572 / 797 | 200 / 167 | 0 / 0 |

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

### Mac M5 · contrôles à charge plus faible

Même comparaison sur les deux films touchés par des retards ou des sauts. Les six duels supplémentaires sont exclus des scores précédents. Rust livre les 1 200 images sans saut ni retard de 40 ms.

| Film · Rust / VLC | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Démarrage (ms) | Images / rappels | Duels CPU stabilisé |
|---|---:|---:|---:|---:|---:|---:|
| [Mémoire · HEVC 1080p](mesures/reprise-perf-18.jsonl) | **1,02** / 1,28 | **1,31** / 3,02 | **123,27** / 255,41 | **124,09** / 834,01 | 600 / 597 | **2** / 1 |
| [Fenêtre et son · H.264 4K](mesures/reprise-fenetre-18.jsonl) | 4,90 / **4,23** | **6,05** / 6,94 | **525,92** / 646,98 | **405,65** / 789,01 | 600 / 501 | 0 / **3** |
