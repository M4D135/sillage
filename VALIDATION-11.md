# Sillage 0.11.0 · validation du 29 décembre 2026

**Sur Mac M5, Sillage utilise de 11,1 à 28,8 % de temps CPU médian en moins que libVLC 3.0.24 sur les quatre mires.** Le [contrôle combiné](mesures/bilan-11.md) confirme aussi un pic mémoire inférieur et une cadence tenue sur chaque fichier. Ces mesures concernent le décodage logiciel et la restitution en mémoire sans fenêtre ni son.

[48 passages des trois lecteurs](mesures/perf-11.jsonl) · [Pixels et dates](mesures/pixels-11.json) · [Provenance des exécutables et des profils](mesures/provenance-11.json) · [Validation de la 0.10](VALIDATION-10.md)

## Lecture à vitesse normale

Les valeurs du premier tableau sont des médianes de temps CPU en secondes entre les présentations 10 et 185. Un écart négatif indique un gain de Sillage. Le second tableau conserve les trois relevés de cette fenêtre, dans l’ordre des essais, puis le CPU total médian avec démarrage et arrêt. Sur les douze comparaisons par tour, dix sont favorables à Sillage. LibVLC utilise moins de CPU au premier tour des deux mires 720p. Le résultat porte sur les médianes de cette série et ne garantit pas une avance sur chaque lecture.

| Mire | 0.10 | 0.11 | libVLC | Écart CPU face à libVLC | Pic mémoire 0.11 / libVLC |
|---|---:|---:|---:|---:|---:|
| H.264 720p | 0,61 s | 0,47 s | 0,66 s | -28,8 % | 74,3 / 143,0 Mio |
| HEVC 720p | 0,82 s | 0,56 s | 0,63 s | -11,1 % | 72,6 / 155,1 Mio |
| H.264 1080p | 1,26 s | 0,72 s | 0,99 s | -27,3 % | 130,5 / 224,4 Mio |
| HEVC 1080p | 1,62 s | 1,00 s | 1,28 s | -21,9 % | 164,9 / 252,1 Mio |

| Mire | 0.11 sur 3 lectures | libVLC sur 3 lectures | CPU total médian 0.11 / libVLC | Images présentées par libVLC |
|---|---:|---:|---:|---:|
| H.264 720p | 0,47 / 0,46 / 0,50 | 0,42 / 0,67 / 0,66 | 0,549 / 2,058 s | 199 / 200 / 200 |
| HEVC 720p | 0,58 / 0,52 / 0,56 | 0,49 / 0,63 / 0,82 | 0,659 / 2,032 s | 200 / 200 / 200 |
| H.264 1080p | 0,82 / 0,64 / 0,72 | 1,02 / 0,76 / 0,99 | 0,894 / 2,484 s | 200 / 200 / 200 |
| HEVC 1080p | 0,98 / 1,06 / 1,00 | 1,28 / 1,41 / 1,17 | 1,174 / 2,762 s | 200 / 200 / 200 |

Sillage a présenté les 2 400 images attendues, avec des cadences de 24,97 à 25,02 images/s. Aucune image n’a atteint 40 ms de retard. Le maximum est de 14,723 ms. La charge moyenne sur une minute au début des passages varie de 4,41 à 15,86.

## Décodage des flux élémentaires

Pour les [128 chronométrages](mesures/decodeurs-11.jsonl), les paquets AVC et HEVC sont extraits sans réencodage. Pour chaque version et chaque résolution, le décodeur passe huit fois à un fil et huit fois à deux fils. Chaque configuration occupe deux fois chaque place dans l’ordre de passage. La durée est le CPU cumulé sur le processus entier, en secondes, pour les 200 images sans présentation, sans conversion RGB et sans calcul du CRC pendant le chronométrage. La colonne de gain compare les choix des lecteurs M5 respectifs, un fil en AVC pour les deux versions, deux fils en HEVC pour la 0.10 et un pour la 0.11. Les mesures à deux fils AVC concernent le laboratoire. Ces temps ne se comparent pas directement à la lecture cadencée de libVLC.

| Mire | 0.10 un fil | 0.10 deux fils | 0.11 un fil | 0.11 deux fils | Gain face à 0.10 | CRC32 YUV |
|---|---:|---:|---:|---:|---:|---|
| H.264 720p | 0,308 s | 0,328 s | 0,263 s | 0,292 s | 14,7 % | 090dfea7 |
| HEVC 720p | 0,459 s | 0,548 s | 0,523 s | 0,529 s | 4,4 % | 3975daf9 |
| H.264 1080p | 0,768 s | 0,891 s | 0,729 s | 0,804 s | 5,0 % | 3994242e |
| HEVC 1080p | 1,332 s | 1,574 s | 1,255 s | 1,257 s | 20,3 % | de6be7cb |

En HEVC 720p, le gain de 4,4 % inclut le passage de deux fils à un fil. À un fil pour les deux versions, la 0.11 consomme davantage de CPU que la 0.10 sur cette mire, avec 0,523 s contre 0,459 s. La médiane à un fil baisse sur les trois autres mires. Les valeurs d’une série isolée ne permettent pas d’attribuer un pourcentage précis à chaque optimisation. La charge moyenne au lancement des processus de cette série varie de 8,08 à 10,86.

Un décodage FFmpeg 9.0 sert à contrôler les trois plans YUV. Pour chaque mire, le décodeur Rust correspondant est vérifié dans ses deux versions, à un et à deux fils. Les 16 contrôles donnent le CRC32 attendu sur les 200 images. Ce contrôle indépendant complète les empreintes des pixels RGB et des PTS du lecteur, comparées à la [référence historique](mesures/pixels-09.json) sur les deux exécutables de livraison.

## Contrôles de la version livrée

- Les [tests du lecteur avec interface](mesures/desktop-11.txt) passent tous (148). Il en va de même des [tests sans interface](mesures/core-11.txt) (135). Ces deux suites se recouvrent. Elles vérifient notamment l’arrêt au milieu d’un lot, la remontée des erreurs du rappel et les changements de format.
- Les [513 tests internes AVC et HEVC](mesures/tests-codecs-11.txt) passent, essais longs inclus. Les [origines et instructions relatives aux corpus](codecs/ORIGINES.md) restent séparées du lecteur.
- Les contrôles du formatage du lecteur, de la création d’une fenêtre invisible et de Clippy [avec](mesures/clippy-desktop-11.txt) et [sans interface](mesures/clippy-core-11.txt) passent. Le bilan rejette un passage manquant, une image manquante et une empreinte RGB altérée.
- Le contrôle des liaisons [arm64](mesures/liaisons-11-arm64.txt) et [M5](mesures/liaisons-11.txt) relève uniquement des bibliothèques macOS. Les outils de génération et le pilote C du témoin libVLC restent dans le laboratoire.

## Ce que mesure le banc

Le Mac M5 exécute Sillage 0.10, Sillage 0.11 et libVLC 3.0.24 arm64 sur quatre MP4 de huit secondes à 25 images/s. Le CPU est le cumul du temps utilisateur et système de tous les fils du processus. Le banc conserve le [protocole de la 0.10](VALIDATION-10.md). Il exclut un échauffement demandé à ×32 par mire et par lecteur. Chaque lecteur passe ensuite une fois en première, deuxième et troisième position à vitesse normale. Les fichiers sont les mêmes à l’octet près, avec vérification SHA-256 avant la lecture.

La colonne CPU principale mesure la différence entre les présentations 10 et 185 sur le compteur du processus fourni par `ps`, au centième de seconde. La médiane porte sur trois lectures. Le filtrage, le démultiplexage, la conversion et la restitution en mémoire sont inclus. Un lecteur peut préparer des images en avance. La fenêtre ne couvre donc pas forcément le travail de décodage de 175 images exactement. La deuxième table donne aussi le CPU de la création du processus à sa sortie, mesuré par `wait4`. Ce total couvre toute la réserve et le démarrage de libVLC, dont le coût varie beaucoup. Le pic mémoire est le maximum résident de chaque processus, puis la médiane des trois maxima.

Les lecteurs utilisent le décodage logiciel et une sortie RV32 à la résolution de la source, sans son, fenêtre ni sous-titres. Le témoin impose avcodec, désactive le décodage matériel, la suppression d’images en retard et le saut d’images. Les compteurs de présentation de libVLC sont ceux des rappels de sortie. Son compteur interne de décodage est distinct. Le banc ne vérifie pas l’identité des pixels du témoin libVLC.

Le contrôle `bilan --exiger-gain` exige quatre médianes de CPU et quatre médianes de mémoire strictement inférieures à libVLC. Les deux lecteurs doivent tenir 24 à 26 images/s sur tous les passages à vitesse normale, et Sillage doit fournir 200 images à chaque fois. Les retards individuels de Sillage sont calculés par rapport à la première présentation, au retour de l’attente dans le pilote mémoire. Le témoin externe ne donne pas cet indicateur. Les seuils de vitesse et les retards individuels mesurent donc deux choses distinctes.

Le témoin vidéo est la [distribution officielle de VideoLAN](TIERS.md), avec contrôle du SHA-256 du DMG et de la signature de l’application. La version antérieure de Sillage est reconstruite depuis `650968a`. Les deux versions M5 ont chacune leur profil LLVM, entraîné sur deux clips de bruit et de rotation de deux secondes à 512 × 288 pixels et 30 images/s. Les mires du comparatif sont exclues de l’entraînement. Les trois lecteurs tournent sur un Mac partagé. Les compilations de Sillage sont suspendues pendant les mesures cadencées. Les autres processus et la fréquence du processeur varient.

## Changements testés

Les [modifications des décodeurs](codecs/ORIGINES.md) concernent les macroblocs CABAC, la prédiction du mouvement, les plans de couleur et les arêtes AVC. En HEVC, le travail porte sur les arêtes, les groupes de coefficients significatifs, la déquantification et les bits de signe ou de suffixe. La transformation directe des groupes simples conserve la parité du signe caché. Le contrôle de lecture groupée des bits compare également la position du lecteur, y compris si un ou deux octets viennent à manquer.

En fichier local, le décodage s’effectue sur un fil distinct de celui qui présente les images. Il prépare un lot pendant la présentation du précédent. La première image part seule. La limite double jusqu’à 16 images, avec remise anticipée quand le délai de préparation est atteint. Chaque lot vise au plus 32 Mio de données vidéo. Une image dépassant le budget part seule. Le canal sans file impose un rendez-vous entre les deux fils. Ce budget exclut les références des codecs, les allocations temporaires, le tampon d’affichage et les images conservées par l’appelant. Le décodeur HEVC utilise un seul fil de décodage derrière ce mécanisme. Les lecteurs de transport et de fragments conservent leur traitement synchrone.

En sortie empruntée sans effet ni sous-titres, Sillage compare les deux lignes de luminance et les deux chromas associés sur 64 colonnes. Sur ARM64, le code Rust utilise NEON pour combiner les écarts bit à bit. Si tous les échantillons concordent, les pixels RV32 précédents restent valides. Dans les autres zones, le fil de décodage transmet les échantillons YUV et le fil de présentation les convertit en RGB. Cette voie exige une largeur multiple de 64 et une hauteur paire. Le lecteur transmet une image YUV complète au départ, sur changement de géométrie, en cas de mouvement trop étendu ou si l’appelant conserve ses images. Le mode fenêtre reçoit les images complètes. Les mesures de sortie empruntée ne donnent donc pas le coût d’une projection à l’écran.

Un premier candidat transmettait des lots YUV sans compacter les différences. Il ne contenait pas encore les derniers raccourcis de prédiction et de filtrage AVC. Sa [série de 48 passages](mesures/perf-11-intermediaire.jsonl) donne [zéro victoire CPU et quatre avantages mémoire](mesures/bilan-11-intermediaire.md). Il présente les 2 400 images avec un retard maximal de 15,543 ms. Sur ce Mac, les médianes varient d’une série à l’autre. On ne peut pas attribuer toute la différence à un changement isolé.

La [deuxième variante](mesures/perf-11-serie2.jsonl) transfère des zones RGB avant la présentation, avec une limite de 48 Mio. Elle [gagne en CPU sur une mire](mesures/bilan-11-serie2.md). En HEVC 1080p, son pic résident médian atteint 265,8 Mio contre 251,9 pour libVLC. Une seule image dépasse le seuil de 40 ms sur les douze passages du candidat. Le [contrôle des décodeurs de cette variante](mesures/decodeurs-11-serie2.jsonl) couvre également les quatre flux. Le candidat suivant ramène les zones à 192 octets de données YUV au lieu de 512 octets en RGB sur 32 bits. Il détecte aussi les prédictions HEVC à poids neutres et traite directement les groupes à un seul coefficient lorsque les paramètres le permettent.

## Portée

Le lecteur et les sources intégrées des deux codecs sont en Rust. Le [contrôle de compilation](examples/audit.rs) inspecte les cibles, les sorties des scripts de construction et les liaisons dynamiques directes. Voir les [bibliothèques système requises](mesures/liaisons-11.txt) et les [outils externes du laboratoire](TIERS.md). La version arm64 générique et la variante optimisée M5 utilisent les API natives de macOS. Le décodage vidéo reste logiciel, sans accélération HEVC créée sur A8.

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
target/release/examples/bilan < mesures/perf-11.jsonl
target/release/examples/bilan --exiger-gain < mesures/perf-11.jsonl
```

Le [protocole des codecs](codecs/ORIGINES.md) couvre les corpus supplémentaires et les tests longs. Les commandes suivantes utilisent le dépôt complet, avec les outils de laboratoire absents du ZIP. Définir les chemins absolus `ffmpeg` vers FFmpeg 9.0, `app` vers la copie vérifiée de VLC.app, `avant` vers l’exemple `perf` M5 de la version 0.10 reconstruite depuis `650968a` avec le même script de profilage, et `d` vers un dossier vide pour les mesures. Les commandes supposent le répertoire de compilation par défaut.

```bash
mkdir "$d/mires"
python3 tools/mires-perf.py "$ffmpeg" "$d/mires"
bash tools/profiler-m5.sh "$ffmpeg" "$d/m5"
root="$app/Contents/MacOS"
clang -O2 -Wall -Wextra -Werror -I"$root/include" -L"$root/lib" -Wl,-rpath,"$root/lib" -o target/release/perf-vlc tools/perf-vlc.c -lvlc
SILLAGE_TEMOIN=Sillage10 SILLAGE_BASELINE="$avant" SILLAGE_PERF="$d/m5/perf-m5" SILLAGE_CHECK="$d/m5/sillage-m5" \
    python3 tools/comparer-perf.py "$app" "$d/mires" > "$d/passages.jsonl"
target/release/examples/bilan --exiger-gain < "$d/passages.jsonl"
```
