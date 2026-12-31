# Sillage 0.16.0 sur Mac, Linux et Windows

Les trois exécutables proviennent du même lecteur en Rust. Les mesures de lecture portent sur macOS et Linux. Le code de la version testée est [d566991](https://github.com/M4D135/sillage/commit/d566991aff8aec819e0ff4b6a0b9d4df10c66718). Les paquets de développement sont locaux. Les [sources](GUIDE.md), les mires et les [résultats du comparatif](README.md#spark-linux-arm64) sont publics.

| Paquet | Vérifié | Limites |
|---|---|---|
| Linux ARM64 | Spark, Ubuntu 24.04.5, glibc 2.39. 175 tests réussis, puis cinq contrôles du paquet. Lecture en mémoire et sous X11. | Fenêtre virtuelle 1 920 × 1 080. Sortie audio ALSA active en sourdine. Écran physique, écoute et Wayland natif à vérifier. |
| Windows x64 | Compilation croisée GNU du lecteur, du vérificateur, du banc et des tests. Architecture PE32+ et tables d’import contrôlées. | PC indisponible pendant les essais. Aucun test exécuté sur Windows. Affichage Win32, WASAPI et performances à vérifier. Exécutables non signés. |
| macOS M5 | 179 tests réussis, puis cinq contrôles du paquet. | Exécutables optimisés pour le M5, signature locale, sans notarisation. Les comparaisons Mac du README identifient séparément la version mesurée. |

## Utiliser le paquet

Décompresser l’archive complète. Garder le dossier `tests` à côté des exécutables pour le contrôle hors ligne. Depuis ce dossier racine, dans PowerShell sous Windows, utiliser les commandes suivantes.

```powershell
.\sillage.exe --version
.\sillage-verifier.exe
.\sillage.exe .\tests\media\avc.mp4 --mute
```

Sous Linux et macOS, utiliser les commandes suivantes.

```sh
./sillage --version
./sillage-verifier
./sillage tests/media/avc.mp4 --mute
```

On peut aussi passer le chemin d’un film, entre guillemets s’il contient des espaces. La commande `play` reste disponible pour les URL. Pour un fichier quelconque, `sillage check FILM` produit le diagnostic JSON sans ouvrir de fenêtre. Le banc `sillage-mesure FILM paced` est réservé aux films de référence à 25 images/s, à partir de zéro, de 200 images chacun ou de 3 000 pour `264-1080-long.mp4`. Il refuse les mires plus courtes du paquet. Aucun paquet ne contient les films du comparatif.

Le [vérificateur](examples/verification.rs) lance le programme voisin et contrôle cinq lectures sans réseau. Il vérifie la version et la plateforme, le nombre d’images, les empreintes des pixels et des horodatages ainsi que le nombre de trames audio et leur fréquence, le cas échéant. Les mires couvrent H.264, HEVC, HLS avec MPEG-TS et deux présentations DASH. Un écart provoque un code de sortie non nul. Il ne teste ni l’écran ni les haut-parleurs.

## Construire

Utiliser Rust stable avec les outils de compilation de la plateforme. Les essais ont utilisé Rust 1.96.1. Sur Ubuntu, prévoir notamment `build-essential pkg-config libasound2-dev libssl-dev libx11-dev libx11-xcb-dev libxcb1-dev libxkbcommon-dev`. Les [liaisons relevées](mesures/liaisons-16.txt) et les [licences](TIERS.md) détaillent le reste. Pour une compilation native sur macOS avec les outils Apple ou sur Windows avec les outils C++ Microsoft, Cargo choisit la cible de la chaîne installée. Une construction locale générique ne reproduit pas le profil M5.

```sh
cargo build --locked --release --bin sillage --example chambre --example verification --example perf
cargo test --locked --release -p sillage
cargo test --locked --release --example chambre
cargo run --locked --release --example verification -- target/release tests
```

Pour la cible GNU Windows depuis Linux, il faut la bibliothèque standard Rust de la cible et MinGW-w64. Les commandes suivantes produisent les exécutables et compilent les tests sans les lancer.

```sh
rustup target add x86_64-pc-windows-gnu
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix
cargo build --locked --release --target x86_64-pc-windows-gnu --bin sillage --example chambre --example verification --example perf
cargo test --locked --release --target x86_64-pc-windows-gnu --no-run -p sillage --example chambre --tests
```

Pour le paquet, copier les exemples `chambre` et `verification` du sous-dossier `examples` à côté du lecteur en les renommant `sillage-mesure` et `sillage-verifier`. Conserver l’extension `.exe` sur Windows. Pour reproduire le relevé des licences, télécharger les dépendances des trois cibles avec `cargo fetch --locked --target aarch64-apple-darwin --target aarch64-unknown-linux-gnu --target x86_64-pc-windows-gnu`, puis exécuter `python3 tools/notices.py`.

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
