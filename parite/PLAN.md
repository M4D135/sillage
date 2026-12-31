# Objectif de parité

La cible est l’ensemble du lecteur VLC et de libVLC. Le point de comparaison reproductible est la distribution source [VideoLAN 3.0.24](https://download.videolan.org/pub/videolan/vlc/3.0.24/), toutes configurations confondues. L'archive inclut le cœur, la bibliothèque, le lecteur, les greffons et les recettes de dépendances. Les applications clientes externes propres à iOS et Android, les dépôts de liaisons et les ajouts de la branche de développement nécessiteront leur propre relevé versionné. Aucune équivalence avec une version 4 ou un produit mobile complet n'est acquise.

## Lire la matrice

1. [fichiers.tsv](fichiers.tsv) recense chaque fichier ordinaire de l’archive, son nombre d’octets et son SHA-256. Les chemins ci-dessous sont relatifs à la racine de cette archive.
2. [ecarts.tsv](ecarts.tsv) situe chaque repère par type, famille, nom, fichier et ligne. Filtrer sur `plugin`, `fourcc`, `alias`, `symbole`, `événement`, `option`, `action`, `commande`, `test`, `banc`, `contrib`, `dépendance` ou `liaison`. Une ligne ouverte n’a pas de preuve de parité. Une ligne partielle renvoie à [preuves.tsv](preuves.tsv), qui ne crédite que le sous-ensemble testé. Ces repères se recouvrent. Leur somme ne mesure pas un pourcentage d’avancement.
3. [plugins.tsv](plugins.tsv) rapproche les définitions de cibles Automake et les noms de `modules/MODULES_LIST`. L’en-tête du catalogue annonce 491 entrées, mais le fichier contient 496 noms. Les cibles `dmxmus`, `glinterop_dxva2` et `openapv` n'y figurent pas. Le nom `schroedinger` n'a pas de définition de cible équivalente relevée.
4. Les détections sont statiques. Les conditions de compilation, macros calculées, noms construits ou répartis sur plusieurs lignes, modules secondaires et fonctions déléguées à des versions externes doivent être contrôlés sur chaque binaire de référence. Une recette ne prouve ni l’installation ni une licence uniforme. Les 316 symboles de libVLC et 764 du cœur restent ouverts, même quand un comportement est observable dans Sillage.
5. [libvlc.tsv](libvlc.tsv) compare 314 prototypes publics détectés aux 316 noms de `lib/libvlc.sym`. Le prototype Evas apparaît uniquement côté en-tête public. Trois fonctions du manifeste ont leur déclaration en interne. Les trois prototypes VLM exclus par `#if 0` ne sont pas comptés. Un contrôle du binaire par configuration reste nécessaire.
6. Pour clôturer une fonction, conserver le média ou son générateur, la configuration, les versions, les sorties des deux lecteurs, les tolérances, le cas d'échec et le résultat reproductible par plateforme. La validation d'une interface C inclut source, ABI, propriété mémoire, ordre des événements et concurrence. Le statut partiel est le meilleur possible avant ces comparaisons.

## Scénarios de réception

Chaque ligne couvre une famille de l’inventaire. Les détails de chaque greffon, option et symbole restent à cocher séparément. La colonne centrale indique ce que Sillage couvre aujourd'hui. Le tiret indique une famille encore ouverte.

| Référence amont et périmètre | Couverture locale | Contrôle à effectuer pour atteindre la parité |
|---|---|---|
| `src/libvlc.c`, `src/modules`, `src/config` | — | Initialisation réentrante, recherche, priorité, cache de modules, configurations, migration et arrêt propre |
| `src/input/input.c`, `control.c`, `es_out.c` | Fichiers, choix par programme, ID ou PID, sauts en secondes et en pourcentage | Cycle complet arrêt, reprise, avance, retour, chapitre, boucle A/B, changements de titre et de programme sans réouverture |
| `src/input/clock.c`, `src/video_output/chrono.h` | PTS, horloge PCM et monotone, PCR 27 MHz, relève entre domaines, PID PCR dédié, DTS de reprise, retour de compteur, rupture signalée, mesure de dérive PCR globale et récente contre une réception horodatée, audio asservi sur TS à PID PCR fixe, présentation pilotée par les dates audio | Asservissement sur changement de domaine, vitesse, pause, changement de périphérique, synchro physique longue |
| `src/input/es_out_timeshift.c`, `modules/stream_filter` | Files bornées, cache de segments et index TS progressif | Prélecture, pause du direct, enregistrement et reprise sur pertes |
| `modules/access`, `src/input/stream*.c` | Fichier local ordinaire et TS non repositionnable sur entrée standard | Dossier, concaténation, descripteur générique, mémoire, archive, droits et annulation |
| `modules/access/http`, `src/network` | Client HTTP(S) pour HLS et DASH, HTTP simulé en mémoire | Mesurer connexions et TLS réels, redirections, proxy, cookies, plages, FTP, SMB, SFTP, NFS, certificats et erreurs |
| `modules/access/rtp`, `live555`, `access_srt`, `rist` | — | UDP, RTP/RTCP, RTSP, SAP/SDP, SRT, RIST, pertes, réordonnancement, reconnexion sur banc autorisé |
| `modules/demux/adaptive`, `dash`, `hls`, `smooth` | HLS TS et fMP4, DASH avec retrait de périodes contiguës, audio séparé et groupes HLS variables alignés, recalage par dates explicites, texte segmenté en direct, débit et repli | Découpages audio différents, horloge UTC, fenêtres de texte partielles, Smooth, plages et reconnexion |
| `modules/access` DVD, Blu-ray, CD, VCD | — | Images libres de droits, menus, angles, langues, navigation et extraction |
| `modules/access` capture et télévision | — | Caméra, microphone, écran, DeckLink, DShow, DVB, SAT>IP, tuner, EPG et télétexte sur matériel autorisé |
| `modules/demux/mp4`, `mkv` | MP4 classique et fragmenté, témoin CMAF, offsets signés, MKV ciblé | Marques ISO, index manquant, éditions multiples, variantes de fragments, pièces jointes, chapitres, pistes et temps variables |
| `modules/demux/mpeg`, `modules/packetizer` | TS multiprogramme de 188 octets, choix du programme, PAT multisections, PMT sur plusieurs paquets et extension numérotée, activation par version complète et CRC, déplacement de table, ajout et retrait de pistes, bascule AVC et HEVC avec huit réserves au maximum, récupération sur copie ou nouvelle image autonome, rappel des paramètres Annex B et AAC-LC ADTS | Redondance sur chemins différents, descripteurs DVB et ATSC, changement de multiplex, pistes ambiguës, PS, extensions 192 et 204 octets, flux élémentaires, PES fractionnés et changements de format |
| `modules/demux` autres conteneurs | WAV, AIFF, FLAC, Ogg audio et MP3 | AVI, ASF, CAF, DV, Real, jeux, MIDI, images, listes, formats historiques et ceux d’avformat |
| `include/vlc_fourcc.h`, `src/misc/fourcc_list.h` | Quelques identifiants reliés aux tests | Pour chaque identifiant et alias, détecter, essayer lecture ou écriture et documenter la combinaison exacte |
| `modules/codec` vidéo | AVC et HEVC logiciels, 8 bits 4:2:0 | MPEG-1/2/4, VC-1, VPx, AV1, Theora, images, entrelacé, multi-tranches, profondeur et erreurs de référence |
| `modules/hw`, VideoToolbox, MediaCodec | — | Détection matérielle effective, surfaces, copie, repli logiciel, chauffe et budget par image. Aucun décodeur matériel HEVC créé sur A8 |
| `modules/codec` audio | PCM, AAC, ALAC, FLAC, MP3 et Vorbis sur témoins | AC-3/E-AC-3, DTS, TrueHD, Opus, multicanal, MIDI, retards d’encodeur, passthrough et changements en continu |
| `src/audio_output`, `modules/audio_mixer`, `audio_filter` | Mono vers stéréo, conversion linéaire à phase continue, correction PCR bornée et sourdine | Routage, gain, volume mémorisé, spatialisation, égaliseur, tempo, normalisation et qualité du rééchantillonnage |
| `modules/audio_output` | CoreAudio local, WAV, ALSA en sourdine sur le Spark | Windows WASAPI, écoute et latence ALSA, Pulse, JACK, Android, iOS, sorties mémoire, perte de périphérique et latence mesurée |
| `src/video_output`, `modules/video_chroma` | YUV vers RGB, fenêtre Mac et X11 virtuel, image PPM | Rendu sur chaque plateforme, surfaces intégrées, accélération, HDR, gammes et matrices, ratio de pixel, rotation et plein écran |
| `modules/video_filter`, `video_splitter`, `visualization` | Niveaux de gris | Comparaisons d’images, désentrelacement, redimensionnement, correction, projection, panorama, clones et visualiseurs |
| `src/input/subtitles.c`, `modules/demux/subtitle.c` | SRT externe UTF-8, WebVTT HLS et DASH, carte 90 kHz, wvtt et stpp en fMP4 | Détection et choix, encodages, ASS, TTML complet, WebVTT enrichi, DVB, VobSub, CC, PGS, décalage et raccords |
| `modules/spu`, `text_renderer`, `src/video_output/vout_subpictures.c` | Texte bitmap latin et chevauchements WebVTT simples | Polices, typographie complexe, styles, bidirectionnel, surimpressions, OSD, zones et chevauchements |
| `src/playlist`, `modules/demux/playlist`, `meta_engine` | Inspection des pistes | M3U, XSPF, PLS, podcasts, médias récents, médiathèque, pochettes, métadonnées, tri, aléatoire, répétition et persistance |
| `modules/services_discovery`, `lib/renderer_discoverer.c` | — | Découverte, ajout et retrait à chaud, UPnP, mDNS, périphériques, rendu distant et Chromecast |
| `src/stream_output`, `modules/stream_out` | Export WAV et capture PPM limités | Chaînes sout, sélection, encodage, transcodage, sous-titres incrustés, duplication, mosaïque, statistiques, flux mémoire |
| `modules/mux`, `access_output`, `src/input/vlm.c` | Fichier WAV | Écriture et relecture TS, PS, Ogg, MP4, AVI, ASF, sorties réseau, VLM, VoD, synchronisation clients sur banc dédié |
| `modules/gui`, `src/interface` | Fenêtre vidéo minimale | Qt, Cocoa, skins, console, navigation, dialogues, préférences, clavier, accessibilité et catalogues de langues |
| `bin`, `src/libvlc-module.c`, `modules/control` | CLI propre et touches locales | Comparer chaque option, raccourci et code retour, RC, gestes, D-Bus et contrôle distant |
| `share/lua`, `modules/lua`, `modules/misc` | — | Extensions, interfaces et scripts, gestion des modules complémentaires et désactivation |
| `lib`, `include/vlc` | API Rust indépendante | 316 exports, types, énumérations, callbacks, médias et listes, lecture mémoire, égaliseur, découverte, journaux, VLM, dialogues et événements |
| `src/libvlccore.sym`, `include/vlc_plugin.h` | — | 764 exports internes, versionnement des greffons, charge, décharge et durée de vie des objets |
| `modules/keystore`, `logger`, `notify` | Erreurs locales et mesures JSON | Secrets factices, isolation, masquage des secrets dans les journaux, dialogues, notifications et gestion des erreurs système |
| `test`, `src/test`, `compat`, `modules/*/Makefile.am` | Tests Rust propres | Distinguer cibles actives, désactivées et conditionnelles, porter les assertions, tests d’intégration, robustesse et performances |
| `configure.ac`, `contrib/src`, `extras/package` | Compilation Mac arm64 | Vérifier manifeste binaire, dépendances et licences par configuration, outils de construction, installation, mise à niveau et désinstallation |

## Plateformes à qualifier

| Famille | Cibles et bancs |
|---|---|
| Apple | macOS arm64 local partiel. macOS x86_64 et iOS restent ouverts. [Banc tvOS sur Apple TV HD](../CHAMBRE.md) en mémoire, avec décodage logiciel de fichiers. L’interface de lecture, la sortie HDMI et le son synchronisé sur tvOS restent ouverts. |
| Microsoft | [Windows x64 GNU](../PLATEFORMES.md#essais-sur-pc). Exécution en mémoire vérifiée sur PC, 175 tests réussis. Win32, Windows ARM64 et conditions Windows Store restent ouverts. Contrôler Direct3D, DXVA, audio, raccourcis et installation. |
| Linux et BSD | [Linux ARM64](../PLATEFORMES.md) en mémoire et X11 virtuel avec ALSA en sourdine. Restent notamment écran physique, Linux x86_64, Wayland, framebuffer, ALSA, Pulse et VA-API, FreeBSD, OpenBSD, NetBSD et DragonFly. |
| Android | ABI ARM et x86 pertinentes, MediaCodec, AudioTrack, cycle de vie, télécommande et Android TV. |
| Autres configurations du source | Vérifier les branches BSDi, Solaris, QNX, HP-UX, OS/2, NaCl, matériel embarqué et variantes historiques. Le fait qu’une branche soit présente ne prouve pas qu’elle soit encore distribuée. |

## Ordre de travail

1. Consolider la restitution sur un corpus plus large et la comparaison différentielle. Vérifier la synchro aux sorties physiques, le coût de décodage, la consommation mémoire et les commandes de transport.
2. Étendre l’asservissement aux changements de PID PCR et aux longues ruptures. Étudier les flux radio, la correction de pertes en rafale, les changements de format et les en-têtes PES fractionnés. Couvrir les flux DASH à disponibilité UTC, les langues HLS à découpages hétérogènes et les changements de base de temps. Garder les tests locaux reproductibles.
3. Étendre les sorties, filtres, sous-titres, contrôles et listes. Traiter ensuite les chaînes de conversion et diffusion, les API compatibles et les interfaces complètes.
4. Rejouer les scénarios et les suites amont sur chaque cible. Vérifier séparément les applications externes avant toute intégration.
