# Lecture 4K sur Mac M5

## Résultats du 30 décembre 2026

Le [tableau comparatif](README.md) distingue les deux séries en mémoire et la série en fenêtre. Les mêmes exécutables ont servi à toutes les lectures Mac de cette campagne. Les mesures sur Apple TV restent celles de la campagne précédente.

| Série | Victoires CPU stabilisé | Victoires CPU total | Images Sillage | Retard maximal | Charge au départ des passages |
|---|---:|---:|---:|---:|---:|
| [4K sous charge](mesures/charge-19.jsonl) | 0/6 | 3/6 | 1200 | 9,129 ms | 12,17 à 32,34 |
| [Mémoire 1](mesures/perf-19.jsonl) | 2/12 | 9/12 | 2400 | 60,004 ms | 7,59 à 15,36 |
| [Fenêtre et son](mesures/fenetre-19.jsonl) | 4/12 | 12/12 | 2400 | 0,926 ms | 3,52 à 7,07 |
| [Mémoire 2](mesures/perf-19b.jsonl) | 6/12 | 11/12 | 2400 | 16,177 ms | 2,33 à 5,13 |

Le [précédent essai en fenêtre](mesures/fenetre-18.jsonl) comptait 153 sauts sur les trois passages H.264 4K. Le [nouvel essai](mesures/fenetre-19.jsonl) en compte zéro, avec 600 présentations et 600 rendus sur le même film. Le Mac était moins chargé pendant ces passages. La précédente version avait aussi [réussi trois relectures à charge plus faible](mesures/reprise-fenetre-18.jsonl). On ne peut donc pas attribuer la disparition des sauts au seul changement de code.

Sur les douze passages mesurés avec son, la sortie a reçu 384 000 trames stéréo à 48 kHz par passage, sans sous-alimentation ni horodatage perdu. Pendant la première série en mémoire, une image H.264 4K était déjà en retard avant l’attente de présentation. Le contrôle strict des douze victoires reste en échec. Les bilans détaillent [la première série en mémoire](mesures/bilan-19.md), [la seconde](mesures/bilan-19b.md) et [la fenêtre avec son](mesures/bilan-av-19.md).

## Ce que mesure le comparatif

Les [films et licences](TIERS.md), les paramètres d’encodage et les deux sondes libVLC sont ceux de la [campagne précédente](DEMARRAGE.md). Les [empreintes](mesures/provenance-19.json) identifient les exécutables et les sources mesurés. Pour chaque série principale, les quatre films de 200 images à 25 i/s sont lus une fois pour l’échauffement puis trois fois par lecteur. L’ordre alterne. Chaque duel associe le même film et le même numéro de passage. La seconde série en mémoire a été décidée avant de la lancer, une fois la charge descendue sous six. Le Mac était verrouillé lors d’un contrôle pendant cette série sans affichage. Les essais supplémentaires sous charge ne concernent que les deux films 4K. Aucun passage n’a été remplacé.

- [Mémoire 1](mesures/perf-19.jsonl) et [mémoire 2](mesures/perf-19b.jsonl) — restitution RV32 sans son. La fenêtre de mesure va du rappel 10 au rappel 185.
- [Fenêtre et son](mesures/fenetre-19.jsonl) — surface 1 920 × 1 080 et audio stéréo à 48 kHz. La fenêtre de mesure va de 0,6 à 7,4 s après le signal de lecture.
- Le CPU stabilisé mesure la différence des temps CPU du processus relevés par `ps` au centième de seconde. Un écart d’un centième ne permet pas de conclure à un gain reproductible. Le CPU total additionne les temps utilisateur et système de `wait4`, lancement et fermeture compris. Un lecteur peut gagner sur le premier critère et perdre sur le second.
- Les compteurs de VLC mesurent les rappels ou les présentations déclarées. Ils ne certifient pas que chaque image est unique. Une perte de VLC et un saut de Sillage sont comptés séparément. Pour Sillage, 40 ms de retard représentent une période entière. Aucun changement de seuil ni de règle de rattrapage.
- Les champs `load_start` et `load_end` indiquent la charge moyenne du Mac sur la dernière minute. Ces mesures sur machine partagée ne permettent pas d’attribuer tous les écarts au seul logiciel.

## Changements mesurés

Sur les fichiers locaux UHD du Mac, après le premier lot, le décodeur livre chaque image prête sans attendre la suivante. En 3 840 × 2 160, quatre images peuvent attendre dans la file. Si la préparation des quatre premières images consomme au moins 75 % de leur intervalle de présentation, la réserve initiale peut passer de 64 à 128 Mio, dans la limite de dix images et d’une échéance de 400 ms vérifiée à chaque image prête. Le premier affichage peut donc être plus tardif. Cette adaptation ne décale pas l’horloge une fois la lecture lancée.

Le décodeur H.264 progressif peut traiter jusqu’à cinq images en parallèle sur Mac. Les fils sont réveillés en fonction des lignes dont ils ont besoin. Les deux décodeurs démarrent leurs fils vidéo persistants dans la classe de service demandée par la lecture sur Mac. Le second passage de l’interpolation HEVC utilise des opérations NEON en Rust sur AArch64. [Détails des décodeurs](codecs/ORIGINES.md).

## Contrôles

Le chemin de décodage logiciel de Sillage est en Rust. Les [liaisons système](mesures/provenance-19.json) comprennent les interfaces natives de macOS. Les sondes C et Objective-C de libVLC sont des exécutables séparés. FFmpeg sert à préparer les fichiers et à vérifier les plans YUV hors chronométrage. Aucun de ces outils ne décode les images pour Sillage pendant les mesures.

Les tests ont réussi dans les deux configurations du lecteur (142 sans interface, 161 avec interface). Le corpus des décodeurs compte 271 tests H.264 et 267 tests HEVC, y compris les cas ignorés par défaut. Les 22 tests des outils tvOS et les contrôles Clippy ont aussi réussi.

Le contrôle de chaque plan [sur huit flux](mesures/pixels-19.jsonl) porte sur 1 088 images. Le banc vérifie aussi l’empreinte RGB et les dates du binaire testé avant chaque série. Le profil de compilation M5 utilise des passages distincts des deux mêmes films, à partir de 12 et 23 secondes. Voir [le script de profilage](tools/profil-films.sh) et [la fabrication des extraits](tools/filmer.sh).

Pour recalculer les résultats à partir des lectures publiées, exécuter depuis la racine du dépôt les commandes suivantes. Ajouter `--exiger-restitution` pour contrôler les images et le son, ou `--exiger-12` pour imposer aussi les douze victoires sur les deux mesures CPU.

```sh
cargo run --locked --release --example bilan -- --film --duel < mesures/perf-19.jsonl
cargo run --locked --release --example bilan -- --film --duel < mesures/perf-19b.jsonl
cargo run --locked --release --example bilan_av -- --film < mesures/fenetre-19.jsonl
```
