# [Sillage Rust](GUIDE.md) vs [VLC](TIERS.md)

## [Comparatif sur Mac M5](LECTURE-4K.md)

**À 25 images/s**, Sillage a livré les 4 800 images, sans retard de 40 ms. Sur la grille fixe, le pire écart a baissé de **15,0 % en mémoire** et de **89,9 % en fenêtre** face à VLC. En lecture stabilisée, Sillage utilise encore **22,1 % et 17,0 % de CPU en plus**, respectivement.

**Mac M5 · H.264 et HEVC en 1080p et en 4K · 25 images/s.** Chaque lecteur passe trois fois sur chacun des quatre films dans chaque mode. Le vert indique la meilleure mesure comparable. Les égalités restent neutres.

[![CPU, mémoire, retards et qualité de Sillage et VLC. La version texte suit le tableau.](mesures/comparatif-24.svg)](mesures/comparatif-24.svg)

<details>
<summary>Lire le tableau en texte</summary>

| Statistique | Sillage Rust | VLC 3.0.24 | Rust face à VLC |
|---|---:|---:|---:|
| **Performances · fenêtre et son** | | | |
| CPU stabilisé cumulé | 56,02 s | 🟢 **47,87 s** | 17,0 % de plus |
| CPU total cumulé | 🟢 **75,29 s** | 94,33 s | 20,2 % de moins |
| Démarrage médian | 🟢 **0,983 s** | 1,352 s | 27,3 % de moins |
| Durée médiane par lecture | 🟢 **9,06 s** | 10,72 s | 15,5 % de moins |
| Pic mémoire médian | 505,8 Mio | 🟢 **470,6 Mio** | 7,5 % de plus |
| **Performances · mémoire sans son** | | | |
| CPU stabilisé cumulé | 40,01 s | 🟢 **32,77 s** | 22,1 % de plus |
| CPU total cumulé | 🟢 **47,35 s** | 62,10 s | 23,8 % de moins |
| Démarrage médian | 🟢 **0,262 s** | 0,933 s | 71,9 % de moins |
| Durée médiane par lecture | 🟢 **8,24 s** | 9,57 s | 13,9 % de moins |
| Pic mémoire médian | 🟢 **296,6 Mio** | 445,6 Mio | 33,4 % de moins |
| **Fluidité · fenêtre et son** | | | |
| Images distinctes | 2 400 / 2 400 | 2 400 / 2 400 | Égalité |
| Images à temps (< 40 ms) | 🟢 **2 400 / 2 400** | 2 398 / 2 400 | 2 de plus |
| Images manquantes | 0 | 0 | Égalité |
| Présentations répétées | 🟢 **0** | 14 | 14 de moins |
| Retard médian | 🟢 **0,443 ms** | 1,298 ms | 65,9 % de moins |
| Retard au 95ᵉ percentile | 🟢 **0,559 ms** | 3,730 ms | 85,0 % de moins |
| Retard maximal | 🟢 **5,496 ms** | 2 889,366 ms | 99,8 % de moins |
| Retards ≥ 40 ms | 🟢 **0** | 2 | 2 de moins |
| Retard max. à 25 i/s | 🟢 **2,532 ms** | 53,979 ms | 95,3 % de moins |
| Écart absolu médian à 25 i/s | 🟢 **0,331 ms** | 7,958 ms | 95,8 % de moins |
| Écart absolu P95 à 25 i/s | 🟢 **5,036 ms** | 13,891 ms | 63,7 % de moins |
| Écart absolu max. à 25 i/s | 🟢 **5,477 ms** | 53,979 ms | 89,9 % de moins |
| Lectures avec alerte audio | 🟢 **0/12** | 1/12 | 1 de moins |
| Fréquence audio | 48 000 Hz | 48 000 Hz | Égalité |
| Trames audio par lecture | 384 000 | 383 980 | Compteurs distincts |
| **Fluidité · mémoire sans son** | | | |
| Images distinctes | 🟢 **2 400 / 2 400** | 2 390 / 2 400 | 10 de plus |
| Images à temps (< 40 ms) | 🟢 **2 400 / 2 400** | 2 390 / 2 400 | 10 de plus |
| Images manquantes | 🟢 **0** | 10 | 10 de moins |
| Présentations répétées | 0 | 0 | Égalité |
| Retard médian | 🟢 **0,023 ms** | 1,261 ms | 98,2 % de moins |
| Retard au 95ᵉ percentile | 🟢 **0,073 ms** | 4,076 ms | 98,2 % de moins |
| Retard maximal | 🟢 **26,319 ms** | 29,506 ms | 10,8 % de moins |
| Retards ≥ 40 ms | 0 | 0 | Égalité |
| Retard max. à 25 i/s | 🟢 **26,319 ms** | 30,970 ms | 15,0 % de moins |
| Écart absolu médian à 25 i/s | 🟢 **0,023 ms** | 8,598 ms | 99,7 % de moins |
| Écart absolu P95 à 25 i/s | 🟢 **0,073 ms** | 12,645 ms | 99,4 % de moins |
| Écart absolu max. à 25 i/s | 🟢 **26,319 ms** | 30,970 ms | 15,0 % de moins |
| **Qualité des images · contrôle séparé** | | | |
| Images identiques à FFmpeg | 1 472 / 1 472 | 1 472 / 1 472 | Égalité |
| **CPU stabilisé par film · fenêtre et son** | | | |
| H.264 1080p | 🟢 **2,05 s** | 2,06 s | 0,5 % de moins |
| H.264 4K | 7,89 s | 🟢 **5,40 s** | 46,1 % de plus |
| HEVC 1080p | 🟢 **1,95 s** | 1,98 s | 1,5 % de moins |
| HEVC 4K | 🟢 **6,36 s** | 6,77 s | 6,1 % de moins |
| **Pic mémoire par film · fenêtre et son** | | | |
| H.264 1080p | 298,0 Mio | 🟢 **264,8 Mio** | 12,5 % de plus |
| H.264 4K | 703,1 Mio | 🟢 **649,7 Mio** | 8,2 % de plus |
| HEVC 1080p | 312,2 Mio | 🟢 **291,8 Mio** | 7,0 % de plus |
| HEVC 4K | 🟢 **699,2 Mio** | 771,5 Mio | 9,4 % de moins |
| **CPU stabilisé par film · mémoire** | | | |
| H.264 1080p | 1,64 s | 🟢 **1,18 s** | 39,0 % de plus |
| H.264 4K | 5,85 s | 🟢 **3,86 s** | 51,6 % de plus |
| HEVC 1080p | 🟢 **1,52 s** | 1,62 s | 6,2 % de moins |
| HEVC 4K | 🟢 **4,24 s** | 4,32 s | 1,9 % de moins |
| **Pic mémoire par film · mémoire** | | | |
| H.264 1080p | 🟢 **164,1 Mio** | 223,3 Mio | 26,5 % de moins |
| H.264 4K | 🟢 **462,8 Mio** | 635,7 Mio | 27,2 % de moins |
| HEVC 1080p | 🟢 **153,9 Mio** | 255,9 Mio | 39,8 % de moins |
| HEVC 4K | 🟢 **458,7 Mio** | 770,2 Mio | 40,4 % de moins |

</details>

Le **CPU stabilisé** mesure le temps de calcul au milieu du film. Un pourcentage en moins signifie que le lecteur demande moins de CPU pour lire les mêmes images. La vitesse de lecture demandée reste la même.

Le **retard** mesure le dépassement de l’échéance du lecteur. **À 25 i/s**, les deux lecteurs ont la même grille, une image toutes les 40 ms à partir de la première. L’écart absolu inclut les avances et les retards. Seule la première apparition de chaque image compte. Les absences et répétitions sont séparées. La mesure s’arrête à la remise au rendu. L’écran peut encore ajouter un délai.

Le **P95** est le seuil sous lequel se situent 95 % des observations. Sur la grille fixe, Sillage gagne 12 duels sur 12 dans chaque mode au P95 de l’écart absolu. Pour le pire écart de chaque lecture, il en gagne 9 sur 12 en mémoire et 12 sur 12 en fenêtre.

Un pic de charge sur le Mac a pénalisé une lecture VLC en fenêtre. L’[analyse des neuf paires à charge plus faible](LECTURE-4K.md#effet-de-la-charge-du-mac) donne un écart maximal à 25 i/s de **5,477 ms pour Sillage et 16,648 ms pour VLC**, avances comprises. Le tableau conserve toutes les lectures. Lors d’un [essai séparé sous forte charge](LECTURE-4K.md#essais-complémentaires-hors-classement), le témoin Rust a eu quatre retards en H.264 4K.

La [série 24](LECTURE-4K.md#série-24) sépare les 48 lectures de performance après échauffement des [48 lectures instrumentées](mesures/retards-24.jsonl) pour la fluidité. Les lignes marquées ² viennent des lectures instrumentées. Les compteurs de trames audio se situent à deux endroits différents. Leur écart ne suffit pas à établir une coupure. Le [contrôle des pixels](mesures/controle-24.jsonl) compare les plans YUV à FFmpeg avant conversion pour l’écran.

Sur les [douze duels HEVC supplémentaires](LECTURE-4K.md#essais-complémentaires-hors-classement), la variante expérimentale Intra utilise **15,0 % de CPU stabilisé en moins** que VLC au cumul (34,17 s contre 40,18 s). Elle gagne **11 duels sur 12** (6/6 en mémoire et 5/6 en fenêtre). Un duel se joue à 0,01 s, la résolution du compteur. Le tableau ci-dessus reste celui du lecteur publié.

## Détail des mesures

**Sillage / VLC** dans chaque case. Les victoires comptent les duels gagnés sur la métrique indiquée. Les égalités ne rapportent aucun point. Les écarts sont calculés avant arrondi, avec VLC comme référence. Les chiffres par film sont les médianes de trois lectures sauf pour les cumuls, les maxima et les percentiles. Les pourcentages CPU sont rapportés à un cœur. Les données Apple TV proviennent des campagnes précédentes.

| Victoires sur 12 · Rust / VLC | CPU stabilisé | CPU total | Pic mémoire | Démarrage | Temps écoulé |
|---|---:|---:|---:|---:|---:|
| Mac M5 · mémoire | 4 / 🟢 **8** | 🟢 **10** / 2 | 🟢 **12** / 0 | 🟢 **12** / 0 | 🟢 **12** / 0 |
| Mac M5 · fenêtre et son | 3 / 🟢 **9** | 🟢 **10** / 2 | 3 / 🟢 **9** | 🟢 **9** / 3 | 🟢 **12** / 0 |

### Mac M5 · mémoire

[CPU stabilisé](mesures/perf-24.jsonl) · Sortie RGB sans son, entre les rappels 10 et 185. Sur les douze passages, Sillage cumule **40,01 s** de calcul et VLC **32,77 s** (+22,1 %). [Bilan](mesures/bilan-24.md)

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 1,64 / 🟢 **1,18** | 🟢 **1,52** / 1,62 | 5,85 / 🟢 **3,86** | 🟢 **4,24** / 4,32 |
| Écart CPU Rust | +39,0 % | −6,2 % | +51,6 % | −1,9 % |
| CPU total (s) | 🟢 **2,02** / 3,28 | 🟢 **1,79** / 3,38 | 🟢 **6,59** / 6,90 | 🟢 **5,17** / 7,25 |
| Pic mémoire (Mio) | 🟢 **164,1** / 223,3 | 🟢 **153,9** / 255,9 | 🟢 **462,8** / 635,7 | 🟢 **458,7** / 770,2 |
| Démarrage (ms) | 🟢 **189,8** / 1 014,2 | 🟢 **124,8** / 818,6 | 🟢 **430,2** / 876,3 | 🟢 **483,3** / 960,7 |
| Temps écoulé (s) | 🟢 **8,16** / 9,87 | 🟢 **8,10** / 9,44 | 🟢 **8,41** / 9,56 | 🟢 **8,45** / 9,56 |
| Cadence centrale (i/s) | 25,00 / 25,00 | 25,00 / 25,01 | 25,00 / 25,01 | 25,00 / 25,00 |
| Images Rust ou compteur VLC cumulés | 600 / 598 | 600 / 597 | 600 / 597 | 600 / 597 |
| Images distinctes ² | 🟢 **600** / 598 | 🟢 **600** / 597 | 🟢 **600** / 597 | 🟢 **600** / 598 |
| Images manquantes ² | 🟢 **0** / 2 | 🟢 **0** / 3 | 🟢 **0** / 3 | 🟢 **0** / 2 |
| Répétitions ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retard médian (ms) ² | 🟢 **0,026** / 1,224 | 🟢 **0,024** / 1,228 | 🟢 **0,021** / 1,293 | 🟢 **0,022** / 1,327 |
| Retard au 95ᵉ percentile (ms) ² | 🟢 **0,054** / 3,896 | 🟢 **0,047** / 4,268 | 🟢 **0,058** / 4,016 | 🟢 **0,272** / 4,054 |
| Retard maximal (ms) ² | 15,773 / 🟢 **5,028** | 🟢 **0,206** / 6,141 | 15,306 / 🟢 **5,377** | 🟢 **26,319** / 29,506 |
| Retards ≥ 40 ms ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retard maximal à 25 i/s (ms) ² | 15,773 / 🟢 **13,424** | 🟢 **0,206** / 15,629 | 15,306 / 🟢 **10,640** | 🟢 **26,319** / 30,970 |
| Écart absolu médian à 25 i/s (ms) ² | 🟢 **0,026** / 9,470 | 🟢 **0,024** / 11,116 | 🟢 **0,021** / 6,187 | 🟢 **0,022** / 5,868 |
| Écart absolu au 95ᵉ percentile à 25 i/s (ms) ² | 🟢 **0,054** / 12,188 | 🟢 **0,047** / 14,212 | 🟢 **0,058** / 9,004 | 🟢 **0,272** / 9,046 |
| Écart absolu maximal à 25 i/s (ms) ² | 15,773 / 🟢 **13,424** | 🟢 **0,206** / 15,629 | 15,306 / 🟢 **10,640** | 🟢 **26,319** / 30,970 |
| Avances ≥ 40 ms à 25 i/s ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retards ≥ 40 ms à 25 i/s ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Duels CPU stabilisé | 0 / 🟢 **3** | 🟢 **3** / 0 | 0 / 🟢 **3** | 1 / 🟢 **2** |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 23,4 / 16,9 | 21,7 / 23,2 | 83,6 / 55,2 | 60,6 / 61,7 |
| CPU moyen (% d’un cœur) | 24,7 / 33,3 | 22,1 / 35,9 | 78,3 / 71,2 | 61,2 / 75,8 |
| CPU utilisateur (s) | 1,946 / 2,992 | 1,756 / 3,171 | 6,384 / 6,575 | 5,090 / 6,951 |
| CPU système (s) | 0,069 / 0,291 | 0,036 / 0,218 | 0,214 / 0,329 | 0,115 / 0,306 |
| Écart CPU total Rust | −38,5 % | −47,0 % | −4,5 % | −28,7 % |
| Écart mémoire Rust | −26,5 % | −39,8 % | −27,2 % | −40,4 % |
| Écart démarrage Rust | −81,3 % | −84,8 % | −50,9 % | −49,7 % |
| Images Rust ou compteur VLC par lecture | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Tampons libérés | 200 / 199 | 200 / 199 | 200 / 199 | 200 / 199 |
| Cadence globale avec démarrage (i/s) | 24,50 / 20,16 | 24,69 / 21,08 | 23,77 / 20,82 | 23,66 / 20,82 |
| Charge Mac au début | 5,29 / 5,66 | 4,36 / 4,35 | 4,70 / 4,74 | 6,33 / 6,94 |
| Charge Mac à la fin | 5,37 / 5,69 | 4,35 / 4,28 | 4,83 / 4,70 | 6,72 / 6,33 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Cadence (i/s) |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 1,31 / 🟢 **1,07** | 🟢 **1,61** / 3,28 | 156 / 223 | 142 / 1 067 | 200 / 199 | 25,00 / 25,01 |
| H.264 1080p | 2 | 1,79 / 🟢 **1,18** | 🟢 **2,21** / 3,17 | 168 / 224 | 196 / 905 | 200 / 200 | 25,00 / 25,00 |
| H.264 1080p | 3 | 1,64 / 🟢 **1,22** | 🟢 **2,02** / 3,38 | 164 / 222 | 190 / 1 014 | 200 / 199 | 25,00 / 25,00 |
| HEVC 1080p | 1 | 🟢 **1,52** / 1,68 | 🟢 **1,79** / 3,79 | 154 / 256 | 122 / 1 049 | 200 / 199 | 25,00 / 25,00 |
| HEVC 1080p | 2 | 🟢 **1,45** / 1,55 | 🟢 **1,72** / 3,31 | 154 / 255 | 125 / 819 | 200 / 199 | 25,00 / 25,01 |
| HEVC 1080p | 3 | 🟢 **1,60** / 1,62 | 🟢 **1,89** / 3,38 | 150 / 256 | 129 / 798 | 200 / 199 | 25,00 / 25,02 |
| H.264 4K | 1 | 5,85 / 🟢 **3,86** | 🟢 **6,59** / 7,02 | 497 / 636 | 430 / 1 269 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 2 | 5,51 / 🟢 **3,51** | 6,29 / 🟢 **6,03** | 444 / 635 | 466 / 825 | 200 / 199 | 25,00 / 25,01 |
| H.264 4K | 3 | 6,02 / 🟢 **4,13** | 7,27 / 🟢 **6,90** | 463 / 639 | 328 / 876 | 200 / 199 | 25,00 / 25,01 |
| HEVC 4K | 1 | 4,87 / 🟢 **4,50** | 🟢 **5,63** / 7,42 | 425 / 770 | 425 / 964 | 200 / 199 | 25,00 / 25,00 |
| HEVC 4K | 2 | 🟢 **4,24** / 4,32 | 🟢 **5,16** / 7,16 | 463 / 772 | 516 / 840 | 200 / 199 | 25,00 / 25,00 |
| HEVC 4K | 3 | 4,21 / 🟢 **4,13** | 🟢 **5,17** / 7,25 | 459 / 770 | 483 / 961 | 200 / 199 | 25,00 / 25,01 |

</details>


### Mac M5 · fenêtre et son

[CPU stabilisé](mesures/fenetre-24.jsonl) · Surface de 1 920 × 1 080 avec son stéréo, entre 0,6 et 7,4 s après le signal de lecture. Sur les douze passages, Sillage cumule **56,02 s** de calcul et VLC **47,87 s** (+17,0 %). [Bilan](mesures/bilan-av-24.md)

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (s) | 🟢 **2,05** / 2,06 | 🟢 **1,95** / 1,98 | 7,89 / 🟢 **5,40** | 🟢 **6,36** / 6,77 |
| Écart CPU Rust | −0,5 % | −1,5 % | +46,1 % | −6,1 % |
| CPU total (s) | 🟢 **2,97** / 6,21 | 🟢 **2,95** / 5,57 | 10,32 / 🟢 **9,27** | 🟢 **7,70** / 10,74 |
| Pic mémoire (Mio) | 298,0 / 🟢 **264,8** | 312,2 / 🟢 **291,8** | 703,1 / 🟢 **649,7** | 🟢 **699,2** / 771,5 |
| Démarrage (ms) | 🟢 **793,6** / 1 751,8 | 🟢 **1 046,4** / 1 608,4 | 🟢 **931,7** / 1 003,0 | 1 071,5 / 🟢 **1 054,3** |
| Temps écoulé (s) | 🟢 **8,85** / 11,80 | 🟢 **9,11** / 10,92 | 🟢 **9,01** / 10,44 | 🟢 **9,14** / 10,06 |
| Images Rust ou compteur VLC cumulés | 600 / 501 | 600 / 501 | 600 / 501 | 600 / 503 |
| Images distinctes ² | 600 / 600 | 600 / 600 | 600 / 600 | 600 / 600 |
| Images manquantes ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Répétitions ² | 🟢 **0** / 5 | 🟢 **0** / 3 | 🟢 **0** / 3 | 🟢 **0** / 3 |
| Retard médian (ms) ² | 🟢 **0,430** / 1,454 | 🟢 **0,461** / 1,254 | 🟢 **0,450** / 1,224 | 🟢 **0,425** / 1,205 |
| Retard au 95ᵉ percentile (ms) ² | 🟢 **0,528** / 4,551 | 🟢 **0,580** / 3,886 | 🟢 **0,572** / 3,070 | 🟢 **0,530** / 3,138 |
| Retard maximal (ms) ² | 🟢 **1,828** / 2 889,366 | 🟢 **2,538** / 8,123 | 🟢 **3,462** / 5,706 | 5,496 / 🟢 **5,320** |
| Retards ≥ 40 ms ² | 🟢 **0** / 2 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retard maximal à 25 i/s (ms) ² | 🟢 **0,322** / 53,979 | 🟢 **2,532** / 16,648 | 🟢 **0,614** / 9,233 | 🟢 **0,501** / 10,005 |
| Écart absolu médian à 25 i/s (ms) ² | 🟢 **0,195** / 10,324 | 🟢 **0,439** / 10,326 | 🟢 **0,446** / 2,317 | 🟢 **0,315** / 4,080 |
| Écart absolu au 95ᵉ percentile à 25 i/s (ms) ² | 🟢 **1,593** / 15,671 | 🟢 **1,669** / 13,153 | 🟢 **3,133** / 6,721 | 🟢 **5,186** / 7,798 |
| Écart absolu maximal à 25 i/s (ms) ² | 🟢 **1,832** / 53,979 | 🟢 **2,532** / 16,648 | 🟢 **3,462** / 9,233 | 🟢 **5,477** / 10,005 |
| Avances ≥ 40 ms à 25 i/s ² | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Retards ≥ 40 ms à 25 i/s ² | 🟢 **0** / 1 | 0 / 0 | 0 / 0 | 0 / 0 |
| Sauts Rust / pertes VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Sous-alimentations Rust / tampons perdus VLC | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 |
| Duels CPU stabilisé | 1 / 🟢 **2** | 1 / 🟢 **2** | 0 / 🟢 **3** | 1 / 🟢 **2** |

<details>
<summary>CPU détaillé, mémoire, cadence et compteurs de restitution</summary>

| Rust / VLC | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| CPU stabilisé (% d’un cœur) | 30,1 / 30,3 | 28,6 / 29,1 | 116,1 / 79,4 | 93,4 / 99,6 |
| CPU moyen (% d’un cœur) | 33,6 / 38,6 | 33,0 / 51,0 | 115,6 / 88,8 | 88,0 / 92,6 |
| CPU utilisateur (s) | 2,857 / 5,567 | 2,776 / 5,098 | 9,795 / 8,705 | 7,400 / 10,218 |
| CPU système (s) | 0,114 / 0,643 | 0,164 / 0,474 | 0,553 / 0,584 | 0,302 / 0,526 |
| Écart CPU total Rust | −52,1 % | −47,0 % | +11,3 % | −28,3 % |
| Écart mémoire Rust | +12,5 % | +7,0 % | +8,2 % | −9,4 % |
| Écart démarrage Rust | −54,7 % | −34,9 % | −7,1 % | +1,6 % |
| Images Rust ou compteur VLC par lecture | 200 / 167 | 200 / 167 | 200 / 167 | 200 / 168 |
| Durée média (ms) | 8 002,4 / 7 827,0 | 8 003,9 / 7 922,0 | 8 004,2 / 7 839,0 | 8 003,7 / 7 834,0 |
| Fréquence audio (Hz) ² | 48 000 / 48 000 | 48 000 / 48 000 | 48 000 / 48 000 | 48 000 / 48 000 |
| Trames audio envoyées ² | 384 000 / 383 980 | 384 000 / 383 980 | 384 000 / 383 980 | 384 000 / 383 980 |
| Début mesure CPU (s) | 0,607 / 0,605 | 0,608 / 0,609 | 0,610 / 0,606 | 0,604 / 0,609 |
| Fin mesure CPU (s) | 7,408 / 7,410 | 7,407 / 7,406 | 7,405 / 7,405 | 7,413 / 7,408 |
| Charge Mac au début | 12,95 / 12,21 | 13,00 / 13,17 | 17,19 / 20,79 | 10,38 / 11,76 |
| Charge Mac à la fin | 12,95 / 15,81 | 13,00 / 13,17 | 17,42 / 17,19 | 11,76 / 10,64 |

</details>


<details>
<summary>12 passages comparés un à un</summary>

| Film | N° | CPU stabilisé (s) | CPU total (s) | Pic (Mio) | Début (ms) | Images / rappels | Sauts / pertes |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 2,05 / 🟢 **1,46** | 🟢 **2,97** / 3,94 | 298 / 265 | 794 / 803 | 200 / 167 | 0 / 0 |
| H.264 1080p | 2 | 🟢 **1,25** / 2,06 | 🟢 **1,88** / 6,21 | 289 / 265 | 418 / 1 752 | 200 / 167 | 0 / 0 |
| H.264 1080p | 3 | 2,29 / 🟢 **2,09** | 🟢 **3,44** / 6,30 | 331 / 265 | 1 034 / 6 501 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 1 | 2,03 / 🟢 **1,98** | 🟢 **3,01** / 6,09 | 295 / 291 | 1 046 / 1 842 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 2 | 1,87 / 🟢 **1,53** | 🟢 **2,95** / 4,67 | 332 / 292 | 1 433 / 1 304 | 200 / 167 | 0 / 0 |
| HEVC 1080p | 3 | 🟢 **1,95** / 2,27 | 🟢 **2,91** / 5,57 | 312 / 293 | 750 / 1 608 | 200 / 167 | 0 / 0 |
| H.264 4K | 1 | 8,74 / 🟢 **5,40** | 11,10 / 🟢 **9,27** | 703 / 649 | 1 062 / 1 003 | 200 / 167 | 0 / 0 |
| H.264 4K | 2 | 6,93 / 🟢 **5,68** | 🟢 **9,13** / 10,07 | 699 / 650 | 932 / 1 399 | 200 / 167 | 0 / 0 |
| H.264 4K | 3 | 7,89 / 🟢 **5,35** | 10,32 / 🟢 **8,88** | 727 / 650 | 856 / 966 | 200 / 167 | 0 / 0 |
| HEVC 4K | 1 | 🟢 **5,22** / 6,77 | 🟢 **7,38** / 10,74 | 699 / 771 | 1 071 / 1 054 | 200 / 168 | 0 / 0 |
| HEVC 4K | 2 | 6,36 / 🟢 **5,52** | 🟢 **7,70** / 9,13 | 729 / 770 | 674 / 860 | 200 / 167 | 0 / 0 |
| HEVC 4K | 3 | 9,44 / 🟢 **7,76** | 🟢 **12,49** / 13,44 | 679 / 772 | 1 590 / 8 625 | 200 / 168 | 0 / 0 |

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
