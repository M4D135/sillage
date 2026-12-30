# Sillage 0.8.0 · validation du 28 décembre 2026

**VLC utilise moins de temps processeur sur les quatre mires. Sillage réduit le pic de mémoire résidente de 29 à 60 % dans le même banc.** Sur 12 lectures Sillage à vitesse normale dans la série principale, 11 ont tenu la cadence à une image par seconde près. Un essai HEVC 1080p est tombé à 22,37 images/s. Le contrôle complémentaire de ce fichier est revenu à environ 25 images/s sur les trois passages.

[Mesures comparatives](mesures/perf-08.jsonl) · [Courbes audio](mesures/synchro-08.svg) · [Vérifications Rust](mesures/tests-08.txt) · [Historique 0.7.0](VALIDATION-07.md)

## Décodage logiciel et conversion des pixels

Mac Apple M5, 10 cœurs, 24 Go, macOS 27.2.1 arm64, rustc 1.96.1 en mode release. Le [lecteur de mesure Rust](examples/perf.rs) et le [témoin C](tools/perf-vlc.c) lié au libVLC officiel 3.0.24 écrivent des pixels RGB 32 bits en mémoire à la résolution de la source. Ni audio, ni interface, ni accélération matérielle de décodage. Le témoin impose avcodec et désactive la suppression des images en retard et le saut de décodage.

| Mire | CPU Sillage | CPU libVLC | Ratio CPU | RSS Sillage | RSS libVLC | Gain RSS |
|---|---:|---:|---:|---:|---:|---:|
| H.264 720p | 1,06 s | 0,56 s | 1,89 × | 91,9 Mio | 141,6 Mio | 35,1 % |
| H.265 720p | 1,13 s | 0,47 s | 2,40 × | 61,1 Mio | 153,9 Mio | 60,3 % |
| H.264 1080p | 2,22 s | 1,18 s | 1,88 × | 159,1 Mio | 223,2 Mio | 28,7 % |
| H.265 1080p | 2,68 s | 1,52 s | 1,76 × | 139,4 Mio | 250,8 Mio | 44,4 % |

Chaque valeur est la médiane de trois processus distincts à vitesse normale. Le compteur CPU de `ps` est lu aux présentations 10 et 185, à 0,01 s près. Le ratio divise le temps processeur de Sillage par celui de libVLC sur ces 175 intervalles, soit environ 7 secondes de vidéo. Le RSS est le maximum du processus entier mesuré par `wait4` sur macOS. Il comprend les bibliothèques résidentes et le démarrage. Il ne représente ni l’énergie, ni la seule mémoire privée, ni la consommation de toute une application à l’écran.

Les [quatre mires](tools/mires-perf.py) sont des MP4 de 200 images, 8 s à 25 images/s, produits avec testsrc2 en 4:2:0 8 bits et vérifiés par SHA-256. Le [pilote](tools/comparer-perf.py) alterne l’ordre des lecteurs. Les passages d’échauffement à ×32 sont conservés à part dans les mêmes fichiers sous `trial=0`. La quantité d’images livrée à cette vitesse varie trop pour comparer les débits maximaux. La première série a dû relancer son dernier cas après un échauffement trop court pour atteindre l’image 185. À ×1, Sillage a livré 200 images par lecture et les rappels de présentation de libVLC en ont livré 199 ou 200. Un rappel manquant en fin de lecture ne suffit pas à prouver une perte de décodage.

La charge du Mac a varié, avec des essais simultanés de direct et de décodage. Le montage en lecture seule de VLC.app et les durées très variables de son initialisation interdisent toute conclusion sur la vitesse de lancement. Le passage à 22,37 images/s reste inclus dans la médiane. Le [contrôle HEVC 1080p supplémentaire](mesures/perf-hevc-08.jsonl), sans les trois décodeurs de charge dédiés, donne 2,70 s CPU et 128,5 Mio pour Sillage contre 1,60 s et 246,9 Mio pour libVLC. Les directs continuaient. Aucune mesure n’établit ici de classement du rendu matériel, des lecteurs complets ou de la stabilité IPTV face à VLC.

### Effet des changements Rust

Dans [la première série](mesures/perf-initial-08.jsonl), Sillage atteignait 301,7 Mio en AVC 1080p et 181,1 Mio en HEVC 1080p. Le moteur conserve désormais les plans YUV dans la file de réordonnancement, convertit les images retenues au moment de les sortir et exploite les chromas communs aux pixels voisins. Les [empreintes RGB et PTS](mesures/pixels-08.json) de Sillage avant et après concordent sur les quatre fichiers. Cette comparaison ne mesure pas l’identité des pixels avec VLC. Le CPU médian de Sillage a baissé dans trois cas et augmenté de 2,02 à 2,68 s en HEVC 1080p. La variation de la charge empêche d’attribuer tous ces écarts au seul changement de code.

Un [banc isolé](tools/blocs-rgb.rs) teste aussi la variante proposée par Antigravity. Elle calcule une seule fois les contributions des chromas pour un bloc de quatre pixels. Les [huit géométries comparées](mesures/blocs-rgb-08.tsv) donnent des pixels identiques, y compris les dimensions impaires. Sur 175 paires alternées après quatre échauffements, les médianes de temps écoulé sont de 1,09 ms par image en 720p pour le parcours actuel contre 6,69 ms par image pour les blocs. En 1080p, elles sont de 4,56 et 46,82 ms par image. Les tampons sont réutilisés, les plans synthétiques restent en mémoire, sans décodage. La forte dispersion est donnée dans les colonnes `mad` en nanosecondes. Cette expérience chargée ne donne aucune preuve de gain. Le candidat reste dans le banc uniquement. Le code de production conserve la conversion par paires.

## Direct MPEG-TS avec sortie audio

La [réception](src/direct.rs) date chaque paquet complet sur l’entrée standard avant de le dupliquer vers les lecteurs audio et vidéo. L’estimateur de [pente PCR](src/ts/pcr.rs) exploite les arrivées les moins retardées sur quatre minutes au plus. Une minute de données et au moins 32 points sont nécessaires. La correction est réévaluée environ chaque seconde, hors de la fonction de rappel audio. Elle dépend de la pente, de l’écart accumulé entre les dates de sortie et le contenu déjà consommé, et d’une intégrale bornée à 100 ppm.

Le rééchantillonneur linéaire conserve sa phase. La consigne est bornée à ±500 ppm et évolue au plus de 30 ppm par seconde. Quand la dernière PCR a plus de deux secondes ou que la pente dépasse la limite, la consigne retourne progressivement vers zéro. Une rupture de domaine réinitialise la référence. Le PID PCR doit rester fixe pour cette commande. Un signal significativement plus lent ou plus rapide, une coupure prolongée de toutes les données ou une autre sortie audio demandent des essais distincts.

La [sortie](src/desktop.rs) démarre avec environ deux secondes de PCM en réserve. Elle signale à la vidéo les nouvelles dates de lecture de CoreAudio. Le délai minimal entre deux présentations est normalement d’une demi-période, plafonnée à 20 ms. Lorsque le retard atteint une période, ce plafond passe à 16,667 ms. Le rattrapage reste limité à trois périodes et à 120 ms au plus. Une image trop ancienne peut encore être écartée, avec comptage. Le [test de réveils successifs](src/desktop.rs) vérifie que deux images ne sont pas présentées au même instant. Les commandes de lecture de fichiers gardent leur fonctionnement habituel.

### Critères et observations

Le [générateur](examples/continu.rs) produit un flux AVC et AAC continu, 25 images/s, stéréo 48 kHz, avec un retour de compteur PCR. Le [pilote en temps réel](tools/direct-audio.py) impose la dérive annoncée et retarde une livraison de 450 ms toutes les 45 s à partir de la seconde 90. Les directs à −120 et +180 ppm ont démarré à moins de deux secondes d’intervalle. Le direct à +120 ppm a démarré environ 80 secondes plus tard. Le test de huit minutes ajoute trois processus de décodage 720p pendant 120 s à mi-parcours. Les trois lectures se partagent donc la machine. Les durées ne s’additionnent pas pour former un direct continu.

Pour réussir, le pilote exige toutes les images et toutes les paires flash et impulsion, aucune sous-alimentation audio, aucune date perdue, un écart absolu au 99ᵉ centile inférieur à 20 ms et un maximum inférieur à 40 ms. Il vérifie aussi la présence du verrouillage, le retour de compteur, le total des PCR, l’écart de pente inférieur à 25 ppm et la dernière erreur de phase interne inférieure à 5 ms sur les essais d’au moins quatre minutes.

| Durée, cible | Pente mesurée | Images présentées | Sauts | Tampon audio vide | Paires | A/V P99 | A/V max |
|---|---:|---:|---:|---:|---:|---:|---:|
| [8 min à -120 ppm](mesures/final-8min-08.json) | −119,72 ppm | 11 937 / 12 000 | 63 | 0 | 240 / 240 | 69,378 ms | 89,895 ms |
| [7 min à +120 ppm](mesures/final-7min-08.json) | 120,15 ppm | 10 472 / 10 500 | 28 | 0 | 210 / 210 | 40,943 ms | 66,252 ms |
| [5 min à +180 ppm](mesures/final-5min-08.json) | 179,92 ppm | 7 453 / 7 500 | 47 | 0 | 150 / 150 | 73,221 ms | 74,238 ms |

**Les trois essais du binaire livré échouent au critère zéro saut.** Ils dépassent également les limites A/V de 20 ms au 99ᵉ centile et de 40 ms au maximum. Le total est de 138 images sautées sur 30 000. Pendant la charge programmée, les trois processus supplémentaires ont traité 28 000 images. L’intervalle le plus long entre deux passages de la boucle, environ 940 ms sur les essais de cinq et huit minutes, est survenu avant cette charge. À 25 images/s, plus de 23 échéances passent pendant cet intervalle. Une reprise ne restaure pas l’instant de présentation perdu.

Sur le direct de cinq minutes, le producteur a enregistré un retard de 942 ms à l’échéance 75,84 s. Le premier saut vidéo est daté de 37,98 s et précède la perte volontaire de PCR. Les 182 PCR ont été retirées entre les secondes 96 et 110, sans toucher aux PES. Le rapport confirme 3 718 PCR reçues et deux verrouillages. Le suivi reprend sans rupture du tampon audio. La boucle n’a attendu une image devenue nécessaire que deux fois selon le compteur estimé. La proximité des retards du producteur et du lecteur est compatible avec une contention commune. Elle n’en identifie pas la cause.

Le [tableau des retards](mesures/comparaison-direct-08.md) distingue les échéances manquées par le producteur, les passages espacés de 40 ms ou plus dans la boucle vidéo et les attentes quand la prochaine image n’est pas encore prête. Les mesures de la source ont une autre origine temporelle que celle du premier bloc audio. Le [calcul de la variation du retard](tools/comparer-direct.py) vérifie séparément les deux signes de dérive. Dans les trois rapports, le verrouillage cesse pendant la vidange finale du tampon, après l’arrêt des PCR. Le champ `last_phase_us` conserve le dernier écart calculé. Les dates de sortie audio ont toutes été transmises et les 600 paires ont été retrouvées. Ces repères couvrent une partie des 30 000 images.

![Écart audio face à la cadence synthétique](mesures/synchro-08.svg)

La courbe compare les dates de sortie CoreAudio à la cadence programmée du générateur, indépendamment de la pente calculée par Sillage. Elle donne en microsecondes la différence `dac_us × (1 + cible_ppm / 1 000 000) − media_us`, convertie en ms sur le graphique. L’origine est le premier bloc joué. L’erreur de phase interne du contrôleur peut différer, surtout après une perte de PCR. Le graphe suit les relevés espacés d’environ dix secondes, sans échantillon artificiel ajouté à la fin.

Le banc force la sourdine sur la sortie intégrée du MacBook Air. Il associe les flashs détectés en mémoire aux impulsions PCM par date de contenu à ±2 ms. L’écart mesuré utilise l’instant de décision de présentation et la date de sortie prévue de l’échantillon. La latence réelle de la dalle et des haut-parleurs reste à mesurer. Les flashs sont espacés de deux secondes. Les autres images peuvent subir un retard plus important. Le champ `max_loop_us` inclut les longues interruptions d’ordonnancement.

### Avant le dernier réglage de rattrapage

| Version de travail | Images sautées | Sous-alimentations audio | Observation |
|---|---:|---:|---|
| [12 min à +120 ppm](mesures/direct-12min-08.json) | 20 / 18 000 | 0 | Première politique de suppression des images en retard, 14 blocages et trois décodeurs supplémentaires |
| [10 min à −120 ppm](mesures/direct-10min-08.json) | 8 / 15 000 | 0 | Interruption de boucle de 138 ms, un flash perdu. L’ancien appariement par rang décale les paires suivantes et invalide les statistiques A/V de ce fichier |
| [6 min à +120 ppm](mesures/direct-6min-08.json) | 1 / 9 000 | 0 | Attente calée sur l’échéance vidéo, 99ᵉ centile A/V de 33,87 ms, un saut à 113,78 s |
| [7 min à +120 ppm](mesures/direct-7min-08.json) | 0 / 10 500 | 0 | Tous les seuils respectés sur ce passage, maximum A/V de 20,20 ms |
| [8 min à −120 ppm](mesures/direct-8min-08.json) | 0 / 12 000 | 0 | Charge de trois décodeurs, maximum A/V de 41,99 ms au-delà du seuil |
| [5 min à +180 ppm](mesures/direct-5min-08.json) | 1 / 7 500 | 0 | Reprise après 14 s sans PCR, 99ᵉ centile A/V de 23,15 ms |
| [5 min à +180 ppm, reprise](mesures/direct-5min-bis-08.json) | 0 / 7 500 | 0 | Deux verrouillages, maximum A/V de 91,19 ms |

Les deux premières versions ne produisaient pas le champ `pairs`. Le validateur actuel signale son absence sans imputer de valeur. Ces sept essais portent sur plusieurs révisions intermédiaires avec des charges différentes. Leur meilleure valeur ne prédit pas les performances du binaire livré. Sa plus longue lecture testée dure huit minutes. Une qualification de plusieurs heures reste ouverte.

## Contrôles et reproduction

Les [134 tests Rust du profil de bureau](mesures/tests-08.txt) et les [124 tests sans les sorties de bureau](mesures/tests-sans-interface-08.txt) passent. Les deux configurations partagent 105 tests d’intégration. Les 10 tests propres au profil de bureau portent sur la logique du programme. Ils ne nécessitent ni écran ni son. Les changements apportés après le contrôle sans interface concernent le code de bureau et les outils externes. Le formatage et Clippy avec avertissements bloquants passent. Le [relevé des liaisons](mesures/liaisons-08.txt) ne contient ni libVLC ni FFmpeg. Les [tests du contrôleur](src/direct.rs) simulent cinq couples de cadences pendant 30 minutes chacun, avec un périphérique indépendant et trois secondes de délai. Ces simulations ne sont pas des lectures en temps réel. Le [relevé d’inventaire vérifié](mesures/inventaire-08.txt) recense 97 rapprochements partiels sur 8 484 repères. Ce décompte ne mesure pas un pourcentage du portage.

Depuis la racine du dépôt, effectuer les contrôles suivants. Le vérificateur de direct sort avec le code 1 pour les trois rapports archivés, conformément aux dépassements relevés. Pour les essais avec sortie, le Mac doit déjà utiliser ses haut-parleurs intégrés reconnus. La configuration système reste inchangée.

```sh
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo test --release --locked --no-default-features
cargo build --release --locked --bins --examples
python3 tools/direct-audio.py 420 120
python3 tools/direct-audio.py 300 180 --trou-pcr
python3 tools/comparer-direct.py mesures/final-{8,7,5}min-08.json
python3 tools/direct-audio.py --verifier mesures/final-*min-08.json
python3 tools/courbes-audio.py mesures/final-{8,7,5}min-08.json > courbes.svg
rustc -O --edition 2024 tools/blocs-rgb.rs -o target/release/blocs-rgb
target/release/blocs-rgb
```

Pour reconstruire les mires et le comparatif, définir `APP` comme chemin vers VLC.app 3.0.24 arm64 monté en lecture seule et `FFMPEG` comme chemin vers FFmpeg 9.0 avec libx264 et libx265. Utiliser un répertoire vide pour les médias.

```sh
d=$(mktemp -d)
python3 tools/mires-perf.py "$FFMPEG" "$d"
python3 tools/direct-audio.py 480 -120 --charge "$d"
root=$(cd "$APP/Contents/MacOS" && pwd)
clang -O2 -Wall -Wextra -Werror -I"$root/include" -L"$root/lib" -Wl,-rpath,"$root/lib" -o target/release/perf-vlc tools/perf-vlc.c -lvlc
python3 tools/comparer-perf.py "$APP" "$d" > "$d/essais.jsonl"
python3 tools/bilan-perf.py "$d/essais.jsonl"
```

Le [calcul des médianes](tools/bilan-perf.py) conserve les essais lents et sort avec le code 1 si une cadence est hors de la plage de contrôle de 24 à 26 images/s. C’est le cas sur la série principale archivée. La série complémentaire passe ce contrôle. Le comparateur C reste extérieur au lecteur. Les auteurs, les licences, la provenance des mires et les dépendances natives figurent dans [TIERS.md](TIERS.md).
