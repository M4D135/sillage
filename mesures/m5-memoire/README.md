# Vibe Lib et libVLC sur MacBook Air M5

Le banc du 1ᵉʳ janvier 2027 appelle les deux bibliothèques directement sur macOS 27.2.1 arm64. Il sépare le coût de la lecture, les commandes, la conformité des pixels, le son et l’ouverture de formats. Un meilleur temps processeur ne garantit ni la restitution de toutes les images ni la prise en charge d’un fichier.

- [Vibe Lib, candidat 3cce22d](https://github.com/M4D135/vibe-lib/tree/3cce22d763d0a1ef55b7bf817b741b645db0102a). Compilation Rust en mode release avec le fichier Cargo.lock du dépôt.
- [libVLC 3.0.24 arm64](https://download.videolan.org/pub/videolan/vlc/3.0.24/macosx/). Les [rappels vidéo en mémoire](https://videolan.videolan.me/vlc-3.0/group__libvlc__media__player.html) imposent des conversions et peuvent limiter l’accélération vidéo. Les résultats décrivent cette intégration. Ils ne mesurent pas la fenêtre de VLC.
- [Données de lecture](passages.jsonl), [contrôles YUV](qualite.json), [navigation](navigation.json), [audio](audio.json), [formats](formats.json) et [empreintes](provenance.json). La commande `python3 resultats.py` recalcule les indicateurs à partir des mesures. Les quatre fichiers de mesure ne sont pas distribués.

## Résultats du candidat

Les 32 lectures opposent directement [Vibe Lib 3cce22d](https://github.com/M4D135/vibe-lib/tree/3cce22d763d0a1ef55b7bf817b741b645db0102a) à libVLC 3.0.24 sur un MacBook Air M5. Pour chaque image livrée, Vibe Lib utilise **41,4 % de temps CPU en moins en automatique** et **26,7 % de moins en logiciel**. Son pic moyen de mémoire résidente est inférieur dans **8 cas sur 8**. La première image arrive plus tôt dans **8 cas sur 8**.

**Dans chaque cellule, Vibe Lib puis libVLC.** Le pic et le délai sont les moyennes de deux passages. Les nombres d’images et d’intervalles longs sont cumulés sur les deux passages. Le P95 mesure l’écart à l’intervalle attendu de 40 ms. Une valeur basse est préférable, sauf pour le nombre d’images.

| Mode | Vidéo | CPU (ms/image) | Pic (Mio) | Début (ms) | Images / 400 | Écart P95 (ms) | ≥ 80 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Automatique | H.264 1080p | 0,70 / 1,53 | 52,4 / 58,8 | 66,4 / 762,8 | 400 / 386 | 0,48 / 2,13 | 0 / 1 |
| Automatique | H.264 4K | 5,01 / 7,64 | 152,9 / 218,2 | 80,6 / 262,5 | 400 / 387 | 2,03 / 1,71 | 0 / 1 |
| Automatique | HEVC 1080p | 1,64 / 3,73 | 51,7 / 59,3 | 52,8 / 165,1 | 400 / 386 | 0,87 / 2,22 | 0 / 1 |
| Automatique | HEVC 4K | 3,57 / 5,72 | 152,7 / 215,6 | 74,0 / 313,3 | 400 / 387 | 1,75 / 2,06 | 0 / 1 |
| Logiciel | H.264 1080p | 6,56 / 7,93 | 106,8 / 174,8 | 36,1 / 691,4 | 400 / 398 | 0,60 / 2,49 | 0 / 0 |
| Logiciel | H.264 4K | 16,22 / 24,94 | 262,5 / 587,3 | 95,3 / 152,0 | 400 / 398 | 0,88 / 2,45 | 0 / 0 |
| Logiciel | HEVC 1080p | 7,39 / 10,39 | 106,1 / 207,6 | 47,4 / 303,0 | 400 / 398 | 0,74 / 2,75 | 0 / 0 |
| Logiciel | HEVC 4K | 21,54 / 27,30 | 318,7 / 725,9 | 146,8 / 342,0 | 400 / 398 | 1,69 / 2,61 | 0 / 0 |

Vibe Lib livre 3 200 images sur 3 200 et libVLC en livre 3 138. Aucun intervalle ne dépasse 80 ms chez Vibe Lib. Pour le H.264 4K automatique, libVLC est plus régulier au 95ᵉ centile, avec 1,71 ms d’écart contre 2,03 ms. Un rappel peut correspondre à une répétition. La sortie vidéo en mémoire de libVLC peut limiter son accélération matérielle. Le banc mesure cette intégration, sans fenêtre et sans mesure de consommation électrique.

Les deux moteurs réussissent les 12 sauts et les 16 contrôles de canaux audio. Les pixels correspondent aux références de l’UIT sur 16 séquences chez Vibe Lib et 15 chez libVLC. La sonde libVLC ne rend aucun pixel sur une séquence HEVC. Ce cas reste indéterminé. Les mesures de performance relèvent du protocole du projet, sans certification de l’UIT.

**Formats** · Vibe Lib ouvre 8 extraits sur 10, avec 40 images sur 40 pour chacun des huit. libVLC ouvre les dix. VP9 en WebM et AV1 en MP4 restent à implémenter dans Vibe Lib.

Une interruption externe a touché le groupe HEVC 4K automatique. Le dossier des films et des modules de contrôle a disparu pendant le troisième passage. Les [trois exécutions du groupe interrompu](interruption.json) restent séparées, sans effet sur les moyennes. Après restauration des quatre MP4 et vérification de leurs empreintes SHA-256, le groupe entier a été repris dans le même ordre. Les 28 autres mesures restent inchangées.

## Profil mémoire du noyau autonome

Ce contrôle compare deux façons de lire les mêmes données avec le décodeur MPEG-2 de Vibe. Il est indépendant des duels avec libVLC. La sonde traite vingt fois une image intra de 3 840 × 2 160 et additionne chaque octet des trois plans. Quatre processus par mode alternent leur ordre. Les huit sommes concordent. Les valeurs sont des médianes de processus, démarrage inclus.

La vue empruntée utilise 14,2 Mio de mémoire résidente contre 26,1 Mio avec copie. Le CPU passe de 0,401 s avec copie à 0,420 s avec la vue. La réduction de mémoire s’accompagne donc ici d’un surcoût CPU de 4,7 %. L’API asynchrone du lecteur conserve des images indépendantes. Cette économie concerne la lecture synchrone avec la vue.

[Mesures des plans](plans4k.json) · [Code Rust](plans4k.rs) · [Lanceur](plans4k.py) · [Démonstration NES](../../autonome/README.md#démo-pour-nes)

## Lecture en mémoire

Chaque vidéo locale muette dure huit secondes et contient 200 images à 25 images/s. Le banc relit les fichiers avant les passages pour contrôler leur SHA-256 et limiter les variations de cache. Il démarre après deux relevés consécutifs de charge inférieure à 5,5 et d’utilisation totale du processeur inférieure à 180 % selon ps. Chaque moteur s’exécute dans son propre processus. Chaque combinaison de mode et de fichier comporte deux passages par moteur dans un ordre inversé. Le premier moteur change selon la combinaison.

Vibe Lib écrit les pixels avec `write_rgba` et libVLC remet des images RV32. Le délai mesure la première image disponible en mémoire à partir de l’initialisation. Le temps CPU utilisateur et système et le maximum de mémoire résidente viennent de wait4 pour le processus complet. Le coût CPU par image divise le CPU cumulé par le nombre de livraisons. Une livraison peut correspondre à une répétition. Le P95 est le 95ᵉ centile, au rang supérieur, des écarts absolus entre les intervalles de livraison et 40 ms. Les transitions entre processus sont exclues.

Le mode automatique laisse à chaque bibliothèque le choix du décodeur. Seule Vibe Lib indique ici, image par image, si la puce vidéo a été utilisée. Le mode logiciel désactive l’accélération chez Vibe et force avcodec sans accélération chez libVLC. Les politiques de restitution usuelles sont conservées. Deux lectures par cas décrivent une session de travail. Les démarrages varient sensiblement. La charge, les caches, la fréquence et les pilotes peuvent faire varier ces chiffres. Aucune mesure de consommation électrique n’a été réalisée.

## Contrôles de conformité

Les recommandations [UIT-T H.264.1](https://www.itu.int/rec/T-REC-H.264.1/en) et [UIT-T H.265.1](https://www.itu.int/rec/T-REC-H.265.1/en) traitent de la conformité des flux et des décodeurs. Les contrôles portent sur une sélection de huit fichiers [AVC](https://www.itu.int/wftp3/av-arch/jvt-site/draft_conformance/AVCv1/) et huit fichiers [HEVC](https://www.itu.int/wftp3/av-arch/jctvc-site/bitstream_exchange/draft_conformance/HEVC_v1/) déposés à l’UIT. Ce sous-ensemble ne confère aucune certification. Les mesures de performance relèvent du protocole du projet.

Les décodeurs Rust de Vibe Lib rendent les plans Y, U et V en ordre d’affichage. Côté libVLC, le filtre [plans](../../tools/retards/plans.c) extrait les octets visibles avant encodage, avec le format d’entrée imposé et un fil de décodage. La sortie complète est vérifiée contre le MD5 du fichier YUV fourni ou l’empreinte des pixels fournie dans l’archive. La clé `vlc_format_impose` contient ce contrôle. La clé `vlc` documente aussi la détection automatique. Une sortie absente reste indéterminée pour la conformité du décodeur.

## Commandes, son et formats

Les mires de navigation contiennent un numéro binaire dans chaque image. Deux essais par codec vérifient la pause après stabilisation, la reprise et trois sauts, à 2,8 s, 5,2 s et 1 s. La première image portant le numéro demandé ou le suivant valide le saut dans la limite de trois secondes. Les délais de reprise et de saut sont mesurés après le retour de la commande et résumés par la médiane des opérations réussies. Les deux modes d’observation diffèrent. Les délais de quelques millisecondes ou moins sont indicatifs.

Pour le son, le contrôle vérifie les impulsions d’un FLAC à 48 kHz. Les signaux sont lus par le bus TV multicanal de Vibe Lib via read_for_tv et les rappels PCM de libVLC. Les canaux sont remis dans le même ordre avant comparaison. Les fichiers de compatibilité vidéo sont des mires synthétiques de 40 images. Une ouverture réussie exige au moins une image et une fin de lecture normale. Le nombre d’images est indiqué séparément. Ces tests locaux ne qualifient ni les téléviseurs ni les conditions d’un réseau réel.

## Recalcul et reproduction

Sans aucun média, `python3 -B verifier.py` contrôle les 32 exécutions, les indicateurs, les références de pixels, les opérations de navigation et les comptages audio et vidéo. Le [journal de charge](charge.txt) contient les seuils observés. Les valeurs de `passages.jsonl` sont exprimées en microsecondes pour les horodatages, en millisecondes pour les délais, en secondes pour le CPU et en Mio pour la mémoire résidente.

### Rejouer les sondes sur macOS arm64

Utiliser un dossier de travail vide. Y placer la révision indiquée dans [provenance.json](provenance.json) sous le nom `vibe-lib`, puis y copier le **contenu** du répertoire [sondes](../m5-direct/sondes). Garder les fichiers de mesures publiés séparément. Le programme reprend un éventuel journal `passages.jsonl` là où il s’est arrêté.

Installer les outils de compilation Apple, Rust, Python 3 et FFmpeg avec les encodeurs x264, x265, VP9 et AV1. Définir quatre variables d’environnement avec des chemins absolus.

- `VLC_APP` désigne VLC.app 3.0.24 arm64 et `VLC_SRC` le dossier des [sources VLC de la même version](https://download.videolan.org/pub/videolan/vlc/3.0.24/vlc-3.0.24.tar.xz). Les modules de mesure restent dans un dossier privé.
- `FF` désigne le binaire FFmpeg. Les essais utilisent FFmpeg 9.0.
- `FILMS` désigne le répertoire des quatre MP4 de lecture. Le [script de préparation](../../tools/filmer.sh) décrit les deux plans, l’encodage et les empreintes des sources. Le banc refuse les MP4 qui diffèrent des empreintes publiées. Les contrôles de conformité, les mires de navigation, les formats et l’audio sont indépendants de ces quatre fichiers.

```bash
export A="$PWD" LAB="$PWD/modules" CARGO_TARGET_DIR="$PWD/cargo"
export VLC="$VLC_APP/Contents/MacOS"
(cd vibe-lib && bash tools/retards/compiler.sh "$VLC_APP" "$VLC_SRC" "$LAB")
cargo build --manifest-path vibe-lib/Cargo.toml --release --locked -p vibe-lib
bash build.sh
python3 -B banc.py
bash extra.sh
python3 -B formats.py
```

La commande suivante télécharge les 16 archives techniques de l’UIT. Comparer les empreintes SHA-256 de `sources.json` à celles de [qualite.json](qualite.json). Le répertoire Cargo doit contenir une seule compilation de chaque décodeur.

```bash
mkdir -p corpus
python3 -B obtenir.py
d="$A/cargo/release/deps"
rustc --edition 2024 -O plans.rs -L dependency="$d" \
    --extern rust_h264="$(ls "$d"/librust_h264-*.rlib)" \
    --extern rust_h265="$(ls "$d"/librust_h265-*.rlib)" -o plans
clang -std=gnu11 -O3 -I"$VLC/include" -L"$VLC/lib" -Wl,-rpath,"$VLC/lib" yuv.c -lvlc -lvlccore -o yuv
python3 -B conformite.py
python3 -B qualite.py
```

Pour analyser une nouvelle session complète, copier `resultats.py`, `verifier.py` et le descriptif `provenance.json` dans le dossier de travail. Actualiser le descriptif avec les versions et empreintes de cette session avant toute diffusion. Les bibliothèques et les sources multimédias conservent leurs licences respectives.


### Rejouer le contrôle de mémoire du noyau

Dans le même répertoire de travail, placer également les deux fichiers plans4k.rs et plans4k.py. La commande FFmpeg crée uniquement la mire. La mesure porte sur le processus Rust.

~~~bash
cargo build --manifest-path vibe-lib/autonome/Cargo.toml --release --locked --offline
rustc -O --edition 2024 plans4k.rs --extern vibe_autonome="$CARGO_TARGET_DIR/release/libvibe_autonome.rlib" -o plans4k
"$FF" -loglevel error -nostdin -f lavfi -i testsrc2=size=3840x2160:rate=25 -frames:v 1 -threads 1 -an -c:v mpeg2video -g 1 -bf 0 -q:v 3 -f mpeg2video intra-4k.m2v
python3 -B plans4k.py intra-4k.m2v
~~~

### Contrôles complémentaires

Pour les [trois mires de 40 images](mires40.json) en 640 × 360, la comparaison porte sur les trois plans YUV avant conversion d’affichage. La différence absolue moyenne avec les pixels de référence FFmpeg est de 0,0044 niveau en MPEG-2 et 0,0547 en MPEG-4 Visual, avec des maxima de deux et trois niveaux. Les 27 648 000 octets du HEVC Main 10 en sortie logicielle sur dix bits concordent. La sortie d’affichage de la bibliothèque reste sur huit bits.

Le [film transformé pour la NES](../../autonome/README.md#film-du-banc-sur-nes) reprend le même MP4 HEVC 4K. Les [contrôles en émulation](nes.json) sont distincts du tableau de performances.
