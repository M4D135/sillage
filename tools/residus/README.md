# Essais séparés sur les coefficients

Les deux variantes sur les coefficients restent hors de Sillage. Les mesures de ce chapitre correspondent à la révision `6795e6c`. Les diffs utilisent les sources modifiées de [rust_h264 et rust_h265](../../codecs/ORIGINES.md), sous MIT ou Apache-2.0. Les deux bibliothèques conservent leurs licences. Le précalcul de la table des contextes et la suppression du vecteur temporaire HEVC adaptent deux propositions du Spark sous Glimmer.

Pour l’AVC, chaque passage compare les positions et les niveaux des coefficients et l’état des 1 024 contextes sur des données pseudo-aléatoires, y compris des troncatures. Le chronomètre mesure ensuite deux algorithmes dans un processus, en nanosecondes de temps écoulé. La colonne centrale additionne les nombres de coefficients et doit être identique.

Pour le HEVC, le script recompilera les deux variantes avec la même cible M5, sans optimisation par profil. Lancer les [tests internes des bibliothèques](../../codecs/ORIGINES.md) au préalable et garder le lien vers le corpus HEVC pendant ce contrôle. Il faut également avoir construit Sillage en mode release. Le script extrait le flux Annex B des MP4 du banc sans réencodage. Il vérifie d’abord les plans YUV avec CRC32 puis mesure les processus sans le calcul du CRC. Le temps CPU est la somme utilisateur et système sur l’ensemble de la lecture de 200 images. Le test des fils d’exécution utilise le décodeur de référence de la 0.10 avec un, deux puis quatre fils. Il mesure le débit sans horloge de présentation, conversion ou fenêtre.

Depuis la racine du dépôt complet, définir `d` vers un dossier de travail absolu, `ffmpeg` vers le binaire du générateur et `mires` vers les MP4 de test. Utiliser des sous-dossiers de travail encore inexistants.

```bash
bash tools/residus/avc.sh "$d/avc"
bash tools/residus/hevc.sh "$d/hevc" "$ffmpeg" "$mires"
python3 tools/residus/fils-hevc.py "$d/hevc"
```

Le test AVC analyse des données synthétiques et la variante HEVC utilise les deux mires de ce codec. Le comparatif avec libVLC est [distinct](../../VALIDATION.md).

À la révision `6795e6c`, le [prototype à deux fils](deux-fils.patch) est un essai supplémentaire en lecture HEVC avec horloge, limité aux fichiers locaux. Il se compare au lecteur à un fil avec les mêmes paramètres de compilation et le même profil. Les relevés du laboratoire sont dans le [rapport](../../VALIDATION.md).

## Calcul des décisions CABAC

Depuis la révision suivante, `bash tools/residus/cabac.sh "$d/cabac"` compare la table de 32 bits de `6795e6c` (reference), une comparaison pour la renormalisation du symbole le plus probable (mask) et cette même comparaison avec la plage du symbole le moins probable précalculée (wide). La troisième variante est celle de la nouvelle série. Le script utilise le dépôt Git local complet. Chaque ligne indique le nombre de coefficients, puis la durée en nanosecondes de temps écoulé. Les trois chemins décodent les mêmes blocs. Les mesures de ce noyau ne représentent pas le coût de la restitution.

## Décodage des quatre mires sans présentation

Le pilote `decodeurs.py` utilise les bibliothèques Rust construites pour les lecteurs. Conserver les fichiers `.rlib` de chaque variante hors des chemins que la compilation suivante peut remplacer. Le champ `filenames` des messages Cargo avec `--message-format json` donne leurs chemins. Pour chaque paire de bibliothèques, donner d’abord le fichier de rust_h264, puis celui de rust_h265. Le pilote compile de petits exécutables de mesure avec la même chaîne Rust.

- `avc09` et `hevc09` proviennent de la version 0.9 à la révision `11ce4e7`, en mode release.
- `avc10` et `hevc10` proviennent du profil optimisé M5 de la nouvelle version. Conserver les fichiers de la deuxième compilation de `tools/profiler-m5.sh`.
- `avc32` et `hevc32` proviennent de la révision `6795e6c`, avec les entrées CABAC de 32 bits. `avc64` et `hevc64` sont celles de la version suivante, avec des entrées de 64 bits. Ces deux paires sont en mode release arm64 standard.
- `crc` désigne la bibliothèque crc32fast de la compilation en mode release, dans son dossier de dépendances.

```bash
python3 tools/residus/decodeurs.py "$d/flux" "$ffmpeg" "$mires" "$crc" \
  "$avc09" "$hevc09" "$avc10" "$hevc10" "$avc32" "$hevc32" "$avc64" "$hevc64" > "$d/temps.jsonl"
```

Le pilote vérifie le SHA-256 du MP4, extrait le flux élémentaire Annex B sans réencodage, puis compare le CRC32 des plans YUV de 200 images à un décodage FFmpeg indépendant. Les cinq configurations alternent dans cinq ordres. Le temps CPU cumulé de chaque processus inclut l’ouverture et la lecture du flux élémentaire, le décodage et le vidage, sans calcul du CRC, conversion RGB, horloge ou fenêtre.

L’essai AVC parallèle utilise le réordonnancement par POC et une profondeur de quatre images sur ces mires. Il reste expérimental. L’API utilisée perd les métadonnées des paquets et peut masquer des erreurs de tranches. La restitution AVC de Sillage conserve le décodeur avec métadonnées. Le lecteur HEVC utilise deux fils pour les fichiers locaux et un pour les transports MPEG-TS et les flux fragmentés.

### Comparaison 0.10 et 0.11

Conserver les deux bibliothèques de chaque compilation M5 avec profil, avant la suivante. Employer les fichiers .rlib listés dans `compilation.jsonl`. Pour la 0.10, utiliser la révision `650968a`. Les profils sont distincts et les clips d’entraînement sont identiques.

```bash
python3 tools/residus/decodeurs.py --versions-10-11 "$d/flux" "$ffmpeg" "$mires" "$crc" \
  "$avc10" "$hevc10" "$avc11" "$hevc11" > "$d/temps.jsonl"
```

Le contrôle YUV précède huit tours de quatre configurations par mire. Le point de départ de l’ordre tourne à chaque passage. Chaque configuration passe donc deux fois à chacune des quatre positions. L’AVC à deux fils ne transmet pas toutes les métadonnées nécessaires au lecteur et sert uniquement à ce test.

### Comparaison 0.10, 0.11 et 0.12 à un fil

Les versions 0.10 et 0.11 utilisent les deux clips d’entraînement d’origine distincts des quatre mires. Le premier essai 0.12 conserve cet entraînement. Le second ajoute deux vidéos de 864 × 480 avec fond fixe et objets mobiles. Le banc compare les exécutables avec leurs profils respectifs. Après chaque compilation, copier les bibliothèques correspondant aux cibles `rust_h264` et `rust_h265` listées dans le JSON de Cargo. Utiliser un dossier de mesures neuf. Le programme extrait les données Annex B sans réencodage, calcule la référence YUV avec FFmpeg et contrôle les douze sorties Rust avant chronométrage. Les douze tours par mire parcourent deux fois les six permutations des trois versions.

```bash
python3 tools/residus/decodeurs.py --versions-10-12 "$d/flux" "$ffmpeg" "$d/mires" "$crc" \
  "$avc10" "$hevc10" "$avc11" "$hevc11" "$avc12" "$hevc12" > "$d/decodeurs.jsonl"
```

### Isoler les changements AVC de l’essai intermédiaire

Le fichier `avc-essai-12.patch` indique les changements écartés. Pour reproduire les quatre variantes, partir du code AVC de la 0.11. La variante `avant` le conserve. Appliquer le correctif à `cabac.rs` seulement pour `cabac`, à `chroma.rs` et `residual.rs` seulement pour `chroma`, aux trois fichiers pour `ensemble`. Le pilote `avc-flux.rs` utilise une bibliothèque compilée par `rustc --edition=2021 --crate-name rust_h264 --crate-type=rlib -Copt-level=3 -Ccodegen-units=1 -Ctarget-cpu=apple-m5 --cfg 'feature="std"'` sans profil. Contrôler chaque sortie sur 200 images avant les mesures. Les huit tours font tourner la liste des quatre variantes d’une position par tour et inversent l’ordre des quatre derniers tours. Le temps CPU cumulé en secondes est mesuré avec `wait4` sur le flux H.264 720p à un seul fil.

### Comparaison 0.12, 0.13 et 0.14 à un fil

Compiler les révisions `74b0a65`, `71044fd` et le candidat 0.14 avec `tools/profiler-m5.sh`. Conserver les deux bibliothèques de chaque version avant de réutiliser le dossier de compilation. Cette commande vérifie chaque flux contre le décodage YUV de référence, puis mesure douze tours par mire. Chaque ordre des trois versions apparaît deux fois. Les 144 lectures chronométrées excluent la conversion RGB, l’horloge et la fenêtre.

```bash
python3 tools/residus/decodeurs.py --versions-12-14 "$d/flux" "$ffmpeg" "$d/mires" "$crc" \
  "$avc12" "$hevc12" "$avc13" "$hevc13" "$avc14" "$hevc14" > "$d/decodeurs.jsonl"
```

### Comparaison 0.12 et 0.13 à un fil

Les deux versions suivent le même entraînement M5 sur les quatre clips de `tools/profiler-m5.sh`. Le pilote commence par vérifier les 200 images YUV de chaque flux face à la référence logicielle. Il alterne ensuite les deux lecteurs douze fois par mire, soit 96 décodages mesurés. Utiliser les bibliothèques de la dernière phase de compilation de chaque lecteur.

```bash
python3 tools/residus/decodeurs.py --versions-12-13 "$d/flux" "$ffmpeg" "$d/mires" "$crc" \
  "$avc12" "$hevc12" "$avc13" "$hevc13" > "$d/decodeurs.jsonl"
```

### Étendue des groupes modifiés

Le programme `zones.rs` lit les 200 images YUV 4:2:0 d’une mire et compare les 199 paires successives. Après la largeur du groupe de deux lignes, les cinq valeurs expriment en pourcentage de l’image le minimum, la médiane, la valeur au rang 186 sur 199, le maximum et la moyenne arithmétique. Ce calcul mesure la surface à reconvertir avant tout repli sur une image entière. Il ne prédit pas directement le temps CPU.

```bash
rustc --edition 2024 -O tools/residus/zones.rs -o "$d/zones"
for h in 720 1080; do
    for c in 264 265; do
        echo "$c-$h"
        "$ffmpeg" -nostdin -threads 1 -v error -i "$d/mires/$c-$h.mp4" -f rawvideo -pix_fmt yuv420p -threads 1 - | "$d/zones" "$h"
    done
done
```

### Isoler les deux modifications HEVC de la 0.13

Depuis le dépôt Git, après le banc à un fil, réutiliser ses flux élémentaires. Les quatre variantes compilées sans profil utilisent la même cible M5, le même compilateur et les mêmes flux. Les fichiers de la révision `74b0a65` servent de référence. Le pilote contrôle les CRC32 YUV de chaque variante avant le chronométrage. Il mesure ensuite douze tours par définition, avec rotation équilibrée.

```bash
python3 tools/residus/isoler-hevc.py "$d/isolation" "$d/flux" "$crc" > "$d/isolation.jsonl"
```

Le contrôle Rust de la série 0.12–0.14 refuse tout changement de tour, de version, de CRC32 YUV, de nombre de fils ou de nombre d’images. L’option `--exiger-hevc` exige une médiane HEVC strictement inférieure aux deux témoins pour chaque définition.

```bash
cargo run --release --locked --offline --example bilan_codec -- --exiger-hevc < "$d/decodeurs.jsonl"
```

### Comparaison directe des échantillons

Après la série, fournir le même FFmpeg, le répertoire des flux élémentaires, le dossier des deux bibliothèques liées au lecteur et celui des dépendances Cargo.

```sh
python3 tools/residus/pixels.py "$ffmpeg" "$flux" "$lib" "$CARGO_TARGET_DIR/release/deps"
```

Le contrôle lit les trois plans YUV image par image et s’arrête au premier octet divergent. Il vérifie aussi la fin de flux, la taille et le nombre d’images. Deux vidéos supplémentaires par codec sollicitent les images B, les tranches multiples et les prédictions d’un fond immobile. Aucun de ces passages n’entre dans les temps CPU.

### Reprofiler le programme de lecture sans changer le banc mémoire

La dernière optimisation de la 0.14 concerne uniquement le transfert du PCM de `src/desktop.rs`. Après le profilage M5 initial, la seconde passe entraîne le seul programme avec les quatre mêmes entrées. Conserver le même dossier Cargo et le même pilote. Le banc mémoire doit rester identique. Pour comparer une nouvelle modification du moteur ou des codecs, refaire le profilage complet et toutes les mesures.

```bash
set -euo pipefail
export CARGO_TARGET_DIR="$(cd "${CARGO_TARGET_DIR:-target}" && pwd)"
export RUSTC_WORKSPACE_WRAPPER="$CARGO_TARGET_DIR/profil" SILLAGE_CPU=apple-m5
work=$(cd "$d/m5" && pwd)
mkdir "$work/interface" "$work/interface/profils"
export SILLAGE_PROFILES="$work/interface/profils"
touch src/main.rs
cargo build --offline --release --locked --bin sillage
for c in 264 265 motion-264 motion-265; do
    "$CARGO_TARGET_DIR/release/sillage" check "$work/entrainement/$c.mp4" > "$work/interface/$c.json"
    cmp "$work/$c.json" "$work/interface/$c.json"
done
xcrun llvm-profdata merge -o "$work/interface/m5.profdata" "$work/interface/profils"/*.profraw
export SILLAGE_PROFILES="$work/interface/m5.profdata"
touch src/main.rs
cargo build --offline --release --locked --bin sillage --example perf --message-format json-render-diagnostics > "$work/interface/compilation.jsonl"
cmp "$work/perf-m5" "$CARGO_TARGET_DIR/release/examples/perf"
cp "$CARGO_TARGET_DIR/release/sillage" "$work/interface/sillage-m5"
unset RUSTC_WORKSPACE_WRAPPER SILLAGE_CPU SILLAGE_PROFILES
```

Utiliser le nouveau binaire `"$d/m5/interface/sillage-m5"` comme dernier argument de `tools/fenetre.py`. Vérifier dans les deux journaux de compilation que les bibliothèques `rust_h264` et `rust_h265` correspondent aux mêmes artefacts, en conservant les empreintes des fichiers liés à chaque programme.

### Restitution HEVC sous charge

Ce contrôle indépendant utilise le répertoire `flux` de la série 0.12–0.14, le chemin `avant` du banc mémoire M5 de la version 0.13 et le binaire du banc 0.14. Dix tâches répètent le décodage HEVC à un seul fil. Chacune doit avoir terminé au moins une lecture avant le départ et une autre au cours de chacun des quatre passages. Le test retient toutes les images présentées à vitesse normale dans l’ordre 0.13, 0.14, 0.14, 0.13. Chaque ligne indique le nombre de lectures de fond terminées par tâche. Les deux versions suivent la même règle de retard de 40 ms. Aucun résultat de ce contrôle n’entre dans les duels contre libVLC.

```bash
python3 tools/residus/charge.py "$d/flux" "$d/mires" "$avant" "$d/m5/perf-m5" > "$d/charge.jsonl"
```

### Pause du décodeur après le premier lot

Cette expérience isole la taille de la réserve au démarrage. Le script construit une copie instrumentée de la bibliothèque arm64 dans un répertoire temporaire sous le dossier Cargo. Il réutilise les dépendances compilées et le banc mémoire. Seul le fil producteur attend 200 ms après la remise du premier lot. Les autres paramètres restent identiques. Les quatre lectures à vitesse normale utilisent un premier lot de sept, une, une puis sept images. Le script relève la durée effective de la pause et le nombre de retards atteignant 40 ms. Il vérifie la mire et ses 200 présentations. Cette intervention n’existe dans aucun des deux exécutables de livraison.

```bash
python3 tools/residus/reserve.py "$d/mires/265-1080.mp4" > "$d/reserve.jsonl"
```

## Essai HEVC du 30 décembre 2026

[Variante de calcul évaluée](idct-glimmer-16.patch) · [48 mesures Mac](../../mesures/idct-hevc-16.jsonl). Correctif expérimental de Glimmer sur la base de `330f02a`, hors du décodeur utilisé sur Chambre. Le test différentiel a été corrigé pour écarter la borne 17 sur les blocs de 16. Il compare le calcul par colonnes actives aux papillons entiers. Les sept tests de la transformation isolée passent. L’exécution de `hevc.rs` sur les trois flux HEVC issus de `filmer.sh` produit les mêmes CRC des 200 images YUV dans les deux versions, à un et deux fils.

Le Mac a compilé les deux versions par `rustc --edition 2024 --crate-name rust_h265 --crate-type rlib -C opt-level=3 -C codegen-units=1 -C target-cpu=apple-m5`, puis le même programme `hevc.rs` avec chaque bibliothèque. Les fichiers d’entrée sont les flux Annex B sans conteneur ni son. Le test commence par une lecture de contrôle avec son argument supplémentaire, puis quatre paires de lectures sans CRC, en inversant l’ordre d’une paire à l’autre. `SILLAGE_LAB_THREADS` fixe le parallélisme. Le temps CPU cumule utilisateur et système pour le processus complet. Il s’agit du décodeur isolé sur une machine partagée.

| HEVC | Fils | Avant, s CPU | Variante, s CPU |
|---|---:|---:|---:|
| 720p | 1 | 1,443 | 1,494 |
| 720p | 2 | 1,711 | 1,761 |
| 1080p | 1 | 3,181 | 3,460 |
| 1080p | 2 | 3,427 | 3,613 |
| 2160p | 1 | 11,167 | 11,170 |
| 2160p | 2 | 11,584 | 11,986 |

Aucune des six médianes de CPU n’a baissé. Le lecteur garde son noyau initial. Le résultat ne préjuge pas du comportement de cette variante sur l’A8.

## H.264 en parallèle sur les films du 30 décembre 2026

[Relevés du décodeur isolé](../../mesures/avc-mac-17.jsonl) · [Pixels vérifiés](../../mesures/plans-avc-17.jsonl) · [Essai Glimmer](../../mesures/cabac-17.txt) · [Résultats en lecture](../../AVC-CHAMBRE.md).

Sur le Mac M5, le programme `avc-flux.rs` décode 200 images Annex B à deux fils. La variante `base` utilise le code de `7105da5`, la variante `rows` la publication par ligne. Compiler chaque bibliothèque avec `rustc --edition 2021 --crate-name rust_h264 --crate-type rlib -C opt-level=3 -C codegen-units=1 -C debuginfo=1 --cfg 'feature="std"'`. Lier séparément chaque variante à `avc-flux.rs` compilé avec `rustc --edition 2024 -O` et la même bibliothèque crc32fast. Pour chaque définition, vérifier les deux sommes YUV dans des lectures de contrôle, avec `SILLAGE_LAB_THREADS=2` et l’argument supplémentaire `check`. Retirer cet argument pour les quatre paires chronométrées, en inversant l'ordre à chaque paire. Les champs CRC rappellent les contrôles hors chronométrage. La mesure porte sur tout le processus, lecture du fichier comprise.

Contrôle supplémentaire sur le même corpus de films et deux petites séquences synthétiques, en comparant chaque octet à FFmpeg. Les chemins supposent que le dossier de travail du banc tvOS et le répertoire Cargo sont déjà définis.

```bash
cargo build --offline --locked --release --lib -p rust_h264 -p rust_h265
rel="${CARGO_TARGET_DIR:-target}/release"
python3 tools/residus/pixels.py "$ff" "$travail/film/flux" "$rel" "$rel/deps" --film --avc-parallele
```

Le [correctif expérimental de Glimmer](cabac-glimmer-17.patch) imbrique deux conditions de recharge CABAC. L’expression externe contient déjà le test interne. Le calcul produit les mêmes valeurs sur 262 144 blocs. Le temps médian de douze passages du noyau passe de 5,95 à 7,42 ms sur M5. La variante est écartée. Pour la reproduire dans un dossier de laboratoire vide, reprendre `avc.sh` en utilisant ce correctif à la place de `avc.patch`.
