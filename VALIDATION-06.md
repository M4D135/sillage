# Sillage 0.6.0 · validation du 28 décembre 2026

**Les 25 images manquantes ont été récupérées sur la mire de référence.** La lecture automatique de `pat_switch.ts` produit 100 images, sans doublon ni unité vidéo rejetée. Les [mesures de la 0.5.0](mesures/bascule-avant-06.json) indiquaient 75 images et 25 PES rejetés. Une sélection explicite du 101 signale encore sa disparition.

[Résultats détaillés](mesures/bascule-06.json) · [Tests de transport](tests/tables.rs) · [Mesures des sorties](mesures/restitution-06.txt) · [Historique 0.5.0](VALIDATION-05.md)

## Ce que montre chaque mire

| Fichier | Point contrôlé | Images | CRC32 RGB attendu et obtenu | CRC32 PTS |
|---|---|---:|---|---|
| `pat_switch.ts` | Le point d’accès HEVC arrive au paquet 94, trois paquets avant le retrait du 101. L’image d’indice 25 ouvre la partie HEVC. | 100 | `404da05c` | `078d6892` |
| `rampe-switch.ts` | Une image P de l’ancien service précède une image B manquante. Les niveaux de gris distinguent chaque image du 202 à partir de l’indice 27. | 100 | `d365a670` | `078d6892` |

Les indices commencent à zéro. Les instants vont de 21 334 à 3 981 334 µs par pas de 40 000 µs. Les deux sorties audio contiennent 193 536 échantillons par canal à 48 kHz, avec la même empreinte PCM `b7ff2b96` qu’avant la bascule. Sur la première mire, la première impulsion est à 421 333 µs et le premier flash à 421 334 µs.

Le [comparateur](tools/comparer-bascule.py) utilise FFmpeg pour décoder séparément les deux services intacts. Sur les mires monochromes, il contrôle les plans YUV et applique le même arrondi de conversion en RGB. Il établit le point de raccord à partir des PTS réellement transmis avant le changement, puis compare les empreintes des images et de leurs 100 dates. Le PCM de chaque bascule est comparé à celui du même multiplex lu sans changement par Sillage.

Le retrait est injecté à chacune des PAT qui suivent la première, dans les deux sens. Les 38 positions de `multi.ts` et les 39 de `rampe.ts` donnent **154 cas réussis sur 154**, soit 15 400 images. Le [test de la rampe](tests/tables.rs) contrôle aussi chaque pixel, directement dans Rust, depuis six positions de départ dont l’instant de bascule et 666 µs après.

## Tables, pertes et domaines PCR

- Le lecteur reconstitue les sections à partir des octets de continuation et du pointeur PSI. Il contrôle les longueurs et le CRC-32/MPEG-2. Les ensembles sont séparés par PID, identifiant et version. Une table complète et courante remplace la précédente en une seule opération. Une mise à jour incomplète en fin de flux reste signalée dans `psi.pending`. Un démarrage sans table complète échoue.
- Les essais couvrent un en-tête coupé après un seul octet, des sections dans le désordre, plusieurs sections par paquet, les doublons, les compteurs 15 → 0, les versions 31 → 0, les tables futures, le CRC erroné et la perte d’une continuation. Le changement de PAT en deux sections prend effet au paquet 97. La table précédente reste active au paquet 91.
- Une PMT standard avec 400 octets de descripteurs est reconstituée sur trois paquets. L’[UIT-T H.222.0, édition 03/2017](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-H.222.0-201703-S%21%21PDF-E&lang=e&type=items) fixe à zéro les deux numéros de section d’une PMT. La lecture de PMT numérotées en plusieurs sections est une tolérance supplémentaire. Des PID PCR contradictoires ou des pistes dupliquées invalident l’ensemble.
- En mode automatique, une réserve par démultiplexeur conserve la vidéo compressée d’un seul autre programme. Elle est limitée à 8 Mio et à 8 192 unités. Une discontinuité ou une perte invalide les références concernées. Si le paquet 94 est marqué défectueux, la vidéo attend le prochain point d’accès et livre 75 images. Dans ce cas dégradé, 26 PES sont ignorés, dont une image antérieure au raccord. Aucune image n’est fabriquée.
- Les compteurs PCR sont déroulés à 27 MHz. L’horloge du voisin est ancrée à la première observation, avec sa propre origine. Les essais décalent ses PCR, PTS et DTS de +41 s ou −2 s, ajoutent une gigue PCR de ±15 ms après l’ancrage et traversent le retour du compteur. Les empreintes vidéo, PTS et PCM restent identiques. Un PID PCR dédié sans charge utile avec extension de 54 ticks est aussi testé.
- Lors d’un déplacement du PID PCR vers un domaine inconnu, un recul ou une avance supérieure à 500 ms déclenche un recalage sur le prochain DTS estimé à partir de la cadence précédente. Le test [de changement de PMT](tests/segments.rs) vérifie les deux décalages. Un recul sans rupture ni déplacement reste une erreur. La règle des 500 ms est un choix de cette version.

## Direct accéléré et restitution

Le [banc de direct](examples/direct.rs) remplace localement une liste HLS glissante. Les pistes audio et vidéo progressent en parallèle. Chaque segment du mode `bascule` contient la même transition AVC vers HEVC, suivie d’une discontinuité annoncée à la frontière suivante.

| Essai | Durée média | Segments | Images | Échantillons par canal | PCR | Paires flash et impulsion |
|---|---:|---:|---:|---:|---:|---:|
| [Avec changement de programme](mesures/direct-bascule-06.json) | 2 h | 1 800 | 180 000 | 345 600 000 | 91 800 | 3 600 |
| [HLS de contrôle](mesures/direct-hls-06.json) | 2 h | 7 200 | 180 000 | 345 600 000 | 180 000 | 3 600 |

Les deux essais ont duré respectivement 59,572 et 59,587 s réelles sur le candidat final. Dans le premier, chaque segment a livré un changement de programme et une relève PCR sans rejet de PES. L’écart maximal aux repères audio et vidéo du banc est de 0 µs sur la chronologie décodée. Le cache final conserve huit segments. Ces essais accélérés ne mesurent ni une dérive physique de deux heures ni les effets d’un réseau réel.

Sur écran intégré et sortie audio interne en sourdine, les [trois lectures](mesures/restitution-06.txt) ont présenté 100, 100 et 72 images. La dernière démarre à 1 102 ms. Aucune image sautée ni sous-alimentation audio n’a été signalée. Le retard maximal est de 2 500 µs. Le décalage entre un écran et un haut-parleur physiques n’a pas été mesuré.

## Comparaison limitée avec libVLC

Le [témoin indépendant](tools/temoin-vlc.c) utilise libVLC 3.0.24 arm64 en mémoire avec le décodage logiciel demandé. Sur cette exécution, les [rappels d’affichage](mesures/temoin-vlc-06.tsv) ont livré 98 présentations sur chacun des multiplex intacts, puis 0 et 2 sur les deux flux avec retrait du programme. Ces deux derniers essais se sont terminés avec seulement 13 312 et 33 792 échantillons par canal. Le compteur interne de décodage et les rappels d’affichage de libVLC comptent des événements différents. Ces résultats décrivent ce banc et cette configuration. Ils ne permettent pas de conclure sur l’application VLC en général. La référence de contenu provient des deux services intacts.

## Reproduire les contrôles

Depuis le dépôt, avec les dépendances Cargo disponibles localement et le chemin du binaire FFmpeg de génération dans la variable FFMPEG, exécuter les commandes suivantes.

```sh
cargo fmt --check
cargo clippy --release --locked --offline --all-targets -- -D warnings
cargo test --release --locked --offline
cargo test --release --locked --offline --no-default-features
cargo build --release --locked --offline --bins --examples
python3 tools/comparer-bascule.py "$FFMPEG"
target/release/examples/direct 7200 120 bascule
target/release/examples/direct 7200 120 hls
sh tools/restitution-transitions.sh target/release/sillage bascule
```

[103 tests avec interface](mesures/tests-06.txt) et [99 sans interface](mesures/tests-sans-interface-06.txt) ont réussi, dont 83 tests d’intégration dans chaque configuration. Aucun test ignoré. Le formatage et Clippy passent. Le [générateur](tools/bascule.py) reproduit les deux fichiers de la rampe octet pour octet avec le FFmpeg indiqué dans [TIERS.md](TIERS.md). La commande de comparaison libVLC est `SILLAGE_SOFT=1 sh tools/temoin-vlc.sh /chemin/VLC.app bascule`. Dans le ZIP décompressé, vérifier le lecteur avec `shasum -a 256 -c mesures/mac-arm64.sha256`.

## Écarts encore ouverts

Le [relevé de VLC 3.0.24](mesures/inventaire-06.txt) compte 4 382 fichiers et 8 484 repères. Les 94 correspondances partielles ne constituent pas une mesure en pourcentage. La [matrice](parite/ecarts.tsv) distingue le démultiplexeur TS de la sortie de multiplexage homonyme. Les 316 symboles de libVLC restent ouverts.

Le lecteur vise ici un multiplex clair de paquets de 188 octets, une vidéo principale par service et des horloges dont les premières observations sont proches dans le multiplex. Il ne garantit pas de bascule sans trou pour plusieurs vidéos, une réserve dépassée, un groupe d’images incomplet, une cadence très variable ou des PCR initiales éloignées. Les en-têtes PES doivent tenir dans le premier paquet. La récupération de toutes les références perdues, les changements de format AAC, les descripteurs de service avancés, le suivi de dérive prolongé et les sorties réseau restent à traiter. Les [autres objectifs de parité](parite/PLAN.md) incluent les codecs, les filtres, les disques, la conversion, les interfaces et les plateformes. Le décodage logiciel ne crée aucune capacité matérielle HEVC sur l’A8.
