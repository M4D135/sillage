# Origine, licences et dépendances

Sillage est un nom de travail indépendant. Les noms VLC, libVLC et VideoLAN identifient les projets étudiés. Aucune affiliation n’est revendiquée. Le cône, les icônes et les interfaces graphiques d’origine ne sont pas repris.

## Référence VideoLAN

- [Archive source VLC 3.0.24](https://download.videolan.org/pub/videolan/vlc/3.0.24/vlc-3.0.24.tar.xz) et [empreinte officielle](https://download.videolan.org/pub/videolan/vlc/3.0.24/vlc-3.0.24.tar.xz.sha256). SHA-256 contrôlé, signature détachée non vérifiée. Le fichier `configure.ac` donne 3.0.24 et le fichier fourni `src/revision.txt` porte la mention `3.0.24-rc1-0-g6de05adcba`. L’empreinte de l’archive fixe la référence.
- [Auteurs](parite/videolan/AUTHORS), [contributeurs et bibliothèques](parite/videolan/THANKS), [GPL](parite/videolan/COPYING) et [LGPL](parite/videolan/COPYING.LIB) conservés à l’identique. Les attributions et en-têtes propres à chaque fichier de l’archive restent à respecter en cas de réutilisation. La matrice en tire des noms et des emplacements. Le lecteur n’embarque ni le code des modules VLC ni ses bibliothèques.
- Les recettes `contrib/src`, drapeaux de configuration et bibliothèques référencées par les greffons relèvent de la cible à reproduire. Ils sont détaillés dans [la matrice](parite/ecarts.tsv). Ils ne sont pas installés par Sillage.

## Code et outils du prototype

Ce dépôt publie les sources de Sillage. Aucune licence générale n’a été choisie pour le code original du projet. Les licences et les attributions des composants tiers restent indiquées ci-dessous et dans leurs dossiers. Les paquets Cargo conservent `publish = false`.

- [Cargo.lock](Cargo.lock) fixe les versions et les sommes de contrôle Cargo. [notices/crates.tsv](notices/crates.tsv) contient auteurs, licences, dépôts et textes des dépendances résolues pour macOS arm64, outils de construction compris. Les textes identiques sont dédupliqués. Les identifiants déclarés par chaque paquet sont conservés.
- Les textes absents des paquets locaux ont été récupérés aux révisions indiquées par les métadonnées des crates. Voir [dasp MIT](https://github.com/RustAudio/dasp/blob/97c3bb9b2363c0b46ac1633858bf1054fd02a980/LICENSE-MIT), [dasp Apache](https://github.com/RustAudio/dasp/blob/97c3bb9b2363c0b46ac1633858bf1054fd02a980/LICENSE-APACHE) et [objc2](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md). La notice objc2 est identique aux quatre révisions consultées. Elle signale notamment un point à vérifier sur les SDK Apple.
- Démultiplexage et audio par [Symphonia](https://docs.rs/symphonia/0.6.1/symphonia/), vidéo par [rust_h264](https://docs.rs/rust_h264/0.6.1/rust_h264/) et [rust_h265](https://docs.rs/rust_h265/0.5.0/rust_h265/). Les implémentations de codecs sont réutilisées. L’orchestration, les corrections de temps, le rééchantillonnage, le rendu des pixels et la CLI sont en Rust.

- La version 0.2 utilise [mpeg2ts](https://docs.rs/mpeg2ts/0.6.1/mpeg2ts/) pour les paquets TS, [m3u8-rs](https://docs.rs/m3u8-rs/6.0.1/m3u8_rs/) pour les listes, [url](https://docs.rs/url/) et [ureq](https://docs.rs/ureq/3.6.1/ureq/) pour les ressources HTTP(S). Le suivi temporel, la continuité et la décision de débit sont écrits dans ce dépôt. Référence HLS utilisée pour les listes et numéros de séquence dans le [RFC 8216](https://www.rfc-editor.org/rfc/rfc8216.html).

## Ajouts de Sillage 0.3

- [roxmltree 0.21.3](https://docs.rs/roxmltree/0.21.3/roxmltree/) sert à la lecture XML des MPD. Ses notices MIT et Apache sont référencées dans le relevé des 127 paquets résolus. Le démultiplexage des fragments, la chronologie DASH et la récupération après pertes sont en Rust dans ce dépôt.
- Références techniques consultées pour le [transport MPEG-TS](https://www.itu.int/rec/T-REC-H.222.0/en), les [fragments ISO BMFF](https://www.w3.org/TR/mse-byte-stream-format-isobmff/), les [horodatages DASH](https://dashif.org/Guidelines-TimingModel/) et les [listes HLS](https://www.rfc-editor.org/rfc/rfc8216.html). Ces lectures ne valent pas certification de conformité.
- Le banc indépendant [temoin-vlc.c](tools/temoin-vlc.c) utilise en C l’API publique de libVLC. Les liaisons à libVLC restent limitées aux outils de mesure. La [distribution officielle de VLC 3.0.24 arm64](https://download.videolan.org/pub/videolan/vlc/3.0.24/macosx/) a été montée en lecture seule pour la comparaison. L’empreinte [SHA-256 publiée](https://download.videolan.org/pub/videolan/vlc/3.0.24/macosx/vlc-3.0.24-arm64.dmg.sha256) et la signature du paquet applicatif ont été vérifiées. La signature détachée du DMG n’a pas été vérifiée. Le paquet Sillage ne contient ni le DMG, ni les bibliothèques, ni les en-têtes de développement de VLC.

## Ajouts de Sillage 0.4

Les modifications de cette version emploient les mêmes bibliothèques et licences. La sélection des pistes, la lecture des périodes, les transitions de table et le traitement des sous-titres sont écrits en Rust dans ce projet. Le banc de référence C utilise désormais un tampon distinct par image. Le paquet n’intègre aucune nouvelle bibliothèque native.

Les contrôles s’appuient sur les [groupes HLS](https://www.rfc-editor.org/rfc/rfc8216.html#section-4.3.4.1), les [repères temporels HLS](https://www.rfc-editor.org/rfc/rfc8216.html#section-3.5), le [format WebVTT](https://www.w3.org/TR/webvtt1/), le [modèle temporel DASH-IF](https://dashif.org/Guidelines-TimingModel/) et le [transport H.222.0](https://www.itu.int/rec/T-REC-H.222.0/en). Les textes et les mires de ce dépôt sont synthétiques.

## Ajouts de Sillage 0.5

Le changement de version ne modifie aucune dépendance du lecteur. Le décodage des échantillons de texte réutilise le lecteur de boîtes ISO BMFF du dépôt et roxmltree pour le XML. Les tests emploient des tables MPEG-TS recalculées sur la mire d’origine, des fragments de texte construits localement et des impulsions AAC de synthèse. Le programme C de comparaison appelle uniquement le libVLC du paquet officiel monté séparément. Ni ce binaire de test ni VLC ni FFmpeg ne sont inclus dans le ZIP.

Les références utilisées comprennent le [transport H.222.0](https://www.itu.int/rec/T-REC-H.222.0/en), les [groupes de rendus HLS](https://www.rfc-editor.org/rfc/rfc8216.html#section-4.3.4.1.1), le [modèle temporel DASH-IF](https://dashif.org/Guidelines-TimingModel/), le [format de flux ISO BMFF](https://www.w3.org/TR/mse-byte-stream-format-isobmff/), [WebVTT](https://www.w3.org/TR/webvtt/) et [TTML2](https://www.w3.org/TR/ttml2/). Les cas couverts sont explicités dans [la validation](VALIDATION.md). Ils ne certifient pas un profil complet ISO/IEC 14496-30 ou IMSC.

## Ajouts de Sillage 0.6

Le lecteur Rust analyse directement les en-têtes TS et PES nécessaires, les tables et leurs CRC. La dépendance [mpeg2ts 0.6.1](https://docs.rs/mpeg2ts/0.6.1/mpeg2ts/) reste dans les dépendances de développement pour fabriquer des variantes de test. Ses notices sont conservées. Les [mires de bascule](tools/bascule.py) et le [contrôle indépendant](tools/comparer-bascule.py) utilisent le même FFmpeg externe que la version précédente. Le témoin C reste séparé.

La référence [UIT-T H.222.0, édition de mars 2017](https://www.itu.int/rec/dologin_pub.asp?id=T-REC-H.222.0-201703-S%21%21PDF-E&lang=e&type=items) décrit la PAT et la table de programme. Les champs section_number et last_section_number valent zéro dans une PMT standard. L’assemblage de plusieurs sections PMT numérotées est une extension de lecture de Sillage pour les flux atypiques. Les tables peuvent traverser des frontières de paquets de transport.

## Ajouts de Sillage 0.7

Les dépendances Cargo sont inchangées. Le lecteur et le moniteur PCR sont en Rust. Les quatre nouveaux fichiers TS courts sont des variantes synthétiques de deux mires du dépôt, fabriquées par [reserves.py](tools/reserves.py) avec la bibliothèque standard de Python. Les comparaisons de pixels utilisent les plans décodés séparément par FFmpeg sur les services sources. Le banc de réception utilise les paquets synthétiques d’un processus local. La mire supplémentaire de cinq minutes du ZIP est fabriquée à partir de la mire AVC et AAC du dépôt par [continu.rs](examples/continu.rs). Aucun logiciel externe supplémentaire n’est livré.

Les entrées partielles de la matrice pour [le traitement AVC](https://code.videolan.org/videolan/vlc/-/blob/3.0.24/modules/packetizer/h264.c) et [le traitement HEVC](https://code.videolan.org/videolan/vlc/-/blob/3.0.24/modules/packetizer/hevc.c) concernent la conservation et la réutilisation des paramètres. Les parseurs de tranches, les points de reprise SEI et la gestion complète des ensembles par identifiant restent ouverts.

## Ajouts de Sillage 0.8

Aucune nouvelle dépendance du lecteur. La boucle de correction du débit et la présentation vidéo utilisent Rust, CPAL et les dates de sortie fournies par CoreAudio. Le repère amont de la matrice est [le traitement de la dérive en sortie audio](https://code.videolan.org/videolan/vlc/-/blob/3.0.24/src/audio_output/dec.c). Le contrôleur local a son propre algorithme.

Le [comparateur C](tools/perf-vlc.c) est compilé avec Clang et lié séparément au libVLC du [DMG arm64 3.0.24 de VideoLAN](https://download.videolan.org/pub/videolan/vlc/3.0.24/macosx/vlc-3.0.24-arm64.dmg). SHA-256 du DMG utilisé `64a89d93cdd30b0e97131743e246373db82d6826ea882d265d46d74b136da2b7`. La signature de VLC.app a passé `codesign --verify --deep --strict`. Les programmes Python produisent les mires via FFmpeg 9.0, pilotent les lecteurs et relèvent les mesures avec `ps` et `wait4`. Ces outils restent extérieurs au binaire Sillage.

## Ajouts de Sillage 0.9

La fenêtre utilise [winit 0.30.13](https://docs.rs/winit/0.30.13/) et [softbuffer 0.4.8](https://docs.rs/softbuffer/0.4.8/). Les trois fichiers Objective-C de minifb ne font plus partie de la compilation. Leurs notices historiques restent archivées. Le relevé macOS recense 150 dépendances résolues, développement compris. Pour [dispatch 0.2.0](https://github.com/SSheldon/rust-dispatch/tree/82d6c7a5b75dc0c71c3f46f87bb6c16a476f7748), le paquet et le dépôt déclarent MIT sans fichier de licence séparé. La [notice](notices/dispatch-0.2.0-MIT.txt) conserve l'auteur et indique la provenance du texte standard.

Le lecteur emploie la fonction de lecture du SPS exposée par `dev-internals` dans la version verrouillée de rust_h264. La conversion NEON utilise les fonctions de Rust et [bytemuck](https://docs.rs/bytemuck/) pour les tableaux de taille fixe. Un appel Rust `unsafe` isolé dans `src/video.rs` permet d’utiliser les instructions NEON uniquement si la cible les garantit à la compilation. Les autres cibles gardent le calcul scalaire. Cela ne transforme pas les décodeurs vidéo logiciels en décodeurs matériels.

Le correctif expérimental de laboratoire `tools/cabac-09.patch` s’appuie sur [rust_h264 0.6.1](https://crates.io/crates/rust_h264/0.6.1) et ses attributions [MIT](notices/rust_h264-LICENSE-MIT.txt) et [Apache-2.0](notices/rust_h264-LICENSE-APACHE.txt). Il comprend une variante de contrôle proposée par Glimmer sur le Spark. La version 0.9 livrée ne l’applique pas.

## Parties non Rust

- Les [liaisons directes](mesures/liaisons-09.txt) du binaire Mac sont QuartzCore, Foundation, CoreGraphics, ApplicationServices, CoreVideo, Carbon, AppKit, libSystem, libobjc, Security, CoreFoundation, libiconv, AudioToolbox, CoreAudio, ColorSync et CoreServices. La fenêtre appelle les API Apple via les liaisons Rust à Objective-C. CPAL s’appuie sur CoreAudio. Pour HTTPS, native-tls et security-framework utilisent les services TLS et les certificats du système Apple, y compris sans sortie de bureau.
- Les témoins C de libVLC et les scripts de banc Python et shell restent dans `tools/` du dépôt pour reproduire les comparaisons. Ils ne font pas partie du programme distribué localement. Les archives de notices, le relevé des [liaisons de la 0.8](mesures/liaisons-08.txt) et l’historique des mesures sont conservés.
- Le SDK macOS, Clang et l’éditeur de liens Apple participent à la construction. Le mode sans fonctionnalités par défaut enlève les deux sorties de bureau. Il utilise toujours les bibliothèques système requises par la bibliothèque standard de Rust. Les dépendances natives des autres cibles restent à mesurer avant de les annoncer comme prises en charge.
- Python 3 sert à l’inventaire et à la fabrication des tests. La génération des médias a utilisé FFmpeg 9.0 fourni par imageio-ffmpeg 0.8.2 avec libx264, libx265, libmp3lame, libvorbis et les encodeurs intégrés. Seules les mires originales et les impulsions synthétiques sont conservées. Aucun de ces outils n’est invoqué par le lecteur ou par les tests Rust. Le contrôle utilise aussi Git, curl, shasum et otool.

## Ajouts de Sillage 0.10

Les sources de rust_h264 et rust_h265 sont maintenant intégrées et modifiées. Les [origines et modifications](codecs/ORIGINES.md) détaillent les révisions, les licences, les empreintes des deux paquets et celles des corpus de validation. Ces corpus restent séparés du lecteur. Le relevé macOS comprend 158 dépendances résolues, tests inclus. Les nouvelles dépendances de sha2 servent aux tests internes du décodeur HEVC.

Le lecteur utilise des intrinsics de Rust pour ARM64 et des déclarations Rust des API macOS. Le [relevé des liaisons](mesures/liaisons-10.txt) liste les bibliothèques et frameworks système. Les bibliothèques C et Objective-C du système, le SDK et les outils de compilation restent externes à Rust. La génération des médias emploie FFmpeg 9.0 avec libx264 et libx265. Le laboratoire emploie aussi Python, Bash, le compilateur C pour le témoin libVLC et LLVM pour les profils de compilation. Ces outils et la copie indépendante de VLC ne font pas partie du lecteur distribué localement.

## Ajouts de Sillage 0.11

La version 0.11 conserve les mêmes versions des dépendances de la 0.10. Voir les [modifications apportées aux deux codecs](codecs/ORIGINES.md), l’[audit arm64](mesures/liaisons-11-arm64.txt) et l’[audit M5](mesures/liaisons-11.txt). Les API macOS utilisées incluent les bibliothèques d’exécution C et Objective-C du système. La réserve vidéo utilise les fils d’exécution et les canaux de la bibliothèque standard Rust. Les mesures externes de cette version emploient à nouveau les outils de laboratoire indiqués ci-dessus. Aucun code de VLC ou de FFmpeg n’entre dans les exécutables Sillage.

## Ajouts de Sillage 0.12

Le lecteur active directement les liaisons Rust `objc2`, `objc2-foundation`, `objc2-io-surface` et `objc2-quartz-core` déjà recensées dans les [notices](notices/crates.tsv). Le module [macOS](src/macos.rs) appelle les API système de gestion du fil de décodage, de la fenêtre et des surfaces partagées. Il ne fait appel à aucun décodeur vidéo système. Les liaisons directes [M5](mesures/liaisons-12.txt) et [arm64](mesures/liaisons-12-arm64.txt) sont relevées séparément.

Les 17 liaisons système observées sont AppKit, ApplicationServices, AudioToolbox, Carbon, ColorSync, CoreAudio, CoreFoundation, CoreGraphics, CoreServices, CoreVideo, Foundation, IOSurface, QuartzCore, Security, libSystem.B.dylib, libiconv.2.dylib et libobjc.A.dylib.

Le laboratoire ajoute un témoin Objective-C `tools/fenetre-vlc.m` pour ouvrir une vue AppKit et observer libVLC. Les témoins C et Objective-C, Clang, Python, Bash, FFmpeg avec libx264, libx265 et son encodeur AAC, VLC et ses modules sont externes au moteur. Les outils de mesure utilisent aussi les utilitaires macOS `ps`, `system_profiler`, `otool`, `codesign`, `sample` et `llvm-profdata`. Aucun binaire VLC, extrait du code de VLC ou média d’abonnement ne fait partie du paquet.

## Sillage 0.13

Cette version conserve les dépendances de la 0.12. Les [changements aux deux décodeurs](codecs/ORIGINES.md) restent en Rust. Les exécutables [arm64](mesures/liaisons-13-arm64.txt) et [M5](mesures/liaisons-13.txt) utilisent les services système de macOS recensés ci-dessus. Les témoins externes servent aux essais. Sillage n’incorpore aucun code de VLC ou de FFmpeg. Il ne fournit pas de décodage matériel HEVC sur l’A8.

## Sillage 0.14

Aucune dépendance ajoutée. Les [modifications du décodeur](codecs/ORIGINES.md) utilisent les intrinsics Rust de `core::arch::aarch64` pour NEON sur les cibles compatibles. Les deux relevés de liaisons [arm64](mesures/liaisons-14-arm64.txt) et [M5](mesures/liaisons-14.txt) permettent de contrôler les bibliothèques système. Les témoins C et Objective-C et les outils Python et shell restent dans le dépôt de laboratoire, hors paquet. Le lecteur appelle les fonctions système `mach_timebase_info`, `mach_absolute_time` et `mach_wait_until` de macOS pour l’attente de présentation sans fenêtre et pour les fichiers locaux avec fenêtre. La voie portable utilise la bibliothèque standard Rust.

## Sillage 0.15

Aucune nouvelle dépendance du lecteur. Les [liaisons du programme M5](mesures/liaisons-15.txt) et [celles de la version arm64](mesures/liaisons-15-arm64.txt) détaillent le recours aux services système de macOS. Les appels NEON du [code modifié](codecs/ORIGINES.md) utilisent les intrinsics Rust. Les exécutables ne contiennent ni libVLC ni les outils du banc externe.

Le comparatif utilise des prises de vues de Wikimedia Commons. Les vidéos et les copies de travail ne sont pas redistribuées dans le paquet.

- [Aerial view of snowy landscape](https://commons.wikimedia.org/wiki/File:Aerial_view_of_snowy_landscape.webm), Mecha.Me, [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). Extrait à partir de la troisième seconde.
- [Chicago Day and Night](https://commons.wikimedia.org/wiki/File:Chicago_Day_and_Night.webm), eli noto, [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). Extrait à partir de la quinzième seconde.

Le laboratoire a assemblé deux plans de cent images, changé la cadence en 25 images/s, produit une réduction en 1080p et réencodé le 1080p et le 2160p en H.264 et HEVC. Un signal sinusoïdal stéréo synthétique a été ajouté pour les passages avec son. Le laboratoire emploie FFmpeg, x264, x265, les pilotes C et Objective-C de libVLC, Python et des scripts shell pour préparer, vérifier et comparer les fichiers. Pour la mesure séparée sur Apple TV HD (tvOS 26.6.1), un hôte UIKit/Swift minimal et un témoin `AVFoundation` isolé ont été compilés sur le disque de travail hors dépôt puis désinstallés de l’appareil. Le logiciel livré ne les requiert pas pour sa lecture.

## Banc Chambre du 30 décembre 2026

Les deux mêmes plans et le même signal de test ont servi au nouveau montage de 200 images en 720p. Les MP4 1080p et 2160p avec son sont identiques à ceux de la campagne Mac 0.15. FFmpeg, x264 et x265 sont utilisés hors du lecteur pour préparer les fichiers.

Le banc de Sillage et son délégué UIKit sont écrits en Rust. Les dépendances de développement supplémentaires sont les liaisons Rust `libc`, `objc2` et `objc2-foundation`. Le code utilise les API de tvOS pour la fenêtre de progression, le processus, les fils et l’horloge. Les [liaisons directes observées](mesures/tvos-banc-16.json) sont UIKit, Foundation, CoreFoundation, Security, libobjc, libiconv et libSystem. La bibliothèque de lecture n’utilise aucun décodeur de ces services. Le lecteur ne contient ni libVLC, ni FFmpeg, ni accès au décodage VideoToolbox.

Le [témoin Objective-C](tools/tvos/temoin.m) est un exécutable indépendant de mesure. Il utilise [TVVLCKit 3.7.3 fourni par VideoLAN](https://download.videolan.org/pub/cocoapods/prod/TVVLCKit-3.7.3-319ed2c0-79128878.tar.xz) et ses composants natifs, dont libVLC et avcodec. Son fichier COPYING.txt est identique à la [LGPL 2.1](parite/videolan/COPYING.LIB) conservée dans ce dépôt. Le framework et les applications de test signées ne sont pas redistribués. La signature et les lancements ont utilisé les outils d’Apple. Les contrôles hors ligne et le rapport utilisent Python 3 et sa bibliothèque standard.

## Sillage 0.16.0

Le [relevé Cargo](notices/crates.tsv) regroupe 203 paquets des trois cibles, y compris les outils et tests. [Le script des notices](tools/notices.py) conserve les textes distribués par leurs auteurs. La dépendance directe `windows-sys` du banc sert aux compteurs CPU et mémoire de Windows.

Le décodage multimédia, la synchronisation, le lecteur et le vérificateur de paquet sont en Rust. Le [relevé des liaisons système](mesures/liaisons-16.txt) précise les dépendances natives. Sur Linux, CPAL utilise ALSA, la fenêtre utilise X11 avec XCB et le transport HTTPS utilise OpenSSL. Sur Windows, les liaisons Win32 servent notamment à la fenêtre et à WASAPI, et Schannel fournit TLS. Le chargement dynamique et les pilotes peuvent ajouter des composants du système. La compilation croisée emploie la chaîne GNU MinGW-w64. Aucun paquet ne fournit de copie de VLC, de FFmpeg ni de serveur graphique. Le témoin libVLC est un outil C séparé, piloté par Python pour les mesures.

### Mesures Windows

Le rendu couleur x86-64 utilise les fonctions SSE2 de `core::arch` dans [le module vidéo](src/video.rs). Aucun nouvel emprunt de code ou de bibliothèque multimédia. Les plans YUV et les pixels RVB sont traités en Rust. Sur Windows, les interfaces système et les bibliothèques liées par la chaîne GNU restent nécessaires.

Le [témoin C](tools/perf-vlc.c) et [la sonde](tools/retards/sonde.c) appartiennent uniquement au banc de comparaison. Ils utilisent les [en-têtes officiels de VideoLAN 3.0.21](https://download.videolan.org/pub/videolan/vlc/3.0.21/vlc-3.0.21.tar.xz) et les DLL de VLC installées sur le PC. L’index indépendant des images est produit avec FFmpeg. Ces outils et DLL ne sont ni liés au lecteur Rust ni distribués avec lui. Les noms VLC et VideoLAN identifient la référence externe.

## Moteur intégrable

Le [paquet `sillage-lecteur`](lecteur/README.md) reprend les bibliothèques du lecteur, sans fenêtre ni transport HTTP. Le son passe par CPAL sur macOS et Windows. Sur Linux, [libloading 0.8](https://docs.rs/libloading/0.8.9/libloading/) ouvre la bibliothèque ALSA du système au premier son, à travers son API publique. Aucun en-tête ni aucune copie d’ALSA n’est distribué. Le mélange, l’horloge et le [rééchantillonnage](lecteur/src/resample.rs) sont écrits en Rust dans ce dépôt. [LICENCES.txt](lecteur/LICENCES.txt) réunit les notices à joindre à une application qui emploie ce paquet.

Sur macOS, ce paquet active la fonction `materiel`. Le [décodage par la puce](src/hardware.rs) appelle alors VideoToolbox, CoreMedia, CoreVideo et CoreFoundation, fournis par le système, à travers leurs API publiques déclarées en Rust. Le lecteur de bureau des comparatifs n’active pas cette fonction et garde ses décodeurs Rust.

## Dock Player Lite

Le lecteur emploie winit, softbuffer et ab_glyph. Sa police Ubuntu Light provient de la dépendance epaint_default_fonts. La [licence de la police Ubuntu](notices/Ubuntu-Light-UFL.txt) accompagne les archives. Le fichier vidéo de démonstration a été créé pour Sillage avec le script tools/traversee.py.
