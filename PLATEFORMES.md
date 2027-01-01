# Sillage 0.16.0 sur Mac, Linux et Windows

Les [versions GitHub](https://github.com/M4D135/vibe-lib/releases) proposent les archives Windows x64, macOS Apple Silicon et Linux x64 et ARM64. Les tests de chaque archive exécutent le vérificateur après extraction. Le lecteur de bureau utilise les décodeurs logiciels. Le moteur intégré à Dock peut aussi exploiter la puce vidéo du Mac.

## Historique des premiers paquets

Les trois exécutables proviennent du même lecteur en Rust. Les mesures en mémoire couvrent les trois plateformes. Les premiers paquets utilisent la révision [d566991](https://github.com/M4D135/vibe-lib/commit/d566991aff8aec819e0ff4b6a0b9d4df10c66718). Les paquets de développement sont locaux. Les [sources](GUIDE.md), les mires et les [résultats du comparatif](HISTORIQUE.md#spark-linux-arm64) sont publics.

| Paquet | Vérifié | Limites |
|---|---|---|
| Linux ARM64 | Spark, Ubuntu 24.04.5, glibc 2.39. 175 tests réussis, puis cinq contrôles du paquet. Lecture en mémoire et sous X11. | Fenêtre virtuelle 1 920 × 1 080. Sortie audio ALSA active en sourdine. Écran physique, écoute et Wayland natif à vérifier. |
| Windows x64 | Le paquet initial a réussi ses cinq contrôles sur PC. La variante optimisée a réussi les 175 tests du lecteur et du banc, puis les contrôles des quatre films. [Méthode](#essais-sur-pc) | Affichage Win32 et sortie WASAPI à valider en session interactive. |
| macOS M5 | 179 tests réussis, puis cinq contrôles du paquet. | Exécutables optimisés pour le M5, signature locale, sans notarisation. Les comparaisons Mac du README identifient séparément la version mesurée. |

## Utiliser le paquet

Décompresser l’archive complète. Garder le dossier `tests` à côté des exécutables pour le contrôle hors ligne. Depuis ce dossier racine, dans PowerShell sous Windows, utiliser les commandes suivantes.

```powershell
.\sillage.exe --version
.\vibe-lib-verifier.exe
.\sillage.exe .\tests\media\avc.mp4 --mute
```

Sous Linux et macOS, utiliser les commandes suivantes.

```sh
./sillage --version
./vibe-lib-verifier
./sillage tests/media/avc.mp4 --mute
```

On peut aussi passer le chemin d’un film, entre guillemets s’il contient des espaces. La commande `play` reste disponible pour les URL. Pour un fichier quelconque, `sillage check FILM` produit le diagnostic JSON sans ouvrir de fenêtre. Le banc `sillage-mesure FILM paced` est réservé aux films de référence à 25 images/s, à partir de zéro, de 200 images chacun ou de 3 000 pour `264-1080-long.mp4`. Il refuse les mires plus courtes du paquet. Aucun paquet ne contient les films du comparatif.

Le [vérificateur](examples/verification.rs) lance le programme voisin et contrôle cinq lectures sans réseau. Il vérifie la version et la plateforme, le nombre d’images, les empreintes des pixels et des horodatages ainsi que le nombre de trames audio et leur fréquence, le cas échéant. Les mires couvrent H.264, HEVC, HLS avec MPEG-TS et deux présentations DASH. Un écart provoque un code de sortie non nul. Il ne teste ni l’écran ni les haut-parleurs.

## Construire

Utiliser Rust stable avec les outils de compilation de la plateforme. Les essais ont utilisé Rust 1.96.1. Sur Ubuntu, prévoir notamment `build-essential pkg-config libasound2-dev libssl-dev libx11-dev libx11-xcb-dev libxcb1-dev libxkbcommon-dev`. Les [liaisons relevées](mesures/liaisons-16.txt) et les [licences](TIERS.md) détaillent le reste. Pour une compilation native sur macOS avec les outils Apple ou sur Windows avec les outils C++ Microsoft, Cargo choisit la cible de la chaîne installée. Une construction locale générique ne reproduit pas le profil M5.

```sh
cargo build --locked --release --bin vibe-lib --example chambre --example verification --example perf
cargo test --locked --release -p sillage
cargo test --locked --release --example chambre
cargo run --locked --release --example verification -- target/release tests
```

Pour la cible GNU Windows depuis Linux, il faut la bibliothèque standard Rust de la cible et MinGW-w64. Les commandes suivantes produisent les exécutables et compilent les tests sans les lancer.

```sh
rustup target add x86_64-pc-windows-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix
cargo build --locked --release --target x86_64-pc-windows-gnu --bin vibe-lib --example chambre --example verification --example perf
cargo test --locked --release --target x86_64-pc-windows-gnu --no-run -p vibe-lib-core --example chambre --tests
```

Pour le paquet, copier les exemples `chambre` et `verification` du sous-dossier `examples` à côté du lecteur en les renommant `sillage-mesure` et `vibe-lib-verifier`. Conserver l’extension `.exe` sur Windows. Pour reproduire le relevé des licences, télécharger les dépendances des trois cibles avec `cargo fetch --locked --target aarch64-apple-darwin --target aarch64-unknown-linux-gnu --target x86_64-pc-windows-gnu`, puis exécuter `python3 tools/notices.py`.

## Essais sur le Spark

Les [huit contrôles des fichiers](mesures/spark-pixels-16.jsonl) retrouvent les mêmes nombres d’images, pixels RVB et horodatages que la [référence Sillage](mesures/pixels-film-15.json). Les quatre versions sonores donnent chacune 384 000 trames à 48 kHz. Ce contrôle de non-régression ne compare pas le rendu des couleurs à VLC.

Les [quatre essais en fenêtre virtuelle](mesures/spark-fenetre-16.jsonl) ont affiché 800 images sur 800 sans saut. La sortie en sourdine a reçu 352 800 trames à 44,1 kHz par film, sans sous-alimentation signalée. Le plus grand retard de présentation atteint **56,8 ms** en HEVC 4K. Ces quatre lectures ne donnent ni le nombre exact de retards ni un comparatif avec la fenêtre de VLC.

Le [temps CPU](mesures/spark-perf-16.jsonl) et les [écarts de présentation](mesures/spark-retards-16.jsonl) sont mesurés dans deux campagnes en mémoire. Les deux lecteurs livrent des images RV32, sans accélération vidéo matérielle ni son. Le témoin externe est libVLC 3.0.20, paquet Ubuntu `3.0.20-3build6`. Les [empreintes des programmes et des résultats](mesures/plateformes-16.json) permettent d’identifier la campagne.

### Reproduire les duels Linux

Prévoir Python 3, les bibliothèques et en-têtes libVLC et libvlccore 3.0.x de même version, les modules VLC et les [quatre fichiers du banc](LECTURE-4K.md). Définir `FILMS` sur le dossier contenant `video`, `VLC_INCLUDE` sur le dossier contenant `vlc`, `VLC_LIB` sur celui des bibliothèques et `VLC_PLUGIN_PATH` sur celui des modules. Pour les horodatages uniquement, `FFMPEG` désigne l’outil externe de préparation de l’index. Utiliser un dossier `LAB` vide à chaque campagne.

```sh
export CARGO_TARGET_DIR="$PWD/target" SILLAGE_FILM=1
rel="$CARGO_TARGET_DIR/release"
export SILLAGE_CHECK="$rel/sillage" VLC_PLUGIN_PATH
bash tools/retards/compiler-linux.sh "$VLC_INCLUDE" "$VLC_LIB" "$rel"
python3 tools/comparer-perf.py "$VLC_PLUGIN_PATH" "$FILMS/video" > "$LAB/cpu.jsonl"
python3 tools/retards/index.py "$FFMPEG" "$FILMS"/video/*.mp4 > "$LAB/frames.jsonl"
python3 tools/retards/mesurer.py "$rel" "$FILMS" "$LAB" video
python3 tools/retards/analyser.py "$LAB" --memoire > "$LAB/retards.jsonl"
```

Le CPU utilisateur et système est lu dans `/proc` aux images 10 et 185, par pas de 10 ms sur ce Spark. Les lignes `trial=0` à vitesse accélérée servent uniquement à l’échauffement. Les lectures chronométrées alternent l’ordre des lecteurs. La [sonde](tools/retards/sonde.c) associe chaque image VLC à sa position grâce à 256 échantillons de luminance et aux horodatages de la remise en mémoire. L’[analyseur](tools/retards/analyser.py) refuse les empreintes inconnues et les lectures incomplètes. Le seuil de retard est de 40 ms. La cadence fixe prend la première image comme origine commune à chaque lecture.

### Essai complémentaire sur le Spark

La [série avec optimisation guidée par profil](mesures/spark-pgo-16.jsonl) reprend les mêmes films, les mêmes réglages du témoin et la révision `0dd12cb`. Le pilote [profil.rs](support/profil.rs) applique la cible `cortex-x925` au lecteur et aux codecs. Le profil provient de deux films d’entraînement 1080p distincts des quatre films mesurés. Les [empreintes](mesures/plateformes-16.json) incluent les deux entrées d’entraînement et les exécutables. Aucun cœur n’est réservé. La charge du Spark varie entre les essais.

Sillage gagne les six passages HEVC. En H.264 1080p, il perd deux fois et obtient une égalité à la résolution de 10 ms. En H.264 4K, il perd les trois duels avec un cumul de 25,27 s contre 20,43 s, soit 23,7 % de plus. Sillage livre ses 2 400 images sans retard de 40 ms sur ce banc CPU. Cette variante reste expérimentale. Le profilage ne remplace pas le paquet Linux sans profilage. Une vérification ultérieure montre que la méthode employée [n’appliquait pas le profil](#profil-de-compilation).

## Essais sur PC

Les essais du 31 décembre 2026 ont utilisé Windows 11 x64, un Intel Core Ultra 5 325 et VLC 3.0.21 64 bits. Les quatre films correspondent aux [empreintes de référence](mesures/pixels-film-15.json). Les cinq contrôles autonomes couvrent deux MP4, HLS et deux présentations DASH. Les quatre lectures de contrôle comparent le nombre d’images, les empreintes des pixels et les horodatages à la référence Rust. Ce contrôle vérifie la stabilité de Sillage. Il ne prouve pas l’identité des sorties couleur avec VLC.

Le lecteur Windows convertit les pixels par SSE2. Le filtre diagonal AVC conserve les résultats des cinq lignes communes à deux positions successives. Pour les fichiers locaux 3 840 × 2 160 autorisant la réutilisation des pixels, le premier lot peut atteindre dix images H.264 ou douze HEVC, dans une limite de préparation de 500 ms vérifiée à chaque image après la première. La présentation libère une place à la fois. Jusqu’à cinq tâches AVC ou trois HEVC travaillent en parallèle selon les processeurs disponibles. Les fragments et le direct conservent leurs réglages.

### Résultats du lecteur Windows

La révision [0dd12cb](https://github.com/M4D135/vibe-lib/commit/0dd12cb) a passé les cinq contrôles de paquet, les 175 tests Windows de Sillage et du banc, et 28 tests ciblés du codec AVC. Le test lent du corpus AVC marqué pour exclusion par défaut n’a pas été exécuté. Les [empreintes du lecteur, du témoin et les comptes de tests](mesures/plateformes-16.json) permettent de distinguer cette variante du premier paquet 0.16.0. Les deux portent le même numéro de développement.

Sur les douze passages du [premier essai Windows](mesures/windows-avant-16.jsonl), le lecteur Rust cumulait 163,02 s de CPU stabilisé et 778 retards. Sur les [douze passages de la variante optimisée](mesures/windows-perf-16.jsonl), il cumule 124,52 s et zéro retard. La baisse observée est de 23,6 %. La charge du PC partagé a varié entre ces campagnes. Il s’agit d’une comparaison de deux séries, sans attribution du gain à une optimisation isolée. La réserve augmente le coût de démarrage et le nombre d’images en mémoire. Les retards comparables à ceux de VLC figurent dans les [lectures instrumentées distinctes](mesures/windows-retards-16.jsonl).

Les [quatre contrôles vidéo](mesures/windows-pixels-16.jsonl) de Sillage portent sur 800 images au total. Les tests d’intégration compilés sous Linux ont été exécutés sur Windows avec le répertoire du paquet comme dossier courant. Le pilote de compilation des tests a fixé `CARGO_BIN_EXE_vibe-lib` à `.\sillage.exe` pour désigner le lecteur local sur le PC.

### Reproduire les mesures Windows

Le témoin externe charge la version de VLC installée sur le PC. Les en-têtes doivent correspondre à cette version. Pour VLC 3.0.21, l’archive des [sources officielles](https://download.videolan.org/pub/videolan/vlc/3.0.21/) a pour SHA-256 `24dbbe1d7dfaeea0994d5def0bbde200177347136dbfe573f5b6a4cee25afbb0`. La sonde Windows attend le symbole de module `3_0_0f`. Les en-têtes Linux modifiés pour `3_0_0ft64` ne conviennent pas.

Depuis la racine du dépôt sous Linux, après la préparation de MinGW-w64 décrite plus haut, désigner par `LAB` le répertoire du banc et par `VLC_SRC` le dossier source de VLC 3.0.21.

```sh
cargo build --locked --release --target x86_64-pc-windows-gnu --example perf
bash tools/retards/compiler-windows.sh "$VLC_SRC/include" "$LAB"
cp "${CARGO_TARGET_DIR:-target}/x86_64-pc-windows-gnu/release/examples/perf.exe" "$LAB/"
cp tools/comparer-windows.ps1 tools/retards/mesurer-windows.ps1 "$LAB/"
python3 tools/retards/index.py "$FFMPEG" "$FILMS"/video/*.mp4 > "$LAB/frames.jsonl"
```

Copier le dossier du banc sur le PC et placer les films dans son sous-dossier `video`. Dans PowerShell, depuis le dossier du banc, exécuter les deux campagnes successivement. Le chemin de la sonde est défini uniquement dans les processus de mesure. Le dossier d’installation de VLC reste intact.

```powershell
.\comparer-windows.ps1 | Set-Content -Encoding utf8 cpu.jsonl
.\mesurer-windows.ps1 | Set-Content -Encoding utf8 traces.jsonl
```

Pour comparer plusieurs versions dans la même série, ranger chacune dans un dossier et indiquer leurs programmes. Chaque version porte le nom de son dossier, et les lecteurs passent à tour de rôle en premier.

```powershell
.\comparer-windows.ps1 -Rust 'avant\perf.exe,apres\perf.exe' | Set-Content -Encoding utf8 cpu.jsonl
```

Depuis la racine du dépôt avec les relevés rapatriés dans `LAB`, recalculer la fluidité. Le tableau publié se recalcule à partir des fichiers conservés dans `mesures`.

```sh
python3 -B tools/retards/analyser-windows.py "$LAB/frames.jsonl" "$LAB/traces.jsonl" > "$LAB/retards.jsonl"
python3 -B tools/retards/bilan-windows.py
```

Le CPU stabilisé est la différence du temps de processeur du processus aux rappels 10 et 185. Les mesures CPU incluent les douze passages à vitesse normale. Les quatre échauffements par lecteur sont exclus. Le pic de mémoire est le maximum de la mémoire résidente observé par Windows jusqu’au rappel 185. Le témoin attend encore 160 ms après le signal de fin avant de fermer VLC. Son temps mural inclut donc cette attente et ne sert pas au classement. L’attente a permis de recevoir trois rappels supplémentaires sur la série CPU et un sur la série de fluidité. Un comptage différent de 200 rend le cumul CPU indicatif et exclut le passage du score des duels à 200 images.

La fluidité provient de 24 autres lectures. L’analyseur commun utilise les PTS de Sillage et identifie chaque image I420 de VLC par 256 échantillons de luminance vérifiés contre l’index indépendant. Il vérifie la correspondance des rappels et rejette les traces incomplètes ou inconnues. L’origine de la cadence fixe est la première image reçue. Une période vaut 40 ms. Les retards comptent les premières présentations, les répétitions sont isolées et chaque image absente reste comptée comme manquante. Les écarts ne mesurent pas la latence d’une dalle.

## Variante CABAC du Spark

Le [correctif expérimental Rust](tools/residus/cabac-spark-16.patch) repose sur la révision `b86dfd4`. Il modifie le calcul des résidus H.264. Il garde la largeur de l’intervalle et la distance à sa borne supérieure dans des registres 64 bits, lit quatre octets d’avance et réutilise le tableau des coefficients pour leurs positions. Les entrées tronquées et le retour au décodeur 16 bits sont vérifiés par comparaison avec le chemin de référence. Les licences du composant [rust_h264](codecs/ORIGINES.md) restent applicables. Le correctif n’est pas activé dans la distribution générale.

Le [premier essai à deux](mesures/spark-cabac-duo-16.jsonl) donne 22,37 s contre 19,65 s, soit 13,8 % de CPU en plus que VLC. Le [contrôle à trois](mesures/spark-cabac-16.jsonl) inclut aussi le lecteur Rust sans correctif. Les deux campagnes de ce paragraphe portent sur le seul film H.264 4K. Sur les trois passages à cadence normale, chaque lecteur occupe une fois chaque position dans l’ordre des essais. Le témoin sans correctif et le candidat utilisent le même profil, le même compilateur et la même cible. Le gain mesuré du correctif est de 2,8 %. Le temps CPU de VLC varie entre les deux séries. L’écart retenu pour le contrôle à trois est de 19,5 %. Le compteur de retard de ce banc porte uniquement sur les deux versions Rust.

Pour reproduire le contrôle, conserver les exécutables `perf` des deux compilations séparément. Vérifier le [corpus amont](codecs/ORIGINES.md#tests-avec-les-corpus-amont) et les [empreintes](mesures/plateformes-16.json). Depuis une copie propre de la révision de base, avec les chemins absolus du banc Linux et le fichier du correctif disponibles, appliquer le correctif avant de compiler le candidat.

```sh
git apply --check "$PATCH_CABAC"
git apply "$PATCH_CABAC"
export SILLAGE_BASELINE="$AVANT/perf" SILLAGE_TEMOIN=Rust-public
export SILLAGE_CHECK="$APRES/sillage" SILLAGE_PERF="$APRES/perf" SILLAGE_FILM=1
python3 -B tools/comparer-perf.py "$VLC_PLUGIN_PATH" "$FILMS/video" 264-2160.mp4
python3 -B tools/comparer-perf.py "$VLC_PLUGIN_PATH" "$FILMS/video" 264-1080.mp4 265-1080.mp4 265-2160.mp4
```

Le [complément sur les trois autres films](mesures/spark-cabac-suite-16.jsonl) utilise les mêmes exécutables. Les fichiers identifient le candidat par `Sillage`, la référence Rust par `Rust-public` et VLC par `libVLC`. Les lignes `trial=0` correspondent au préchauffage. La commande `python3 -B tools/retards/bilan-cabac.py` vérifie les empreintes des films, les sorties des contrôles vidéo, le nombre de livraisons et la rotation des trois lecteurs avant de recalculer les tableaux.

Le contrôle sur le Spark couvre 295 tests du codec AVC, 175 du lecteur et du banc, cinq contrôles du paquet et les quatre films. Le binaire de l’essai cible le Spark ARM64. Les résultats Windows et Mac concernent le lecteur sans ce correctif.

## Nouvelle série CPU sur Spark et Windows x86-64-v3

La révision [ccd7496](https://github.com/M4D135/vibe-lib/commit/ccd7496) intègre le correctif CABAC de la campagne précédente. Ne réappliquer le patch historique que sur sa base d’origine. Le lecteur et les décodeurs vidéo sont en Rust. Les [dépendances système](TIERS.md), le témoin libVLC et les outils de mesure externes restent distincts. Ces essais portent sur la sortie RV32 en mémoire, sans son. La fenêtre et le son du Mac relèvent d’une autre série.

Les quatre extraits, leurs [empreintes et références RGB et PTS](mesures/pixels-film-15.json) et les bornes du chronométrage restent identiques. Les passages à vitesse 32 préchauffent les lecteurs. Les calculs comparent uniquement les passages à vitesse 1, entre les rappels 10 et 185. Les écarts utilisent le temps de VLC comme dénominateur. Un changement de charge ou du temps de VLC entre deux campagnes influe sur le pourcentage.

### Spark

La [série à trois](mesures/spark-file-16.jsonl) alterne Sillage, libVLC et le précédent Sillage avec CABAC, nommé `Rust-CABAC`. La file de démarrage passe à trois images pour les fichiers AVC UHD locaux avec réemploi sur Linux ARM64. Les autres résolutions et le direct conservent leurs réglages. Le profil de compilation a également été recalculé après le changement de CABAC, mais il [n’était pas appliqué](#profil-de-compilation). Le nouveau lecteur dépense 4,7 % de temps CPU en moins que le précédent sur le H.264 4K, mais un peu plus sur les trois autres films. Les lectures Rust ne présentent aucun retard de 40 ms. Le banc CPU ne mesure pas ce retard chez VLC.

### Windows

La [série sur le HP](mesures/windows-perf-v3-16.jsonl) utilise les filtres de mouvement SSSE3, les calculs intermédiaires SSE2 et la conversion de deux lignes par AVX2. Cette compilation exige **x86-64-v3**. Utiliser la compilation générique sur les autres PC. Le filtre de déblocage SSE2 testé séparément après cette série ne fait pas partie de cette mesure. Aucun changement de priorité ni interruption des autres applications. La charge avant chaque lancement est dans `load_start_pct`. Les [contrôles RGB et PTS](mesures/windows-pixels-v3-16.jsonl) couvrent les 800 images par rapport aux références de Sillage. Ils ne mesurent pas une préférence visuelle face à VLC.

Le temps CPU cumulé de Sillage passe de 124,52 à 114,66 s entre les séries Windows, soit 7,9 % de moins. Celui de VLC passe de 51,14 à 61,91 s. L’évolution de l’écart global ne mesure donc pas à elle seule le gain du code. Pour les duels stricts, les deux compteurs doivent atteindre exactement 200. La [trace de présentation](mesures/windows-retards-v3-16.jsonl) vient de lectures séparées.

### Reproduire les compilations et le bilan

Sur Ubuntu ARM64 avec Rust 1.96.1, utiliser le dossier de profil `$work` contenant les extraits `training/264.mp4` et `training/265.mp4` préparés comme dans [profil-films.sh](tools/profil-films.sh). Prévoir llvm-tools-preview et les outils de compilation croisée cités plus haut. Conserver un profil par apprentissage. Pour reproduire la provenance des profils, apprendre sur la révision 2d81d25 pour Windows et le précédent Sillage. Pour le nouveau Spark, apprendre sur la même base avec le correctif CABAC. L’apprentissage est effectué sur le Spark dans les deux cas. Les mesures Windows, elles, s’exécutent sur le PC. Les commandes ci-dessous emploient le script de la révision ccd7496, dont le profil [n’avait pas d’effet](#profil-de-compilation). Le script actuel prend d’autres arguments.

```sh
# Depuis les sources d’apprentissage
bash tools/profil-spark.sh apprendre "$work"
# Depuis les sources à mesurer, avec le profil correspondant
bash tools/profil-spark.sh spark "$work"
bash tools/profil-spark.sh windows-v3 "$work"
# Depuis la révision qui contient les résultats
python3 -B tools/retards/bilan-cabac.py --file-courte
python3 -B tools/retards/bilan-windows.py --v3
```

Utiliser le protocole de comparaison à trois avec `SILLAGE_TEMOIN=Rust-CABAC` et les quatre films. Sur le PC, utiliser les deux commandes de la rubrique « Essais sur PC » avec le binaire x86-64-v3. Les commandes de bilan sans option conservent les séries précédentes.

Les vérifications sur le Spark ont couvert les 175 tests de Sillage et du banc, les 295 tests AVC, les 273 tests HEVC et les cinq contrôles du paquet. Sur le M5, les 295 tests AVC ont également réussi. Ces tests de conformité ne donnent pas de nouveau score CPU sur Mac.

## Décodage par blocs, série sur le Spark

La révision [fe0f42a](https://github.com/M4D135/vibe-lib/commit/fe0f42a) traite des blocs entiers dans la prédiction, les transformées et les filtres des deux décodeurs, en NEON sur ARM64, en AVX2 et SSE2 sur x86-64. Les [modifications des codecs](codecs/ORIGINES.md#31-décembre-2026--décodage-par-blocs) en donnent le détail. Sous Linux et Windows, le lecteur garde aussi les grands blocs de mémoire d’une image à la suivante au lieu de les rendre au système. Cette [réserve](src/memory.rs) contient 256 Mio au plus et se vide à la fin de la lecture. Le Mac ne l’utilise pas.

La [série à trois](mesures/spark-blocs-perf-16.jsonl) reprend les quatre films, la rotation des lecteurs, les bornes du chronométrage et libVLC 3.0.20 des campagnes précédentes. Le témoin `Rust-avant` est le code public ccd7496, recompilé sur le même Spark avec la méthode publiée. La charge du Spark passe de 4,5 à 2,2 pendant la série. VLC et le témoin y sont plus rapides que lors de la campagne précédente. L’évolution de l’écart avec VLC d’une campagne à l’autre ne mesure donc pas à elle seule le gain du code. Au sein de cette série, le témoin dépense 14,8 % de CPU en moins que VLC, et le nouveau lecteur 29,0 % de moins que le témoin. Ce gain réunit les nouveaux noyaux, la réserve de mémoire et le profil de compilation.

Les [horodatages](mesures/spark-blocs-retards-16.jsonl) viennent de 24 lectures séparées, avec la même sonde et le même analyseur que la première campagne. Les [empreintes](mesures/plateformes-16.json) identifient les exécutables, le profil et les extraits d’apprentissage.

### Profil de compilation

Les scripts des campagnes précédentes n’appliquaient pas le profil appris. Cargo fait entrer le chemin du pilote de compilation et la cible dans le nom des fonctions. L’apprentissage et la compilation employaient deux pilotes distincts, et LLVM ne signale pas un profil sans correspondance. Avec cette méthode, aucune des 539 fonctions de codec présentes dans l’exécutable du Spark ne retrouve ses compteurs. Les temps publiés restent ceux des exécutables mesurés, seule leur mention d’un profil est inexacte. Le binaire Mac de la [série 26](LECTURE-4K.md#série-26) est dans le même cas, aucune de ses 540 fonctions de codec n’a de compteurs.

Le [pilote actuel](support/profil.rs) fixe l’identifiant de chaque bibliothèque et le format des noms. Les [scripts](tools/profil-commun.sh) affichent le nombre de fonctions sans compteurs après chaque compilation. Il est nul sur le Spark. Sur le Mac, il ne reste que des fonctions inutilisées, retirées du programme d’apprentissage par l’éditeur de liens. Sous Windows, seules les fonctions génériques sur un type de la bibliothèque standard restent sans compteurs.

### Reproduire la série

Sur Ubuntu ARM64 avec Rust 1.96.1 et `llvm-tools-preview`, `$sources` désigne le dossier de `neige.webm` et `chicago.webm`, dont le [script des extraits](tools/profil-extraits.sh) vérifie les empreintes. Les quatre extraits d’apprentissage, en 1080p et en 4K, prennent d’autres plans que les mesures. Le profil Windows demande aussi la cible `x86_64-unknown-linux-musl` et `qemu-x86_64` avec AVX2, dont la variable `QEMU` peut donner le chemin. Les deux codecs s’y exécutent seuls, grâce aux exemples `annexb_avc` et `annexb_hevc`.

```sh
bash tools/profil-spark.sh apprendre "$work" "$ffmpeg" "$sources"
bash tools/profil-spark.sh spark "$work"
bash tools/profil-spark.sh apprendre-x86 "$work" "$ffmpeg"
bash tools/profil-spark.sh windows-v3 "$work"
```

Lancer [comparer-perf.py](tools/comparer-perf.py) comme pour la [variante CABAC](#variante-cabac-du-spark), avec `SILLAGE_TEMOIN=Rust-avant` et les quatre films, puis les horodatages comme pour les [duels Linux](#reproduire-les-duels-linux). Les tableaux se recalculent à partir des fichiers conservés.

```sh
python3 -B tools/retards/bilan-cabac.py --blocs
python3 -B tools/retards/bilan-linux.py --blocs
```

### Vérifications

Sur le Spark, 303 tests AVC, 282 tests HEVC, 181 tests du lecteur et du banc et les cinq contrôles du paquet réussissent. Les quatre films gardent leurs pixels et leurs dates. Les tests des codecs réussissent aussi en x86-64 et en x86-64-v3 sous QEMU, avec et sans AVX2, soit 1 815 exécutions. Ils comparent chaque noyau à une écriture directe de la norme ou au calcul par échantillon. Sur le Mac M5, les mêmes tests des codecs, 184 tests du lecteur et les quatre films réussissent également.

Sur les 48 premières images de chaque film, le décodage x86-64-v3 exécute [59 à 60 % d’instructions en moins](mesures/x86-instructions-16.json) en H.264 et 44 à 45 % en HEVC que la révision ccd7496, pour des images identiques. Un nombre d’instructions relevé sous QEMU n’est pas un temps de calcul. Aucun temps n’est encore mesuré sur un PC ni sur un Mac avec cette version.
