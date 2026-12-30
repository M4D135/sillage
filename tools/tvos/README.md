# Banc de restitution en mémoire sur Apple TV

Le programme de mesure Rust et le témoin VideoLAN sont deux exécutables indépendants. Aucun ne distribue de vidéo, ne sollicite un abonnement ou ne démarre un service. Le logiciel de production ne dépend pas du témoin.

## Relecture des preuves sans Apple TV

À la racine du dépôt, exécuter `python3 tools/tvos/verifier.py`. Le code de sortie décrit l’intégrité du dossier. Ajouter `--exiger-25` pour imposer la cadence aux mesures Rust. Lancer `python3 -m unittest discover -s tools/tvos` pour les essais négatifs du contrôleur.

## Construction du banc

Utiliser un Mac avec Xcode, le SDK tvOS et un compilateur Rust disposant de la cible `aarch64-apple-tvos`. Utiliser le même répertoire Cargo pour le Mac et la TV. Vérifier la place libre sur le volume de travail avant la compilation. Préparer les deux sources vidéo décrites dans [TIERS.md](../../TIERS.md) sous les noms `neige.webm` et `chicago.webm`. Le script en vérifie les empreintes. Les destinations `film` et `hd` doivent être libres.

```bash
bash tools/filmer.sh "$ff" "$src" "$travail/film"
bash tools/filmer.sh "$ff" "$src" "$travail/hd" hd
cargo build --offline --locked --release --no-default-features --example chambre
for f in "$travail"/{film,hd}/son/*.mp4; do
    "${CARGO_TARGET_DIR:-target}/release/examples/chambre" "$f" verify
done
TVOS_DEPLOYMENT_TARGET=17.0 cargo build --offline --locked --release \
    --no-default-features --target aarch64-apple-tvos --example chambre
```

Le banc attend les six MP4 avec piste sonore à côté de l’exécutable dans une application de développement tvOS. Le point d’entrée est `target/aarch64-apple-tvos/release/examples/chambre` si la cible Cargo est celle par défaut. La fenêtre UIKit visible affiche un compteur. La version sans activation demande une seule tranche de temps en arrière-plan. Un dépassement de cette limite invalide le passage.

## Témoin VideoLAN

Utiliser l’[archive tvOS 3.7.3 de VideoLAN](https://download.videolan.org/pub/cocoapods/prod/TVVLCKit-3.7.3-319ed2c0-79128878.tar.xz). Empreinte SHA-256 du téléchargement de cette campagne `b5f90c226ed54d9dc1c03901c60dc7749b74a53caace2c3047e4c0b7a063e46c`. Conserver les notices et la [LGPL 2.1](../../parite/videolan/COPYING.LIB) fournies. Construire depuis la racine du projet.

```bash
ref="$travail/TVVLCKit-binary/TVVLCKit.xcframework/tvos-arm64/TVVLCKit.framework"
bash tools/tvos/temoin.sh "$ref" "$travail/temoin"
```

Dans un paquet local séparé, placer ce témoin à la place du programme Rust et le framework dynamique signé dans `Frameworks`. Inclure `COPYING.txt`. Aucune copie du framework n’entre dans les livrables Sillage. Le témoin impose le module avcodec logiciel, désactive le son et les sous-titres, demande RV32 sans abandon de trames et relève les rappels de libVLC. Les statistiques internes de libVLC sont archivées séparément des appels de présentation.

## Exécution locale autorisée

Utiliser uniquement un profil de développement dédié à l’app temporaire sur l’appareil de test autorisé. Vérifier le modèle, le jumelage et l’absence de tout paquet portant le même identifiant avant chaque installation. Signer le contenu imbriqué avant le paquet et vérifier la signature. Ne jamais archiver de profil, d’identité ou d’identifiant matériel avec les mesures. Désinstaller chaque paquet après ses essais, y compris si un essai échoue, puis vérifier son absence.

Pour chaque passage lancer un nouveau processus avec trois arguments, par exemple `264-720.mp4 paced background`. Fournir le nom de fichier seul. `background` accompagne un lancement sans activation. `visible` accompagne un lancement au premier plan sur un écran autorisé. Seule la ligne préfixée par `SILLAGE ` contient le relevé JSON. Conserver le code de sortie. Une mesure complète exige une sortie normale.

- `verify` contrôle les pixels RGB24, les PTS et les 384 000 couples stéréo AAC décodés à 48 kHz. L’audio est lu avant la mesure vidéo.
- `speed` calcule le débit maximal avec conversion RV32, sans attente ni contrôle de couleur.
- `paced` suit les PTS à vitesse normale. Rust cale la première image sur l’instant où elle est prête, puis conserve cette origine pendant les 200 images. Le témoin utilise sa propre horloge. Les deux programmes échantillonnent le temps CPU utilisateur et système de leur processus entre les rappels 10 et 185. L’intervalle de 175 images vaut 7 secondes à 25 images/s. Le CPU peut dépasser le temps mural quand plusieurs cœurs travaillent.

Une comparaison des CPU doit aussi tenir compte du nombre de rappels, des retards et du travail réalisé avant le dixième rappel. Ces essais ne mesurent ni la synchronisation HDMI ni la restitution sonore en temps réel.

## Lecture de l’archive

Chaque ligne associe la mesure à un nom d’essai, un mode de lancement, un numéro de passage et un SHA-256 du MP4. Les lignes `incomplete` sont des diagnostics du témoin ayant retourné le code 6, avec l’état et le nombre de sorties observés. Elles ne contiennent aucun temps CPU estimé. Les autres relevés de libVLC peuvent avoir un nombre de rappels différent du nombre d’images attendu. Le contrôleur exige les séries prévues et signale les effectifs sans attribuer de victoire.

Les empreintes avant signature sont conservées dans [la provenance](../../mesures/tvos-banc-16.json). Le suffixe `-visible` désigne le même programme au premier plan. La variante `reserve` est également utilisée au premier plan pour la 4K. `tampon` et `hevc28` sont les essais de préparation de 24 puis 28 images en 1080p. La variante `hevc6` autorise six lots de quatre images en attente. La version retenue `unitaire` autorise 24 envois unitaires après l’amorçage en HEVC 1080p. L’activation de la réserve dépend du codec, de la taille et de la nature locale de l’entrée. Le dossier contient les essais intermédiaires et les mesures de la version retenue.

Pour reconstruire la page hors ligne, exécuter `python3 tools/tvos/rapport.py > CHAMBRE.html` après validation des fichiers. Les essais du noyau HEVC isolé sont décrits dans [le dossier des coefficients](../residus/README.md).

## H.264 en continu sur Chambre

La [campagne AVC](../../AVC-CHAMBRE.md) conserve les témoins historiques séparément. Depuis la racine du dépôt, exécuter `python3 tools/tvos/avc.py` pour contrôler les relevés. Avec `--exiger-1080`, la commande impose la cadence aux cinq passages H.264 1080p retenus. Avec `--exiger-25`, le contrôle inclut aussi le film 2160p.

Créer le fichier de deux minutes dans le dossier `film` produit plus haut avec le même exécutable FFmpeg. Les quinze répétitions passent par un seul démultiplexeur pendant la mesure. L’audio du fichier court a son propre contrôle.

```bash
cd "$travail/film"
"$ff" -v error -stream_loop 14 -i video/264-1080.mp4 -map 0:v:0 -an \
    -c:v copy -movflags +faststart -n 264-1080-long.mp4
shasum -a 256 264-1080-long.mp4
"$ff" -v error -i 264-1080-long.mp4 -map 0:v:0 -c copy \
    -bsf:v h264_mp4toannexb -f h264 - | python3 -c '
from pathlib import Path
import sys
a = Path("flux/264-1080.h264").read_bytes()
for i in range(15):
    assert sys.stdin.buffer.read(len(a)) == a, i
assert not sys.stdin.buffer.read(1)'
```

Placer le fichier long avec les vidéos du banc et lancer `264-1080-long.mp4 paced visible`. Chaque processus traite une seule lecture. La première image fixe l’origine. Chaque PTS attendu est vérifié à 40 000 µs d’intervalle. Les quinze relevés cumulatifs ne remettent à zéro ni l’horloge, ni le décodeur, ni la file. Le mode visible cadencé demande à UIKit de maintenir l’écran actif pendant la vie du processus. Le banc affiche la progression et calcule les pixels en mémoire. Les essais de couleur et d’audio s’effectuent sur les fichiers courts en mode `verify`.

### Séries successives de la campagne AVC

Les noms du fichier JSONL correspondent aux mesures archivées. `lignes` publie des indicateurs de mouvement par ligne. `fifo` ajoute une réserve maximale de 24 images avec une limite initiale de 1 s. `continu` ajoute le film de deux minutes. `actif` empêche la mise en veille pendant la lecture. `amorcage` relève le délai maximal à 2 s après le décodage de la première image H.264 1080p. `priorite` demande la classe interactive au seul fil qui remet les images pendant l’essai cadencé visible. Le champ `interactive_qos` indique si le système a accepté la demande.

### Duels mémoire sur le Mac

Le mode `--film --duel` du programme `bilan` accepte les deux lecteurs dans un ordre alterné et exige 32 lignes. Chaque lecteur effectue un échauffement accéléré exclu du score puis trois lectures à vitesse normale pour chaque vidéo. Le format historique à trois lecteurs conserve ses 48 lignes et son contrôle de rotation. Les deux modes vérifient les vidéos de référence, l’ordre, la cadence et les compteurs.

```bash
cargo run --offline --locked --release --example bilan -- \
    --film --duel --exiger-restitution < mesures/perf-17.jsonl
```

Dans le répertoire Cargo partagé par les essais, vérifier la création des fichiers `.profraw` et la recompilation lors du passage en lecture du profil. Sur cette machine il a fallu reconstruire les trois paquets du projet pour le second profil. Le protocole de [profilage M5](../profiler-m5.sh) entraîne les deux codecs sur des mires distinctes des vidéos de test. Utiliser le [témoin officiel et son empreinte](../../TIERS.md), compiler `perf-vlc` comme dans [le protocole antérieur](../../VALIDATION-14.md) dans le répertoire Cargo actif, puis lancer depuis le dépôt avec le dossier de vidéos sans audio.

```bash
SILLAGE_FILM=1 SILLAGE_PERF="$m5/perf-m5" SILLAGE_CHECK="$m5/sillage-m5" \
    python3 tools/comparer-perf.py "$app" "$travail/film/video"
```

Pour isoler la régression sur le film 4K, fournir en plus `SILLAGE_BASELINE` contenant le chemin vers l’exécutable de mesure M5 de `7105da5`, `SILLAGE_TEMOIN=Sillage7105da5` et le dernier argument `264-2160.mp4`. Cette série de douze lignes concerne une seule vidéo.

## Démarrage, filtrage HEVC et charge CPU

La [campagne de démarrage](../../DEMARRAGE.md) utilise les quatre fichiers avec piste sonore de `tools/filmer.sh` et le fichier de deux minutes décrit ci-dessus. La lecture cadencée tvOS mesure le rendu RGB en mémoire. Le mode de contrôle séparé vérifie l’audio et la vidéo. Les relevés d’un passage continu comprennent quinze points de mesure.

Pour relire les résultats depuis la racine du dépôt, exécuter les commandes suivantes. Le premier contrôle accepte les échecs de cadence documentés. L’option `--exiger-25` impose le temps réel au candidat sur les quatre films et la lecture longue.

```sh
python3 -B tools/tvos/demarrage.py
python3 -B -m unittest discover -s tools/tvos
python3 -B tools/tvos/demarrage.py --exiger-25
```

Le profil d’optimisation provient de deux passages de six secondes en 1080p, un par codec, sur Mac M5. Les plans d’apprentissage commencent aux secondes 12 et 23 des deux films et durent trois secondes chacun. Les plans de mesure commencent aux secondes 3 et 15 et durent quatre secondes chacun. Les extraits sont disjoints et proviennent des deux mêmes tournages. Pour la campagne publiée, l’instrumentation précédait les modifications du lecteur et du filtre HEVC. L’arbre source correspondant est le premier commit public `cbf778c`. Le compilateur tvOS réutilise le profil macOS pour les fonctions compatibles, avec la cible tvOS générique. Les empreintes identifient les exécutables effectivement mesurés. Une recompilation peut donner des octets différents.

```sh
bash tools/profil-films.sh apprendre "$travail/profil" "$ff" "$src"
bash tools/profil-films.sh mac "$travail/profil"
bash tools/profil-films.sh tv "$travail/profil"
```

Utiliser le même dossier de mesures entre les trois étapes et un dossier neuf pour un autre apprentissage. Vérifier la recompilation des deux codecs et du lecteur. Les binaires macOS sont dans `release` et le banc est dans `aarch64-apple-tvos/release/examples/chambre` sous le répertoire Cargo. Les étapes de signature et d’exécution restent séparées. Le script de profilage n’installe aucune application.
