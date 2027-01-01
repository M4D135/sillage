# Lecture 4K sur Mac M5

## Série 32

Le 1ᵉʳ janvier 2027, le lecteur autonome [`2d19b5e`](mesures/provenance-32.json) et libVLC 3.0.24 arm64 ont lu les quatre mêmes films sur le Mac M5 en décodage logiciel. Cette série mesure le changement de gestion de la première image en fenêtre, avec son. Le banc sans fenêtre reste celui de la série 31.

Sur les douze duels, Sillage cumule **22,89 s** de CPU stabilisé contre **35,25 s** pour VLC (−35,1 %). Le [banc](tools/fenetre.py) alterne les deux lecteurs sur une surface de 1 920 × 1 080 avec les haut-parleurs internes. Il attend deux relevés de charge sous 5,5 et de CPU cumulé sous 180 % avant chaque duel. La charge peut évoluer pendant la lecture. Le calcul couvre les secondes 0,6 à 7,4 de chaque passage après exclusion des huit échauffements.

Le tableau donne les médianes de trois [lectures par film et par lecteur](mesures/fenetre-32.jsonl). Les pics sont les maxima de mémoire résidente. La colonne 31 fournit le repère historique. Seuls les deux lecteurs de la série 32 servent au calcul des écarts.

| Film | CPU Sillage / VLC (s) | Écart CPU | Duels gagnés | Sillage 31 (Mio) | Sillage 32 (Mio) | VLC 32 (Mio) | Écart mémoire face à VLC |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 0,82 / 1,50 | −45,3 % | 3/3 | 332,2 | 250,4 | 261,6 | −4,3 % |
| H.264 4K | 2,72 / 4,11 | −33,8 % | 3/3 | 688,2 | 542,2 | 645,1 | −16,0 % |
| HEVC 1080p | 0,75 / 1,59 | −52,8 % | 3/3 | 335,0 | 212,6 | 292,5 | −27,3 % |
| HEVC 4K | 3,12 / 4,33 | −27,9 % | 3/3 | 565,4 | 505,2 | 776,0 | −34,9 % |

Les [24 lectures instrumentées](mesures/retards-32.jsonl) comptent séparément les présentations au rendu. Le retard suit l’échéance de chaque lecteur. Le P95 et le maximum mesurent l’écart absolu à la cadence fixe. Aucun des deux lecteurs ne signale d’alerte audio à 48 kHz.

| Sortie | Lecteur | Images distinctes | Absentes | Répétitions | Retards ≥ 40 ms | P95 à 25 i/s | Maximum à 25 i/s |
|---|---|---:|---:|---:|---:|---:|---:|
| Fenêtre et son | Sillage | 2 400 | 0 | 0 | 0 | 0,447 ms | 0,650 ms |
| Fenêtre et son | VLC | 2 400 | 0 | 12 | 0 | 12,473 ms | 14,716 ms |

La commande `python3 -B tools/comparatif-31.py --check` vérifie les deux séries et le visuel historique.

## Série 31

Le MacBook Air M5 a lu quatre extraits de huit secondes à 25 images/s, le 31 décembre 2026 en mémoire et le 1ᵉʳ janvier 2027 avec fenêtre et son. Sillage et libVLC 3.0.24 arm64 décodent en logiciel. Le journal de compilation indique `3f5d757`. Le code du lecteur Mac est celui de `fe0f42a`. La série 31 précède les changements de gestion de la première image. Elle concerne le lecteur autonome. Sillage utilise le [profil de compilation M5](PLATEFORMES.md#profil-de-compilation). Les résultats s’appliquent aux [exécutables mesurés](mesures/provenance-31.json).

**Avec fenêtre et son**, Sillage gagne 12 duels sur 12 et cumule 28,75 s de CPU stabilisé contre 47,24 s pour VLC (−39,1 %). **En mémoire**, Sillage gagne les 9 duels à 200 images de chaque côté, avec 22,44 s contre 31,10 s (−27,8 %). Sur les 12 duels, les temps sont de 26,62 s et 36,06 s (−26,2 %).

### Temps CPU par passage

Chaque paire donne **Sillage / VLC**, en secondes de calcul tous cœurs confondus. Les médianes incluent les trois passages de chaque film. La dernière colonne indique la plage de charge moyenne sur une minute au départ des six processus.

| Sortie | Film | Passage 1 | Passage 2 | Passage 3 | Écart des médianes | Charge au départ |
|---|---|---:|---:|---:|---:|---:|
| Fenêtre et son | H.264 1080p | 1,71 / 3,17 | 1,20 / 1,65 | 1,49 / 2,26 | −34,1 % | 3,48 à 5,25 |
| Fenêtre et son | H.264 4K | 2,94 / 5,25 | 2,84 / 5,17 | 2,90 / 5,25 | −44,8 % | 2,57 à 2,89 |
| Fenêtre et son | HEVC 1080p | 2,01 / 2,87 | 1,83 / 2,55 | 2,00 / 2,96 | −30,3 % | 2,59 à 4,05 |
| Fenêtre et son | HEVC 4K | 3,26 / 5,42 | 3,27 / 5,22 | 3,30 / 5,47 | −39,7 % | 2,60 à 3,40 |
| En mémoire | H.264 1080p | 1,25 / 1,61 † | 1,27 / 1,58 | 1,41 / 1,62 † | −21,1 % | 2,69 à 3,96 |
| En mémoire | H.264 4K | 2,79 / 4,10 | 2,90 / 3,91 | 2,87 / 3,92 | −26,8 % | 1,85 à 2,33 |
| En mémoire | HEVC 1080p | 1,52 / 1,73 † | 1,41 / 1,74 | 1,44 / 1,77 | −17,2 % | 1,83 à 2,42 |
| En mémoire | HEVC 4K | 3,30 / 4,80 | 3,19 / 4,63 | 3,27 / 4,65 | −29,7 % | 1,83 à 1,98 |

† VLC a livré 199 rappels RV32 et Sillage 200. Ces trois duels restent visibles dans les résultats d’ensemble. Le classement à 200 images les exclut des deux côtés.

- [En mémoire](mesures/perf-31.jsonl), le [banc sans son](tools/comparer-perf.py) relève le CPU entre les rappels RV32 10 et 185. L’ordre tourne entre Sillage, VLC et un témoin antérieur (`Rust-avant`). Le témoin et le tour 0 à vitesse accélérée sont hors classement.
- [Avec fenêtre et son](mesures/fenetre-31.jsonl), le [banc audiovisuel](tools/fenetre.py) mesure de 0,6 à 7,4 s après le signal de lecture. Les lecteurs alternent sur la même surface de 1 920 × 1 080 pixels, avec l’écran interne et les haut-parleurs du Mac. Le tour 0 sert à l’échauffement.
- Avant chaque tour, le [contrôle de charge](tools/retards/repos.py) attend deux relevés consécutifs sous les deux seuils (charge de 5,5 et CPU cumulé de 180 %). La charge peut évoluer ensuite. Les écarts comparent les deux lecteurs dans une même série. Trois répétitions par film donnent une indication sur ce Mac.

### Temps de calcul, mémoire et fluidité

Les temps CPU totaux incluent le démarrage et la fermeture. Le démarrage correspond au signal de lecture en fenêtre et au premier rappel vidéo en mémoire. Le pic mémoire est le maximum résident de chaque processus. Les valeurs par film sont les médianes des trois passages, dans l’ordre Sillage / VLC.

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

**Mémoire occupée.** En fenêtre, le pic médian de Sillage calculé sur les douze passages est plus bas. Sur trois films sur quatre, VLC garde pourtant l’avantage. Le HEVC 4K fait exception avec 565,4 Mio pour Sillage et 771,0 Mio pour VLC. En mémoire sans son, Sillage utilise moins de mémoire sur les quatre films.

**Images et son.** Le compteur interne de VLC indique 167 ou 168 images en fenêtre pendant les essais CPU. Les [48 lectures instrumentées](mesures/retards-31.jsonl), effectuées séparément, permettent de compter les présentations des deux lecteurs au même stade. En fenêtre, chaque lecteur remet les 2 400 images distinctes au rendu, avec 12 présentations supplémentaires pour VLC. Aucun des deux ne signale d’alerte audio à 48 kHz. Les compteurs de trames audio sont placés à des étapes différentes. Pendant les lectures CPU, Sillage ne signale aucun saut en fenêtre ni retard de 40 ms en mémoire.

Le retard suit l’échéance de chaque lecteur. Le P95 (95ᵉ percentile) et le maximum indiquent l’écart absolu à une grille de 40 ms à partir de la première présentation. Seule la première apparition de chaque image compte. Les sondes mesurent la remise au rendu. L’écran peut encore ajouter un délai.

Pour vérifier les tableaux et le [visuel](mesures/comparatif-31.svg) à partir des trois journaux, exécuter `python3 -B tools/comparatif-31.py --check` à la racine du dépôt. Le [générateur](tools/comparatif-31.py) vérifie les empreintes des films et des journaux, les paires et les horodatages. Les contrôles et campagnes antérieurs suivent.

## Contrôle de la version suivante

Le lecteur `8bd2611` traite les arêtes AVC en place, convertit les couleurs par paires de pixels et adapte la réserve HEVC UHD. Les 177 tests du lecteur, les 293 tests AVC, les 273 tests HEVC et les sept tests de l’analyse des retards passent sur Mac M5. Les [1 472 images contrôlées](mesures/controle-27.jsonl) correspondent aux références YUV. La comparaison complète face à VLC ci-dessous reste celle de la série 26.

Dans [quatre lectures de diagnostic](mesures/pression-hevc-27.jsonl) du même film HEVC 4K avec une charge moyenne du Mac supérieure à 22, la version `538cb9a` cumule 397 retards sur 400 images et `8bd2611` en cumule 373. Le pire retard passe de 25,13 à 2,83 secondes. La lecture reste trop lente et le démarrage de la nouvelle version demande autour de six secondes. Ce diagnostic ne mesure pas VLC.

### Filtre H.264 4K à un fil

[Mesures brutes](mesures/filtre-27.jsonl) de deux versions de Sillage. Seuls les [cinq fichiers du filtre AVC](https://github.com/M4D135/vibe-lib/compare/538cb9a...8bd2611) changent dans le décodeur. Le filtre traite directement les arêtes entre blocs sans recopier la zone entière. Le test lit les mêmes 200 images H.264 4K sur un fil, sans horloge de présentation, conversion RVB, son ni fenêtre. Les deux contrôles initiaux ont donné la même somme de contrôle YUV `695d827b`. Ils sont exclus des temps.

| Passage | Avant · `538cb9a` | Après · `8bd2611` | CPU économisé |
|---|---:|---:|---:|
| 1 | 9,340 s | 9,237 s | 1,1 % |
| 2 | 9,825 s | 9,094 s | 7,4 % |
| 3 | 9,727 s | 9,159 s | 5,8 % |
| 4 | 10,600 s | 9,189 s | 13,3 % |
| Total | 39,492 s | 36,679 s | 7,1 % |
| Médiane | 9,776 s | 9,174 s | 6,2 % |

Sur les quatre paires, le nouveau filtre économise **7,1 % de CPU cumulé** et **6,2 % en médiane**. Le Mac fonctionnait sur batterie. Sa charge moyenne au départ variait de 38,07 à 50,12. Ce résultat porte sur le décodeur H.264 à un fil et ne prédit pas le score face à VLC en lecture cadencée.

Pour reproduire, utiliser le [programme de lecture Annex B](tools/residus/avc-flux.rs) avec le flux `264-2160.h264` des [contrôles vidéo](mesures/controle-27.jsonl). Compiler la bibliothèque `rust_h264` de chaque révision avec les fonctions `default` et `std`, Rust 2021, `-C opt-level=3 -C codegen-units=1 -C target-cpu=apple-m5` et le même profil M5 que [la série 26](mesures/provenance-26.json). Lier chaque bibliothèque au programme avec les mêmes options, sans profil pour le programme. Avec `SILLAGE_LAB_THREADS=1`, contrôler d’abord A puis B avec un deuxième argument `--check`, puis mesurer B A A B A B B A sans cet argument. Chaque durée additionne les temps utilisateur et système du processus complet obtenus par `wait4`. Les deux versions sont lancées à la même priorité réduite de 10.

## Série 26

Le 2026-12-31, le MacBook Air M5 a lu les mêmes extraits de huit secondes à 25 images/s dans Sillage `538cb9a` et libVLC 3.0.24 arm64. Les deux décodent en logiciel. Le profil de compilation de Sillage vient de passages distincts des mêmes deux sources. Une vérification ultérieure montre qu’il [n’était pas appliqué](PLATEFORMES.md#profil-de-compilation). Les deux lecteurs ont alterné sur chaque film, avec la session ouverte. [Versions, bibliothèques liées et empreintes](mesures/provenance-26.json)

La charge a fortement varié entre les modes. Les essais en mémoire ont coïncidé avec d’autres compilations sur batterie. Le délai a dépassé 40 ms sur 416 des 600 images HEVC 4K, dont 182 sur la dernière lecture. Les trois lectures AVC 4K ont tenu les échéances. Toutes les mesures sont conservées.

### CPU par passage

Les valeurs sont les secondes de calcul du processus, tous cœurs confondus. Chaque case donne Sillage puis VLC. Le résultat par film compare les médianes de trois lectures. Le score sur douze compare chaque paire séparément. La durée complète inclut la préparation et la fermeture.

| Sortie | Film | Passage 1 | Passage 2 | Passage 3 | CPU stabilisé de Sillage par rapport à VLC |
|---|---|---:|---:|---:|---:|
| [Mémoire](mesures/perf-26.jsonl) | H.264 1080p | 1,63 / 1,30 | 1,96 / 1,57 | 2,02 / 1,64 | 24,8 % de plus |
| [Mémoire](mesures/perf-26.jsonl) | H.264 4K | 8,95 / 6,89 | 7,47 / 7,35 | 7,88 / 8,65 | 7,2 % de plus |
| [Mémoire](mesures/perf-26.jsonl) | HEVC 1080p | 1,71 / 1,65 | 2,10 / 1,43 | 1,33 / 1,38 | 19,6 % de plus |
| [Mémoire](mesures/perf-26.jsonl) | HEVC 4K | 10,86 / 7,40 | 10,06 / 7,80 | 10,05 / 6,83 | 35,9 % de plus |
| [Fenêtre et son](mesures/fenetre-26.jsonl) | H.264 1080p | 1,12 / 1,35 | 1,18 / 1,29 | 1,16 / 1,27 | 10,1 % de moins |
| [Fenêtre et son](mesures/fenetre-26.jsonl) | H.264 4K | 3,85 / 5,46 | 3,53 / 3,81 | 5,64 / 4,43 | 13,1 % de moins |
| [Fenêtre et son](mesures/fenetre-26.jsonl) | HEVC 1080p | 1,01 / 1,14 | 1,10 / 1,29 | 0,90 / 1,36 | 21,7 % de moins |
| [Fenêtre et son](mesures/fenetre-26.jsonl) | HEVC 4K | 4,03 / 3,98 | 4,24 / 4,00 | 3,55 / 4,01 | 0,8 % de plus |

- Mémoire, **2/12** en CPU stabilisé. Le CPU cumulé de Sillage est de 22,5 % de plus en régime établi et de 19,7 % de moins sur la lecture complète.

- Fenêtre et son, **9/12** en CPU stabilisé. Le CPU cumulé de Sillage est de 6,2 % de moins en régime établi et de 33,2 % de moins sur la lecture complète.

La mesure en mémoire va du dixième au 185ᵉ rappel RV32, sans son. En fenêtre, elle va de 0,6 à 7,4 s après le démarrage de la lecture avec son stéréo, sur l’écran et les haut-parleurs internes. Les deux lecteurs peuvent avoir des quantités de vidéo différentes déjà décodées à ces bornes. Le CPU total reste donc indispensable. Le Mac faisait tourner d’autres tâches et la charge figure dans les relevés. Trois essais par cas ne garantissent pas le même classement à chaque exécution.

### Incidents pendant les mesures CPU

Ces relevés utilisent le compteur du lecteur Rust. Pour comparer le retard des deux lecteurs avec la même méthode, voir plus bas les 48 lectures instrumentées, effectuées séparément. La charge du système est la moyenne sur une minute observée au lancement du processus.

| Film | Charge au départ des deux lecteurs en mémoire | Retards Rust ≥ 40 ms en mémoire | Pire retard Rust en mémoire | Sauts Rust en fenêtre | Sous-alimentations audio Rust |
|---|---:|---:|---:|---:|---:|
| H.264 1080p | 7,55 à 19,84 | 0 / 600 | 30,596 ms | 0 | 0 |
| H.264 4K | 12,18 à 16,81 | 0 / 600 | 19,973 ms | 0 | 0 |
| HEVC 1080p | 17,34 à 21,41 | 0 / 600 | 31,184 ms | 0 | 0 |
| HEVC 4K | 15,03 à 18,12 | 416 / 600 | 1898,747 ms | 0 | 0 |

### Travail sur le H.264

- Le décodeur recherche ensemble les deux composantes des écarts de mouvement pour les contextes CABAC. Il conserve deux octets par bloc et par liste au lieu de quatre. Même après division par deux en vidéo entrelacée, une valeur saturée reste au-dessus du seuil maximal de 32. Le calcul du vecteur et des pixels conserve toute sa précision.
- Le filtre de déblocage NEON évite de calculer le filtrage fort des arêtes de luminance quand aucune ligne ne le demande.
- La prédiction chroma 8 × 8 peut utiliser les lignes déjà disponibles. Le chemin général reste actif aux bords et si la fenêtre de référence est incomplète.
- Le lecteur peut transmettre deux images à la fois sur un fichier AVC UHD local. Il repasse à une image quand la réserve baisse. Le décodeur tient compte de la réserve avant de démarrer ses fils supplémentaires. Les dates, les contrôles de format et la cadence restent les mêmes.

### Images, son et régularité

Le [journal des 48 lectures instrumentées](mesures/retards-26.jsonl) sépare les images manquantes, les présentations en double et les retards d’au moins 40 ms. L’écart absolu est mesuré depuis la première présentation sur une grille fixe de 40 ms, dans les deux sens. La mesure s’arrête à la remise au rendu. Les [contrôles des 1 472 images](mesures/controle-26.jsonl) comparent les trois plans YUV des deux décodeurs à FFmpeg avant conversion. [Protocole reproductible](tools/retards/README.md)

| Sortie | Lecteur | Images distinctes | Absentes | Répétées | Retards ≥ 40 ms | Pire retard | P95 absolu à 25 i/s | Pire écart absolu à 25 i/s |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Mémoire | Rust | 2400 | 0 | 0 | 0 | 10,413 ms | 2,918 ms | 10,413 ms |
| Mémoire | VLC | 2396 | 4 | 0 | 0 | 18,322 ms | 13,292 ms | 18,739 ms |
| Fenêtre et son | Rust | 2400 | 0 | 0 | 0 | 9,668 ms | 9,220 ms | 9,659 ms |
| Fenêtre et son | VLC | 2400 | 0 | 11 | 0 | 18,354 ms | 13,126 ms | 18,690 ms |

### Charge de la série 26

Le témoin A est Sillage `2491d1b`. B désigne le lecteur de cette série. Ces essais complémentaires comparent deux versions de Sillage, hors du classement face à VLC. Chaque tâche de fond décode en boucle le H.264 1080p. L’ordre A, B, B, A donne deux lectures H.264 4K par version. Le CPU stabilisé est cumulé. Le démarrage et le pic mémoire sont les médianes.

| Décodages de fond | Version | Images | Retards ≥ 40 ms | Pire retard | CPU stabilisé | Démarrage | Pic mémoire | Charge au départ |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| [2](mesures/charge-26.jsonl) | A · témoin | 400 | 98 | 822,269 ms | 18,81 s | 1,037 s | 643,3 Mio | 5,36 à 7,14 |
| [2](mesures/charge-26.jsonl) | B · Sillage 26 | 400 | 0 | 14,935 ms | 17,31 s | 0,835 s | 620,5 Mio | 6,40 à 6,66 |
| [4](mesures/charge-forte-26.jsonl) | A · témoin | 400 | 0 | 37,891 ms | 18,28 s | 2,352 s | 915,4 Mio | 9,87 à 18,67 |
| [4](mesures/charge-forte-26.jsonl) | B · Sillage 26 | 400 | 1 | 53,860 ms | 15,62 s | 3,727 s | 1096,6 Mio | 10,90 à 20,43 |
| [6](mesures/charge-six-26.jsonl) | A · témoin | 400 | 365 | 4848,274 ms | 22,14 s | 2,417 s | 524,3 Mio | 20,47 à 25,74 |
| [6](mesures/charge-six-26.jsonl) | B · Sillage 26 | 400 | 382 | 5116,082 ms | 22,12 s | 3,130 s | 491,1 Mio | 23,68 à 25,47 |

## Série 25

Le 30 décembre 2026 sur MacBook Air M5, Sillage `73c6d34` et VLC 3.0.24 décodent en logiciel les mêmes extraits de huit secondes à 25 images/s. Le profil de compilation M5 a été régénéré sur d’autres passages des mêmes sources. On alterne l’ordre des lecteurs entre les duels. Tous les passages de la campagne finale sont inclus. Le tableau principal utilise la session ouverte pour les deux modes. Les mesures en fenêtre utilisent l’écran et les haut-parleurs internes. [Environnement, exécutables et empreintes](mesures/provenance-25.json)

### H.264 4K sous charge

Les [quatre retards de la série 24](#essais-complémentaires-hors-classement) venaient d’un essai supplémentaire, lors d’un pic de charge de 21,75 sur le Mac. On ne peut pas rejouer à l’identique les tâches qui tournaient ce soir-là. Pour rendre l’essai reproductible, on décode maintenant en parallèle deux, quatre ou six copies du film 1080p pendant la lecture du 4K en mémoire. Chaque passage traite les 200 images. Le [protocole](tools/retards/README.md#charge-h264-sur-mac) fixe le nombre de décodages concurrents. Il laisse les autres tâches du Mac inchangées.

Le témoin A utilise le H.264 de la série 24. Le candidat B utilise le H.264 de la série 25. Chaque série suit l’ordre A, B, B, A et contrôle les dates, le fichier et, séparément, les pixels RVB. Les chiffres ci-dessous portent sur les deux lectures de chaque version. Le CPU stabilisé est cumulé. Le démarrage et le pic mémoire sont les médianes.

| Décodages de fond | Version | Images | Retards ≥ 40 ms | Pire retard | CPU stabilisé | Démarrage | Pic mémoire | Charge au départ |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| [2](mesures/charge-25.jsonl) | A · témoin | 400 | 79 | 281,459 ms | 16,31 s | 0,465 s | 451,1 Mio | 8,45 à 9,51 |
| [2](mesures/charge-25.jsonl) | B · Sillage 25 | 400 | 0 | 6,851 ms | 14,31 s | 0,730 s | 529,8 Mio | 10,49 à 10,51 |
| [4](mesures/charge-forte-25.jsonl) | A · témoin | 400 | 0 | 10,384 ms | 17,90 s | 0,444 s | 451,0 Mio | 7,81 à 8,19 |
| [4](mesures/charge-forte-25.jsonl) | B · Sillage 25 | 400 | 0 | 3,367 ms | 15,49 s | 0,776 s | 613,1 Mio | 7,78 à 7,85 |
| [6](mesures/charge-six-25.jsonl) | A · témoin | 400 | 0 | 14,998 ms | 13,59 s | 0,372 s | 452,8 Mio | 2,13 à 4,51 |
| [6](mesures/charge-six-25.jsonl) | B · Sillage 25 | 400 | 0 | 2,071 ms | 12,48 s | 0,680 s | 528,8 Mio | 3,33 à 3,79 |

Le candidat livre ses 1 200 images sans retard de 40 ms, avec un maximum de 6,851 ms. Le témoin enregistre 79 retards sur un seul passage. Les charges au départ du candidat se situent entre 3,33 et 10,51. Le pic historique de 21,75 n’a pas été reproduit avec le candidat final. Ces tests montrent le coût supplémentaire de la réserve au démarrage et en mémoire. Ils ne garantissent pas la cadence sous toute charge.

Une [version intermédiaire](mesures/essais-25.jsonl) avec quatre places en régime établi a livré 39 images en retard lors du troisième passage de son essai à deux décodages concurrents. Le premier retard est apparu à l’image 73 et le pire a atteint 433,577 ms à la réception de l’image, avant l’attente du minuteur. La campagne comparative a été interrompue au début de la première lecture et reprise intégralement avec le moteur corrigé. Les quinze places de réserve partagées ont ensuite suffi avec deux concurrents. Avec quatre concurrents, le réglage à quatre fils a connu 111 retards sur un passage et aucun sur l’autre. Le pic de 1 679,285 ms s’est produit à l’image 81. Le réglage à trois ou six fils et à priorité habituelle a ensuite tenu les deux passages à deux concurrents, puis cumulé 295 retards à quatre concurrents. Un autre essai a maintenu une priorité élevée à six fils, avec zéro retard sur 400 images. Cette priorité permanente a été écartée. La priorité conditionnelle avec la réserve de seize images a donné 112 retards sur 400 à quatre concurrents, contre 324 pour le témoin. Les essais intermédiaires restent hors classement.

Les [16 traces de diagnostic](mesures/diagnostic-25.jsonl) à réserve partagée de seize images précèdent la correction du démarrage. Quatre ou six décodages de fond se relancent en boucle. Le plafond de fils varie entre trois et six. Le nombre de fils et la charge du Mac changent entre les passages, ce qui empêche d’attribuer tous les écarts au réglage. Dans le huitième essai à quatre concurrents, la deuxième image prend 535 ms et le délai initial de 500 ms libère le lot avant la décision à six images. Dans les traces, `n` est le plafond, `handoff` la décision éventuelle de bascule et `trace_us` donne pour chaque image, en microsecondes, la date vidéo, le temps depuis le départ, le temps des appels de décodage, la remise à la file et le temps depuis la remise précédente.

- En H.264 3 840 × 2 160 sur fichier local, le Mac mesure le coût de quatre intervalles de vidéo à la fois. Il réserve 10 % du temps au rendu, plafonne le crédit à deux périodes et passe en parallèle lorsque le déficit dépasse une période. Une première image du groupe qui demande plus de six périodes déclenche la bascule immédiatement. Le plafond est de trois fils, ou de six si la durée de calcul atteint une fois et demie celle de la vidéo.
- Le lecteur prépare six images, puis jusqu’à dix ou seize si la préparation est lente. Il contrôle le délai à chaque image. La limite initiale est de 1,6 s depuis la première image prête. À six images, si la réserve doit grandir, la limite devient le double du temps déjà écoulé, entre 0,9 et 1,6 s. L’ouverture et le premier décodage s’y ajoutent. Si les seize premières images prennent plus de temps que leur durée vidéo, le lecteur estime le nombre d’images supplémentaires nécessaires pour absorber le déficit sur quatre secondes. La limite de préparation passe alors à cinq secondes, contrôlée à chaque nouvelle image. La file prend la taille du premier lot, avec un minimum de seize et un maximum de 64 images, image en préparation comprise. En parallèle, sous huit images en réserve, les fils de décodage demandent la classe interactive de macOS. Dès que la réserve atteint huit images, les nouvelles tâches demandent à nouveau la priorité habituelle. Cette demande peut être refusée et peut augmenter la consommation d’énergie. Le premier lot utilise les mêmes places. Seize images représentent près de 190 Mio de plans 4:2:0 à huit bits et 64 images près de 760 Mio, hors références du codec et surfaces de rendu. Démarrage et mémoire peuvent augmenter.
- La prédiction aux bords en H.264 réutilise les noyaux de l’intérieur de l’image. Sur le [décodeur isolé](tools/residus/avc-flux.rs), les [seize mesures préliminaires](mesures/bords-25.jsonl) donnent 3,6 % de CPU cumulé en moins en 1080p sur un fil et 1,7 % de moins en 4K sur deux fils. Chaque cas alterne les deux versions quatre fois chacune. Ces mesures précèdent le renforcement des contrôles d’indices. Elles ne mesurent pas le lecteur complet.
- La prédiction Intra HEVC évaluée séparément en série 24 est intégrée au décodeur Rust. Le correctif historique n’est plus à appliquer.

### Retards et régularité

Le [journal commun](mesures/retards-25.jsonl) conserve les 48 lectures, y compris les répétitions. La première apparition de chaque image est comparée à son échéance et à une grille de 40 ms ancrée sur la première remise. L’écart absolu inclut les avances. Les absences sont comptées séparément. La sonde s’arrête à la remise au rendu. Le délai physique de l’écran reste inconnu.

| Mode | Lecteur | Distinctes | Absentes | Répétées | Retards ≥ 40 ms | Retard max. | P95 absolu à 25 i/s | Max. absolu à 25 i/s | Avances / retards ≥ 40 ms à 25 i/s |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Mémoire | Sillage | 2400 | 0 | 0 | 0 | 0,176 ms | 0,040 ms | 0,176 ms | 0 / 0 |
| Mémoire | VLC | 2388 | 12 | 0 | 0 | 7,325 ms | 13,141 ms | 17,312 ms | 0 / 0 |
| Fenêtre et son | Sillage | 2400 | 0 | 0 | 0 | 5,239 ms | 4,739 ms | 5,224 ms | 0 / 0 |
| Fenêtre et son | VLC | 2400 | 0 | 12 | 0 | 7,617 ms | 26,503 ms | 30,772 ms | 0 / 0 |

### Dernière image en mémoire

Sur les douze passages instrumentés de VLC, la dernière image manque à la sortie mémoire lors de 12 lectures. Aucune autre position ne manque dans ce mode pour VLC. Le [banc de référence](tools/perf-vlc.c) demande l’arrêt lorsque libVLC signale la fin de lecture. Un [contrôle supplémentaire](mesures/fin-vlc-25.jsonl) hors classement attend encore 250 ms avant de demander l’arrêt, une fois par film. La dernière image manque alors dans 4 cas sur quatre. Ces compteurs décrivent les remises observées en mémoire. Ils ne permettent pas de conclure que le décodeur a omis cette image ou que la fenêtre de VLC aurait présenté le même comportement.

### Session du Mac

Le [premier essai de fluidité en mémoire](mesures/retards-mixte-25.jsonl) et les [mesures CPU correspondantes](mesures/perf-mixte-25.jsonl) ont commencé avec la session verrouillée. Le Mac a été déverrouillé pendant les dernières lectures HEVC 4K du test de performance. Après le début du banc en fenêtre, nous avons décidé de refaire intégralement le banc mémoire avec le même état de session que la fenêtre, avant de connaître le résultat de cette seconde série. Ce sont ces nouvelles lectures qui figurent au tableau. Le matériel, les quatre fichiers et les exécutables sont identiques. La charge du système et l’ordre des essais ont pu influencer les résultats.

Dans le [premier essai](mesures/bilan-mixte-25.md), le CPU stabilisé cumulé atteint 33,19 s pour Sillage et 31,89 s pour VLC, soit 4,1 % de plus. Sillage gagne 3 duels sur 12 en régime stabilisé et 12 sur 12 sur la lecture complète. Les deux lecteurs livrent 2 400 images distinctes sans retard de 40 ms. Le pire écart absolu à la grille de 25 i/s est de 4,230 ms pour Sillage et 24,837 ms pour VLC. Ces passages ne sont pas cumulés avec la session ouverte.

### CPU du lecteur

Les [mesures mémoire](mesures/bilan-25.md) portent sur l’intervalle entre les rappels 10 et 185. Les [mesures en fenêtre avec son](mesures/bilan-av-25.md) portent sur la période de 0,6 à 7,4 s après le signal de lecture. Les 16 échauffements sont conservés dans les fichiers et exclus des scores. Chaque lecteur réalise douze passages par mode. Le temps CPU total inclut le démarrage et la fermeture.

| Sortie | Codec | CPU stabilisé Sillage | VLC | Écart face à VLC | Duels gagnés sur CPU stabilisé | Sur CPU total | Charge au départ |
|---|---|---:|---:|---:|---:|---:|---:|
| [Mémoire](mesures/perf-25.jsonl) | H.264 | 16,41 s | 16,84 s | 2,6 % de moins | 3/6 | 6/6 | 1,74 à 2,10 |
| [Mémoire](mesures/perf-25.jsonl) | HEVC | 15,77 s | 19,07 s | 17,3 % de moins | 6/6 | 6/6 | 1,17 à 1,93 |
| [Mémoire](mesures/perf-25.jsonl) | Ensemble | 32,18 s | 35,91 s | 10,4 % de moins | 9/12 | 12/12 | 1,17 à 2,10 |
| [Fenêtre et son](mesures/fenetre-25.jsonl) | H.264 | 15,25 s | 18,16 s | 16,0 % de moins | 5/6 | 6/6 | 1,96 à 5,55 |
| [Fenêtre et son](mesures/fenetre-25.jsonl) | HEVC | 14,24 s | 18,62 s | 23,5 % de moins | 6/6 | 6/6 | 3,17 à 7,50 |
| [Fenêtre et son](mesures/fenetre-25.jsonl) | Ensemble | 29,49 s | 36,78 s | 19,8 % de moins | 11/12 | 12/12 | 1,96 à 7,50 |

Les douze passages CPU de chaque mode ont réussi les contrôles de restitution de Sillage. Le H.264 4K représente les quatre défaites en CPU stabilisé. En mémoire, l’écart cumulé est de 0,25 s sur trois lectures. En fenêtre, le troisième passage demande 3,79 s contre 3,71 s pour VLC. Le CPU total reste inférieur à celui de VLC sur chacun des 24 passages.

### Essai complémentaire H.264 4K en mémoire

Le [journal des 28 lectures](mesures/lots-25.jsonl) et la [variante expérimentale](tools/residus/lots-25.patch) restent hors du tableau principal. Le correctif s’applique à la révision `684cf9f` et ne fait pas partie du lecteur distribué.

- `taille` compare le binaire publié A (champ `burst` à zéro) à un prototype B livrant les images par groupes de deux, quatre ou huit. Les groupes de deux donnent la meilleure médiane sur trois lectures, 3,70 s de CPU stabilisé contre 3,96 s, avec environ 40 Mio supplémentaires. Ce premier prototype n’impose pas le même quota sur le lot initial.
- `quota` alterne quatre lectures de A et quatre de B avec le même plafond d’images en file. Le nouveau B est la variante fournie. Il limite les groupes à deux, avec un retour à l’unité en cas de réserve basse. Le temps CPU stabilisé moyen passe de 3,970 à 3,855 s (2,9 % de moins), le CPU total moyen baisse de 2,8 % et le pic mémoire moyen augmente de 18,8 Mio.
- `duel` compare cette variante à libVLC. Les deux échauffements à vitesse accélérée sont exclus. Les médianes de CPU stabilisé sont de 3,89 s pour la variante et de 3,92 s pour VLC. Sur trois duels, la variante gagne une fois et cumule 11,68 s contre 11,38 s, soit 2,6 % de plus. Sillage rend les 600 images sans retard de 40 ms. Le correctif passe 174 tests du lecteur et le contrôle séparé des dates et du RVB des 200 images. Le gain CPU face à VLC reste insuffisant pour remplacer la version du comparatif.

### Fidélité et périmètre

Les tests de cette série comprennent 173 tests du lecteur, 282 du décodeur H.264, 273 du décodeur HEVC et sept contrôles de l’analyse des horodatages. Les tests de corpus des décodeurs, y compris ceux normalement ignorés, ont été exécutés sur le Mac.

Les [16 contrôles](mesures/controle-25.jsonl) couvrent 800 images filmées et 672 images synthétiques, en 8 et 10 bits. Les 1 472 images de chaque décodeur correspondent à FFmpeg sur les trois plans YUV au même rang. La colorimétrie après composition par macOS n’est pas évaluée. Les compteurs audio observent les trames de Sillage et les blocs remis à AudioUnit par VLC à des étapes différentes. Ils ne mesurent pas directement le son entendu.

Le lecteur et les décodeurs sont écrits en Rust. Ils utilisent les [services du système](TIERS.md) pour les horloges, la fenêtre et le son. FFmpeg, libVLC et les sondes C et Objective-C sont des outils externes du banc. [Reproduire les mesures](tools/retards/README.md)

## Série 24

Le 30 décembre 2026 sur MacBook Air M5, quatre films de 8 s à 25 images/s, trois duels par film et par mode. Le lecteur Rust et VLC 3.0.24 décodent en logiciel. Le comparatif porte sur ces fichiers et cette machine. L’ordre de passage alterne entre les duels. Les campagnes de fluidité et de performance utilisent les mêmes exécutables Sillage. [Versions et empreintes](mesures/provenance-24.json).

### Les six retards HEVC 4K en mémoire

Les six images du deuxième passage de la [série 23](mesures/retards-23.jsonl) dépassaient 40 ms de retard. Voici le retard de ces mêmes images, en millisecondes, sur les trois nouvelles lectures. La numérotation commence à zéro.

| Image | Série 23 · passage 2 | Série 24 · passage 1 | Passage 2 | Passage 3 |
|---:|---:|---:|---:|---:|
| 91 | 72,837 | 0,019 | 0,016 | 0,020 |
| 95 | 54,920 | 0,027 | 0,015 | 0,612 |
| 97 | 44,878 | 0,029 | 0,012 | 0,017 |
| 99 | 77,192 | 0,085 | 0,014 | 0,022 |
| 100 | 42,622 | 0,028 | 0,017 | 0,021 |
| 101 | 45,642 | 0,018 | 0,021 | 0,017 |

Sur les 600 images HEVC 4K en mémoire, Sillage livre 600 images distinctes. Le pire retard atteint 26,319 ms et aucune image n’atteint 40 ms.

- Sur Mac, la file HEVC 4K des fichiers locaux peut passer de quatre à neuf images après le premier lot. Les cinq places supplémentaires représentent environ 59 Mio de plans 4:2:0 à 8 bits en 3 840 × 2 160. Les références du codec et l’affichage s’ajoutent à cette réserve.
- En mémoire, le minuteur dort en plusieurs étapes bloquantes sur une même échéance absolue. En fenêtre, la première image locale attend le début réel du flux audio estimé par l’horodatage de sortie. Une lecture en pause garde son aperçu.
- De la Full HD à l’UHD sur Mac, le décodage commence sur un fil. Toutes les quatre périodes, Sillage compare le temps de calcul au temps du film. Dès 75 % en HD, il passe en parallèle. En UHD, il attend deux groupes consécutifs à 75 % ou un groupe à 100 %. La transition conserve les références de décodage et les dates. Cette stratégie concerne les fichiers locaux. Elle peut coûter du temps au démarrage.

### Retard à la remise au rendu

Les [48 lectures instrumentées](mesures/retards-24.jsonl) incluent tous les passages. Le seuil de retard est de 40 ms. Les résultats utilisent les premières apparitions distinctes, sans remplacer une absence par une répétition ni imputer de date aux images manquantes. La [méthode de la série 23](#série-23) précise les deux points de mesure. Le délai physique de l’écran reste inconnu.

| Mode | Lecteur | Distinctes | Absentes | Répétitions | Médiane (ms) | P95 (ms) | Maximum (ms) | ≥ 40 ms |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Mémoire | Rust | 2 400 | 0 | 0 | 0,023 | 0,073 | 26,319 | 0 |
| Mémoire | VLC | 2 390 | 10 | 0 | 1,261 | 4,076 | 29,506 | 0 |
| Fenêtre et son | Rust | 2 400 | 0 | 0 | 0,443 | 0,559 | 5,496 | 0 |
| Fenêtre et son | VLC | 2 400 | 0 | 14 | 1,298 | 3,730 | 2889,366 | 2 |

### Grille commune à 25 images/s

Pour chaque lecture, on prend la première image reçue comme origine. À chaque image suivante, on soustrait de l’instant de remise les 40 ms attendues par numéro d’image écoulé. Une absence ne décale donc pas la grille. Le retard maximal correspond à la colonne « Écart maximal à 25 i/s » de la série 23. Les écarts absolus comptent aussi les avances, même lorsque l’horloge du lecteur se recale. Le P95 est la valeur de rang ⌈0,95 × N⌉ après tri des N observations.

| Mode | Lecteur | Retard max. (ms) | Écart absolu médian (ms) | P95 absolu (ms) | Maximum absolu (ms) | Retards ≥ 40 ms | Avances ≥ 40 ms |
|---|---|---:|---:|---:|---:|---:|---:|
| Mémoire | Rust | 26,319 | 0,023 | 0,073 | 26,319 | 0 | 0 |
| Mémoire | VLC | 30,970 | 8,598 | 12,645 | 30,970 | 0 | 0 |
| Fenêtre et son | Rust | 2,532 | 0,331 | 5,036 | 5,477 | 0 | 0 |
| Fenêtre et son | VLC | 53,979 | 7,958 | 13,891 | 53,979 | 1 | 0 |

### Effet de la charge du Mac

La charge moyenne sur une minute est passée de 6,16 au départ de Sillage à 20,71 au départ de VLC sur le deuxième duel H.264 1080p en fenêtre. VLC y a démarré en 11,60 s et signalé sept pertes de tampon audio. Ce passage reste dans tous les résultats principaux. L’écart maximal ne mesure donc pas à lui seul une différence intrinsèque entre lecteurs.

Vérification complémentaire après observation de la pointe, sans modifier le classement. On ne garde ici que les paires dont les quatre relevés de charge, au début et à la fin de chaque lecture, restent au plus à 10, le nombre de cœurs logiques du Mac. Ce seuil ne garantit pas une machine au repos.

| Mode | Lecteur | Duels retenus | Écart absolu médian à 25 i/s (ms) | Maximum absolu (ms) | Retard maximal selon le lecteur (ms) |
|---|---|---:|---:|---:|---:|
| Mémoire | Rust | 9 | 0,022 | 26,319 | 26,319 |
| Mémoire | VLC | 9 | 8,131 | 30,970 | 29,506 |
| Fenêtre et son | Rust | 9 | 0,440 | 5,477 | 5,496 |
| Fenêtre et son | VLC | 9 | 6,478 | 16,648 | 8,123 |

### CPU, mémoire et démarrage

Les campagnes de performance emploient les bancs de la [série 22](#série-22-du-30-décembre-2026). Chaque mode exclut un échauffement par film et par lecteur, soit 8 lectures sur 32. Le CPU stabilisé additionne le temps utilisateur et système entre les rappels 10 et 185 en mémoire et entre 0,6 s et 7,4 s après le signal de lecture en fenêtre. Les lectures continuent à 25 images/s. Le CPU total inclut démarrage et arrêt. Le pic mémoire est le maximum résident du processus. Le premier rappel en mémoire et le signal de lecture en fenêtre ne mesurent pas la même étape. La campagne CPU utilise directement les modules de l’application VLC en lecture seule. La campagne instrumentée dispose d’un cache des modules dans son répertoire de mesure. Le coût de chargement des modules entre dans le démarrage et le CPU total, ce qui empêche de les interpréter comme du temps de décodage seul.

Le contrôle de l’écran interne a interrompu le banc en fenêtre après les dix premiers relevés, entre l’échauffement H.264 4K et le premier duel sur ce film. Après vérification de la configuration, le banc a repris au premier relevé manquant avec les mêmes exécutables. Les dix premiers relevés sont conservés sans changement.

| Mode | CPU gagné | CPU Rust | CPU VLC | Écart Rust | CPU total gagné | Images Rust | Charge au départ |
|---|---:|---:|---:|---:|---:|---:|---:|
| [Mémoire](mesures/perf-24.jsonl) | 4/12 | 40,01 s | 32,77 s | 22,1 % de plus | 10/12 | 2 400 | 4,25 à 7,14 |
| [Fenêtre et son](mesures/fenetre-24.jsonl) | 3/12 | 56,02 s | 47,87 s | 17,0 % de plus | 10/12 | 2 400 | 6,53 à 23,19 |

Le [banc mémoire](mesures/bilan-24.md) ne relève aucun retard Rust d’au moins 40 ms. Le [banc avec son](mesures/bilan-av-24.md) ne relève ni saut d’image, ni sous-alimentation audio, ni perte d’horodatage côté Rust. Ces compteurs internes restent distincts des mesures communes à la remise au rendu. Les deux campagnes ne s’additionnent pas dans le comparatif.

### Son et fidélité

Sur les lectures instrumentées en fenêtre, chaque lecteur sort du son stéréo à 48 kHz. Sillage compte ses trames stéréo, VLC celles des blocs remis à AudioUnit. Le décompte des alertes utilise les sous-alimentations signalées par Sillage et les pertes de tampons signalées par VLC. Les alertes ne donnent pas la durée de silence entendue.

Les [16 contrôles de pixels](mesures/controle-24.jsonl) couvrent 800 images filmées et 672 images synthétiques, en 8 et 10 bits. Les 1 472 images de chaque décodeur sont identiques à FFmpeg sur les trois plans YUV au même rang. Le contrôle ne mesure pas la colorimétrie après composition par macOS. Le logiciel de lecture et les décodeurs sont écrits en Rust. Ils utilisent les services d’horloge, de fenêtre et d’audio du système. FFmpeg, libVLC et les sondes C et Objective-C sont des outils de comparaison externes.

[Reproduire le contrôle](tools/retards/README.md)

### Essais complémentaires hors classement

Les [88 mesures supplémentaires](mesures/essais-24.jsonl) explorent les limites du lecteur et des variantes de travail. Elles ne changent ni les exécutables ni les scores du comparatif. Le journal conserve l’ordre dans chaque essai. Les trois derniers essais concernent uniquement le HEVC.

**Charge du Mac.** Sur 16 lectures en mémoire avec la sonde `chambre` sur Mac, les 3 200 images ont été livrées. Au premier passage H.264 4K avec le réglage témoin, la charge de départ était de 21,75 pour 10 cœurs logiques. Quatre images ont atteint 40 ms de retard, la première au rang 5 et la pire au rang 8 en comptant à partir de 1. Le retard maximal était déjà de 134,574 ms à la réception de l’image, avant l’attente du minuteur. Pour les images prêtes à temps, le retard maximal au réveil était de 3,293 ms. La sonde a relevé le passage au décodage parallèle à 160 ms de vidéo. Ces observations ne suffisent pas à isoler la cause.

Dans `charge`, a trace la décision de la version publiée, b tient compte de la marge de décodage accumulée avant de passer en parallèle et c ajoute l’envoi par lots. La charge a baissé au fil des lectures. Les variantes b et c n’ont pas connu le même pic. Dans `ouverture`, A est le lecteur publié et B évite une surface noire de départ. Les huit lectures avec son ont livré 1 600 images sans saut ni retard de 40 ms. L’effet sur le pic mémoire varie selon les passages.

**Variante HEVC.** Le [correctif Intra](tools/residus/intra-24.patch) est expérimental. Il s’applique au moteur de la série 24 (révision `4b628a2`) avec `git apply tools/residus/intra-24.patch` depuis la racine du dépôt. Les quatre fichiers conservent les [licences du décodeur HEVC](codecs/ORIGINES.md). Pour revenir au témoin, utiliser `git apply -R tools/residus/intra-24.patch` sans modifier ces fichiers entre-temps. Ce correctif était inactif dans la distribution de la série 24. La série 25 l’intègre directement.

Intra modifie la prédiction, les échantillons de référence et l’écriture des résidus en Rust. Sur la sonde `brut`, A désigne le décodeur publié et B la variante, avec deux fils et sans limitation de cadence. Huit lectures par définition alternent dans l’ordre ABBA BAAB. En 4K, le cumul CPU baisse de 2,8 % avec B mais la médiane augmente de 1,7 %. Les 273 tests HEVC passent. Sur le même corpus de contrôle, les 1 472 images des deux codecs restent identiques à la référence.

Les essais `memoire` et `fenetre` remettent le lecteur à 25 images/s. Le tableau additionne le CPU stabilisé de trois lectures après un échauffement par lecteur (tour 0). L’ordre de passage tourne entre les trois lecteurs. La dernière colonne indique le retard maximal selon le compteur du lecteur expérimental. Ces essais CPU ne mesurent pas les dates de présentation de VLC. Le champ `frames` de VLC en fenêtre est le maximum du compteur interne observé par le [banc CPU](tools/fenetre-vlc.m), pas un décompte des images distinctes. Seules les séries instrumentées du classement permettent de comparer les retards et les images manquantes.

| HEVC | Sillage publié | Intra | VLC | CPU Intra face à VLC | Duels CPU gagnés par Intra contre VLC | Retard max. Intra |
|---|---:|---:|---:|---:|---:|---:|
| Mémoire · 2160p | 15,46 s | 🟢 **11,91 s** | 12,88 s | 7,5 % de moins | 3/3 | 1,866 ms |
| Mémoire · 1080p | 5,06 s | 🟢 **4,44 s** | 5,56 s | 20,1 % de moins | 3/3 | 13,789 ms |
| Fenêtre et son · 2160p | 11,96 s | 🟢 **11,28 s** | 14,51 s | 22,3 % de moins | 3/3 | 2,652 ms |
| Fenêtre et son · 1080p | 7,19 s | 🟢 **6,54 s** | 7,23 s | 9,5 % de moins | 2/3 | 2,710 ms |

En mémoire en 4K, le premier passage de Sillage publié consomme 7,44 s de CPU contre 3,88 s et 4,14 s aux deux suivants. La comparaison de trois passages reste sensible à cette variation. En 1080p avec son, le deuxième duel se joue à 0,01 s (2,42 s contre 2,43 s), soit la résolution du compteur CPU. Ce duel ne donne pas une avance solide. Le troisième est perdu de 0,04 s (2,76 s contre 2,72 s). Aucune mesure de cette variante n’est attribuée au lecteur publié.

## Série 23

### Retard mesuré à la remise au rendu

Le 30 décembre 2026 sur MacBook Air M5, [48 lectures instrumentées](mesures/retards-23.jsonl) de quatre films de 8 s, à 25 images/s. Chacun a été lu trois fois par lecteur, dans chaque mode, à vitesse normale. L’ordre de passage alterne. Les empreintes SHA-256 des fichiers sont les mêmes que dans la série 22. Toutes les lectures de la série 23 comptent. Les essais de mise au point sont exclus.

| Mode | Lecteur | Images distinctes | Absentes | Répétitions | Médiane | 95ᵉ percentile | Maximum | Retards ≥ 40 ms |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Fenêtre et son | Rust | 2400 | 0 | 0 | 0,434 ms | 0,537 ms | 1,479 ms | 0 |
| Fenêtre et son | VLC | 2400 | 0 | 12 | 1,234 ms | 3,709 ms | 17,016 ms | 0 |
| Mémoire | Rust | 2400 | 0 | 0 | 3,953 ms | 10,006 ms | 77,192 ms | 6 |
| Mémoire | VLC | 2389 | 11 | 0 | 1,282 ms | 4,243 ms | 30,006 ms | 0 |

Une ligne de la trace contient dans l’ordre le numéro de l’image à partir de zéro, l’instant de remise et l’échéance, en microsecondes. L’origine des temps est la première remise. Pour chaque image, on garde sa première apparition. Le retard est la différence positive entre remise et échéance. Une avance vaut zéro. Une absence reste une absence, hors du calcul des percentiles. Les répétitions ne font jamais monter le total d’images distinctes. Les chiffres par mode regroupent les images des 12 lectures. Le maximum est le pire cas observé.

- **Sillage** fournit le PTS de chaque image. En mémoire, la mesure se fait après l’attente de son échéance. En fenêtre, la sonde prend l’heure juste avant la remise à la fenêtre et utilise l’horloge média, pilotée par le son. Cette mesure inclut la préparation depuis la décision du lecteur. Le compteur interne de la série 22 s’arrêtait à cette décision.
- **libVLC 3.0.24** fournit sa propre échéance vidéo. Le [module de mesure externe](tools/retards/sonde.c) lit 256 points de luminance avant la conversion et recherche leur signature dans l’[index des images de référence](mesures/index-23.jsonl). Toute collision dans un film ou signature inconnue invalide le relevé. On lit l’horloge VLC à l’entrée du rappel RV32 en mémoire, ou juste avant de transmettre l’image à la sortie macOS `caopengllayer` en fenêtre. Les dates de la sonde et de cette sortie doivent correspondre.
- **Limite commune** — Le délai du compositeur et de la dalle reste inconnu. Une répétition en fin de lecture ne prouve pas une saccade. Les résultats décrivent ces fichiers courts et cette machine. La charge varie entre les lectures et les sondes ont un coût. Les mesures de performance du tableau restent celles de la série 22, sans cette instrumentation.

### Contrôle à cadence fixe

Les horloges des lecteurs peuvent se recaler. Pour ce deuxième calcul, on prend la première image remise comme origine et on attend chaque image suivante 40 ms après la précédente d’après son numéro dans le film. Aucun recalage ultérieur. Il s’agit du décalage cumulé depuis la première image, y compris le démarrage de l’audio.

| Mode | Lecteur | Décalage positif maximal | Décalages ≥ 40 ms |
|---|---|---:|---:|
| Fenêtre et son | Rust | 23,052 ms | 0 |
| Fenêtre et son | VLC | 16,819 ms | 0 |
| Mémoire | Rust | 77,192 ms | 6 |
| Mémoire | VLC | 30,319 ms | 0 |

### Son et pixels

En fenêtre, les deux sorties stéréo fonctionnent à 48 kHz. Sillage compte les trames de sa sortie audio. La sonde VLC additionne les échantillons par canal des blocs remis à AudioUnit (`auhal`). La mesure porte sur des trames stéréo. Les compteurs de sous-alimentation et de tampons perdus ont des définitions différentes. Une trame transmise ne garantit pas qu’elle a été entendue.

Sur les 12 lectures en fenêtre, chaque lecteur remet les 2 400 images attendues. VLC répète aussi la dernière image à chaque lecture. Le compteur public de VLC indique 167 ou 168 images par film alors que la sonde en identifie 200 distinctes. En mémoire, l’image numéro 199, la dernière du film, manque dans 11 sorties VLC sur 12. Il s’agit d’une absence au rappel de sortie. Le contrôle séparé des pixels retrouve bien toutes les images au décodage.

Les six retards de Sillage à partir de 40 ms se concentrent sur le deuxième passage HEVC 4K en mémoire. Les images concernées portent les numéros 91, 95, 97, 99, 100 et 101 autour du changement de plan. En fenêtre, la sonde trouve 384 000 trames stéréo par lecture pour Sillage et 383 980 pour VLC. L’écart de 20 trames correspond à 0,417 ms à 48 kHz. Aucune alerte audio n’a été signalée par l’un ou l’autre lecteur.

Les [16 contrôles indépendants](mesures/controle-23.jsonl) couvrent 800 images filmées et 672 images synthétiques, en 8 et 10 bits. Les 1 472 images de chaque décodeur correspondent octet par octet aux trois plans YUV de FFmpeg. Pour les quatre films, le banc VLC ouvre le MP4 dont provient le flux élémentaire contrôlé côté Rust. Pour les autres fichiers, les deux utilisent le même flux élémentaire. Le banc VLC force le décodeur logiciel avcodec et lit les plans visibles avant l’encodage de sortie. FFmpeg et le décodeur VLC partagent donc une famille de code. Ce contrôle vérifie les pixels décodés, sans évaluer les couleurs après conversion ni l’affichage physique.


[Procédure et tests](tools/retards/README.md) · [Versions, empreintes et bibliothèques liées](mesures/provenance-23.json)

## Série 22 du 30 décembre 2026

Le [comparatif](README.md) porte sur les mêmes quatre extraits de huit secondes à 25 images/s. Le Mac M5 décode en logiciel, avec trois duels par extrait et un échauffement exclu par lecteur. Les deux modes utilisent la même révision. La colonne CPU cumule les douze intervalles stabilisés, entre les rappels 10 et 185 en mémoire et entre 0,6 et 7,4 s après le signal de lecture en fenêtre. Les victoires sont comptées par paire. La charge du Mac varie au cours des mesures.

| Mode | Duels gagnés en CPU stabilisé | CPU Rust | CPU VLC | Écart Rust | Duels gagnés en CPU total | Images Rust | Retard maximal Rust | Charge au départ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| [Mémoire](mesures/perf-22.jsonl) | 0/12 | 40,32 s | 34,02 s | 18,5 % de plus | 12/12 | 2 400 | 19,825 ms | 3,26 à 5,02 |
| [Fenêtre et son](mesures/fenetre-22.jsonl) | 6/12 | 46,79 s | 48,86 s | 4,2 % de moins | 12/12 | 2 400 | 1,699 ms | 4,15 à 17,57 |

Le [bilan mémoire](mesures/bilan-22.md) confirme que les 2 400 images respectent le seuil de 40 ms, y compris les 600 images HEVC 1080p. Le [bilan fenêtre et son](mesures/bilan-av-22.md) ne relève aucun saut, aucune sous-alimentation audio ni perte d’horodatage pour Sillage. VLC ne signale aucune perte vidéo ou audio. Les rappels VLC ne mesurent pas le nombre exact d’images distinctes à l’écran.

### Les 266 retards en mémoire

Les [266 retards de la série 20](mesures/perf-20.jsonl) portaient tous sur le HEVC 1080p. Le compteur signale une image livrée au moins 40 ms après son échéance. Il ne faut pas additionner ces retards aux sauts de la fenêtre.

Sur les fichiers locaux Mac dès 1 920 × 1 080, le décodeur utilise deux fils HEVC et jusqu’à trois fils AVC progressif, puis jusqu’à cinq fils AVC en UHD. Entre la Full HD et l’UHD, deux lots peuvent attendre la présentation. En 1080p, chaque lot contient au plus quatre images après le démarrage. Si les trois premières images consomment au moins 75 % du temps qui les sépare à l’écran, la première réserve peut atteindre seize images, 64 Mio ou 640 ms de préparation. Le lecteur vérifie ces bornes à chaque image terminée. Il conserve les dates d’origine. Ce réglage ne s’applique ni au direct ni à tvOS.

[Diagnostic de charge](mesures/reserve-22.jsonl) sur le Mac M5, avec d’autres travaux simultanés. Chaque exécution de l’exemple Rust `chambre` lit un MP4 en mémoire, à cadence réelle et sans son. La version `serie20` est le témoin. La variante `reserve` comprend le nouveau décodage parallèle HD, la réserve et la conversion RGB, avant la modification du filtre AVC. Les 14 exécutions sont toutes conservées. La charge au départ allait de 26,28 à 33,12 lors du diagnostic. La série principale en mémoire s’est déroulée sous une charge bien plus faible. Elle ne démontre donc pas une disparition des retards dans toutes les conditions.

| Film | Images par version | Retards du témoin | Retards avec réserve | Démarrage médian, témoin → réserve | Pic mémoire médian, témoin → réserve |
|---|---:|---:|---:|---:|---:|
| H.264 1080p | 600 | 518 | 0 | 366 → 136 ms | 104 → 145 Mio |
| HEVC 1080p | 600 | 76 | 0 | 332 → 167 ms | 138 → 147 Mio |
| H.264 4K | 200 | 177 | 174 | 917 → 746 ms | 456 → 484 Mio |

La réserve HD coûte de la mémoire. L’essai 4K sous charge reste insuffisant, avec 1,673 s de retard maximal sur le nouveau lecteur. Ces mesures dépendent de la charge du Mac et ne comptent pas dans les duels contre VLC.

### Contrôle des pixels

En H.264, le filtre diagonal NEON réutilise six lignes de sommes intermédiaires. Le test différentiel compare notamment les 64 combinaisons extrêmes de ces lignes avec le calcul scalaire. La conversion RGB NEON utilise des calculs entiers centrés sur 128. Le test exhaustif compare les 16 777 216 triplets YUV 8 bits au calcul scalaire. Le test macOS relit les trois surfaces après rotation et compare chaque pixel au rendu RGB, y compris le canal d’opacité. Le mode fenêtre convertit directement les images complètes vers la surface partagée si les dimensions sont compatibles. Le repli RGB couvre le redimensionnement et les modifications partielles.

Les [huit flux](mesures/pixels-19.jsonl) et les [huit cas synthétiques](mesures/blocs-20.jsonl) ont été revérifiés avec les décodeurs de cette série. Les fichiers de contrôle sont identiques aux précédents. Les 1 472 images représentent 6 337 585 152 octets YUV comparés à FFmpeg. Ce contrôle indépendant ne mesure pas la qualité de sortie de VLC.

Les 277 tests AVC et les 267 tests HEVC passent, y compris les cas ignorés par défaut. Les suites du lecteur comptent 143 tests sans interface et 163 avec interface, tous réussis.

Le décodage, les files et la conversion de Sillage sont écrits en Rust. Les [liaisons système](mesures/provenance-22.json) incluent les interfaces natives de macOS pour la fenêtre, le son et l’horloge. Les outils de référence emploient libVLC et FFmpeg séparément. La série réutilise le profil de compilation de la série 20 et les mêmes fichiers de test.

Les outils de référence ont été recompilés avec les mêmes sources et le même disque de distribution de VLC. Le chemin de liaison vers libVLC est propre à chaque compilation. Pour recalculer les scores depuis les mesures brutes, lancer les deux commandes suivantes.

```sh
cargo run --locked --release --example bilan -- --film --duel < mesures/perf-22.jsonl
cargo run --locked --release --example bilan_av -- --film < mesures/fenetre-22.jsonl
```

## Série 20 du 30 décembre 2026

Le [comparatif](README.md) oppose la version Rust de Sillage à libVLC 3.0.24 arm64 en décodage logiciel. Chaque série comprend un échauffement et trois lectures par lecteur pour chacun des quatre films de huit secondes. L’ordre des lecteurs alterne. Les scores excluent les échauffements. Les plages de charge incluent les échauffements et sont relevées au début de chaque passage.

| Série | CPU stabilisé | CPU total | Les deux CPU | Images Sillage sur 2 400 | Retard maximal | Charge du Mac |
|---|---:|---:|---:|---:|---:|---:|
| [Mémoire](mesures/perf-20.jsonl) | 2/12 | 10/12 | 2/12 | 2 400 | 3 506,214 ms | 10,39 à 23,59 |
| [Fenêtre et son](mesures/fenetre-20.jsonl) | 6/12 | 11/12 | 6/12 | 2 400 | 1,001 ms | 10,81 à 23,01 |

### Que sont devenus les 153 sauts ?

Sur les trois lectures H.264 4K en fenêtre, [la série 18](mesures/fenetre-18.jsonl) comptait 447 images présentées et 153 sauts. [La série 19](mesures/fenetre-19.jsonl) en comptait 600 et zéro saut. Dans [la série 20](mesures/fenetre-20.jsonl), le lecteur a présenté **600 images sur 600** et le compteur de sauts vaut **0**. La charge du Mac varie entre ces campagnes. Les relectures de la version précédente à charge réduite avaient également livré toutes les images. Il reste impossible d’isoler l’effet du code à partir des seules différences de compteurs.

| Contrôle sur les douze passages mesurés | Résultat Sillage |
|---|---:|
| Retards d’au moins 40 ms en mémoire | 266 |
| Sauts en fenêtre | 0 |
| Images remises au rendu | 2 400 |
| Sous-alimentations audio | 0 |
| Horodatages audio perdus | 0 |
| Trames stéréo remises à 48 kHz | 4 608 000 |

En mémoire, le CPU stabilisé de Sillage est inférieur sur deux des trois passages HEVC 4K. En H.264 4K, les trois passages de chaque mode restent à l’avantage de VLC. Les 1 200 images 4K présentées en mémoire restent en deçà de 40 ms de retard. Les 266 retards proviennent des deux premiers passages HEVC 1080p. Le lecteur a remis ces images après l’échéance, avant même l’appel d’attente. Le troisième passage du même film est à l’heure.

Les douze passages de Sillage satisfont les critères de restitution en fenêtre. Le contrôle commun réussit sur 11 duels sur 12. Au deuxième passage H.264 1080p, libVLC signale dix tampons audio perdus. Le duel reste dans les totaux. En CPU stabilisé avec son, Sillage gagne les six passages HEVC et VLC les six passages H.264.

Le CPU stabilisé couvre les rappels vidéo 10 à 185 en mémoire et l’intervalle de 0,6 à 7,4 s après le signal de lecture en fenêtre. Les relevés de temps CPU par processus ont une résolution de 0,01 s. Le CPU total comprend aussi le démarrage et la fermeture. [Bilan mémoire](mesures/bilan-20.md) et [bilan avec son](mesures/bilan-av-20.md). Les mesures sur Apple TV restent celles des campagnes précédentes.

Les deux séries ont été enregistrées pendant d’autres travaux sur le Mac. La comparaison porte sur les mêmes fichiers et les mêmes règles de mesure. Le temps CPU dépend aussi des cœurs disponibles et de leur fréquence. Un gain observé sur ce Mac ne garantit donc pas le même résultat à faible charge ni sur un autre appareil.

Les [empreintes de la série 20](mesures/provenance-20.json) identifient les exécutables, les sources, les liaisons système et le profil de compilation. Les bibliothèques macOS fournissent notamment les fenêtres et la sortie audio. La sonde de référence utilise libVLC dans un processus distinct. Les tests couvrent 276 cas H.264, 267 HEVC, 142 du lecteur sans interface et 161 avec interface. Les contrôles Clippy ont réussi.

Ces commandes recalculent les scores. Ajouter `--exiger-restitution` pour contrôler les délais et la restitution ou `--exiger-12` pour imposer les douze victoires sur les deux mesures CPU en plus de la restitution.

```sh
cargo run --locked --release --example bilan -- --film --duel < mesures/perf-20.jsonl
cargo run --locked --release --example bilan_av -- --film < mesures/fenetre-20.jsonl
```

### Décodage seul

Les [24 relevés par processus](mesures/decode-20.jsonl) portent sur les 200 images de chaque flux Annex B. Le chronomètre additionne les temps CPU utilisateur et système du processus complet, lecture comprise, sans conversion RGB ni présentation. Le contrôle des plans est séparé du chronométrage. La référence et les variantes utilisent le profil de compilation de la série 19. Les duels en lecture utilisent un profil régénéré sur les mêmes séquences d’apprentissage.

| Décodeur | Fils | Référence, moyenne de deux lectures | Variante retenue, même méthode | Écart |
|---|---:|---:|---:|---:|
| H.264 1080p | 1 | 2,012 s | 1,918 s | −4,7 % |
| H.264 4K | 5 | 9,847 s | 9,120 s | −7,4 % |
| HEVC 1080p | 1 | 1,965 s | 1,872 s | −4,8 % |
| HEVC 4K | 2 | 7,543 s | 7,171 s | −4,9 % |

Les références `a0` et `h2` utilisent les décodeurs de la série 19. En H.264, `a1` modifie le lecteur CABAC et `a2` ajoute la consultation directe des voisins et les transformations des coefficients non nuls. En HEVC, `h4` regroupe les quatre intervalles par état. La variante `h5` y ajoute les décalages de normalisation. Les versions retenues sont issues de `a2` et `h4`. La version finale évite aussi d’entrer dans la boucle des quatre blocs de luminance quand leur masque est nul. Elle construit directement la table HEVC à partir des intervalles et des transitions.

Deux passages avec une charge variable ne suffisent pas à établir l’amplitude du gain. Ces moyennes servent à choisir les variantes à soumettre au banc complet. Elles n’entrent dans aucun score contre VLC.

### Retards sous forte charge

Les [lectures de diagnostic](mesures/pression-20.jsonl) en mémoire cadencée utilisent uniquement Sillage. Elles portent sur des étapes intermédiaires. Dans la première série, `base` précède la nouvelle réserve UHD et `reserve` correspond à la série 19. Une lecture HEVC 4K de `reserve` a livré 200 images dont 191 en retard, avec un pic de 4,177 s. Dans la seconde série, une lecture H.264 4K de `wide` avec le nouveau CABAC seul a livré 200 images dont 88 en retard. Une image livrée trop tard reste un échec au contrôle du délai, même lorsque le nombre total est exact.

### Relectures hors du comparatif

Après les duels, [vingt lectures en mémoire](mesures/relectures-20.jsonl) ont opposé le même exécutable Sillage à deux variantes expérimentales, sans VLC. Chaque ligne du tableau donne le temps CPU stabilisé moyen et le nombre total de retards d’au moins 40 ms. Les résultats restent séparés des scores du README.

| Essai | Film | Lectures par version | Série 20 | Variante |
|---|---|---:|---:|---:|
| Envoi HD image par image après amorçage | HEVC 1080p | 2 | 1,955 s · 0 retard | 2,215 s · 0 retard |
| Envoi HD image par image après amorçage | H.264 1080p | 2 | 2,130 s · 0 retard | 2,175 s · 0 retard |
| Filtrage groupé des bords de chrominance et sélection des filtres de luminance | H.264 4K | 4 | 9,375 s · 2 retards | 9,400 s · 0 retard |
| Même filtrage | H.264 1080p | 2 | 2,460 s · 0 retard | 2,605 s · 71 retards |

La référence a livré toutes les images. Les deux retards H.264 4K se concentrent sur une même lecture avec un pic de 91,202 ms. Les retards HEVC 1080p de la série principale ne se sont pas reproduits. Le temps CPU moyen du lecteur complet ne baisse dans aucun des quatre cas. Les deux variantes restent au stade expérimental.

### Validation des décodeurs

Les [changements de décodage](codecs/ORIGINES.md) restent en Rust. Sur les quatre films et les quatre flux complémentaires, la comparaison YUV a reproduit [les mêmes résultats](mesures/pixels-19.jsonl). Huit [séquences supplémentaires](mesures/blocs-20.jsonl) exercent les transformations de luminance, la prédiction intra contrainte, CAVLC et HEVC en 8 et 10 bits. Les 1 472 images totalisent 6 337 585 152 octets identiques à FFmpeg. Les tests 10 bits portent sur les décodeurs isolés. Les films du comparatif sont en 8 bits.

Pour rejouer les cas synthétiques avec le même banc après la compilation des deux bibliothèques, utiliser un répertoire temporaire existant, un exécutable FFmpeg avec libx264 et libx265 et les bibliothèques Rust de la même compilation.

```bash
cargo build --offline --locked --release --lib -p rust_h264 -p rust_h265
rel="${CARGO_TARGET_DIR:-target}/release"
python3 tools/residus/pixels.py "$ff" "$travail" "$rel" "$rel/deps" --blocs
```

## Série 19 du 30 décembre 2026

Le [tableau comparatif de la série 19](https://github.com/M4D135/vibe-lib/tree/9e5de313515509b53ef889eac726f3c88a40a8b8#comparatif) distingue les deux séries en mémoire et la série en fenêtre. Les mêmes exécutables ont servi à toutes les lectures Mac de cette campagne. Les mesures sur Apple TV restent celles de la campagne précédente.

| Série | Victoires CPU stabilisé | Victoires CPU total | Images Sillage | Retard maximal | Charge au départ des passages |
|---|---:|---:|---:|---:|---:|
| [4K sous charge](mesures/charge-19.jsonl) | 0/6 | 3/6 | 1200 | 9,129 ms | 12,17 à 32,34 |
| [Mémoire 1](mesures/perf-19.jsonl) | 2/12 | 9/12 | 2400 | 60,004 ms | 7,59 à 15,36 |
| [Fenêtre et son](mesures/fenetre-19.jsonl) | 4/12 | 12/12 | 2400 | 0,926 ms | 3,52 à 7,07 |
| [Mémoire 2](mesures/perf-19b.jsonl) | 6/12 | 11/12 | 2400 | 16,177 ms | 2,33 à 5,13 |

Le [précédent essai en fenêtre](mesures/fenetre-18.jsonl) comptait 153 sauts sur les trois passages H.264 4K. Le [nouvel essai](mesures/fenetre-19.jsonl) en compte zéro, avec 600 présentations et 600 rendus sur le même film. Le Mac était moins chargé pendant ces passages. La précédente version avait aussi [réussi trois relectures à charge plus faible](mesures/reprise-fenetre-18.jsonl). On ne peut donc pas attribuer la disparition des sauts au seul changement de code.

Sur les douze passages mesurés avec son, la sortie a reçu 384 000 trames stéréo à 48 kHz par passage, sans sous-alimentation ni horodatage perdu. Pendant la première série en mémoire, une image H.264 4K était déjà en retard avant l’attente de présentation. Le contrôle strict des douze victoires reste en échec. Les bilans détaillent [la première série en mémoire](mesures/bilan-19.md), [la seconde](mesures/bilan-19b.md) et [la fenêtre avec son](mesures/bilan-av-19.md).

### Ce que mesure le comparatif

Les [films et licences](TIERS.md), les paramètres d’encodage et les deux sondes libVLC sont ceux de la [campagne précédente](DEMARRAGE.md). Les [empreintes](mesures/provenance-19.json) identifient les exécutables et les sources mesurés. Pour chaque série principale, les quatre films de 200 images à 25 i/s sont lus une fois pour l’échauffement puis trois fois par lecteur. L’ordre alterne. Chaque duel associe le même film et le même numéro de passage. La seconde série en mémoire a été décidée avant de la lancer, une fois la charge descendue sous six. Le Mac était verrouillé lors d’un contrôle pendant cette série sans affichage. Les essais supplémentaires sous charge ne concernent que les deux films 4K. Aucun passage n’a été remplacé.

- [Mémoire 1](mesures/perf-19.jsonl) et [mémoire 2](mesures/perf-19b.jsonl) — restitution RV32 sans son. La fenêtre de mesure va du rappel 10 au rappel 185.
- [Fenêtre et son](mesures/fenetre-19.jsonl) — surface 1 920 × 1 080 et audio stéréo à 48 kHz. La fenêtre de mesure va de 0,6 à 7,4 s après le signal de lecture.
- Le CPU stabilisé mesure la différence des temps CPU du processus relevés par `ps` au centième de seconde. Un écart d’un centième ne permet pas de conclure à un gain reproductible. Le CPU total additionne les temps utilisateur et système de `wait4`, lancement et fermeture compris. Un lecteur peut gagner sur le premier critère et perdre sur le second.
- Les compteurs de VLC mesurent les rappels ou les présentations déclarées. Ils ne certifient pas que chaque image est unique. Une perte de VLC et un saut de Sillage sont comptés séparément. Pour Sillage, 40 ms de retard représentent une période entière. Aucun changement de seuil ni de règle de rattrapage.
- Les champs `load_start` et `load_end` indiquent la charge moyenne du Mac sur la dernière minute. Ces mesures sur machine partagée ne permettent pas d’attribuer tous les écarts au seul logiciel.

### Changements mesurés

Sur les fichiers locaux UHD du Mac, après le premier lot, le décodeur livre chaque image prête sans attendre la suivante. En 3 840 × 2 160, quatre images peuvent attendre dans la file. Si la préparation des quatre premières images consomme au moins 75 % de leur intervalle de présentation, la réserve initiale peut passer de 64 à 128 Mio, dans la limite de dix images et d’une échéance de 400 ms vérifiée à chaque image prête. Le premier affichage peut donc être plus tardif. Cette adaptation ne décale pas l’horloge une fois la lecture lancée.

Le décodeur H.264 progressif peut traiter jusqu’à cinq images en parallèle sur Mac. Les fils sont réveillés en fonction des lignes dont ils ont besoin. Les deux décodeurs démarrent leurs fils vidéo persistants dans la classe de service demandée par la lecture sur Mac. Le second passage de l’interpolation HEVC utilise des opérations NEON en Rust sur AArch64. [Détails des décodeurs](codecs/ORIGINES.md).

### Contrôles

Le chemin de décodage logiciel de Sillage est en Rust. Les [liaisons système](mesures/provenance-19.json) comprennent les interfaces natives de macOS. Les sondes C et Objective-C de libVLC sont des exécutables séparés. FFmpeg sert à préparer les fichiers et à vérifier les plans YUV hors chronométrage. Aucun de ces outils ne décode les images pour Sillage pendant les mesures.

Les tests ont réussi dans les deux configurations du lecteur (142 sans interface, 161 avec interface). Le corpus des décodeurs compte 271 tests H.264 et 267 tests HEVC, y compris les cas ignorés par défaut. Les 22 tests des outils tvOS et les contrôles Clippy ont aussi réussi.

Le contrôle de chaque plan [sur huit flux](mesures/pixels-19.jsonl) porte sur 1 088 images. Le banc vérifie aussi l’empreinte RGB et les dates du binaire testé avant chaque série. Le profil de compilation M5 utilise des passages distincts des deux mêmes films, à partir de 12 et 23 secondes. Voir [le script de profilage](tools/profil-films.sh) et [la fabrication des extraits](tools/filmer.sh).

Pour recalculer les résultats à partir des lectures publiées, exécuter depuis la racine du dépôt les commandes suivantes. Ajouter `--exiger-restitution` pour contrôler les images et le son, ou `--exiger-12` pour imposer aussi les douze victoires sur les deux mesures CPU.

```sh
cargo run --locked --release --example bilan -- --film --duel < mesures/perf-19.jsonl
cargo run --locked --release --example bilan -- --film --duel < mesures/perf-19b.jsonl
cargo run --locked --release --example bilan_av -- --film < mesures/fenetre-19.jsonl
```
