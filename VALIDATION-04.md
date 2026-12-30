# Sillage 0.4.0 · validation du 28 décembre 2026

**70 tests réussis sur Mac arm64**, dont 53 tests d’intégration. Les 66 tests communs ont aussi réussi sans interface. Formatage et Clippy contrôlés avec avertissements bloquants. Couverture de lignes non mesurée. Aucune certification de conformité ou d’équivalence globale avec VLC.

[Tests de bureau](mesures/tests-04.txt) · [Sans interface](mesures/tests-sans-interface-04.txt) · [Historique 0.3.0](VALIDATION-03.md) · [Limites par fonction](parite/PLAN.md)

## Localisation de l’écart DASH

La [mire](tests/segments/video.mpd) contient deux images blanches à 400 et 5 400 ms et deux impulsions AAC. Le contrôle [FFmpeg](tools/comparer-dash.py) décode chaque représentation entière, puis assemble les images RGB correspondant aux décisions enregistrées par Sillage. Il vérifie la longueur, les transitions vers le blanc et le CRC32 sur les octets RGB concaténés dans l’ordre. Le [résultat sur sept manifestes](mesures/dash-04.json) concorde pour les sept, dont 150 images avec le changement de taille au second segment et 300 sur les deux périodes. La première image porte le numéro 1.

Le [témoin libVLC 3.0.24](tools/temoin-vlc.c) utilise les sorties mémoire sans écran ni son et un tampon distinct par image. Les callbacks comptent les déverrouillages et présentations. Les deux compteurs concordent sur les treize lectures. Le compteur interne de décodage de VLC peut dépasser le nombre d’images de la source. Il est conservé séparément. Les deux bancs n’observent pas le même point de sortie.

| Mire et choix de décodeur VLC | Images présentées au rappel VLC | Flashs VLC | Images décodées par Sillage | Flashs Sillage |
|---|---:|---:|---:|---:|
| Deux résolutions, choix automatique | 119 | 1 | 150 | 2 |
| Résolution basse seule ou haute seule | 144 | 2 | 150 | 2 |
| Deux résolutions, avcodec forcé | 144 | 1 | 150 | 2 |
| Résolution fixe, avcodec forcé | 150 | 2 | 150 | 2 |
| Deux débits pointant vers les mêmes fragments | 143 | 2 | 150 | 2 |
| Deux périodes, changement de taille à 6 s | 264 | 3 | 300 | 4 |

Sur le MPD d’origine, les deux lecteurs prennent le fragment 1 en 160×96 puis les cinq suivants en 320×192. Le journal VLC relève un redémarrage du démultiplexeur. Le premier flash manque aux rappels, y compris sans son ou en remplaçant la chronologie vidéo par une durée fixe. Sur ce même fichier, forcer le débit bas ou haut dans VLC restitue les deux flashs aux positions 11 et 136. Le redémarrage seul ne suffit pas à expliquer la perte puisque le témoin à fragments identiques conserve les deux repères. La cause interne précise dans VLC reste à établir. Sillage conserve toutes les images attendues.

Le témoin VLC automatique livre 288 768 échantillons par canal sur six secondes, contre 288 000 dans la durée utile de la présentation. Le décodage forcé par avcodec livre 289 792 échantillons dans ce banc. Aucune égalité des tampons PCM entre lecteurs n’est revendiquée.

[Relevé libVLC et ordre des fragments](mesures/temoin-vlc-04.tsv) · [Comparaisons des conteneurs et segments](mesures/segments-04.json)

## Portée des nouvelles fonctions

| Domaine | Comportement contrôlé | Limites actuelles |
|---|---|---|
| PMT et PCR | Version 31 → 0, PID 256/257 → 300/301, PCR 256 → 300, même vidéo, même audio et navigation par les identifiants initiaux. Le programme voisin reste intact. Autre essai avec bascule AVC → HEVC sur une image autonome. | PAT stable. Correspondance non ambiguë et même nombre de pistes reconnues. Une PMT contradictoire à version constante, un changement de configuration AAC ou une piste supprimée provoquent une erreur. La recherche peut repartir plus tôt après la modification de la table. |
| DASH | Périodes contiguës, départs explicites ou déduits, changement de taille, nouvelles initialisations, sauts avant, sur et après la frontière. Les deux blocs de 288 000 échantillons sont identiques. Une période annoncée après le début du direct est lue et reste accessible par navigation. | Début à zéro, au plus 64 périodes par MPD et 128 groupes. Le direct testé garde les périodes précédentes, avec rangs de groupes stables. Pas de calcul de disponibilité UTC, retrait de période, lacune, recouvrement, SegmentBase, plage ou faible latence. Même configuration AAC requise. |
| Audio HLS | Sélection par défaut, nom ou langue, échec explicite si le choix manque. Deux pistes AAC/fMP4 à repères différents, saut à 5 145 ms, décalage d’origine commun de 41 s, changement à 5 s et retour à la piste précédente si la nouvelle liste manque. | Groupes stables entre variantes. Listes à durées proches et même état de fin. Rotation interactive à la demande. Les fichiers d’essai n’établissent pas la compatibilité avec tous les directs ni avec les coupures d’horloge indépendantes des pistes. |
| Sous-titres | WebVTT UTF-8 externe. HLS avec en-tête par segment ou carte d’initialisation, décalage MPEGTS/LOCAL, retour du compteur 33 bits et mise à jour par séquence. DASH statique en deux périodes. Contrôle image par image des intervalles affichés et des sauts. | Texte latin simple, retour à la ligne et superposition. Pas de styles, placement CSS, polices complexes, TTML, WebVTT incorporé dans un fragment MP4 ni de piste texte DASH dynamique. Le segment texte actif doit être disponible. |
| Accès | Fichiers locaux confinés au dossier et accès HTTP simulé en mémoire. Les tests de lecture et les références emploient uniquement des mires synthétiques. | Aucun essai d’abonnement, de TLS distant, de flux chiffré, de téléviseur ou de service réseau. Les sources HTTP(S) restent limitées à la même origine sans redirection. |

## Direct et restitution

Les essais de direct portent sur des listes locales évolutives. Les résultats mesurent la chronologie des échantillons et des images décodées. L’horloge physique de la sortie audio et celle de l’écran ne sont pas instrumentées.

| Publication accélérée | Images | Échantillons par canal | Paires flash et impulsion | Plus grand écart |
|---|---:|---:|---:|---:|
| [DASH, 3 600 s de média](mesures/direct-dash-04.json) | 90 000 | 172 800 000 | 1 200 | 0 µs |
| [HLS, 7 200 s de média](mesures/direct-hls-04.json) | 180 000 | 345 600 000 | 3 600 | 0 µs |

Les deux bancs ont duré respectivement 149,579 et 71,019 secondes réelles. Les listes sont publiées par lots de 24 et 120 secondes respectivement. L’essai DASH a révélé 768 échantillons de remplissage après une modification de la fin de période. Le [test de régression](tests/segments.rs) reproduit ce cas en six secondes. La durée finale publiée et la fin utile du paquet AAC bornent maintenant la sortie.

Lors de la [première série en fenêtre](mesures/restitution-04-charge.txt), le Mac exécutait aussi des essais et compilations. Le lecteur a sauté une image à 6,52 s sur la mire à deux périodes. Aucune sous-alimentation audio signalée. Le décodage séparé livre les 300 images. La [seconde série](mesures/restitution-04.txt) utilise le même écran intégré et la sourdine de l’application. Elle a présenté les 902 images des cinq lectures, sans saut ni sous-alimentation audio, avec un retard maximal signalé de 7,572 ms. La rotation des pistes est testée par l’API sans envoyer de frappes à la fenêtre.

## Reproduire

Depuis la racine du dépôt avec les dépendances disponibles localement, exécuter les commandes suivantes. Le dernier script ouvre des fenêtres uniquement avec les sorties locales de référence.

```sh
cargo fmt --check
cargo clippy --locked --offline --all-targets --release -- -D warnings
cargo test --release --locked --offline
cargo test --release --locked --offline --no-default-features
cargo build --release --locked --offline
cargo run --release --locked --offline --example direct -- 3600 24 dash
cargo run --release --locked --offline --example direct -- 7200 120 hls
python3 tools/comparer-dash.py /chemin/ffmpeg
python3 tools/comparer-segments.py /chemin/ffmpeg
SILLAGE_DIAG=1 sh tools/temoin-vlc.sh /chemin/VLC.app dash
sh tools/restitution-pistes.sh
```

Le banc VLC facultatif nécessite une distribution officielle avec en-têtes et bibliothèques. Il écrit les résultats bruts en sortie standard. Les trois dernières colonnes du relevé conservé proviennent des journaux de diagnostic. Les noms de chemins temporaires ont été retirés. Les scripts [pistes.py](tools/pistes.py) et [variantes.py](tools/variantes.py) fabriquent les pistes et variantes de test à partir du corpus de [segments.py](tools/segments.py).

Dans le ZIP décompressé, exécuter `shasum -a 256 -c mesures/mac-arm64.sha256`. Le binaire de développement est signé localement et non notarié. Voir les [attributions et dépendances](TIERS.md) et les [83 correspondances partielles parmi 8 484 repères](mesures/inventaire-04.txt). Les repères se recouvrent. Leur proportion ne mesure pas l’avancement global. Le lecteur reste indépendant de VLC. Le HEVC est décodé en logiciel, sans ajout de capacité matérielle à l’A8.
