# Sillage 0.14.0 · validation du 29 décembre 2026

**Sillage 0.14 consomme moins de CPU que libVLC 3.0.24 sur les douze passages en mémoire et les douze passages avec fenêtre et son.** Les deux lecteurs décodent par logiciel sur le même MacBook Air M5. Les quatre mires synthétiques durent huit secondes chacune à 25 images par seconde. Chaque mode compte trois passages par mire, hors chauffe.

Les 14 retards d’au moins une image observés en mémoire sur la 0.13 ne réapparaissent pas dans la série finale. La préparation initiale plus longue décale la première image de 8 à 21 ms selon les médianes par mire. Le contrôle du décodage HEVC à un fil donne un gain de 6,52 % en 720p et de 5,29 % en 1080p face à la 0.13. Les résultats des séries précédentes et les variations de charge figurent plus bas.

| Résultat des douze duels par mode | Mémoire RV32 | Fenêtre et son |
|---|---:|---:|
| CPU stabilisé inférieur | 12/12 | 12/12 |
| CPU total inférieur | 12/12 | 12/12 |
| Médianes de CPU stabilisé gagnées | 4/4 | 4/4 |
| Présentations Sillage | 2 400/2 400 | 2 400/2 400 |
| Images en retard d’au moins 40 ms | 0 | 0 |
| Plus grand retard constaté | 15,912 ms | 1,813 ms |

[Validation 0.13](VALIDATION-13.md) · [Exécutables et profils](mesures/provenance-14.json) · [Empreintes des pixels et des dates](mesures/pixels-14.json) · [Dépendances et licences](TIERS.md)

Chaque duel oppose les deux lecteurs sur une même mire au même numéro de tour. Les chiffres ci-dessous sont des secondes CPU. Un écart négatif des médianes favorise Sillage. Le CPU stabilisé vient de deux relevés de `ps` au centième de seconde. Un écart de cet ordre est fragile. Le CPU total, relevé avec `wait4`, inclut l’initialisation et la fermeture du lecteur et des greffons.

## Mémoire RV32

[48 lectures](mesures/perf-14.jsonl) · [Contrôle des images, du CPU et de la mémoire](mesures/bilan-14.md)

| Mire | Sillage, trois essais | libVLC, trois essais | Gains | Écart des médianes | Total médian Sillage / libVLC |
|---|---:|---:|---:|---:|---:|
| H.264 720p | 0,44 / 0,44 / 0,42 | 0,97 / 0,88 / 0,97 | 3/3 | -54,6 % | 0,524 / 2,279 |
| H.265 720p | 0,24 / 0,24 / 0,24 | 0,29 / 0,29 / 0,30 | 3/3 | -17,2 % | 0,290 / 1,608 |
| H.264 1080p | 0,48 / 0,48 / 0,48 | 0,52 / 0,53 / 0,51 | 3/3 | -7,7 % | 0,579 / 1,928 |
| H.265 1080p | 0,58 / 0,54 / 1,13 | 0,69 / 0,97 / 1,18 | 3/3 | -40,2 % | 0,698 / 3,024 |

Le banc mesure de la présentation 10 à la présentation 185 et vérifie une cadence comprise entre 24 et 26 images par seconde. Une chauffe accélérée par lecteur précède trois rotations à vitesse normale entre la 0.13, la 0.14 et libVLC. Charge moyenne sur une minute au départ des lectures mesurées de 2,19 à 11,56. Le rappel de libVLC a été observé de 199 à 200 fois par lecture. Le nombre d’images Sillage en retard d’au moins 40 ms passe de 14 dans la dernière série de la version 0.13 à 0 dans cette série.

Les sorties locales qui réutilisent les images préparent jusqu’à sept images avant le premier rappel. Une fois la première décodée, le fil contrôle un délai de 150 ms après chaque image. Une opération de décodage déjà en cours peut dépasser ce délai. La remise d’un lot reste bornée par le budget de 32 Mio, sauf image individuelle plus grande. Un lot supplémentaire peut être en préparation. Le direct et la sortie par images possédées gardent leur démarrage immédiat. La cadence, les dates de référence et les seuils du banc restent identiques. Dans la dernière version, le lecteur sans fenêtre et le rappel de présentation du banc utilisent `wait_for_presentation`. Sur macOS, cette fonction attend une échéance Mach sans boucle active et revient à l’attente standard en cas d’interruption. Le temps est toujours relevé avec `Instant` avant et après l’attente. En cas de retard, le banc indique séparément ceux déjà présents à l’entrée du rappel. Aucune image tardive n’est retirée du compte.

### Évolution face au témoin 0.13 de cette série

| Mire | Écart CPU stabilisé | Première image 0.13 en ms | Première image 0.14 en ms | Pic médian 0.14 en Mio |
|---|---:|---:|---:|---:|
| H.264 720p | -2,2 % | 8,3 | 29,6 | 69,7 |
| H.265 720p | -4,0 % | 8,7 | 16,9 | 61,2 |
| H.264 1080p | -5,9 % | 18,1 | 33,5 | 99,5 |
| H.265 1080p | -7,9 % | 19,8 | 37,6 | 132,3 |

## Fenêtre et son

[32 lectures](mesures/fenetre-14.jsonl) · [Contrôles par duel](mesures/bilan-av-14.md) · [MP4 sonorisés](mesures/mires-av-12.json)

| Mire | Sillage, trois essais | libVLC, trois essais | Gains | Écart des médianes | Total médian Sillage / libVLC |
|---|---:|---:|---:|---:|---:|
| H.264 720p | 0,23 / 0,52 / 0,51 | 1,10 / 1,11 / 0,76 | 3/3 | -53,6 % | 0,726 / 2,557 |
| H.265 720p | 0,63 / 0,62 / 0,63 | 1,23 / 1,23 / 1,21 | 3/3 | -48,8 % | 0,871 / 2,718 |
| H.264 1080p | 0,86 / 0,83 / 0,59 | 2,00 / 1,33 / 1,98 | 3/3 | -58,1 % | 1,176 / 3,606 |
| H.265 1080p | 1,01 / 1,05 / 1,03 | 2,26 / 2,12 / 2,21 | 3/3 | -53,4 % | 1,394 / 3,868 |

Après une lecture de chauffe par lecteur et par mire, le banc alterne les deux lecteurs sur l’écran Retina interne et les haut-parleurs intégrés. Les pistes vidéo sont remultiplexées sans réencodage avec un signal AAC stéréo de 375 Hz à faible niveau. La fenêtre de mesure va de 0,6 à 7,4 s après le signal de départ. Le plus grand écart sur les bornes ou la durée atteint 26,23 ms pour une tolérance de 50 ms. La charge au départ varie de 2,96 à 4,32.

Sillage a dessiné 2 400 images, toutes sur surface partagée, et remis 4 608 000 trames stéréo à 48 kHz. Il ne signale aucune image sautée, aucune sous-alimentation audio et aucune perte d’horodatage audio. La [relecture des surfaces](mesures/surfaces-14.txt) contrôle séparément les 800 images sur trois surfaces en rotation. Ces vérifications portent sur les données remises au système.

Le témoin externe utilise la vue AppKit et l’audio de libVLC. Son compteur de présentation indique de 167 à 167 images pour des positions finales de 7839 à 7989 ms. Le banc vérifie aussi la visibilité, les tampons audio joués et les pertes déclarées. Ces compteurs ne certifient pas l’affichage physique des 200 images de libVLC.

## Décodage à un seul fil

[144 lectures](mesures/decodeurs-14.jsonl) · [Contrôle des médianes](mesures/bilan-codec-14.md) · [Changements dans les codecs](codecs/ORIGINES.md)

| Mire | 0.12 (s) | 0.13 (s) | 0.14 (s) | Écart face à 0.12 | Écart face à 0.13 | CRC32 YUV |
|---|---:|---:|---:|---:|---:|---|
| H.264 720p | 0.24012 | 0.23954 | 0.22566 | -6.02 % | -5.79 % | 090dfea7 |
| H.264 1080p | 0.53620 | 0.53686 | 0.50376 | -6.05 % | -6.16 % | 3994242e |
| H.265 720p | 0.26366 | 0.26177 | 0.24469 | -7.19 % | -6.52 % | 3975daf9 |
| H.265 1080p | 0.58188 | 0.57464 | 0.54423 | -6.47 % | -5.29 % | de6be7cb |

Chaque résultat est la médiane de douze décodages complets. Les six ordres possibles sont équilibrés. Les bibliothèques liées aux trois lecteurs M5 sont testées directement sur les flux élémentaires. Avant chaque série, la sortie YUV des 200 images est vérifiée contre la référence FFmpeg. Les mesures excluent l’horloge, la conversion et le calcul des empreintes. La charge au départ va de 3,16 à 4,18.

[Vérification octet par octet](mesures/plans-14.jsonl) hors chronométrage. Sur les quatre flux du banc et quatre autres flux fixes ou animés à tranches multiples, le décodeur de référence et les bibliothèques M5 ont produit les mêmes 1 088 images en YUV 4:2:0 à huit bits. Les plans et la longueur totale sont contrôlés, y compris les dernières images réordonnées.

## Charge concurrente en HEVC 1080p

Le [test sous charge](mesures/charge-14.jsonl) alterne deux passages par version sur la mire à l’origine des 14 retards. Dix décodages HEVC indépendants à un fil tournent simultanément sur le même Mac à dix cœurs. Chaque tâche termine au moins un flux de 200 images pendant chacun des quatre passages. Les nombres de flux de fond ci-dessous additionnent les dix tâches. La commande figure dans `tools/residus/README.md`.

| Ordre | Version | Flux de fond terminés | Cadence (i/s) | Retards ≥ 40 ms sur 200 | Retard maximal (ms) |
|---:|---|---:|---:|---:|---:|
| 1 | 0.13 | 60 | 25,006 | 0 | 10,271 |
| 2 | 0.14 | 60 | 24,990 | 0 | 10,017 |
| 3 | 0.14 | 60 | 25,033 | 0 | 11,614 |
| 4 | 0.13 | 60 | 25,027 | 0 | 10,620 |

Ce contrôle supplémentaire reste séparé des duels contre libVLC. Au premier passage HEVC 1080p de la série 0.13 historique, la charge moyenne sur une minute au démarrage était de 12,79. Dans la série principale 0.14, elle était de 3,01 pour ce passage. Les processus concurrents et les conditions thermiques de la première série ne sont pas reproductibles à l’identique.

Les deux versions respectent les échéances dans ce test. Il ne reproduit donc pas à lui seul l’incident de la 0.13 et ne permet pas de quantifier quelle part de la baisse des retards vient du code.

### Effet de la réserve au démarrage

Le [test de pause du décodeur](mesures/reserve-14.jsonl) isole la taille du premier lot dans une copie instrumentée du code 0.14 arm64. Après la première remise, le fil de décodage attend 200 ms. L’affichage continue à vitesse normale. Sur la mire HEVC 1080p, les quatre pauses mesurées durent de 205,781 à 210,031 ms.

| Images préparées au départ | Retards ≥ 40 ms par passage | Plus grand retard | Images remises |
|---|---:|---:|---:|
| 1 | 4 puis 5 | 180,751 ms | 400/400 |
| 7 | 0 puis 0 | 12,242 ms | 400/400 |

Les passages ont suivi l’ordre 7, 1, 1, 7. La réserve absorbe cette interruption au démarrage. Une interruption plus longue ou un blocage du fil d’affichage lui-même peut encore provoquer un retard. L’instrumentation de cette expérience est limitée au laboratoire.

## Essais et limites

Le [pilote en mémoire](mesures/perf-14-pa.jsonl) perd quatre duels sur quatre, sans retard de 40 ms. Il ne comprend qu’un tour par mire. La [première exploration à un fil](mesures/decodeurs-14-pilote.jsonl) ne compte que six tours par mire.

La première série complète donne [2/12 en mémoire](mesures/perf-14-essai1.jsonl) et [12/12 avec fenêtre et son](mesures/fenetre-14-essai1.jsonl). Deux égalités en mémoire sont comptées comme des échecs. Le premier passage HEVC 1080p présente une image en retard de 231,555 ms. Sur les [144 essais à un fil](mesures/decodeurs-14-essai1.jsonl), le HEVC 720p reste plus coûteux que la 0.13 de 3,25 %. La version suivante raccourcit la recherche des prédictions de mouvement en HEVC, spécialise le traitement des coefficients et des bandes et réduit les calculs des macroblocs AVC.

La deuxième série complète gagne [4/12 en mémoire](mesures/perf-14-essai2.jsonl) et [12/12 avec fenêtre et son](mesures/fenetre-14-essai2.jsonl). Une image en retard de 58,979 ms est relevée en HEVC 720p. Le [contrôle HEVC sur un fil](mesures/bilan-codec-14-essai2.md) montre un gain sur la 0.13 de 9,72 % en 720p et 6,90 % en 1080p. La troisième série utilise le traitement commun des arêtes de chrominance en AVC, la conversion conjointe de deux lignes des tuiles RGB, une seule unité de génération du code par composant Sillage et l’attente de présentation macOS.

La [troisième série en mémoire](mesures/perf-14-essai3.jsonl) gagne 5/12 avec 2 400 images, aucun retard de 40 ms et un maximum de 27,496 ms. Le CPU total et le pic mémoire médian sont plus faibles pour chaque mire. Avec [fenêtre et son](mesures/fenetre-14-essai3.jsonl), elle gagne 10/12 en CPU stabilisé. Une image AVC 720p est sautée au troisième passage. Le contraste entre les deux passages HEVC 1080p à 0,80 et 1,73 s CPU justifie une série supplémentaire. Le Mac était sur batterie lors du relevé de fin de la troisième série.

La [quatrième série en mémoire](mesures/perf-14-essai4.jsonl) utilise le même exécutable que la troisième. Elle gagne 10/12 avec quatre médianes gagnées, aucun retard et deux défaites en AVC. L’[ancien programme de mesure](mesures/ancien-14.jsonl) lié aux mêmes bibliothèques gagne quatre duels sur quatre avec un seul tour par mire, sans remplacer la série complète. Le lecteur avec fenêtre a ensuite reçu le rattrapage des réveils tardifs sur les fichiers. Lorsque deux images sont dues au même réveil, le lecteur présente la première, puis la suivante après une durée réduite. Les retards supérieurs à trois périodes, plafonnées à 120 ms au total, peuvent encore conduire à un saut. L’horloge audio continue d’avancer. Les empreintes et une comparaison binaire vérifient que l’exécutable de mesure en mémoire et les deux bibliothèques de décodage sont identiques. La décision de refaire la série en mémoire a précédé le lancement du banc et fait suite à la baisse de la charge observée sur la machine. Les seuils et l’ordre de passage sont inchangés. Les mesures de décodage isolé et les contrôles de pixels sont communs aux deux séries.

Le [quatrième essai avec fenêtre](mesures/fenetre-14-essai4.jsonl) gagne 12/12 en CPU stabilisé. Le compilateur a signalé que le profil précédent ne décrivait plus le nouveau contrôle du temps de présentation. La cinquième version testée régénère tout le profil à partir des quatre autres vidéos d’entraînement et vérifie aussi la possibilité d’omettre le filtrage des macroblocs AVC de mouvement uniforme dont tous les bords ont une force nulle.

La [cinquième série avec fenêtre et son](mesures/fenetre-14-essai5.jsonl) gagne 11/12. Au premier passage AVC 1080p, Sillage consomme 0,85 s CPU et libVLC 0,78 s. La correction suivante concerne uniquement `src/desktop.rs`, dans le programme de lecture. En lecture locale, le producteur publie jusqu’à 256 trames stéréo à la fois. Le rappel audio lit un bloc sans allocation si celui-ci est complet. La voie par échantillon conserve la fin de piste, la gestion d’un manque de données et le direct. Un test contrôle les deux côtés du tampon circulaire, le mode muet, les échantillons, les positions et le dernier bloc incomplet.

Pour la version livrée, le banc mémoire est celui de la cinquième série et le banc avec fenêtre celui de la sixième. La seconde compilation reprend les mêmes bibliothèques et régénère le profil du seul programme de lecture avec les quatre médias d’entraînement. La comparaison octet par octet confirme l’identité du banc mémoire et des bibliothèques de décodage entre les deux séries. Les [empreintes](mesures/provenance-14.json) permettent de comparer `perf-zeta` à `perf-14` et les bibliothèques de la cinquième série à celles de la version 0.14. Aucun tour individuel ne provient d’une autre série.

Les séries sont conservées entières. La charge externe du Mac fluctue pendant les essais. L’avance de la préparation sur l’affichage peut aussi faire varier le nombre d’images décodées entre les deux relevés CPU. Le changement de départ a un coût visible sur la première image. Les mesures de bout en bout et les tests à un fil apportent deux vérifications complémentaires.

## Tests et périmètre

- [Lecteur avec interface](mesures/desktop-14.txt), 157 tests. [Sans interface](mesures/core-14.txt), 138 tests. Ces configurations ont des tests communs.
- [Codecs](mesures/tests-codecs-14.txt), 526 tests avec les corpus amont. [Clippy avec interface](mesures/clippy-desktop-14.txt) et [sans interface](mesures/clippy-core-14.txt).
- Les deux audits, [arm64](mesures/liaisons-14-arm64.txt) et [M5](mesures/liaisons-14.txt), recensent les services macOS liés au lecteur. Le moteur, les codecs intégrés, les commandes et la fenêtre sont en Rust. Les outils de mesure externes sont exclus du ZIP.
- La [matrice fonctionnelle](parite/ecarts.tsv) répertorie les écarts avec VLC et libVLC. Quatre mires de huit secondes sur un MacBook Air M5 ne suffisent pas à établir une supériorité générale.

## Reproduire les vérifications

Les [contre-épreuves](mesures/controles-14.txt) vérifient le rejet d’une image manquante, d’une égalité CPU, d’un changement de CRC, d’une mesure décalée ou d’une série incomplète. Les options `--exiger-12`, `--exiger-gain` et `--exiger-hevc` activent les critères stricts.

```bash
cargo fmt --check -p sillage
cargo clippy --release --locked -p sillage --all-targets --no-deps -- -D warnings
cargo clippy --release --locked -p sillage --all-targets --no-default-features --no-deps -- -D warnings
cargo test --release --locked
cargo test --release --locked --no-default-features
cargo build --release --locked --bins --examples
cargo build --release --locked --bin sillage --message-format json | target/release/examples/audit
target/release/examples/surface
target/release/examples/bilan_codec --exiger-hevc < mesures/decodeurs-14.jsonl
target/release/examples/bilan < mesures/perf-14.jsonl
target/release/examples/bilan --exiger-12 --exiger-gain < mesures/perf-14.jsonl
target/release/examples/bilan_av --exiger-12 < mesures/fenetre-14.jsonl
```

Dans le dépôt complet, `python3 tools/controles-14.py` rejoue les contre-épreuves en mémoire à partir des mesures originales. Le [protocole des codecs](codecs/ORIGINES.md) couvre les corpus supplémentaires et les tests longs. Les commandes suivantes utilisent le dépôt complet, avec les outils de laboratoire absents du ZIP. Définir les chemins absolus `ffmpeg` vers FFmpeg 9.0, `app` vers la copie vérifiée de VLC.app, `avant` vers l’exemple `perf` M5 de la version 0.13 reconstruite depuis `71044fd` avec le même script de profilage, et `d` vers un dossier vide pour les mesures. Les commandes supposent le répertoire de compilation par défaut.

```bash
mkdir "$d/mires"
python3 tools/mires-perf.py "$ffmpeg" "$d/mires"
bash tools/profiler-m5.sh "$ffmpeg" "$d/m5"
root="$app/Contents/MacOS"
clang -O2 -Wall -Wextra -Werror -I"$root/include" -L"$root/lib" -Wl,-rpath,"$root/lib" -o target/release/perf-vlc tools/perf-vlc.c -lvlc
SILLAGE_TEMOIN=Sillage13 SILLAGE_BASELINE="$avant" SILLAGE_PERF="$d/m5/perf-m5" SILLAGE_CHECK="$d/m5/sillage-m5" \
    python3 tools/comparer-perf.py "$app" "$d/mires" > "$d/passages.jsonl"
target/release/examples/bilan --exiger-12 --exiger-gain < "$d/passages.jsonl"
```

Pour reproduire le second profilage du programme de lecture, exécuter la section « Reprofiler le programme de lecture » de `tools/residus/README.md` juste après la commande de profilage M5, avant de recompiler un autre composant. Dans ce cas, passer `"$d/m5/interface/sillage-m5"` à la commande `tools/fenetre.py` ci-dessous.

Sur ce Mac, le second banc crée les quatre MP4 sonorisés. Il ouvre les deux lecteurs à tour de rôle sur l’écran Retina interne et utilise les haut-parleurs intégrés à 48 kHz. Il vérifie la configuration avant chaque ouverture. Lancer uniquement dans cet environnement, en conservant le volume du système.

```bash
bash tools/mires-av.sh "$ffmpeg" "$d/mires" "$d/son"
clang -O2 -Wall -Wextra -Werror -fobjc-arc -framework AppKit -I"$root/include" -L"$root/lib" -Wl,-rpath,"$root/lib" -o target/release/fenetre-vlc tools/fenetre-vlc.m -lvlc
python3 tools/fenetre.py "$app" "$d/son" "$d/m5/sillage-m5" > "$d/av.jsonl"
target/release/examples/bilan_av --exiger-12 < "$d/av.jsonl"
```

La relecture des surfaces se lance avec `SILLAGE_TEST_MIRES="$d/son" cargo test --release --locked --lib decoded_frames_roundtrip -- --nocapture`. Le protocole des flux élémentaires dans `tools/residus/README.md` utilise les bibliothèques Rust correspondant aux lecteurs M5. Les outils externes sont conservés dans le dépôt et exclus du paquet.
