# Sillage 0.9.0 · validation du 29 décembre 2026

**Le lecteur occupe moins de mémoire sur les quatre mires. Il ne bat pas encore libVLC en temps CPU.** Sur 12 lectures normales, Sillage livre 2 400 images sur 2 400, avec une cadence mesurée entre 24,99 et 25,01 images/s. Le contrôle automatique de supériorité échoue sur les quatre mires.

[48 passages bruts](mesures/perf-09.jsonl) · [Médianes et cadences](mesures/bilan-09.md) · [Liaisons du lecteur](mesures/liaisons-09.txt) · [Version précédente](VALIDATION-08.md)

## Décodage logiciel sur le Mac M5

Chaque case CPU représente le temps processeur médian entre la 10ᵉ et la 185ᵉ présentation. La mémoire est la médiane des pics de mémoire résidente de chaque processus. Les gains sont arrondis à partir des octets mesurés.

| Mire | CPU 0.8 | CPU 0.9 | CPU libVLC | Pic 0.9 | Pic libVLC | Baisse du pic face à libVLC |
|---|---:|---:|---:|---:|---:|---:|
| AVC 720p | 0,74 s | 0,80 s | 0,42 s | 53,3 Mio | 142,8 Mio | 62,7 % |
| HEVC 720p | 0,86 s | 0,81 s | 0,44 s | 40,1 Mio | 154,9 Mio | 74,1 % |
| AVC 1080p | 1,43 s | 1,19 s | 1,18 s | 94,9 Mio | 224,5 Mio | 57,7 % |
| HEVC 1080p | 1,23 s | 1,57 s | 1,31 s | 63,2 Mio | 251,7 Mio | 74,9 % |

L’AVC 720p et le HEVC 1080p régressent en CPU par rapport au témoin 0.8 lors de cette série. À 1080p AVC, l’écart de 10 ms entre 0.9 et libVLC est du même ordre que le pas de lecture du compteur. Les mesures varient avec la charge. Par exemple, la 0.9 en AVC 1080p utilise successivement 1,99, 1,15 et 1,19 s de CPU. Les résultats décrivent cette machine et ces fichiers. Ils ne permettent pas de conclure sur l’accélération vidéo matérielle, l’autonomie, les performances d’affichage ou la rapidité de tous les codecs.

### Méthode

- Mac Apple M5, 10 cœurs, 24 Go, macOS arm64, rustc 1.96.1 en mode release. Sillage 0.8 rebâti depuis la révision locale `86a9c7e`. La comparaison porte sur la voie vidéo de la 0.9, inchangée depuis ces mesures. Le pilote alterne les positions des trois programmes sur les trois passages à cadence normale. Les quatre passages accélérés par programme, marqués `trial=0`, servent à l’échauffement et sont exclus des médianes.
- Les quatre MP4 de testsrc2 en 4:2:0 8 bits durent 8 s, à 25 images/s. Les empreintes SHA-256 sont identiques à celles du [banc précédent](mesures/pixels-08.json). Chaque programme décode par logiciel et présente les pixels RV32 en mémoire à la résolution de la source, sans fenêtre, son ni sous-titres.
- Le témoin C utilise le libVLC officiel 3.0.24 arm64. Il force avcodec et désactive la suppression d’images en retard et le saut de décodage. Il mesure 199 rappels de présentation sur ces lectures. Les statistiques internes de libVLC ne correspondent pas nécessairement aux rappels du témoin. Une différence de rappels ne prouve pas une perte à l’écran.
- Entre les deux versions Rust, la médiane de disponibilité de la première image passe de 72–167 ms à 23–33 ms selon la mire. La référence VideoLAN est montée depuis un DMG en lecture seule et son initialisation est très variable. Les délais de démarrage entre produits ne sont donc pas comparables.

### Distinguer vitesse de calcul et cadence

Un autre [contrôle de 36 exécutions](mesures/accelere-09.jsonl) alterne les deux lecteurs Rust et une variante intermédiaire à vitesse demandée ×32. La mesure porte sur tout le processus, temps utilisateur plus système. Chaque série comporte six passages de 200 images à 720p. La médiane AVC passe de 500 à 472 ms et la médiane HEVC de 608 à 501 ms. La variante intermédiaire `perfneon` conserve les anciennes files et n’active que la nouvelle conversion dans le chemin vidéo. Les résultats accélérés ne remplacent pas ceux des lectures cadencées.

### Expérience AVC séparée du lecteur

Les [mesures de CABAC](mesures/cabac-09.tsv) portent sur un million de décisions binaires par série. La variante 0 est la version amont, la 1 fusionne les états et prépare la renormalisation et la 2 est la proposition Glimmer avec prélecture des octets. Les trois chemins rendent les mêmes résultats sur 524 288 transitions vérifiées, y compris les états hors des limites normales. Les médianes de temps écoulé sur 18 passages par variante sont respectivement de 9,89, 7,30 et 11,33 ms. La forte dispersion du temps écoulé limite cette observation.

Les [32 lectures AVC accélérées](mesures/cabac-films-09.jsonl) comparent la variante 1 à une compilation locale de la bibliothèque amont, à charge élevée. Sur huit passages par version et par résolution, le CPU médian passe de 1,202 à 1,188 s en 720p et de 2,680 à 2,637 s en 1080p. Les gains de 1,2 % et 1,6 % restent du même ordre que les fluctuations des essais. Cette expérience vérifie le nombre d’images et les dates. Il reste à qualifier les pixels sur davantage de profils réels et de flux corrompus avant de maintenir une version modifiée du décodeur.

Le dépôt complet conserve `tools/cabac-09.patch`, applicable par `patch -p1` dans une copie séparée de rust_h264 0.6.1. Les tests ajoutés se nomment `transition_grid` et `bench_grid`. Le lecteur 0.9 utilise toujours la version amont. Le résultat du banc principal n’inclut aucun gain hypothétique de cette variante.

## Contrôles de fidélité

Le [profil initial](mesures/profil-08-avant-09.txt) situe le calcul des résidus et la conversion des couleurs parmi les postes à traiter. Les valeurs sont des nombres d’échantillons du profileur. La conversion utilise désormais des groupes de 16 pixels sur les cibles ARM64 qui garantissent NEON. Les fins de ligne restent scalaires. Les tests comparent les 16 777 216 triplets YUV au calcul entier de référence. Les tests de largeurs impaires vérifient également le placement des chromas.

Les [empreintes CRC32 des pixels et des dates](mesures/pixels-09.json) correspondent à la 0.8 sur les 800 images des quatre fichiers. La commande `check` calcule le CRC par blocs de 1 024 pixels, avec un test spécifique pour les blocs partiels. Cette optimisation ne participe pas au banc de lecture.

Les deux nouvelles mires de 96 × 64 pixels à 25 images/s contiennent chacune 50 images avec groupes de 12 et jusqu’à quatre images B successives. Les CRC RGB24 indépendants sont `be082fbe` en AVC et `d5b75e5b` en HEVC. Ils ont été obtenus en décodant les plans YUV avec FFmpeg 9.0 puis en appliquant les coefficients BT.601 entiers de Sillage. Le [test de navigation](tests/flux.rs) compare les pixels et dates restants après sept sauts par vidéo, dont la dernière image.

La première image est disponible après cinq paquets AVC et quatre paquets HEVC sur ces fichiers. La limite AVC dépend du SPS, avec une réserve prudente de 16 images quand la valeur est inconnue. La sortie HEVC s’appuie sur l’ordre de présentation du décodeur avec une date par unité d’accès prise en charge. Ces tests ne couvrent pas les images volontairement non présentées, toutes les couches temporelles, le 10 bits ou tous les changements de paramètres.

## Direct MPEG-TS avec perte de PCR

Le [rapport de cinq minutes](mesures/direct-5min-09.json) passe tous les seuils du banc de la version 0.8. La sortie audio intégrée du Mac a fonctionné en silence à 48 kHz. La vidéo a été présentée en mémoire. Les mesures comparent les dates de présentation des flashs à celles des impulsions audio estimées au convertisseur de sortie. Elles ne mesurent pas la lumière d’un écran ni le son d’un haut-parleur.

| Contrôle | Résultat |
|---|---:|
| Images présentées | 7 500 sur 7 500 |
| Images en retard d’au moins une période | 3 |
| Images sautées, ruptures audio, dates perdues | 0, 0, 0 |
| Couples flash et impulsion | 150 sur 150 |
| Écart absolu A/V au 99ᵉ centile | 13,310 ms |
| Écart maximal A/V | 39,423 ms |
| Pente PCR estimée pour +180 ppm injectés | +179,975 ppm |
| Dernière erreur de phase mesurée | 67 µs |

Le producteur injecte cinq attentes de 450 ms, un retour du compteur et la suppression de 182 PCR entre les secondes 96 et 110. Le verrouillage disparaît à 100,27 s puis est de nouveau observé à 110,29 s. Les trois décodeurs lancés à mi-parcours ont traité 11 000 images supplémentaires en charge. La boucle vidéo a connu cinq intervalles d’au moins 40 ms, dont un de 60,359 ms. Le dernier point tracé en lecture est verrouillé. Le champ `locked_at_end` est faux après le vidage, la référence expirant au-delà de deux secondes sans nouvelle PCR. La marge sous le seuil maximal de 40 ms est de 0,577 ms. Un succès isolé ne garantit pas la stabilité sur plusieurs heures.

Dans le dépôt complet, utiliser `python3 tools/direct-audio.py 300 180 --trou-pcr --charge "$d"` avec les mires à 720p dans le dossier `$d`. Le contrôle du rapport archivé se rejoue avec `python3 tools/direct-audio.py --verifier mesures/direct-5min-09.json`.

## Composition du lecteur

La fenêtre en Rust utilise winit et softbuffer. La présentation de trois formats sur une surface invisible a réussi. Le redimensionnement, les bandes noires et les raccourcis AZERTY sont testés. La validation visuelle d’une vraie fenêtre et la mesure physique du délai entre son et écran restent à faire.

Le [contrôle Rust](examples/audit.rs) a recensé 140 noms de cibles Rust distincts dans la construction du binaire. Les trois sources Objective-C de minifb disparaissent. Le contrôle n’a trouvé ni fichier objet natif ni archive native dans les dossiers de sortie inspectés des scripts Cargo. Il a relevé 16 liaisons dynamiques directes, toutes fournies par macOS, dont le moteur Objective-C du système. Ce contrôle ne prouve pas l’absence d’assembleur ou de code natif dans toute la chaîne de compilation et ses dépendances transitives. Voir [les origines et dépendances](TIERS.md).

## Vérifications reproductibles

Les [141 tests avec interface](mesures/tests-09.txt) et les [128 tests sans interface](mesures/tests-sans-interface-09.txt) passent. Clippy passe dans les deux configurations avec les avertissements traités comme des erreurs.

```sh
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo clippy --release --locked --no-default-features --all-targets -- -D warnings
cargo test --release --locked
cargo test --release --locked --no-default-features
cargo build --release --locked --bins --examples
cargo build --release --locked --bin sillage --message-format json | target/release/examples/audit
target/release/examples/surface
target/release/examples/bilan < mesures/perf-09.jsonl
target/release/examples/bilan --exiger-gain < mesures/perf-09.jsonl
```

La dernière commande sort avec le code 1 tant que la comparaison ne satisfait pas tous les critères. Pour régénérer les données dans le dépôt complet, suivre le [protocole 0.8](VALIDATION-08.md) en conservant le binaire de mesure Rust 0.8 avant de construire la 0.9. Fournir son chemin absolu dans `SILLAGE_BASELINE` à `tools/comparer-perf.py` pour activer le troisième témoin. Le ZIP local contient le code Rust et les mesures. Les outils externes de laboratoire restent dans le dépôt complet.

La [matrice](parite/ecarts.tsv) conserve 8 484 repères et 97 correspondances partielles. Aucun repère n’a été déclaré équivalent sur la seule base de ce comparatif.
