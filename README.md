# [Sillage Rust](GUIDE.md) vs [VLC](TIERS.md)

## [Comparatif](LECTURE-4K.md)

**Sillage / VLC** dans chaque case. En gras, le coût ou le délai le plus bas, ou le plus grand nombre de victoires. Les scores comptent les duels gagnés sur la métrique indiquée, indépendamment des pertes. Un tiret indique une mesure absente. Films de 8 s à 25 images/s, décodage logiciel, 30 décembre 2026.

| Victoires sur 12 · Rust / VLC | CPU stabilisé | CPU total | Pic mémoire | Démarrage | Temps écoulé |
|---|---:|---:|---:|---:|---:|
| Mac M5 · mémoire 1 | 2 / **10** | **9** / 3 | **12** / 0 | **12** / 0 | **12** / 0 |
| Mac M5 · mémoire 2 | 6 / 6 | **11** / 1 | **12** / 0 | **12** / 0 | **12** / 0 |
| Mac M5 · fenêtre et son | 4 / **8** | **12** / 0 | **12** / 0 | **12** / 0 | **12** / 0 |

Les deux séries en mémoire utilisent les mêmes exécutables. La seconde a démarré à charge plus faible, avec le Mac verrouillé pendant une partie des mesures. Médianes de trois lectures, sauf en 4K sur Apple TV où il y a un passage par lecteur. Les échauffements Mac sont exclus. Un écart négatif favorise Rust. Les images et incidents cumulés couvrent tous les passages mesurés. Les compteurs de VLC ne garantissent pas des images distinctes. Le démarrage correspond au premier rappel vidéo en mémoire et au signal de lecture en fenêtre. Les pourcentages CPU sont rapportés à un cœur et peuvent dépasser 100 %.

### Mac M5 · mémoire 1

[Sillage et libVLC 3.0.24](mesures/perf-19.jsonl) en RGB, sans son. CPU et cadence entre les rappels 10 et 185. Sillage a livré 2 400 images, dont une avec 60 ms de retard. VLC a émis 2 389 rappels.

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 1,85 / **1,38** | 1,40 / 1,40 | 8,86 / **4,65** | 5,27 / **3,54** |
| Écart CPU Rust | +34,1 % | 0,0 % | +90,5 % | +48,9 % |
| CPU total (s) | **2,31** / 4,32 | **1,82** / 4,20 | 10,44 / **8,55** | **6,16** / 7,53 |
| Pic mémoire (Mio) | **139,9** / 222,5 | **137,5** / 255,1 | **490,6** / 634,8 | **389,2** / 771,1 |
| Démarrage (ms) | **219,7** / 4 272,6 | **226,3** / 4 036,0 | **375,7** / 2 225,7 | **138,5** / 1 252,5 |
| Temps écoulé (s) | **8,19** / 13,29 | **8,20** / 12,91 | **8,36** / 14,71 | **8,11** / 10,21 |
| Cadence centrale (i/s) | 25,00 / 25,01 | 25,00 / 25,01 | 25,00 / 25,00 | 25,00 / 25,00 |
| Images ou rappels cumulés | 600 / 598 | 600 / 597 | 600 / 597 | 600 / 597 |
| Retard maximal (ms) | 8,58 / — | 5,65 / — | 60,00 / — | 5,23 / — |
| Retards ≥ 40 ms | 0 / — | 0 / — | 1 / — | 0 / — |
| Duels CPU stabilisé | 0 / **3** | **2** / 1 | 0 / **3** | 0 / **3** |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 26,4 / 19,7 | 20,0 / 20,0 | 126,6 / 66,4 | 75,3 / 50,6 |
| CPU moyen (% d’un cœur) | 28,2 / 32,5 | 22,1 / 30,1 | 124,9 / 59,3 | 76,0 / 73,6 |
| CPU utilisateur (s) | 2,266 / 3,983 | 1,789 / 3,884 | 10,014 / 8,056 | 6,079 / 7,152 |
| CPU système (s) | 0,046 / 0,333 | 0,025 / 0,311 | 0,321 / 0,487 | 0,081 / 0,337 |
| Écart CPU total Rust | −46,5 % | −56,6 % | +22,1 % | −18,2 % |
| Écart mémoire Rust | −37,1 % | −46,1 % | −22,7 % | −49,5 % |
| Écart démarrage Rust | −94,9 % | −94,4 % | −83,1 % | −88,9 % |
| Images ou rappels par lecture | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Compteur interne vidéo | 200 / 401 | 200 / 401 | 200 / 401 | 200 / 401 |
| Tampons libérés | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Cadence globale avec démarrage (i/s) | 24,42 / 14,98 | 24,39 / 15,41 | 23,93 / 13,53 | 24,66 / 19,48 |
| Charge Mac au début | 9,32 / 9,07 | 8,19 / 8,09 | 12,89 / 13,61 | 10,21 / 9,71 |
| Charge Mac à la fin | 9,07 / 9,32 | 8,09 / 8,06 | 14,18 / 12,89 | 9,71 / 9,19 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Cadence (i/s) |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 1,80 / **1,34** | **2,30** / 4,19 | 136 / 223 | 221 / 1 332 | 200 / 199 | 24,99 / 25,01 |
| H.264 1080p | 2 | 1,93 / **1,38** | **2,39** / 4,35 | 146 / 222 | 220 / 4 273 | 200 / 200 | 25,00 / 25,02 |
| H.264 1080p | 3 | 1,85 / **1,42** | **2,31** / 4,32 | 140 / 222 | 212 / 4 274 | 200 / 199 | 25,01 / 25,00 |
| HEVC 1080p | 1 | **1,30** / 1,40 | **1,73** / 4,20 | 138 / 255 | 226 / 1 211 | 200 / 199 | 25,01 / 25,01 |
| HEVC 1080p | 2 | **1,40** / 1,56 | **1,82** / 4,57 | 141 / 230 | 262 / 11 478 | 200 / 199 | 25,00 / 25,01 |
| HEVC 1080p | 3 | 1,52 / **1,31** | **1,94** / 3,88 | 130 / 257 | 194 / 4 036 | 200 / 199 | 24,99 / 25,01 |
| H.264 4K | 1 | 9,18 / **4,70** | 10,96 / **8,73** | 488 / 636 | 636 / 2 226 | 200 / 199 | 25,01 / 25,01 |
| H.264 4K | 2 | 8,86 / **4,65** | 10,44 / **8,55** | 491 / 635 | 376 / 15 018 | 200 / 199 | 25,00 / 25,00 |
| H.264 4K | 3 | 6,79 / **4,15** | 8,17 / **7,60** | 535 / 634 | 324 / 1 266 | 200 / 199 | 25,00 / 25,00 |
| HEVC 4K | 1 | 5,29 / **4,17** | **6,59** / 8,13 | 407 / 772 | 423 / 1 253 | 200 / 199 | 25,00 / 25,00 |
| HEVC 4K | 2 | 5,27 / **3,54** | **6,16** / 7,53 | 385 / 771 | 138 / 1 455 | 200 / 199 | 25,00 / 25,00 |
| HEVC 4K | 3 | 4,30 / **3,53** | **5,11** / 7,02 | 389 / 771 | 135 / 1 169 | 200 / 199 | 25,00 / 25,00 |

</details>

### Mac M5 · mémoire 2

[Sillage et libVLC 3.0.24](mesures/perf-19b.jsonl) en RGB, sans son. CPU et cadence entre les rappels 10 et 185. Sillage a livré 2 400 images sans retard de 40 ms ou plus. VLC a émis 2 389 rappels.

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | **1,63** / 1,86 | **1,28** / 1,48 | 5,01 / **3,65** | 4,18 / **3,87** |
| Écart CPU Rust | −12,4 % | −13,5 % | +37,3 % | +8,0 % |
| CPU total (s) | **1,94** / 3,51 | **1,56** / 3,13 | **5,86** / 6,12 | **5,02** / 6,47 |
| Pic mémoire (Mio) | **140,0** / 223,3 | **134,2** / 255,6 | **465,5** / 635,4 | **380,8** / 769,6 |
| Démarrage (ms) | **117,3** / 729,7 | **103,1** / 737,0 | **169,3** / 787,6 | **141,8** / 830,6 |
| Temps écoulé (s) | **8,09** / 9,27 | **8,08** / 9,32 | **8,14** / 9,36 | **8,12** / 9,44 |
| Cadence centrale (i/s) | 25,00 / 25,01 | 25,00 / 25,01 | 25,00 / 25,01 | 25,00 / 25,01 |
| Images ou rappels cumulés | 600 / 597 | 600 / 597 | 600 / 597 | 600 / 598 |
| Retard maximal (ms) | 5,08 / — | 5,10 / — | 16,18 / — | 5,09 / — |
| Retards ≥ 40 ms | 0 / — | 0 / — | 0 / — | 0 / — |
| Duels CPU stabilisé | **3** / 0 | **3** / 0 | 0 / **3** | 0 / **3** |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 23,3 / 26,6 | 18,3 / 21,2 | 71,6 / 52,2 | 59,7 / 55,3 |
| CPU moyen (% d’un cœur) | 23,9 / 37,9 | 19,3 / 33,7 | 72,0 / 64,4 | 61,8 / 68,6 |
| CPU utilisateur (s) | 1,897 / 3,325 | 1,535 / 2,945 | 5,723 / 5,846 | 4,929 / 6,216 |
| CPU système (s) | 0,040 / 0,188 | 0,021 / 0,190 | 0,143 / 0,241 | 0,115 / 0,258 |
| Écart CPU total Rust | −44,8 % | −50,4 % | −4,1 % | −22,4 % |
| Écart mémoire Rust | −37,3 % | −47,5 % | −26,7 % | −50,5 % |
| Écart démarrage Rust | −83,9 % | −86,0 % | −78,5 % | −82,9 % |
| Images ou rappels par lecture | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Compteur interne vidéo | 200 / 401 | 200 / 401 | 200 / 401 | 200 / 401 |
| Tampons libérés | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Cadence globale avec démarrage (i/s) | 24,71 / 21,46 | 24,76 / 21,36 | 24,56 / 21,26 | 24,62 / 21,08 |
| Charge Mac au début | 3,24 / 2,97 | 2,52 / 2,74 | 2,87 / 3,59 | 4,40 / 4,58 |
| Charge Mac à la fin | 2,97 / 2,91 | 2,52 / 2,48 | 3,55 / 3,82 | 4,53 / 4,59 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Cadence (i/s) |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | **1,65** / 1,84 | **1,97** / 3,57 | 155 / 223 | 117 / 794 | 200 / 199 | 24,99 / 25,02 |
| H.264 1080p | 2 | **1,55** / 1,86 | **1,90** / 3,46 | 137 / 223 | 142 / 730 | 200 / 199 | 25,01 / 25,01 |
| H.264 1080p | 3 | **1,63** / 1,92 | **1,94** / 3,51 | 140 / 223 | 116 / 710 | 200 / 199 | 25,00 / 25,01 |
| HEVC 1080p | 1 | **1,20** / 1,41 | **1,47** / 3,02 | 134 / 255 | 102 / 724 | 200 / 199 | 25,02 / 25,00 |
| HEVC 1080p | 2 | **1,42** / 1,82 | **1,72** / 3,65 | 133 / 256 | 126 / 837 | 200 / 199 | 25,00 / 25,01 |
| HEVC 1080p | 3 | **1,28** / 1,48 | **1,56** / 3,13 | 134 / 258 | 103 / 737 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 1 | 4,95 / **3,90** | **5,77** / 6,18 | 450 / 633 | 169 / 772 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 2 | 5,01 / **3,65** | **5,86** / 6,12 | 474 / 635 | 169 / 843 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 3 | 5,09 / **3,63** | 5,96 / **5,92** | 465 / 635 | 169 / 788 | 200 / 199 | 25,00 / 25,00 |
| HEVC 4K | 1 | 4,04 / **3,87** | **4,75** / 6,45 | 381 / 768 | 126 / 814 | 200 / 199 | 25,00 / 25,01 |
| HEVC 4K | 2 | 4,18 / **3,91** | **5,02** / 6,47 | 377 / 770 | 142 / 831 | 200 / 199 | 25,00 / 25,01 |
| HEVC 4K | 3 | 4,37 / **3,76** | **5,62** / 6,96 | 403 / 770 | 459 / 853 | 200 / 200 | 24,98 / 25,01 |

</details>

### Mac M5 · fenêtre et son

[Sillage et libVLC 3.0.24](mesures/fenetre-19.jsonl) sur une surface de 1 920 × 1 080, son stéréo actif. CPU stabilisé entre 0,6 et 7,4 s. Sillage a présenté 2 400 images sur 2 400, sans saut ni sous-alimentation audio. VLC déclare 0 pertes vidéo.

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 1,17 / **1,16** | **1,31** / 2,14 | 4,93 / **4,22** | 4,27 / **4,20** |
| Écart CPU Rust | +0,9 % | −38,8 % | +16,8 % | +1,7 % |
| CPU total (s) | **1,75** / 3,15 | **1,78** / 4,00 | **6,33** / 6,86 | **5,47** / 6,96 |
| Pic mémoire (Mio) | **232,2** / 261,7 | **243,8** / 291,4 | **616,1** / 643,7 | **560,2** / 770,7 |
| Démarrage (ms) | **382,1** / 863,6 | **277,5** / 760,5 | **359,8** / 737,2 | **299,6** / 758,1 |
| Temps écoulé (s) | **8,45** / 9,77 | **8,35** / 9,54 | **8,45** / 9,58 | **8,38** / 9,58 |
| Images ou rappels cumulés | 600 / 501 | 600 / 501 | 600 / 502 | 600 / 501 |
| Retard maximal (ms) | 0,61 / — | 0,63 / — | 0,62 / — | 0,93 / — |
| Sauts Rust / pertes VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Sous-alimentations Rust / tampons perdus VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Duels CPU stabilisé | 1 / **2** | **3** / 0 | 0 / **3** | 0 / **3** |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 17,2 / 17,1 | 19,3 / 31,5 | 72,5 / 62,0 | 62,8 / 61,8 |
| CPU moyen (% d’un cœur) | 20,7 / 32,8 | 21,3 / 42,0 | 74,9 / 71,6 | 64,8 / 72,7 |
| CPU utilisateur (s) | 1,666 / 2,885 | 1,694 / 3,743 | 6,098 / 6,571 | 5,334 / 6,692 |
| CPU système (s) | 0,085 / 0,269 | 0,076 / 0,257 | 0,261 / 0,293 | 0,134 / 0,283 |
| Écart CPU total Rust | −44,5 % | −55,5 % | −7,8 % | −21,5 % |
| Écart mémoire Rust | −11,3 % | −16,3 % | −4,3 % | −27,3 % |
| Écart démarrage Rust | −55,8 % | −63,5 % | −51,2 % | −60,5 % |
| Images ou rappels par lecture | 200 / 167 | 200 / 167 | 200 / 167 | 200 / 167 |
| Compteur interne vidéo | — / 401 | — / 401 | — / 401 | — / 401 |
| Images remises au rendu | 200 / — | 200 / — | 200 / — | 200 / — |
| Images en surface partagée | 200 / — | 200 / — | 200 / — | 200 / — |
| Durée média (ms) | 8 005,4 / 7 941,0 | 8 004,7 / 7 937,0 | 8 004,4 / 7 940,0 | 8 005,1 / 7 850,0 |
| Fréquence audio (Hz) | 48 000 / — | 48 000 / — | 48 000 / — | 48 000 / — |
| Trames audio envoyées | 384 000 / — | 384 000 / — | 384 000 / — | 384 000 / — |
| Compteur interne audio | — / 751 | — / 751 | — / 751 | — / 751 |
| Tampons audio joués | — / 375 | — / 375 | — / 375 | — / 375 |
| Horodatages perdus | 0 / — | 0 / — | 0 / — | 0 / — |
| Annulations | 0 / — | 0 / — | 0 / — | 0 / — |
| Début mesure CPU (s) | 0,606 / 0,602 | 0,607 / 0,608 | 0,607 / 0,602 | 0,606 / 0,606 |
| Fin mesure CPU (s) | 7,404 / 7,406 | 7,408 / 7,409 | 7,406 / 7,407 | 7,407 / 7,408 |
| Charge Mac au début | 6,29 / 5,71 | 3,63 / 3,72 | 5,48 / 5,48 | 4,39 / 4,47 |
| Charge Mac à la fin | 5,71 / 5,14 | 3,63 / 3,72 | 5,48 / 5,48 | 4,32 / 4,47 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Sauts / pertes |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 1,15 / **1,09** | **1,75** / 3,15 | 226 / 262 | 382 / 988 | 200 / 167 | 0 / 0 |
| H.264 1080p | 2 | **1,17** / 1,23 | **1,67** / 3,14 | 238 / 262 | 304 / 864 | 200 / 167 | 0 / 0 |
| H.264 1080p | 3 | 1,25 / **1,16** | **2,00** / 3,50 | 232 / 260 | 528 / 787 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 1 | **1,60** / 2,14 | **2,03** / 4,00 | 244 / 291 | 284 / 756 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 2 | **0,98** / 2,15 | **1,45** / 4,01 | 236 / 291 | 254 / 761 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 3 | **1,31** / 1,99 | **1,78** / 3,81 | 250 / 291 | 277 / 771 | 200 / 167 | 0 / 0 |
| H.264 4K | 1 | 4,88 / **4,21** | **6,33** / 6,75 | 632 / 644 | 357 / 725 | 200 / 168 | 0 / 0 |
| H.264 4K | 2 | 5,05 / **4,28** | **6,52** / 6,95 | 616 / 643 | 360 / 750 | 200 / 167 | 0 / 0 |
| H.264 4K | 3 | 4,93 / **4,22** | **6,19** / 6,86 | 608 / 645 | 362 / 737 | 200 / 167 | 0 / 0 |
| HEVC 4K | 1 | 4,23 / **4,12** | **5,59** / 6,91 | 596 / 769 | 591 / 730 | 200 / 167 | 0 / 0 |
| HEVC 4K | 2 | 4,34 / **4,22** | **5,47** / 7,11 | 560 / 772 | 300 / 780 | 200 / 167 | 0 / 0 |
| HEVC 4K | 3 | 4,27 / **4,20** | **5,42** / 6,96 | 548 / 771 | 276 / 758 | 200 / 167 | 0 / 0 |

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

### Mac M5 · mémoire 4K sous charge

Six duels supplémentaires [sur les deux films 4K](mesures/charge-19.jsonl), exclus des scores principaux. Les médianes excluent les échauffements.

| Film · Rust / VLC | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Démarrage (ms) | Images / rappels | Duels CPU stabilisé |
|---|---:|---:|---:|---:|---:|---:|
| H.264 | 7,89 / **4,67** | 9,53 / **8,63** | **490,98** / 637,36 | **418,37** / 1 463,41 | 600 / 597 | 0 / **3** |
| HEVC | 5,89 / **4,88** | **7,02** / 9,05 | **411,12** / 771,52 | **415,81** / 1 337,64 | 600 / 597 | 0 / **3** |
