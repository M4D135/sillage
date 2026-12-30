# Sillage 0.5.0 · validation du 28 décembre 2026

**90 tests réussis avec bureau, dont 71 tests d’intégration. Les 86 tests sans interface ont également réussi.** Aucun test ignoré dans ces deux exécutions. Formatage et Clippy contrôlés avec avertissements bloquants. La parité complète avec VLC et libVLC reste ouverte. La cible testée est macOS 27.2.1 arm64 avec Rust et Cargo 1.96.1. La couverture de lignes et le décalage entre écran et haut-parleurs physiques ne sont pas mesurés.

[Tests avec bureau](mesures/tests-05.txt) · [Sans interface](mesures/tests-sans-interface-05.txt) · [Tests de transition](tests/transitions.rs) · [Historique 0.4.0](VALIDATION-04.md) · [Matrice](parite/ecarts.tsv)

## Changements en cours de lecture

| Cas | Observation reproductible | Limite |
|---|---|---|
| PAT | Passage 31 → 0 → 1. La PMT du programme 101 passe de 4096 à 4100 et revient. Les empreintes vidéo et PCM restent identiques pendant le retrait et le retour du voisin. | Tables courantes à section unique, même identifiant de multiplex, au moins un service. Une version inchangée avec des routes différentes échoue. |
| Programme supprimé | En sélection automatique, le lecteur quitte le 101 pour le 202. Une sélection explicite du 101 signale la disparition et arrête la lecture. | Le passage AVC vers HEVC attend le prochain accès autonome. Sur cette mire, 25 unités sont écartées et 75 images sur 100 sont décodées. Les deux programmes d’essai partagent la même chronologie. |
| PMT | Le PID 259 est ajouté puis retiré. Sélectionné par identifiant, il restitue une impulsion à 3 621 333 µs contre un flash à 3 621 334 µs. Si le premier son est annoncé tard, le zéro est la première image. Le premier signal utile et le second flash tombent à 3,6 s et à 600 ms après un saut à 3 s. | Même configuration AAC requise. L’échange simultané de plusieurs PID sans correspondance univoque, le changement de nature audio/vidéo du même PID et la disparition de toutes les pistes reconnues sont refusés. |
| Piste audio retirée | Le choix automatique suit l’autre piste AAC si elle existe. Le choix explicite ne lit pas les paquets orphelins. Le retour après un trou conserve la durée vidéo et produit du silence dans l’intervalle. | Un retrait définitif peut terminer la piste épinglée avant la vidéo. La détection d’une première piste tardive peut parcourir tout le fichier TS local. |
| DASH glissant | La session démarre à 120 s dans le MPD. Les identifiants de groupes résistent à une inversion de leur ordre. Les fenêtres successives peuvent partager une période ou ne publier que la suivante. Revenir avant la première période conservée échoue. Un saut dans la période commune garde le bon temps. | Au plus 64 périodes et 128 groupes par MPD. Le raccord doit être contigu, à 1 ms près pour la période retirée. Pas de calcul de disponibilité UTC, SegmentBase ou faible latence. Conserver les identifiants de groupes ou un rang stable en leur absence. |
| Groupes HLS | Le choix audio suit la variante vidéo réellement lue, y compris si l’audio est lu le premier. Une impulsion à 5,2 s distingue le groupe haut du groupe bas à 5,8 s. Le plafond et la perte d’une variante provoquent le choix bas. Les séquences audio 3 et 91 et la séquence vidéo 44 avancent indépendamment. | Listes audio externes aux bornes alignées à 1 ms, même configuration AAC. Les groupes de sous-titres HLS doivent rester stables. Traduction absente ou ambiguë entre groupes et mélange interne/externe refusés. |
| Dates HLS | Avec une seconde de décalage artificiel dans les tfdt du groupe haut, le lecteur refuse l’horloge incohérente sans référence et restitue les deux impulsions attendues avec les dates de programme. Une date contradictoire échoue. | Recalage ciblé sur audio externe fMP4 à groupes variables. Il faut une date sur la vidéo initiale et sur les fragments à recaler. Pas d’interpolation générale entre horloges indépendantes ni de changement AAC vers E-AC-3. |

Les [relevés MPEG-TS](mesures/transports-05.json) incluent la sélection explicite du 259 pour la mire `add.ts`. Les [mires TS](tests/support/multiplex.rs) gardent les paquets de la mire multiprogramme et recalculent les tables et leurs CRC. Cinq fichiers livrés sont recomparés à leur générateur. Les paquets hors des routes actives sont écartés avant démultiplexage, sans décaler les positions dans le fichier. Le rapport donne les totaux et les 64 premiers changements de tables. Le test du PID 259 impose un signal audible dans les données décodées. La première version de la mire plaçait toute la piste entre deux impulsions, ce qui ne permettait pas de distinguer un décodeur muet.

## Texte fMP4 et comparaison avec libVLC

Le [générateur](tools/texte-mp4.py) produit deux pistes de texte, wvtt et stpp, avec les mêmes répliques. La première est visible de 800 à 1 400 ms. La suivante passe de 2 800 à 3 200 ms, à cheval sur deux fragments. Une troisième la recouvre à partir de 3 100 ms et se termine à 4 000 ms. Les fins sont exclues. À 25 images/s, le texte occupe 45 images sur 150, dont deux avec les deux répliques. Un saut à 3 010 ms redonne les 74 dernières images de la lecture intégrale.

Le [contrôle indépendant](mesures/transitions-05.json) vérifie que FFmpeg extrait du fichier local exactement les 360 octets wvtt et 316 octets stpp des fragments séparés. L’empreinte RGB sans texte de FFmpeg est `c2fd75cb`. Sillage retrouve cette valeur en local, en HLS et en DASH. Après incrustation, les six combinaisons donnent `ba8e96fb`. Les PTS restent identiques. La mire DASH de texte seule n’a pas d’audio. Le PCM de la mire locale et celui de la présentation HLS restent inchangés. Un autre test décale de 80 ms l’origine de composition vidéo et vérifie l’effet sur le premier sous-titre.

Le [témoin libVLC 3.0.24](tools/temoin-vlc.c) écrit en mémoire. Sur ces mires noires, il compte une image avec texte si le centre est sombre et au moins cinq pixels de la moitié basse dépassent le seuil de luminosité. La mire sans texte sert de contrôle négatif. Le nombre de rappels de présentation de libVLC et le nombre d’images décodées par Sillage sont observés à deux étapes différentes. Le test ne compare ni la typographie ni une fenêtre VLC native.

| Source et sélection libVLC | Texte / présentations, [automatique](mesures/temoin-vlc-05.tsv) | Texte / présentations, [avcodec imposé](mesures/temoin-vlc-logiciel-05.tsv) | Texte / images décodées Sillage |
|---|---:|---:|---:|
| MP4 sans texte | 0 / 144 | 0 / 150 | 0 / 150 |
| MP4 wvtt, langue fra ou piste 0 | 0 / 137 | 30 / 137 | 45 / 150 |
| MP4 stpp, langue eng ou piste 1 | 0 / 144 | 45 / 150 | 45 / 150 |
| DASH, préférence fra | 0 / 143 | 45 / 149 | 45 / 150 |
| HLS, préférence fra | 0 / 144 | 45 / 150 | 45 / 150 |

En sélection automatique, le [journal des deux pistes forcées](mesures/diagnostic-vlc-05.txt) indique VideoToolbox et une impossibilité d’incruster YUVA sur CVPN. Le décodeur de sous-titres a bien été ouvert. La cause de l’écart résiduel sur le wvtt local en mode logiciel reste ouverte. Les sept [comparaisons DASH avec FFmpeg](mesures/dash-05.json) vérifient les débits retenus, toutes les images et les flashs. Voir aussi les [autres conteneurs](mesures/segments-05.json) et le [témoin de changement de résolution](VALIDATION-04.md).

Le rendu de texte est limité au latin simple. wvtt lit les boîtes de réplique et d’absence de texte. stpp prend en charge les paragraphes TTML UTF-8, les temps de paragraphe, les retours à la ligne et le texte des spans. Les styles riches, les temps imbriqués, les images IMSC, le positionnement élaboré et les profils complets ne sont pas validés. Les pistes de texte en DASH dynamique doivent accompagner chaque période et couvrir sa durée utile. Le renouvellement des morceaux de texte au milieu d’une période incomplète reste à tester.

## Direct accéléré et affichage

Les producteurs locaux remplacent les manifestes sans serveur. Le banc multipériode associe une période de 6 s à deux lecteurs concurrents. Il inverse l’ordre des groupes et alterne 160 × 96 et 320 × 192. Il vérifie les PTS image par image, les intervalles des répliques, les impulsions et les flashs. À chaque frontière il reste deux groupes audiovisuels dans le rapport. Le cache de ces deux groupes contenait au plus 2 494 octets aux instants contrôlés. Cette mesure exclut les autres allocations du processus.

| Essai | Temps média | Images | Échantillons par canal | Paires son et image | Images avec texte | Écart maximal aux repères |
|---|---:|---:|---:|---:|---:|---:|
| [600 périodes wvtt](mesures/periodes-fr-05.json) | 1 h | 90 000 | 172 800 000 | 1 200 | 27 000 | 0 µs |
| [600 périodes stpp](mesures/periodes-en-05.json) | 1 h | 90 000 | 172 800 000 | 1 200 | 27 000 | 0 µs |
| [DASH, 3 600 segments](mesures/direct-dash-05.json) | 1 h | 90 000 | 172 800 000 | 1 200 | 0 | 0 µs |
| [HLS, 7 200 segments](mesures/direct-hls-05.json) | 2 h | 180 000 | 345 600 000 | 3 600 | 0 | 0 µs |

Les deux lectures avec texte ont duré 30,110 et 24,315 secondes réelles. Les essais à une seule variante DASH et HLS ont duré respectivement 149,498 et 59,601 secondes. Ces bancs à une seule variante par groupe ont précédé la dernière correction du choix entre plusieurs débits locaux. Un [premier essai sans texte](mesures/periodes-05.json) couvre les mêmes repères. Les relevés JSON donnent la durée réelle de chaque exécution. Le temps de média cumulé et la synchronisation au décodage ne démontrent ni une endurance en temps réel sur réseau ni une synchronisation physique des sorties.

Une [première série en fenêtre](mesures/restitution-05.txt) a présenté 824 images sur sept lectures en sourdine, sans saut ni sous-alimentation audio, pour un retard maximal signalé de 10,543 ms. La [série finale](mesures/restitution-finale-05.txt) a présenté les 824 images, sans saut ni sous-alimentation audio, avec un maximum de 7,036 ms. Le script contrôle à chaque ouverture qu’il n’y a que l’écran intégré et la sortie audio locale de référence.

Deux [échecs sans interface sous charge](mesures/avant-correction-disque-05.txt) ont mis en évidence une dépendance du choix de résolution au temps de lecture sur disque. Le débit mesuré sur un très petit fichier variait entre les exécutions. Les mêmes tests ont été conservés. Après le premier segment local, le lecteur prend la meilleure variante disponible sous le plafond. Un test impose des estimations fictives de 1 et 50 000 000 bits/s. La marge réseau de 20 % reste réservée à HTTP(S).

## Reproduire

Depuis la racine du dépôt avec les dépendances disponibles localement, exécuter les commandes suivantes. Le dernier script ouvre des fenêtres sur le Mac de référence uniquement.

```sh
cargo fmt --check
cargo clippy --locked --offline --all-targets --release -- -D warnings
cargo test --release --locked --offline
cargo test --release --locked --offline --no-default-features
cargo build --release --locked --offline
cargo run --release --locked --offline --example multiplex -- pat_move nouvelle-mire.ts
cargo run --release --locked --offline --example periodes -- 600 fr
cargo run --release --locked --offline --example periodes -- 600 en
cargo run --release --locked --offline --example direct -- 3600 24 dash
cargo run --release --locked --offline --example direct -- 7200 120 hls
python3 tools/comparer-transitions.py /chemin/ffmpeg
python3 tools/comparer-dash.py /chemin/ffmpeg
python3 tools/comparer-segments.py /chemin/ffmpeg
SILLAGE_DIAG=1 sh tools/temoin-vlc.sh /chemin/VLC.app texte
SILLAGE_DIAG=1 SILLAGE_SOFT=1 sh tools/temoin-vlc.sh /chemin/VLC.app texte
sh tools/restitution-transitions.sh
```

Le ZIP local s’utilise avec `./sillage` et se vérifie avec `shasum -a 256 -c mesures/mac-arm64.sha256`. Le binaire de développement n’est pas notarié. Les [93 correspondances partielles parmi 8 484 repères](mesures/inventaire-05.txt) se recouvrent. On ne peut pas en déduire un pourcentage de parité. Les [dépendances natives et leurs licences](TIERS.md) sont documentées. Le décodage HEVC reste logiciel. Le port ne crée aucune capacité matérielle HEVC sur l’A8.
