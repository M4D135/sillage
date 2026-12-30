# H.264 sur l’Apple TV HD de Chambre

30 décembre 2026 · AppleTV5,3 · A8 · tvOS 26.6.1

**Sur Chambre, le réglage retenu a livré les 6 600 images H.264 1080p à 25 images/s sans perte ni retard de 40 ms.** Les trois passages courts durent huit secondes chacun et les deux passages longs durent deux minutes chacun. La version précédente livrait 581 images avec au moins 40 ms de retard sur 600. Sur les mêmes passages courts, la nouvelle en livre 600 dans l’ordre sans dépasser ce seuil. Le coût CPU reste supérieur à celui de libVLC. Le film 4K reste trop lent.

[Comparatif interactif](CHAMBRE.html) · [Relevés tvOS](mesures/tvos-avc-17.jsonl) · [Binaires avant signature et dépendances système](mesures/tvos-banc-17.json) · [Témoins historiques](CHAMBRE.md) · [Protocole](tools/tvos/README.md) · [Sources et licences des médias](TIERS.md)

## Huit secondes au premier plan sur le même appareil

Médianes de trois lectures en 1080p. En 4K, un passage par version. Le CPU cumule le temps utilisateur et système de tous les fils. La colonne centrale mesure l’intervalle entre les images 10 et 185. Le total inclut la préparation de la première image. Les débits de ce tableau portent sur le même intervalle central, y compris les attentes de présentation.

| Version | i/s | CPU central | CPU total | Première image | Retards ≥ 40 ms |
|---|---:|---:|---:|---:|---:|
| libVLC 3.0.23, 1080p | 25,32 | 5,99 s | 7,22 s | 0,53 s | non mesurés |
| Sillage initial, 1080p | 22,04 | 10,52 s | 12,39 s | 0,75 s | 581 / 600 |
| Sillage avec publication par ligne, 1080p | 25,55 | 10,10 s | 11,45 s | 0,69 s | 425 / 600 |
| Sillage avec réserve, 1080p | 25,01 | 9,20 s | 11,78 s | 1,38 s | 0 / 600 |
| Sillage avec amorçage étendu, 1080p | 25,01 | 8,88 s | 11,77 s | 1,51 s | 0 / 600 |
| **Sillage avec priorité de présentation, 1080p** | **25,00** | **8,86 s** | **11,75 s** | **1,52 s** | **0 / 600** |
| Sillage initial, 4K | 4,74 | 47,26 s | 54,64 s | 2,14 s | 197 / 200 |
| Sillage avec publication par ligne, 4K | 6,20 | 46,28 s | 53,18 s | 2,32 s | 197 / 200 |

Le [témoin libVLC logiciel](mesures/tvos-chambre-16.jsonl) et Sillage initial proviennent de la campagne précédente sur les mêmes fichiers. libVLC a rendu 200, 202 et 200 rappels en 1080p, sans preuve que chaque rappel correspond à une image distincte. En 4K, ses 142 rappels ne permettent pas de calculer un score comparable. La cadence élevée de la variante intermédiaire masque un rattrapage après des retards pouvant atteindre 891 ms.

Le réglage retenu réduit les retards au prix de **0,77 s de démarrage supplémentaire** par rapport à la version initiale et d'un pic mémoire médian passant de 75 à 138 Mio. Le gain CPU de 15,8 % entre les deux repères tombe à 5,2 % sur la lecture complète. Le CPU central dépasse celui de libVLC d’environ 48 %. Le CPU total inclut l’initialisation de libVLC, tandis que le compteur de Sillage démarre après la sélection des pistes. La comparaison des totaux entre lecteurs reste indicative. En 1080p sans attente, une lecture des 200 images prend 7,32 s, démarrage inclus, soit 27,33 images/s.

## Deux minutes sans remise à zéro

Le MP4 sans son contient quinze répétitions du même montage. Chaque flux élémentaire répété a été comparé octet par octet au flux H.264 original. Les 3 000 images passent par une seule instance du lecteur. Chaque date est contrôlée par rapport à l’origine du film, par pas de 40 ms. Les quinze relevés cumulatifs permettent de vérifier la continuité. La durée théorique de la première à la dernière image est de 119,960 s.

| Changements cumulés | Démarrage | Durée après démarrage | Retards sur 3 000 | Pire écart |
|---|---:|---:|---:|---:|
| Réserve seule | 1,41 s | 121,380 s | 31 | 1 525,54 ms |
| Maintien en activité, essai 1 | 1,84 s | 119,969 s | 0 | 12,90 ms |
| Maintien en activité, essai 2 | 2,48 s | 119,966 s | 69 | 290,23 ms |
| Amorçage étendu, essai 1 | 1,54 s | 119,967 s | 1 | 48,40 ms |
| Amorçage étendu, essai 2 | 3,27 s | 119,967 s | 0 | 15,20 ms |
| **Priorité de présentation, essai 1** | **1,94 s** | **119,963 s** | **0** | **1,22 ms** |
| **Priorité de présentation, essai 2** | **3,12 s** | **119,963 s** | **0** | **2,22 ms** |

Le maintien de l’écran actif ne suffit pas à garantir la cadence. Au deuxième essai, 68 des 69 retards surviennent dans les 200 premières images. Avec le délai étendu, la seule image tardive est la 2 890ᵉ du premier passage. Elle était prête avant son échéance et le fil de présentation s’est réveillé trop tard. Le banc tvOS demande désormais la classe interactive pour ce fil pendant la lecture cadencée visible. Le système a accepté la demande sur les cinq passages finaux.

Dans le moteur, la réserve concerne les fichiers locaux tvOS avec réutilisation des tampons en 1080p. Elle limite la préparation à 24 images ou 72 Mio, puis livre une image à la fois. Le délai initial H.264 de deux secondes court à partir de la première image décodée et se vérifie à chaque nouvelle image. Ouverture et réordonnancement s'y ajoutent. La lecture réseau ne passe pas par cette réserve.

## Ce qui a été vérifié

- Les trois modes du banc servent respectivement à contrôler les pixels et le son, à mesurer le débit maximal et à présenter selon les PTS. La présentation produit des pixels RV32 en mémoire. La TV affiche le compteur de progression. Le contrôle AAC s’effectue séparément sur les fichiers courts. Les essais ne couvrent ni la sortie HDMI du film, ni la synchronisation avec les haut-parleurs, ni un direct réseau.
- Les contrôles courts retrouvent les CRC RGB du Mac, `e739b1f4` en 1080p et `51eaedc6` en 4K. Ils retrouvent aussi les 200 PTS et les 384 000 couples stéréo à 48 kHz. Les deux passages longs contrôlent chaque PTS et la taille de chaque image. Les CRC de couleur sont exclus du chronométrage.
- Le décodeur est écrit en Rust, y compris les calculs NEON. Aucun appel à libVLC, FFmpeg ou VideoToolbox dans Sillage. L’app temporaire lie UIKit, Foundation, CoreFoundation, Security, libobjc, libiconv et libSystem. Xcode et les outils Apple assurent la compilation finale, la signature et l’exécution. FFmpeg prépare et vérifie les fichiers. Le témoin libVLC est un programme distinct. Ces mesures n’ajoutent aucun décodeur matériel à l’A8.
- Le banc a été désinstallé de Chambre et son absence vérifiée. Aucun média privé, identifiant matériel ou profil de signature n’est conservé dans le dépôt.

## Comparaison sur le Mac M5

Sur les deux films H.264, quatre paires de mesures du [décodeur à deux fils](mesures/avc-mac-17.jsonl) hors conteneur donnent les médianes suivantes. Les deux exécutions d’une paire sont alternées. Le contrôle de fidélité précède la mesure.

| Film | Temps initial → par ligne | CPU initial → par ligne |
|---|---:|---:|
| 1080p | 1,090 → 0,835 s | 1,373 → 1,340 s |
| 4K | 4,092 → 3,095 s | 5,187 → 5,115 s |

La publication par ligne permet à une image B de lire des indicateurs de mouvement avant la fin de sa référence. Elle réduit le temps écoulé de 23 à 24 % dans ce test. Les [544 images comparées à FFmpeg](mesures/plans-avc-17.jsonl) correspondent sur les 3 142 250 496 octets YUV.

En lecture cadencée, le [premier comparatif en mémoire](mesures/bilan-17.md) donne 6/12 victoires en CPU stabilisé et 12/12 en CPU total. Le [contrôle 4K à trois lecteurs](mesures/rotation-4k-17.jsonl) mesure 4,76 s de CPU stabilisé pour `7105da5`, 5,07 s avec la publication par ligne et 4,11 s pour libVLC. Les trois passages de la variante par ligne sont plus coûteux que ceux de la version précédente. Le choix de la table de mouvement est donc configurable. La restitution Mac attend la table complète. Le banc tvOS conserve le mode par ligne mesuré avant l’ajout de ce réglage Mac.

### Dernière série Mac en mémoire

[32 passages](mesures/perf-mac-17.jsonl) · [Bilan de la version retenue](mesures/bilan-mac-17.md) · [Première série](mesures/perf-17.jsonl) · [Méthode](tools/tvos/README.md)

Les deux lecteurs alternent pour chaque paire. Les échauffements accélérés sont exclus. Les chiffres ci-dessous sont les médianes de trois passages par vidéo à vitesse normale. Le témoin Mac est libVLC 3.0.24. Les durées incluent les fils du processus, en secondes CPU.

| Film | Sillage 10–185 | libVLC 10–185 | Passages gagnés 10–185 | Sillage total | libVLC total |
|---|---:|---:|---:|---:|---:|
| H.264 1080p | 1,66 | 1,59 | 1 / 3 | 1,94 | 3,19 |
| HEVC 1080p | 1,53 | 1,76 | 3 / 3 | 1,85 | 3,37 |
| H.264 4K | 4,62 | 4,09 | 0 / 3 | 5,33 | 6,44 |
| HEVC 4K | 5,54 | 4,69 | 0 / 3 | 6,36 | 7,26 |

**Sillage consomme moins de CPU sur 4 des 12 intervalles stabilisés et sur les 12 processus complets.** Il remet les 2 400 images sans retard de 40 ms. Le témoin a remis 199 rappels au deuxième passage H.264 4K. On ne peut donc pas certifier une égalité du nombre d’images sur toutes les paires. Ces scores comptent les temps mesurés.

La médiane H.264 4K redescend sous les 4,76 s de la version précédente mesurée dans la rotation à trois. Les deux séries n’ont pas la même charge machine. Sur le H.264 1080p, le lecteur Rust à un fil reste à 1,66 s tandis que le témoin passe de 1,89 à 1,59 s. Le passage de 6 à 4 victoires rappelle la variabilité de ces mesures. Aucun changement de performances ne peut être extrapolé au mode fenêtre et son, dont la dernière campagne reste celle de [Sillage 0.15](VALIDATION.md).

Le [test CABAC de Glimmer](tools/residus/README.md) et l’essai séparé de lecture des plans de référence n’ont pas été intégrés au moteur. Le premier ralentit le noyau isolé, le second donne moins de 0,4 % d’écart médian en 4K. Le dépôt conserve les résultats et les empreintes des programmes de mesure. Le paquet Mac 0.15 déjà livré reste inchangé.

## Rejouer les contrôles

Depuis le dépôt, `python3 tools/tvos/avc.py --exiger-1080` vérifie les mesures et la cadence des cinq lectures H.264 1080p retenues. L’option `--exiger-25` inclut la 4K et échoue. Pour le Mac, `cargo run --release --locked --offline --example bilan -- --film --duel --exiger-restitution < mesures/perf-mac-17.jsonl` vérifie la restitution de Sillage. L’option `--exiger-12` exige aussi les douze victoires CPU et échoue.
