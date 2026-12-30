# Sillage 0.10.0 · validation du 29 décembre 2026

**Le contrôle de supériorité échoue sur les quatre mires.** Sur la première série du binaire livré, la version optimisée pour M5 utilise entre 14,6 et 34,2 % de temps CPU en moins que Sillage 0.9. Il emploie encore entre 25,4 et 43,1 % de plus que libVLC. Son pic de mémoire résidente est inférieur de 52,6 à 61,7 % à celui de libVLC et supérieur à celui de Sillage 0.9.

[48 passages du candidat](mesures/perf-10.jsonl) · [Médianes, délais et cadences](mesures/bilan-10.md) · [Empreintes des images et dates](mesures/pixels-10.json) · [Binaires et entraînement](mesures/provenance-10.json)

## Première série du binaire livré, de la 10ᵉ à la 185ᵉ image

| Mire | 0.9 | 0.10 M5 | libVLC 3.0.24 | Baisse face à 0.9 | Surcoût face à libVLC | Pic mémoire 0.10 / libVLC | Retards sur 600 images de la 0.10 |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 720p | 1,05 s | 0,76 s | 0,55 s | 27,6 % | 38,2 % | 57,22 / 143,02 Mio | 1 |
| HEVC 720p | 1,08 s | 0,89 s | 0,71 s | 17,6 % | 25,4 % | 59,83 / 156,39 Mio | 0 |
| H.264 1080p | 2,37 s | 1,56 s | 1,09 s | 34,2 % | 43,1 % | 106,64 / 224,84 Mio | 143 |
| HEVC 1080p | 2,54 s | 2,17 s | 1,66 s | 14,6 % | 30,7 % | 109,19 / 251,88 Mio | 24 |

Le candidat a livré les **2 400 images attendues** sur les douze passages à vitesse normale. Sur la fenêtre chronométrée, les cadences moyennes vont de 24,98 à 25,02 images/s. La ponctualité reste imparfaite. Sur l’ensemble des quatre mires, 168 images ont au moins 40 ms de retard par rapport à la première présentation, avec un maximum de 495,216 ms. Les retards mesurent le retour de l’attente dans le pilote de restitution en mémoire. Le témoin libVLC ne rapporte pas cet indicateur.

La charge moyenne du Mac sur une minute va de 26,22 à 98,10 en début de passage. Elle varie entre les programmes d’un même tour. Les chiffres caractérisent ce banc sous forte contention. Ils ne prédisent pas le résultat sur un Mac au repos. Le gain face à la 0.9 inclut les modifications du code, le profilage et la spécialisation M5. Les 48 relevés comprennent les douze échauffements exclus des médianes et 36 lectures à vitesse normale.

## Nouvelle série avec les mêmes binaires

La [reprise de 48 passages](mesures/perf-10-reprise.jsonl) commence quand la charge redescend. Elle varie finalement entre 7,58 et 125,51 en début de lecture. Les [résultats de la reprise](mesures/bilan-10-reprise.md) confirment les quatre avantages en mémoire et les quatre écarts de CPU en faveur de libVLC. Le lecteur a livré les 2 400 images attendues, dont 412 avec au moins 40 ms de retard. Les deux mires 720p tiennent la cadence. En 1080p, au moins une des trois lectures tombe sous 24 images/s pour chaque codec. Les minima sont de 17,81 images/s en H.264 et 14,98 en HEVC. Le retard le plus important atteint 5,37 s en HEVC.

| Mire | 0.9 | 0.10 M5 | libVLC 3.0.24 | Baisse face à 0.9 | Surcoût face à libVLC | Pic mémoire 0.10 / libVLC | Retards sur 600 images de la 0.10 |
|---|---:|---:|---:|---:|---:|---:|---:|
| H.264 720p | 1,09 s | 0,74 s | 0,55 s | 32,1 % | 34,5 % | 57,23 / 142,91 Mio | 0 |
| HEVC 720p | 1,05 s | 0,84 s | 0,68 s | 20,0 % | 23,5 % | 62,86 / 155,22 Mio | 0 |
| H.264 1080p | 2,43 s | 1,59 s | 1,13 s | 34,6 % | 40,7 % | 98,77 / 224,94 Mio | 218 |
| HEVC 1080p | 2,29 s | 1,94 s | 1,47 s | 15,3 % | 32,0 % | 112,80 / 251,80 Mio | 194 |

En cumulé sur ces deux séries du lecteur livré, Sillage fournit 4 800 images, dont 580 avec au moins 40 ms de retard. Le temps CPU médian de lecture inclut le démultiplexage et le rendu en mémoire. Le chronométrage distinct des flux élémentaires ci-dessous compare uniquement les versions Rust.

## Décodage seul des flux élémentaires

Pour ces [100 passages](mesures/decodeurs-10.jsonl), le laboratoire a extrait les quatre flux Annex B sans réencodage, puis vérifié les trois plans YUV des 200 images de chaque flux dans les cinq configurations. Les 20 CRC32 concordent avec ceux obtenus en décodant les MP4 avec FFmpeg 9.0. Ce contrôle indépendant précède les mesures. La version M5 à un fil en H.264 et celle à deux fils en HEVC correspondent aux choix de la lecture locale dans le binaire optimisé.

| Mire | 0.9 | arm64 table 32 bits | arm64 table 64 bits | M5 un fil | M5 deux fils | Baisse face à 0.9 avec les fils du lecteur M5 | CRC32 YUV |
|---|---:|---:|---:|---:|---:|---:|---|
| H.264 720p | 0,595 s | 0,512 s | 0,483 s | 0,431 s | 0,530 s | 27,5 % | 090dfea7 |
| HEVC 720p | 0,598 s | 0,537 s | 0,457 s | 0,455 s | 0,523 s | 12,5 % | 3975daf9 |
| H.264 1080p | 1,241 s | 1,138 s | 1,013 s | 1,148 s | 1,061 s | 7,6 % | 3994242e |
| HEVC 1080p | 1,863 s | 1,503 s | 1,550 s | 1,382 s | 1,710 s | 8,2 % | de6be7cb |

Ces temps CPU médians proviennent de cinq passages dans cinq ordres alternés. Ils cumulent le travail des fils pendant toute la durée du processus, y compris l’ouverture du flux brut et le vidage. Les versions arm64 utilisent un seul fil et les mêmes options de compilation. La largeur indiquée concerne une entrée de la table CABAC. Les versions M5 utilisent la nouvelle table, la spécialisation processeur et le profil d’entraînement.

Ces mesures excluent la présentation, les dates MP4 et la conversion RGB. Elles ne sont pas directement comparables aux temps de la lecture cadencée avec libVLC. Les [mesures brutes](mesures/decodeurs-10.jsonl) montrent une forte dispersion, avec une charge moyenne du Mac entre 6,84 et 12,50. Sur la mire HEVC 1080p, le temps CPU du décodeur M5 à un fil varie de 0,988 à 2,197 s. La table de 64 bits réduit la médiane arm64 sur trois mires. Elle coûte 3,1 % de plus sur la quatrième, en HEVC 1080p.

En HEVC M5, le passage à deux fils fait monter le débit médian de 437 à 683 images/s en 720p et de 139 à 233 images/s en 1080p. Le temps CPU cumulé augmente sur les deux mires. Le choix de deux fils pour les fichiers HEVC privilégie la régularité sous charge, mesurée séparément. L’AVC parallèle reste expérimental, faute de transmission des métadonnées des paquets et d’un traitement équivalent des erreurs de tranches dans cette API.

## Contrôles de la distribution

- Les [145 tests avec fenêtre et son](mesures/desktop-10.txt) et les [132 tests sans ces fonctions](mesures/core-10.txt) passent. Les deux configurations partagent des tests. Les essais HEVC incluent des arrêts en cours de décodage, une erreur du rappel, la reprise après saut et le vidage des dernières images. La création d’une fenêtre invisible a également réussi.
- Les [509 tests des deux bibliothèques](mesures/tests-codecs-10.txt) passent avec les corpus amont, y compris les cas longs. Le formatage de Sillage et les contrôles Clippy en [configuration bureau](mesures/clippy-desktop-10.txt) et [configuration minimale](mesures/clippy-core-10.txt) passent.
- Les deux binaires vérifiés par signature locale, [arm64](mesures/liaisons-10-arm64.txt) et [M5](mesures/liaisons-10.txt), reproduisent chacun les 800 images et les horodatages de la 0.9 selon les CRC32 de chaque flux. La voie M5 recense 140 noms de cibles Rust distincts et 16 liaisons système directes.
- L’outil de bilan rejette aussi les relevés incomplets, les comptes d’images non conformes et un CRC de pixels altéré. Le contrôle de gain retourne un code d’échec pour les deux séries du binaire livré.

## Choix de la variante

Les variantes et leurs commandes se trouvent dans `tools/residus` dans le dépôt complet. Une [expérience AVC sur les coefficients](mesures/residus-avc-10.txt) remplaçant les positions par un masque de 64 bits a reproduit 262 144 blocs et leurs états de contexte. Les médianes de temps écoulé sur douze passages étaient de 23,06 ms pour la référence et de 23,25 ms pour la variante. Cette dernière reste hors du lecteur.

Une [variante HEVC](mesures/residus-hevc-10.jsonl) précalcule les positions de contexte et supprime un vecteur temporaire. Elle passe les 255 tests de cette variante et reproduit les plans YUV. Sur six passages par version sans horloge, son temps CPU médian augmente en 720p de 0,951 à 0,963 s et baisse en 1080p de 2,054 à 1,999 s. D’autres compilations étaient en cours pendant une partie des essais isolés.

En [HEVC 1080p sans horloge](mesures/fils-hevc-10.jsonl), le décodeur seul atteint 27,3, 113,4 puis 144,2 images/s avec un, deux puis quatre fils. Le temps CPU cumulé sur le fichier reste proche de deux secondes, respectivement 2,072, 2,003 et 2,003 s. Le débit mesuré en temps réel écoulé dépend de la disponibilité des cœurs.

En [lecture HEVC cadencée](mesures/lecture-fils-hevc-10.jsonl), sur trois passages à vitesse normale par version, le nombre d’images en retard d’au moins 40 ms passe de 91 à 0 en 720p et de 230 à 5 en 1080p. Dans le relevé, `Sillage1` désigne la version à un fil et `Sillage` le prototype à deux fils. Ce dernier réutilise le profil d’entraînement à un fil. Le compilateur a écarté certains compteurs devenus incompatibles. Les deux fichiers ont passé le contrôle des pixels et des dates. Le lecteur livré a ensuite été recompilé avec un profil propre au chemin à deux fils. Il conserve un fil pour MPEG-TS et les flux fragmentés. Le témoin libVLC ne rapporte pas de compteurs individuels de retard.

| Mire HEVC | CPU un fil | CPU deux fils | CPU libVLC | Pic mémoire un fil | Pic mémoire deux fils | Pic mémoire libVLC |
|---|---:|---:|---:|---:|---:|---:|
| 720p | 0,93 s | 0,93 s | 0,72 s | 43,0 Mio | 61,8 Mio | 155,0 Mio |
| 1080p | 1,96 s | 1,96 s | 1,52 s | 81,2 Mio | 113,0 Mio | 251,7 Mio |

La nouvelle table de décisions CABAC utilise 8 Kio dans chaque décodeur. Elle garde la plage normalisée du symbole le moins probable et remplace le comptage des zéros initiaux par une comparaison sur l’autre branche. Sur 262 144 blocs AVC, les coefficients, les positions et l’état des 1 024 contextes sont identiques. La médiane de 36 chronométrages du calcul des résidus passe de 16,24 à 15,16 ms lors du [premier essai](mesures/cabac-avc-10.txt) puis de 21,60 à 18,52 ms lors de [la reprise](mesures/cabac-avc-10-reprise.txt). Les chiffres sont des temps écoulés pour un noyau sur des données synthétiques, distincts des mesures CPU des fichiers complets.

## Historique du comparatif

La [première série](mesures/perf-10-intermediaire.jsonl) de la révision `3181745` remporte [une mire sur quatre](mesures/bilan-10-intermediaire.md), en HEVC 1080p. La [deuxième série](mesures/perf-10-serie2.jsonl), révision `6795e6c`, avec un seul fil HEVC, en remporte [zéro](mesures/bilan-10-serie2.md). Les [profils de calcul](mesures/profil-10-serie2.txt) et les [empreintes de cette révision](mesures/provenance-10-serie2.json) restent disponibles. Les différences de charge entre séries empêchent de déduire le gain d’une optimisation isolée par soustraction.

Le [profil des deux codecs livrés](mesures/profil-10.txt) montre le décodage CABAC des macroblocs, le filtrage des arêtes et les coefficients résiduels en AVC. Sur les fils HEVC, le décodage des coefficients et la compensation de mouvement sont les deux premières fonctions de calcul. Les appels d’attente des fils figurent aussi dans le relevé. Les nombres sont les échantillons de sommet de pile du profileur macOS en lecture demandée à ×32. Ils ne représentent pas des millisecondes de CPU.

## Ce qui a changé

Le moteur décode chaque image. La voie de restitution en mémoire compare les deux lignes de luminance et les deux chromas associés par groupes de 128 colonnes. Si les échantillons sont tous identiques à ceux de l’image précédente, le groupe RGB déjà calculé reste valide. La fin de ligne et les changements de taille sont traités explicitement. Les sous-titres et le filtre de niveaux de gris désactivent cette réutilisation des valeurs. Le test de conversion ARM64 examine les 16 777 216 triplets YUV.

Après la première image d’un fichier local, le lecteur peut regrouper le décodage de cinq images. Elle cesse d’accumuler dès que la file des images prêtes atteint cinq images, dépasse 12 Mio ou que le temps écoulé depuis le rappel atteint 12 ms. Ces seuils sont vérifiés après chaque paquet, sans interrompre une image en cours de décodage. Les images en cours dans le décodeur et sa réserve de réordonnancement sont distinctes de cette file. La fin de fichier vide la file. Le direct MPEG-TS, le flux fragmenté et la voie qui transfère les images à la fenêtre gardent leurs propres délais.

Les [modifications des décodeurs](codecs/ORIGINES.md) incluent les décisions CABAC, la prédiction de mouvement, les arêtes entre blocs AVC et le filtre SAO de HEVC. Les deux tests CABAC confrontent chacun 524 288 transitions à la référence. Les tests de couleurs vérifient également les formats impairs, les modifications isolées de chaque plan et le changement de dimensions. Les tests de lecture confrontent les images empruntées aux images transférées, avec et sans filtres. En HEVC local, le lecteur collecte aussi les éventuelles erreurs asynchrones au vidage du décodeur.

## Conditions du comparatif

- Apple M5, macOS arm64, rustc 1.96.1, LLVM 22.1.2. La version 0.9 est reconstruite depuis `11ce4e7`. Les profils du candidat sont entraînés avec deux clips de bruit et rotation à 512 × 288 pixels, 30 images/s pendant deux secondes. Les quatre mires du comparatif restent séparées de cet entraînement.
- Même protocole que pour la [version 0.9](VALIDATION-09.md). Quatre fichiers MP4 de 8 s, à 25 images/s, en 4:2:0 8 bits. Les deux lecteurs décodent par logiciel et fournissent du RV32 en mémoire à la résolution de la source, sans son, fenêtre ni sous-titres. Le témoin utilise une copie locale du [paquet VideoLAN arm64 3.0.24](TIERS.md), vérifiée par signature et empreinte du DMG. Le témoin impose avcodec et désactive la suppression des images en retard et le saut de décodage.
- Un passage accéléré d’échauffement par programme et par mire est exclu des médianes. Les trois lecteurs tournent ensuite à vitesse normale dans trois ordres différents. Chaque mesure CPU additionne le travail des fils du processus entre les présentations 10 et 185. Le compteur `ps` a un pas de 10 ms. La mémoire est la médiane des pics résidents du processus entier. La durée d’initialisation de libVLC est très variable et reste en dehors de la fenêtre CPU.
- Le verdict automatique exige un CPU et un pic mémoire médians strictement inférieurs à ceux de libVLC sur chacune des quatre mires. Sillage doit fournir les 200 images à chaque fois et les deux lecteurs doivent être entre 24 et 26 images/s. Le témoin C relève les rappels de libVLC et ses statistiques internes séparément. Ces deux compteurs peuvent différer. Le témoin ne prouve pas l’identité des pixels avec ceux de libVLC.
- Le contrôle préalable vérifie l’empreinte SHA-256 de chaque MP4 puis les CRC32 des pixels RGB et des PTS du candidat contre [la version 0.9](mesures/pixels-09.json), ainsi que le nombre d’images et la géométrie. Le pilote de mesure Rust appelle la même voie vidéo et vérifie chaque PTS. Il ne fait pas tourner le calcul des CRC pendant le chronométrage.
- Les relevés incluent la charge moyenne du Mac sur la dernière minute au début et à la fin de chaque lecture. Le Mac est partagé et les fréquences des cœurs ne sont pas fixes. Aucune compilation de Sillage pendant les séries. Les mesures évaluent le coût de la restitution vidéo en mémoire, démultiplexage et conversion compris. Elles n’isolent pas le seul temps du décodeur.

## Portée

Le lecteur et les sources intégrées des deux codecs sont en Rust. Le [contrôle de compilation](examples/audit.rs) inspecte les cibles, les sorties des scripts de construction et les liaisons dynamiques directes. Voir les [bibliothèques système requises](mesures/liaisons-10.txt) et les [outils externes du laboratoire](TIERS.md). La version arm64 générique et la variante optimisée M5 utilisent les API natives de macOS. Le décodage vidéo reste logiciel, sans accélération HEVC créée sur A8.

Cette version ne change pas la couverture de la [matrice de parité](parite/ecarts.tsv). Les 8 484 repères et 97 correspondances partielles ne constituent pas une certification d’équivalence à VLC. Le comparatif ne mesure ni autonomie, ni délai physique entre l’écran et les haut-parleurs, ni consommation en mode matériel.

## Reproduire les vérifications

Depuis la racine du dépôt, ces commandes utilisent le lecteur arm64 standard. La dernière retourne une erreur si le seuil de supériorité n’est pas atteint.

```bash
cargo fmt --check -p sillage
cargo clippy --release --locked -p sillage --all-targets --no-deps -- -D warnings
cargo clippy --release --locked -p sillage --all-targets --no-default-features --no-deps -- -D warnings
cargo test --release --locked
cargo test --release --locked --no-default-features
cargo build --release --locked --bins --examples
cargo build --release --locked --bin sillage --message-format json | target/release/examples/audit
target/release/examples/surface
target/release/examples/bilan < mesures/perf-10.jsonl
target/release/examples/bilan --exiger-gain < mesures/perf-10.jsonl
```

Le [protocole des codecs](codecs/ORIGINES.md) couvre les corpus supplémentaires et les tests longs. Les commandes suivantes utilisent le dépôt complet, avec les outils de laboratoire absents du ZIP. Définir les chemins absolus `ffmpeg` vers FFmpeg 9.0, `app` vers la copie vérifiée de VLC.app, `avant` vers l’exemple `perf` de la version 0.9 et `d` vers un dossier vide pour les mesures. Les commandes supposent le répertoire de compilation par défaut.

```bash
mkdir "$d/mires"
python3 tools/mires-perf.py "$ffmpeg" "$d/mires"
bash tools/profiler-m5.sh "$ffmpeg" "$d/m5"
root="$app/Contents/MacOS"
clang -O2 -Wall -Wextra -Werror -I"$root/include" -L"$root/lib" -Wl,-rpath,"$root/lib" -o target/release/perf-vlc tools/perf-vlc.c -lvlc
SILLAGE_BASELINE="$avant" SILLAGE_PERF="$d/m5/perf-m5" SILLAGE_CHECK="$d/m5/sillage-m5" \
    python3 tools/comparer-perf.py "$app" "$d/mires" > "$d/passages.jsonl"
target/release/examples/bilan --exiger-gain < "$d/passages.jsonl"
```
