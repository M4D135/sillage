# Sillage 0.3.0 · validation du 28 décembre 2026

**57 tests réussis sur Mac arm64**, dont 41 tests d’intégration. Les 53 tests communs ont aussi réussi sans sortie de bureau. Formatage, Clippy avec avertissements bloquants et signature locale du binaire vérifiés. Aucune mesure de couverture de lignes.

[Tests de bureau](mesures/tests-03.txt) · [Sans interface](mesures/tests-sans-interface-03.txt) · [Comparaison des segments](mesures/segments-03.json) · [Endurance](mesures/direct-03.json) · [Historique 0.2.0](VALIDATION-02.md)

## Cinq chantiers

| Fonction | Preuve obtenue | Écarts connus |
|---|---|---|
| MPEG-TS multiprogramme | Le même fichier contient les programmes 101 et 202. Le premier utilise les PID 256 et 257 en AVC/AAC, le second 258 et 259 en HEVC/AAC. Chacun retrouve les CRC vidéo et audio de sa source et dispose de sa propre référence PCR. Les passages 101 → 202 → 101 → 202 conservent le temps demandé. | PAT et PMT stables. Un programme lu à la fois. Le changement rouvre les décodeurs. Les programmes radio seuls ne figurent pas dans la rotation au clavier. |
| Récupération | Suppression d’un paquet vidéo, suppression d’un paquet audio, doublon exact, indicateur TEI, préfixe parasite et retrait de 17 octets au milieu d’un paquet. Le dernier cas écarte 171 octets et retrouve le dernier PTS du témoin. Le programme voisin continue. Un segment HLS ou DASH manquant est signalé, sans raccourcir la chronologie. | Mode volontaire avec `--recover`. Recherche de synchronisation bornée à 64 Kio, paquets de 188 octets uniquement. Pas de réparation du contenu perdu, de retransmission, de correction d’erreurs ou de réordonnancement réseau. La reprise requiert des tables et une unité autonome lisibles. Un trou en fin de flux ou plus de trois segments indisponibles peut rester fatal. |
| DASH | MPD statique et dynamique. Listes explicites, modèles hérités, numéros formatés, temps, répétitions et fenêtre glissante. Audio séparé à 64 kbit/s et vidéo passant de 160 à 500 kbit/s. Test du plafond et du repli. | Une période à origine zéro. Le direct suit des numéros et une chronologie explicitement publiés. Pas de calcul de disponibilité à partir de l’horloge UTC, de changements de période, de SegmentBase, de plages, de DRM ou de faible latence. Premier groupe compatible retenu. |
| MP4 fragmenté | Fichiers autonomes, HLS avec EXT-X-MAP, DASH, AVC, HEVC, AAC-LC et un témoin CMAF. Index des fragments, temps de décodage tfdt et décalages de composition trun. Les départs à 5 145 ms laissent 21 images et 41 040 échantillons par canal. Le second flash et le son surviennent à 255 ms de la nouvelle origine. | Une description par piste, éditions simples, fragments complets avec tfdt et mdat associé, index en mémoire limité à deux millions d’échantillons et métadonnées de 32 Mio par boîte. Pas de fichier hybride, de chiffrement ni de validation générale CMAF. |
| Direct prolongé | Publication locale évolutive, lectures audio et vidéo concurrentes et vérification de chaque PTS vidéo. Les relevés ci-dessous distinguent la cadence réelle et l’accélération. | Fichiers synthétiques et fenêtres locales. Internet, TLS réel, variation de latence, dérive physique et abonnement non testés. |

Les [16 nouveaux tests d’intégration](tests/segments.rs) détaillent ces contrôles. Les essais négatifs couvrent aussi les indices de piste invalides, les sorties de dossier, les durées nulles, les répétitions excessives, les manifestes protégés et les décalages d’échantillon hors de la zone média.

## Endurance du direct

Mesures produites par [le banc Rust](examples/direct.rs). La publication commence avec un premier lot disponible. Le temps écoulé jusqu’à la fin du décodage peut donc être inférieur à la durée du média. Les essais réemploient des motifs de quatre secondes en HLS et six secondes en DASH. La vidéo est décodée sans fenêtre et l’audio sans périphérique.

| Essai | Durée du média | Durée mesurée | Images | Échantillons par canal | Paires flash-son |
|---|---:|---:|---:|---:|---:|
| HLS, 1 segment par seconde | 604 s | 603,107 s | 15 100 | 28 992 000 | 302 |
| HLS, 120 segments par seconde | 2 h | 59,931 s | 180 000 | 345 600 000 | 3 600 |
| DASH, 24 segments par seconde | 1 h | 149,715 s | 90 000 | 172 800 000 | 1 200 |

Le premier passage réel comptait 512 échantillons de remplissage AAC en trop. Dès réception de la fin de liste, la durée finale est maintenant appliquée à la coupe audio. La répétition à cadence réelle a retrouvé la longueur exacte. Les trois essais corrigés atteignent la fin de liste et trouvent un écart maximal nul entre les marqueurs décodés, sur ces signaux discrets. Cela ne donne pas une latence physique de zéro.

Le cache contenait huit segments à la fin de chaque essai. Les maxima de mémoire résidente du processus étaient respectivement de 15,6 Mio, 66,8 Mio et 33,0 Mio. Le cache des données est borné, mais les descriptions de segments et les décisions sont conservées jusqu’à 100 000 segments. Le rapport final consomme aussi de la mémoire. L’endurance illimitée reste ouverte. Le second passage à cadence réelle a eu lieu après la correction de fin de piste, avant les derniers ajouts de récupération et de listes explicites. Les essais accélérés utilisent le moteur final.

## Comparaisons externes

- Le [banc libVLC 3.0.24](mesures/temoin-vlc-03.tsv) a atteint la fin des deux programmes TS, des quatre fichiers fragmentés, de la liste HLS et du MPD. Les callbacks audio du témoin détectent deux impulsions dans chaque cas. Pour DASH, les trois essais fournissent un seul flash vidéo au callback, contre les deux attendus dans les images décodées par Sillage. Les sept autres cas fournissent deux flashs dans les deux lecteurs. L’origine de cet écart DASH reste à isoler.
- Les compteurs internes de libVLC, ses rappels vidéo en RV32 à 320 × 192 et ses rappels audio en PCM 48 kHz ne sont pas directement comparables aux images et échantillons natifs livrés par Sillage. Les totaux diffèrent. On ne déduit ni parité parfaite ni avantage de performance de ce relevé. Aucune des 316 fonctions C de libVLC n’est déclarée compatible par cette comparaison.
- Le [contrôle RGB sur huit cas à qualité fixe](mesures/segments-03.json) donne la même taille et le même CRC32 que FFmpeg 9.0. Pour DASH, la référence décode l’initialisation et les six fragments de la représentation basse. La neuvième entrée consigne la sélection adaptative du lecteur. Sur les [17 médias du banc précédent](mesures/reference-03.json), les dix vidéos monochromes concordent. L’écart maximal sur la mire couleur est toujours de 1 sur 255. Les six fichiers audio seuls ne font pas l’objet d’une comparaison PCM à FFmpeg.

## Fenêtre du Mac

Les [sept lectures](mesures/restitution-03.txt) ont soumis 821 images sans saut ni sous-alimentation audio signalée. Le retard maximal observé est de 22,407 ms sur le programme 101. Ces essais utilisent l’écran intégré du MacBook Air et la sourdine de l’application. Les raccourcis sont couverts par des tests de logique, sans saisie manuelle. Aucune TV ni cible de production utilisée. Le HEVC reste logiciel. Le port ne crée aucune capacité matérielle HEVC sur A8.

## Reproduction

```sh
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
cargo test --locked --release --no-default-features
cargo build --locked --release
cargo build --locked --release --example direct
target/release/examples/direct 604 1 hls
target/release/examples/direct 7200 120 hls
target/release/examples/direct 3600 24 dash
python3 tools/comparer.py /chemin/ffmpeg
python3 tools/comparer-segments.py /chemin/ffmpeg
sh tools/temoin-vlc.sh /chemin/VLC.app
sh tools/restitution-segments.sh
```

Le dernier script ouvre des fenêtres locales en sourdine. La comparaison libVLC requiert une distribution Mac externe avec ses en-têtes et bibliothèques. Le relevé inclut deux répétitions supplémentaires du MPD. Les médias se recréent dans un dossier vide avec `python3 tools/segments.py /chemin/ffmpeg /chemin/dossier-vide` à partir du dépôt. La construction du lecteur et ses tests Rust n’emploient aucune de ces deux références externes.

Dans le ZIP décompressé, vérifier le binaire avec `shasum -a 256 -c mesures/mac-arm64.sha256`. Voir les [attributions et dépendances](TIERS.md), le [plan](parite/PLAN.md) et les [69 correspondances partielles parmi 8 484 repères](mesures/inventaire-03.txt). Ces repères se recouvrent et leur proportion ne mesure pas l’avancement global.
