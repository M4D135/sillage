# Sillage 0.7.0 · validation du 28 décembre 2026

**Les 24 ordres de passage entre quatre services ont restitué 100 images sur 100.** Sur les deux mires AVC et HEVC, les 508 essais avec copie intacte ont conservé l’audio et la vidéo. Sans redondance, la lecture reprend au prochain accès décodable et signale les pertes.

[Programme de test](tests/reserves.rs) · [Mesures de bascule](mesures/reserves-07.json) · [Mesures de perte](mesures/pertes-07.json) · [Historique 0.6.0](VALIDATION-06.md)

## Programmes de secours

La mire [quatre.ts](tests/segments/quatre.ts) contient deux contenus vidéo distincts réutilisés sur quatre services. Le programme 101 porte de l’AVC, le 202 du HEVC, le 303 de l’AVC et le 404 du HEVC. Les décalages de leurs compteurs sont respectivement de 0, +41, −2 et +13 secondes. La PAT retire successivement les services actifs.

| Passage sur la mire fournie | Paquet de bascule | Premier indice affiché du nouveau service |
|---|---:|---:|
| 101 vers 404 | 201 | 27 |
| 404 vers 303 | 375 | 53 |
| 303 vers 202 | 549 | 77 |

Les indices commencent à zéro. L’image HEVC 52 arrive avant la 51. Toutes deux sont disponibles avant la deuxième bascule. Le [comparateur](tools/comparer-reserves.py) reconstruit ces limites depuis les PTS présents sur chaque PID, puis compare les empreintes des pixels avec celles des deux services intacts décodés par FFmpeg. Pour les 24 permutations, les PTS et le PCM concordent avec les références. Le test Rust vérifie aussi chaque pixel à quatre positions de départ. Le [balayage des 154 transitions à deux services](mesures/bascule-07.json) conserve les mêmes empreintes que [la version 0.6.0](mesures/bascule-06.json).

Le lecteur automatique garde la première vidéo des huit premiers services voisins éligibles par numéro. Il suit séparément leurs groupes d’images et leurs PCR. Une nouvelle PMT, un déplacement de table, une discontinuité ou une perte invalident la réserve concernée. La sélection explicite d’un service désactive les réserves. Dans [dix.ts](tests/segments/dix.ts), le neuvième voisin reste sélectionnable avec `--program 1010`.

La charge vidéo compressée en attente, paramètres mémorisés compris, est plafonnée à 16 Mio par démultiplexeur. La part égale par voisin est limitée à 8 Mio et à 8 192 unités. Une saturation écarte le groupe devenu inutilisable. Le [test de saturation](src/ts/standby.rs) remplit les huit réserves à moins de 184 octets chacune de leur part. Dépasser la huitième ne fait perdre aucune des sept autres. Ce compteur exclut les capacités libres des allocations, les structures de gestion et la mémoire de décodage. Une lecture audio et vidéo utilise deux démultiplexeurs.

## Perte d’une référence vidéo

Avec `--recover`, la recherche d’un paquet de remplacement est limitée à 32 paquets de transport, au prochain paquet du même PID et à la prochaine PAT ou PMT connue. Le lecteur compare l’en-tête et le compteur de continuité. Pour un début PES il exige aussi des dates PTS, DTS et PCR concordantes. Il peut remettre dans l’ordre deux paquets voisins du même PID. Il ne substitue jamais le contenu d’un programme indépendant.

| Cas | Observation |
|---|---|
| Copie intacte avant ou après le paquet marqué défectueux | [508 positions et ordres](mesures/pertes-07.json), dont 16 cas de début d’accès. Une seule injection, aucune rupture résiduelle et aucune perte de PES. |
| Paquet HEVC défectueux puis copie au voisinage de la bascule | [100 images](tests/segments/acces-double.ts), mêmes PTS et PCM que la référence. |
| Même défaut, aucune copie | [75 images](tests/segments/acces-perdu.ts). Écart de 1,040 s entre les deux images de part et d’autre du trou, audio conservé. |
| Perte en plein accès AVC | Unité incomplète rejetée. La première image rendue est à 1 021 334 µs. |
| Perte de la deuxième référence active et paramètres non répétés à la suivante | Réutilisation des paramètres complets de la même piste. En AVC, 75 images. En HEVC, 73 images, car les images 24 et 23 sont transportées après la référence perdue et sont écartées. |
| Perte sur la réserve HEVC puis bascule et référence sans paramètres | Le test reproduisait 50 images avant correction. La reprise en livre 75 avec les mêmes pixels et les mêmes dates que lorsque les paramètres sont répétés. |
| Perte sur le service 202, deux autres changements, accès sans paramètres avant sa sélection | Les quatre services rendent ensemble 100 images. Une coupure locale juste avant cet accès invalide les anciens paramètres, même si le service 404 utilise aussi HEVC. |
| Suppression physique du dernier point d’accès | Les pistes non rétablies figurent dans `recovery.unrecovered_pids`. L’audio valide et la vidéo encore décodable sont conservés en récupération. |

Le [banc combiné](tools/comparer-reserves.py) injecte aussi des défauts au cours des 24 permutations de services. Il couvre 192 lectures avec un début d’accès défectueux sur la piste active, 432 sur les pistes en réserve et 48 lectures avec les 13 débuts d’accès touchés dans le même multiplex. Les deux ordres d’arrivée de la copie sont exercés. Dans les 672 lectures, les 1 248 paquets sont réparés avec les mêmes empreintes audio et vidéo que les témoins intacts. Ces lectures complètent les 508 essais sur des TS à un seul programme.

Les [paramètres Annex B](src/ts/access.rs) sont limités à 64 Kio pour chaque piste vidéo suivie. Un changement de configuration invalide les paramètres précédents. Le lecteur ne fabrique aucune référence manquante. Les copies entre chemins réseau indépendants, la correction par parité et les pertes en rafale dépassant la fenêtre restent ouvertes.

## Durée et synchronisation

Les listes HLS glissantes sont remplacées localement sans serveur. Chaque segment contient quatre secondes de média avec discontinuité annoncée à la frontière. Le troisième essai lit un TS continu, sans réinitialiser les horloges. Ce sont des lectures accélérées de sources synthétiques.

| Banc | Temps média | Images | PCR | Paires son et image | Écart maximal |
|---|---:|---:|---:|---:|---:|
| [Quatre services, 5 400 changements](mesures/direct-quatre-07.json) | 2 h | 180 000 | 93 600 | 3 600 | 0 µs |
| [1 800 copies réparées](mesures/direct-copie-07.json) | 2 h | 180 000 | 91 800 | 3 600 | 0 µs |
| [Une chronologie continue](mesures/continu-07.json) | 4 h | 360 000 | 187 200 | 7 200 | 1 µs |

Les deux bancs HLS ont duré 90,071 et 90,730 s réelles. Chaque lecture a livré 345 600 000 échantillons par canal. Le second repère du banc à quatre services est le niveau de gris de l’image 90. Le compteur `flashes` inclut ce repère. Dans le TS de quatre heures, les PTS, DTS, PCR et compteurs de continuité ont été prolongés sur la même échelle. Il contient 691 201 536 échantillons par canal, dont 1 536 de fin AAC. Le banc TS a duré 43,863 s réelles. Le compteur PCR est passé par zéro une fois. Le temps de réception synthétique injecte +25 ppm, soit 359,989 ms d’avance cumulée. La pente médiane mesurée est de +24,99999998 ppm. La lecture évalue l’alignement sur la chronologie décodée, sans mesurer la latence physique des sorties.

## Horloge PCR contre réception

Le [moniteur Rust](src/ts/pcr.rs) suit un PID. La référence vient d’un fichier d’arrivées ou de l’horloge monotone à la lecture du paquet complet sur l’entrée standard. Les paquets abîmés et les répétitions identiques du PID sont écartés. Une discontinuité annule les estimations. Une date de réception décroissante ou un recul PCR non signalé provoque une erreur.

- `drift_ppm` est la pente brute de l’avance du compteur émetteur par rapport au temps reçu. `recent_ppm` suit une fenêtre de 60 à 120 s.
- `low_delay_ppm` ne conserve que l’arrivée présentant le plus d’avance par seconde PCR terminée. Les deux régressions globales donnent aussi des durées corrigées.
- `robust_ppm` calcule la médiane des pentes par paires sur les quatre dernières minutes de ces observations. Les instants égaux sont ignorés par paire. La [régression de test](tests/pcr.rs) impose 120 ms de retard sur les 20 dernières secondes d’une séquence de deux minutes. L’estimation reste à +100 ppm, puis converge à −100 ppm quand la vitesse change et que les anciens points expirent.
- `envelope_ppm` compare les points du premier tiers de la fenêtre aux points du dernier tiers. Pour chaque départ, on retient la pente maximale vers les arrivées du dernier tiers, puis le minimum entre ces pentes maximales. Un retard au départ tend à surestimer la pente et un retard à l’arrivée tend à la sous-estimer. La méthode suppose une vitesse stable et au moins un court délai comparable dans chacun des deux tiers. Elle peut se tromper si la latence minimale change, si le débit est irrégulier à la source ou si les horodatages contiennent des valeurs aberrantes trop précoces. La méthode `receiver_duration` sert à convertir un intervalle PCR local, après stabilisation.

Le [banc accéléré de 28 heures](mesures/derive-28h-07.jsonl) traite 2 520 001 observations pour chacune des quatre vitesses avec une gigue alternée de ±5 ms. Il franchit deux retours de compteur par vitesse. Les erreurs des pentes globales et de la médiane sont inférieures à 0,000001 ppm sur ces signaux réguliers.

### Deux minutes sur l’entrée standard

Le [producteur](tools/arrivees.py) injecte +100 ppm dans 3 001 paquets. En relecture horodatée, la mesure vaut +100 ppm. Avec un tube, le lecteur dépend aussi de la file du système et du réveil des deux processus. Les seuils de contrôle sont conservés à 35 ppm d’erreur pour la pente brute et la médiane.

| Essai | Pente brute (ppm) | Moindre retard (ppm) | Médiane (ppm) |
|---|---:|---:|---:|
| [Première mesure](mesures/tube-initial-07.jsonl) | +120,08 | indisponible | indisponible |
| [Mac sous charge](mesures/tube-charge-07.jsonl) | −571,50 | +58,87 | indisponible |
| [Avec médiane sous charge](mesures/tube-mediane-07.jsonl) | +201,63 | +104,96 | +101,52 |
| [Sans autre banc Sillage, binaire sans interface](mesures/tube-seul-07.jsonl) | +41,96 | +91,40 | +95,31 |

La pente brute dépasse la tolérance dans trois essais sur quatre. Les deux essais incluant la médiane respectent la tolérance pour cette mesure. Ce contrôle reste actif dans le script. Une latence minimale qui change durablement peut aussi biaiser la médiane. Le moniteur ne distingue pas dans tous les cas une variation de transport d’une dérive d’horloge.

### Quatre minutes à cadence réelle

Le [générateur Rust](examples/derive.rs) se réveille toutes les 40 ms en visant des échéances absolues. Les quatre séries partagent le même instant de réception monotone sur le Mac. Chacune comporte 6 001 observations et un retour de compteur. Le seuil d’erreur est de 25 ppm pour la pente brute et la médiane.

| Vitesse injectée (ppm) | Pente brute (ppm) | Moindre retard (ppm) | Médiane (ppm) |
|---:|---:|---:|---:|
| −35 | −14,008 | −33,970 | −34,626 |
| 0 | +20,993 | +1,117 | +0,398 |
| +25 | +45,993 | +26,117 | +25,398 |
| +100 | +120,995 | +101,115 | +100,398 |

Les [quatre mesures](mesures/derive-reel-07.jsonl) respectent les deux seuils. L’erreur maximale de la médiane vaut 0,398 ppm. Une [mesure antérieure](mesures/derive-initial-07.jsonl) donnait 0,136 ppm d’erreur brute. Un [autre essai sous charge](mesures/derive-charge-07.jsonl) s’était arrêté au premier échec avec −153,315 ppm mesurés pour −35 ppm injectés. Le banc actuel affiche les quatre résultats avant de renvoyer son statut.

### Cinq minutes en temps réel avec audio et vidéo

Le [banc TS local](tools/direct-pcr.py) a envoyé 15 675 paquets de 188 octets au moniteur par un tube anonyme. La source contient une piste AVC et une piste AAC. Les paquets sont groupés aux échéances PCR. La référence synthétique avance de +25 ppm. Le générateur horodate l’émission juste avant l’écriture et le destinataire horodate la réception après lecture d’un paquet complet.

| Mesure (ppm) | Pente brute | Moindre retard | Médiane |
|---|---:|---:|---:|
| Échéances théoriques | +25,000 | +25,000 | +25,000 |
| Émission effective | −108,043 | +4,768 | +14,444 |
| Réception effective | −228,172 | −14,950 | +1,959 |

Sur les [mesures complètes](mesures/direct-pcr-07.json), le récepteur a compté 3 900 PCR, 1 retour de compteur, 0 paquet signalé défectueux et 0 discontinuité. On vérifie séparément une erreur maximale de 25 ppm pour la pente brute et pour la médiane, à l’émission et à la réception. Les deux pentes brutes dépassent le seuil final. Les deux médianes le respectent sur le dernier relevé, avec une erreur de 23,04 ppm en réception. À 280 s, l’erreur de la médiane de réception atteint 39,4 ppm. Le décodage des mêmes octets sauvegardés par la source, après émission, donne 7 500 images et 14 401 536 échantillons par canal. L’écart maximal entre repères décodés est de 1 µs. Seul le transport et son suivi PCR sont cadencés en temps réel pendant ces cinq minutes.

![Écart des estimations PCR au cours des cinq minutes](mesures/courbes-pcr-07.svg)

### Second passage enregistré et rejoué

Le [second passage en direct](mesures/direct-releve-07.json) conserve un [instant monotone pour chacun des 15 675 paquets](mesures/arrivees-07.txt). La source et le destinataire passent les quatre contrôles finaux de pente brute et médiane. Les 3 900 PCR sont présentes. Le décodage de contrôle retrouve les 7 500 images et les 150 paires de repères avec 1 µs d’écart maximal.

| Vitesse attendue de +25 ppm | Pente brute (ppm) | Moindre retard (ppm) | Médiane (ppm) | Enveloppe (ppm) |
|---|---:|---:|---:|---:|
| Émission | +20,899 | +22,971 | +24,694 | non calculée |
| Réception | +19,962 | +23,360 | +24,903 | +24,979 |

Le [contrôle de relecture](tools/rejouer-pcr.py) régénère le TS et compare chaque champ des 30 relevés en utilisant exactement les mêmes dates de réception. Toutes les valeurs publiées en direct concordent. La colonne supplémentaire de l’enveloppe est calculée lors de cette [relecture](mesures/relecture-pcr-07.json). Sur les 24 points disponibles après stabilisation, l’enveloppe s’étend de +24,741 à +28,209 ppm, soit une erreur maximale de 3,21 ppm. Le premier passage ne conservait pas les dates individuelles et ne permet pas de calculer cette valeur a posteriori.

![Comparaison des trois estimations sur les mêmes dates enregistrées](mesures/courbes-relecture-07.svg)

### Vingt-quatre heures simulées avec changement de vitesse

Le [scénario variable](mesures/derive-variable-07.json) fait avancer une même PCR pendant quatre phases de six heures, sans réinitialisation. La source omet un paquet sur dix et des rafales de deux secondes toutes les deux minutes. Le récepteur subit une gigue de 0 à 4 ms et 120 ms de retard supplémentaire pendant vingt secondes toutes les cinq minutes. Le test omet 248 400 paquets et conserve 1 911 601 observations.

| Phase (ppm) | Médiane à 1 min | À 2 min | À 3 min | À 4 min |
|---:|---:|---:|---:|---:|
| +100 | indisponible | +100 | +100 | +100 |
| −35 | +98,44 | +33,78 | −35 | −35 |
| +25 | −35 | −4,73 | +25 | +25 |
| 0 | +25 | +12,90 | 0 | 0 |

Les 1 428 contrôles à la minute, à partir de la quatrième minute de chaque phase, respectent une tolérance de 1 ppm. L’estimateur lisse les changements rapides. La dernière fenêtre brute récente indique −834,43 ppm sous l’effet de la file retardée alors que la dernière médiane indique 0 ppm. Les valeurs de temps corrigées sont des diagnostics. Aucun asservissement de la carte son à la PCR n’est activé.

## Restitution locale et tests

Le [premier essai en sourdine](mesures/restitution-07.txt) a rendu deux fois 100 images, avec un retard maximal de 38 318 µs. La vérification des sorties a interrompu le banc avant la troisième mire. Lors du [passage complet sur le Mac](mesures/restitution-suite-07.txt), les trois lectures ont rendu 100, 100 et 75 images. Le retard maximal indiqué par le lecteur est de 2 251 µs, sans saut à l’affichage ni manque de données audio. Les 25 images absentes de la dernière mire étaient déjà perdues au niveau du transport. Aucun écran de télévision n’a été utilisé.

Le formatage et Clippy passent avec les avertissements traités en erreurs. Les [123 tests avec interface](mesures/tests-07.txt) et les [119 tests sans interface](mesures/tests-sans-interface-07.txt) réussissent sans exclusion. Les deux configurations partagent 101 tests d’intégration.

## Reproduire les mesures

Depuis le dépôt sur macOS arm64, utiliser les dépendances verrouillées. L’option `--offline` suppose que le cache Cargo est disponible. Les comparaisons de pixels demandent un chemin absolu vers FFmpeg dans la variable `FFMPEG`. L’exécutable de référence reste externe au paquet. Les essais cadencés sont sensibles à la charge de la machine.

```sh
cargo fmt --check
cargo clippy --release --locked --offline --all-targets -- -D warnings
cargo test --release --locked --offline
cargo test --release --locked --offline --no-default-features
cargo build --release --locked --offline --bins --examples
python3 tools/comparer-reserves.py "$FFMPEG"
python3 tools/comparer-bascule.py "$FFMPEG"
python3 tools/balayage-pertes.py
target/release/examples/direct 7200 80 quatre
target/release/examples/direct 7200 80 copie
target/release/examples/continu 14400
target/release/examples/derive 100800
target/release/examples/derive 86400 variable
target/release/examples/derive 240 reel
python3 tools/rejouer-pcr.py mesures/direct-releve-07.json mesures/arrivees-07.txt
python3 tools/direct-pcr.py --arrivees nouveaux-instants.txt > mesure-sillage-pcr.json
python3 tools/courbes-pcr.py mesure-sillage-pcr.json > mesure-sillage-pcr.svg
python3 tools/arrivees.py target/release/sillage --reel
```

Le [banc de restitution](tools/restitution-transitions.sh) se lance avec `sh tools/restitution-transitions.sh target/release/sillage reserves`. Il contrôle la présence exclusive de l’écran et de la sortie audio intégrés de ce Mac avant chaque lecture. Dans le dossier du ZIP décompressé, vérifier l’[empreinte du binaire](mesures/mac-arm64.sha256) avec `shasum -a 256 -c mesures/mac-arm64.sha256`.

## Portée

Le [relevé VLC 3.0.24](mesures/inventaire-07.txt) compte 4 382 fichiers, 8 484 repères et 96 correspondances partielles. Les catégories se recouvrent. Les 316 symboles de libVLC restent à implémenter et à vérifier. Le [plan de parité](parite/PLAN.md) suit les écarts. Les [dépendances et attributions](TIERS.md) et les [liaisons macOS](mesures/liaisons-07.txt) accompagnent le lecteur.

Ce banc ne vérifie ni plusieurs heures en temps réel sur un réseau de diffusion, ni le décalage entre un écran physique et le son émis, ni une correction de vitesse appliquée en sortie. Il ne valide aucune accélération matérielle HEVC supplémentaire sur A8.
