# Sillage 0.2.0 · validation du 28 décembre 2026

**Résultat sur le Mac de test** — 40 tests réussis avec la sortie de bureau, 37 sans cette sortie. Les 37 sont communs aux deux configurations. Les six lectures en fenêtre ont soumis 443 images au total sans saut ni sous-alimentation audio signalée. Il s’agit d’un moteur expérimental indépendant. La parité avec VLC reste ouverte.

[Tests avec interface](mesures/tests-02.txt) · [Sans interface](mesures/tests-sans-interface-02.txt) · [Scénarios JSON](mesures/flux-02.json) · [Tests de flux](tests/flux.rs) · [Validation 0.1.0](VALIDATION-01.md)

## Ce que les essais établissent

| Cas synthétique | Observation |
|---|---|
| MP4 de 60 s, départ à 59,4 s | 15 images et 26 460 échantillons par canal à 44,1 kHz. Flash et impulsion à 200 ms de la nouvelle origine, tolérance de 23 µs. Les retours successifs rétablissent le nombre de données attendu. |
| MP4 en couleur, cadence fractionnaire | Quatre repositionnements au milieu ou au début de la séquence. Pixels et PTS recalés identiques au décodage continu. Le MP4 à retard audio volontaire conserve ses 120 ms et les 3 360 derniers échantillons restent lisibles après la fin de la vidéo. |
| TS en AVC puis HEVC, AAC à 48 kHz | 100 images par fichier. Premier flash à 421 334 µs, premier signal à 421 333 µs. Écart maximal admis de 25 µs pour chacune des deux paires. Chaque fichier porte 52 PCR sur le PID 256, un intervalle de 3,92 s et un pas maximal de 80 ms. |
| Retour naturel du compteur de 33 bits | Décalage de tous les PCR, PTS et DTS d’un TS à travers le retour à zéro. Un franchissement détecté, mêmes PTS vidéo, mêmes positions des impulsions et même nombre d’échantillons. |
| Rupture PCR | Recul de 2 s au troisième groupe d’images. Erreur s’il est non signalé. Avec le drapeau de discontinuité, le raccord au DTS suivant restaure les temps du témoin sans compter un retour naturel. |
| Index progressif TS | Les sauts à 3,231 s, 1,755 s et 3,123456 s retrouvent les PTS, dimensions et flashs du parcours continu. L’index raccourcit le parcours vidéo. Dans le contrôle HEVC à 1,755 s, la vidéo repart à l’octet 8 648 et lit 157 paquets sur 203 après le parcours audio. |
| HLS à quatre segments | Choix à 160 puis 500, 500 et 500 kbit/s annoncés. Le passage de 160 × 96 à 320 × 192 conserve 100 images, 192 000 échantillons par canal et les impulsions à 0,4 et 3,6 s. Avec plafond à 250 kbit/s, les quatre segments restent à 160 kbit/s. Une variante haute manquante provoque un repli. |
| HLS à 3,44 s | Ouverture du seul quatrième segment. Il reste 14 images et 26 880 échantillons par canal. |
| Direct simulé | Les séquences 80 et 81 sont suivies de 81 et 82. Sans répéter 81, le lecteur présente 75 images, traite une discontinuité puis la fin de liste. Sauter un numéro attendu déclenche une erreur. |
| HTTP simulé | Un transport en mémoire répond aux requêtes de liste et de segment, puis 25 unités vidéo et 25 PCR sont extraits du segment. Les liens hors origine sont refusés. Aucun port ouvert. |

Le corpus provient de signaux et d’images de test générés localement. Les cas négatifs couvrent aussi les entrées tronquées, l’indicateur TEI, un paquet brouillé, une longueur PES incorrecte, un PCR absent au départ, un saut du compteur de continuité, un ADTS invalide, les listes chiffrées, les plages d’octets, les segments avec carte d’initialisation et les chemins sortant du dossier de la liste.

## Comparaison des pixels

Le [contrôle de 17 entrées](mesures/reference-02.json) décode chaque média dans Sillage et utilise FFmpeg 9.0 comme référence RGB pour les 11 vidéos. Les CRC32 de dix vidéos concordent, y compris les deux TS et chaque variante HLS lue à qualité fixe. Sur la mire couleur à 30 000/1 001 images par seconde, l’écart maximal est de 1 sur 255 et l’écart moyen absolu de 0,178 sur 1 866 240 composantes. Les six entrées uniquement audio sont contrôlées dans Sillage. Le rendu audio n’a pas fait l’objet d’une comparaison PCM à FFmpeg. Les suites de VLC et la comparaison directe à son exécutable restent à réaliser.

## Restitution

Mac Apple M5, macOS 27.2.1 arm64, rustc et Cargo 1.96.1 en mode release. Écran du MacBook Air et sortie audio intégrée en sourdine dans l’application. Une lecture par ligne, [relevé complet](mesures/restitution-02.txt).

| Scénario | Images soumises | Retard maximal de soumission |
|---|---:|---:|
| AVC en TS | 100 | 2,912 ms |
| HEVC en TS | 100 | 2,491 ms |
| HLS adaptatif | 100 | 5,155 ms |
| HLS depuis 1 100 ms | 72 | 2,480 ms |
| HEVC en TS depuis 1 755 ms | 56 | 6,652 ms |
| MP4 depuis 59 400 ms | 15 | 7,898 ms |

Le retard compare le PTS de l’image à l’horloge du lecteur au moment de la soumission. Les tests de synchronisation numérique examinent les données décodées. La latence physique de l’écran et des haut-parleurs n’a pas été mesurée. Les calculs des raccourcis sont testés automatiquement. Les essais en fenêtre utilisent les positions de la ligne de commande. Aucune saisie clavier manuelle n’a été vérifiée.

## Limites de cette tranche

- Le MP4 classique exploite les tables de temps et d’images clés. Les autres fichiers peuvent nécessiter un parcours depuis le début. Pour le TS local, les points de reprise en mémoire supposent une PAT, une PMT et une image autonome avec PCR à la suite. Ils sont bornés à 100 000 par session, avec 500 ms de marge avant la cible. Un premier saut lointain peut nécessiter un parcours linéaire. Le fichier doit rester stable. Une demande après la dernière image peut être refusée.
- TS de 188 octets non chiffré, un programme, PMT stable, premier PCR avant les PTS, un PES par image AVC ou HEVC, ADTS AAC-LC mono ou stéréo avec trames entières par PES. En-têtes PES simples sans bourrage supplémentaire. Les paquets perdus arrêtent la lecture. Le raccord de discontinuité estime la cadence à partir des DTS précédents. Ce mécanisme ne mesure pas la dérive d’un émetteur réseau sur plusieurs heures.
- HLS avec segments TS autonomes, mêmes PID et même format audio sur les variantes. Séquences, durées et coupures alignées. Au premier segment, priorité au débit minimal. Ensuite, marge de 20 % sur le débit estimé, baisse immédiate et montée lissée. La vitesse mesurée sur disque dépend du cache système. Le banc local ne qualifie ni Internet, ni TLS en conditions réelles, ni une diffusion continue de longue durée.
- Limites de 2 Mio par manifeste, 32 Mio par segment et 8 segments ou 64 Mio de données en cache. En direct, l’historique des descriptions et décisions atteint au plus 100 000 segments. Un segment attendu absent pendant quatre durées cibles provoque un arrêt, sous réserve des délais de lecture. Les anciens segments ne sont pas garantis disponibles. DASH, Smooth, fMP4, groupes audio séparés, chiffrement et faible latence restent ouverts.
- Les limites de couleur, profondeur, son et sous-titres du [premier jalon](VALIDATION-01.md) demeurent. Le HEVC reste logiciel. Aucun matériel de décodage HEVC ajouté sur A8. Aucune validation tvOS, TV ou abonnement. Aucun service lancé ni déploiement.
- [49 correspondances partielles pour 8 484 repères](mesures/inventaire-02.txt) dans la référence VLC 3.0.24. Les lignes se recouvrent et n’indiquent pas un pourcentage d’avancement. Les 316 symboles de libVLC et 764 du cœur restent ouverts.

## Reproduire

Les tests Rust utilisent les fichiers versionnés. Cargo peut devoir récupérer les dépendances lors de la première construction. Formatage, Clippy, tests, compilation et vérification de signature locale ont réussi. La couverture de lignes n’a pas été mesurée.

```sh
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
cargo test --locked --release --no-default-features
cargo build --locked --release
codesign --verify target/release/sillage
python3 tools/comparer.py /chemin/ffmpeg
python3 tools/inventaire.py /chemin/vlc-3.0.24.tar.xz --check
```

Le script `sh tools/restitution-flux.sh` ouvre six fenêtres successives sur l’écran local, en sourdine. Pour régénérer les témoins TS et HLS dans un nouveau dossier vide, utiliser `python3 tools/flux.py /chemin/ffmpeg /chemin/dossier-vide`. Dans le paquet décompressé, vérifier le binaire avec `shasum -a 256 -c mesures/mac-arm64.sha256`. Les composants tiers figurent dans [TIERS.md](TIERS.md).
