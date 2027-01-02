# <img src="player/icon.png" width="36" height="36" alt=""> Vibe Lib

**Vibe Lib** est le moteur vidéo Rust de [Vibe Player](https://github.com/M4D135/vibe-player). Pour l’essayer, lancez **Vibe Player Lite** et choisissez **Lire la démo**. Vous pouvez aussi déposer une vidéo, plusieurs fichiers ou une playlist locale M3U ou M3U8. Le lecteur fonctionne sans compte ni installation de VLC.

[Site de téléchargement](https://flux.estrasse.fr/vibe-lib/) · [Toutes les versions](https://github.com/M4D135/vibe-lib/releases) · [Résultats par machine](#vibe-lib-dans-vibe-player) · [Commandes de Lite](player/README.md) · [Bibliothèque Rust](lecteur/README.md) · [Licences](TIERS.md)

## Télécharger Vibe Lib 0.17.0

| Système | Vibe Player Lite | À ouvrir après extraction | Outils en terminal |
| --- | --- | --- | --- |
| Windows x64 | [ZIP Windows](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-player-lite-Windows-x64.zip) | `Vibe Player Lite.exe` | [Vibe Lib](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-lib-tools-Windows-x64.zip) |
| macOS sur puce Apple | [ZIP Mac](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-player-lite-macOS-arm64.zip) | `Vibe Player Lite.app` | [Vibe Lib](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-lib-tools-macOS-arm64.zip) |
| Linux x64 | [ZIP Linux x64](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-player-lite-Linux-x64.zip) | `vibe-player-lite` | [Vibe Lib](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-lib-tools-Linux-x64.zip) |
| Linux ARM64 | [ZIP Linux ARM64](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-player-lite-Linux-arm64.zip) | `vibe-player-lite` | [Vibe Lib](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-lib-tools-Linux-arm64.zip) |

**Pour les développeurs** · [Sources de vibe-lib 0.1.2 et de son espace Cargo](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-lib-Rust.zip) · [Intégration dans une application](lecteur/README.md)

Le ZIP de la bibliothèque se compile indépendamment de Lite, sans interface graphique. La démo de Lite dure 12 secondes et reste muette. Les fichiers MP4 et Matroska en H.264 ou HEVC progressif 8 bits 4:2:0 sont pris en charge dans les [limites du moteur](lecteur/README.md#ce-qui-est-lu). Les outils en terminal incluent cinq contrôles hors ligne avec leurs mires. Les versions Linux sont construites sur Ubuntu 24.04 pour X11 ou XWayland. La signature macOS est locale, sans notarisation. [Empreintes SHA-256 des téléchargements](https://github.com/M4D135/vibe-lib/releases/latest/download/SHA256SUMS.txt)

**Apple TV et Android TV** · La [bibliothèque TV autonome](https://github.com/M4D135/vibe-lib/releases/download/tv-0.17.0-r2/vibe-lib-Rust-TV.zip) ([guide](lecteur/README.md#apple-tv-et-android-tv)) prend en charge les films UHD jusqu’à 3840 × 2160 dans Vibe Player et les pistes compatibles en PCM 5.1 et 7.1. Si l’ouverture de la sortie multicanale échoue, elle réessaie en stéréo.

## Utiliser Vibe Lib

- **Lire un fichier** · Depuis les sources, lancer `cargo run --release --locked --bin vibe-lib -- film.mp4` avec les prérequis du [guide](GUIDE.md).
- **Intégrer le moteur** · Le paquet `vibe-lib` fournit les images, le son et les commandes de lecture à une autre application. Son [guide d’intégration](lecteur/README.md) décrit les formats et la réserve mémoire facultative.
- **Comparer les versions** · Les [mesures 4K](LECTURE-4K.md) et les [résultats par plateforme](PLATEFORMES.md) identifient les révisions, les conditions et les limites de chaque série.

## Vibe Lib et libVLC sur le Mac M5

[Protocole, mesures et sondes](mesures/m5-2027-01-02/README.md)

Le 2 janvier 2027, sur MacBook Air M5, [Vibe Lib 5d3841f](https://github.com/M4D135/vibe-lib/tree/5d3841f475cd5c03eb8f3a0eafbbc0d8cf53b403) a consommé **71,5 % de temps CPU en moins par image en automatique** et **44,4 % de moins en logiciel** que libVLC 3.0.24. Sur les huit comparaisons, le pic moyen de mémoire résidente, le délai de première image et l’écart P95 sont plus bas pour Vibe Lib.

**Vibe Lib / libVLC** dans chaque cellule. Deux lectures par moteur et par ligne. Le temps CPU est rapporté aux images livrées. Le pic mémoire et le délai sont moyennés. Les images et les intervalles d’au moins 80 ms sont cumulés. Le P95 porte sur l’écart absolu à la cadence de 40 ms.

| Mode | Vidéo | CPU (ms/image) | Pic (Mio) | Début (ms) | Images / 400 | Écart P95 (ms) | ≥ 80 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Automatique | H.264 1080p | 1,47 / 9,24 | 50,1 / 104,4 | 70,5 / 2304,6 | 400 / 386 | 0,74 / 2,27 | 0 / 0 |
| Automatique | H.264 4K | 6,04 / 15,34 | 149,0 / 266,3 | 74,9 / 767,7 | 400 / 388 | 3,71 / 5,01 | 0 / 1 |
| Automatique | HEVC 1080p | 2,22 / 9,70 | 50,2 / 103,7 | 51,8 / 765,4 | 400 / 388 | 1,84 / 4,22 | 0 / 1 |
| Automatique | HEVC 4K | 3,52 / 12,14 | 150,3 / 260,6 | 64,3 / 1143,8 | 400 / 388 | 2,79 / 4,35 | 0 / 2 |
| Logiciel | H.264 1080p | 8,19 / 15,75 | 109,8 / 223,4 | 34,3 / 1378,1 | 400 / 398 | 0,73 / 2,45 | 0 / 0 |
| Logiciel | H.264 4K | 17,55 / 32,02 | 226,5 / 637,4 | 92,6 / 1115,2 | 400 / 400 | 1,75 / 5,44 | 0 / 0 |
| Logiciel | HEVC 1080p | 9,91 / 16,39 | 106,2 / 255,6 | 45,7 / 836,2 | 400 / 400 | 1,80 / 4,48 | 0 / 0 |
| Logiciel | HEVC 4K | 19,12 / 34,29 | 252,1 / 774,0 | 134,0 / 1133,3 | 400 / 400 | 1,44 / 5,28 | 0 / 0 |

Sur les 32 lectures, Vibe Lib livre 3 200 images et libVLC 3 148. Un rappel peut contenir une image répétée. Aucun intervalle n’atteint 80 ms chez Vibe Lib, contre quatre chez libVLC. Ces mesures incluent l’initialisation de chaque processus et de ses modules. Les vidéos de huit secondes et la sortie en mémoire favorisent les démarrages rapides. Le mode automatique de libVLC peut limiter l’accélération avec cette sortie. Le banc ne mesure ni la consommation électrique, ni le son, ni l’affichage à l’écran.

[Contrôles complémentaires de navigation, audio et conformité](mesures/m5-memoire/README.md)

Les deux moteurs réussissent les 12 sauts et les 16 contrôles de canaux audio. Les pixels correspondent aux références de l’UIT sur 16 séquences chez Vibe Lib et 15 chez libVLC. La sonde libVLC ne rend aucun pixel sur une séquence HEVC. Ce cas reste indéterminé. Les mesures de performance relèvent du protocole du projet, sans certification de l’UIT.

**Formats** · Vibe Lib ouvre 8 extraits sur 10, avec 40 images sur 40 pour chacun des huit. libVLC ouvre les dix. VP9 en WebM et AV1 en MP4 restent à implémenter dans Vibe Lib.

### Noyau vidéo sans dépendance externe

Le [noyau autonome](autonome/README.md) décode deux profils en Rust sûr, MPEG-2 progressif et MPEG-4 Visual simple, avec images I et P. La vue empruntée évite de copier les plans. En [émulation Amiga](autonome/amiga/README.md), Vibe Lib lit directement une mire MPEG-2 de 64 × 48 sans conversion préalable. L’A500 avec extension atteint 0,51 image/s et l’A1200 atteint 2,67 images/s pour une source à 25 images/s. Le décodage direct sur NES reste à réaliser. L’ensemble de Vibe Lib conserve ses [composants tiers](TIERS.md), notamment pour H.264, HEVC et l’audio.

## Vibe Lib dans Vibe Player

**1ᵉʳ janvier 2027** · [Vibe Player 0.3.3](https://github.com/M4D135/vibe-player/releases/tag/v0.3.3) et [Vibe Lib 0.17.0](https://github.com/M4D135/vibe-lib/releases/tag/v0.17.0). Le mode Automatique démarre avec Vibe Lib sur ordinateur. Une préférence VLC déjà enregistrée reste valable. VLC reste disponible pour les formats et fonctions qui nécessitent un relais.

**Lire les résultats** · Un écart négatif indique que Vibe Lib utilise moins de temps processeur. Le point vert exige une comparaison des images et des pistes réussie, un temps CPU strictement inférieur et aucune perte des deux côtés. Une égalité, une perte ou une lecture incomplète ne vaut jamais une victoire.

<!-- duels-dock -->

### VPS · Linux x64 · 4/4

Ubuntu 24.04 en machine virtuelle KVM, huit processeurs virtuels. Vibe Player 0.3.3 et VLC 3.0.20, décodage logiciel.

| Vidéo | CPU Vibe Lib | CPU VLC | Écart CPU | Pertes Vibe Lib / VLC | Verdict |
| --- | ---: | ---: | ---: | ---: | --- |
| H.264 1080p | 5,43 s | 6,28 s | −13,5 % | 0 / 0 | 🟢 Vibe Lib |
| H.264 4K | 22,10 s | 24,40 s | −9,4 % | 0 / 0 | 🟢 Vibe Lib |
| HEVC 1080p | 6,72 s | 7,78 s | −13,7 % | 0 / 0 | 🟢 Vibe Lib |
| HEVC 4K | 29,71 s | 31,18 s | −4,7 % | 0 / 0 | 🟢 Vibe Lib |

Ces mesures concernent le VPS, dont les processeurs sont partagés. Elles ne prédisent pas celles de tous les ordinateurs Linux.

### Mac M5 · macOS ARM64 · Auto 4/4 · Logiciel 4/4

**Auto** · Apple Silicon, Vibe Player 0.3.3 et VLCKit 3.0.23. Vibe Lib utilise la puce vidéo. **Logiciel** · La [compilation de contrôle](https://github.com/M4D135/vibe-player/tree/775712f8a42578a40c2c22942c35e855c510727d) désactive la puce pour les deux lecteurs avec `--verify-engines-cpu`. Le moteur de bureau reste à la révision 0.17.0.

| Vidéo | CPU Vibe Lib | CPU VLC | Écart CPU | Pertes Vibe Lib / VLC | Verdict |
| --- | ---: | ---: | ---: | ---: | --- |
| Auto · H.264 1080p | 0,43 s | 2,02 s | −78,8 % | 0 / 0 | 🟢 Vibe Lib |
| Auto · H.264 4K | 1,04 s | 3,73 s | −72,0 % | 0 / 0 | 🟢 Vibe Lib |
| Auto · HEVC 1080p | 0,37 s | 1,08 s | −66,0 % | 0 / 0 | 🟢 Vibe Lib |
| Auto · HEVC 4K | 1,07 s | 3,29 s | −67,3 % | 0 / 0 | 🟢 Vibe Lib |
| Logiciel · H.264 1080p | 2,80 s | 4,86 s | −42,5 % | 0 / 0 | 🟢 Vibe Lib |
| Logiciel · H.264 4K | 5,09 s | 8,49 s | −40,1 % | 0 / 0 | 🟢 Vibe Lib |
| Logiciel · HEVC 1080p | 1,79 s | 4,01 s | −55,5 % | 0 / 0 | 🟢 Vibe Lib |
| Logiciel · HEVC 4K | 6,12 s | 14,55 s | −57,9 % | 0 / 0 | 🟢 Vibe Lib |

Ces résultats mesurent l’intégration dans Vibe Player avec VLCKit. Le [comparatif direct sur M5](mesures/m5-2027-01-02/README.md) utilise les bibliothèques sans interface graphique.

### HP · Windows x64 · 4/4

Windows 11, Intel Core Ultra 5 325. Vibe Player 0.3.3 et VLC 3.0.21.

| Vidéo | CPU Vibe Lib | CPU VLC | Écart CPU | Pertes Vibe Lib / VLC | Verdict |
| --- | ---: | ---: | ---: | ---: | --- |
| H.264 1080p | 5,35 s | 7,39 s | −27,7 % | 0 / 0 | 🟢 Vibe Lib |
| H.264 4K | 17,89 s | 23,95 s | −25,3 % | 0 / 0 | 🟢 Vibe Lib |
| HEVC 1080p | 5,02 s | 6,50 s | −22,8 % | 0 / 0 | 🟢 Vibe Lib |
| HEVC 4K | 19,42 s | 25,53 s | −23,9 % | 0 / 0 | 🟢 Vibe Lib |

Les vidéos du banc sont muettes. Les six contrôles de passage au moteur VLC sont exécutés séparément.

<!-- fin-duels-dock -->

### Méthode

Les deux moteurs lisent les mêmes extraits muets de huit secondes à 25 images/s. Le banc de Vibe Player mesure 175 images par passage, de la dixième à la 185ᵉ, conversion pour l’interface comprise. Les colonnes CPU additionnent les temps affichés des deux passages de chaque moteur, dans l’ordre Vibe Lib, VLC, VLC puis Vibe Lib. Le banc calcule l’écart avant arrondi. Les pertes sont celles signalées par chaque moteur pendant ces passages. Les résultats dépendent du matériel et de sa charge.

Pour reproduire un duel, lancer `dock-iptv --verify-engines film.mp4` avec le programme de Vibe Player adapté au système. Pour imposer le décodage logiciel aux deux lecteurs, utiliser `dock-iptv --verify-engines-cpu film.mp4` avec la compilation de contrôle. Pour vérifier les tableaux, lancer `python3 -B tools/duels-dock.py --check` à la racine de Vibe Lib.

[Mesures et empreintes des programmes](mesures/duels-dock.json) · [Contrôles de Vibe Player](https://github.com/M4D135/vibe-player/actions/runs/53148181981)

## Mémoire du lecteur

**Vibe Player Lite sur le VPS** · La fenêtre de 900 × 552 sous X11 sur écran virtuel atteint 10,5 Mio à l’accueil. Les pics de mémoire résidente du processus, en ouvrant chaque film séparément, atteignent 122 Mio en H.264 1080p, 331 Mio en H.264 4K, 123 Mio en HEVC 1080p et 498 Mio en HEVC 4K. Chaque vidéo a été suivie du démarrage automatique du titre suivant. Ces relevés du lecteur léger sont distincts des duels du lecteur complet.

Sur le VPS Linux x64, le passage de neuf à quatre images en attente pour le H.264 4K réduit le pic de mémoire résidente de **415,7 à 355,6 Mio** dans une sonde isolée de la bibliothèque, soit 14,5 %. Le fichier de 200 images est lu en entier sans perte dans les deux cas. Il s’agit du pic du processus de test, conversion RGBA comprise.

Le HEVC 4K conserve onze places. À six places, un second essai a perdu 12 images sur 200. Pour limiter la mémoire d’affichage de Lite, la conversion vers la fenêtre traite deux lignes à la fois, sans réserver une seconde image RVB 4K complète.

## Vérifications

La dernière CI de la bibliothèque et de Lite compte 1 009 passages réussis, 4 ignorés et 1 138 filtrés sur les quatre plateformes. Les [tests TV](https://github.com/M4D135/vibe-player/actions/runs/53165823353) comptent 256 réussites Apple TV et 179 Android TV. Sur le simulateur Apple TV 4K, les mires AVC 5.1 et HEVC 7.1 passent en 3840 × 2160 avec pause et reprise. Le nombre de canaux PCM soumis au système ne garantit pas leur restitution sur un ampli HDMI. Les boîtiers physiques restent à tester.

Les [quatre tâches de CI](https://github.com/M4D135/vibe-lib/actions/runs/53165761304) testent le moteur, le lecteur Lite et sa playlist, puis extraient chaque paquet. Les cinq contrôles des outils couvrent H.264, HEVC, HLS et DASH. Lite teste son clip, la pause, la navigation et le dessin sans écran. Son accueil animé s’arrête quand la fenêtre perd le focus ou qu’un média est ouvert.

**Mac M5 · 592 tests locaux réussis.** Les [corpus des décodeurs](codecs/ORIGINES.md) couvrent 303 tests H.264, 282 tests HEVC et 7 tests VideoToolbox. Sur 99 flux, les 2 559 images correspondent à la référence Rust. La puce décode intégralement 97 de ces flux. Le moteur confie 117 autres flux au logiciel et le banc écarte quatre flux illisibles ou à l’ordre incertain. [Résultats détaillés du M5](mesures/mac-m5.json)

## Historique et autres matériels

- [Mesures précédentes de Dock et du lecteur autonome](HISTORIQUE.md), avec les essais incomplets et les résultats défavorables.
- [Mac M5 avec fenêtre et son](LECTURE-4K.md#série-32), avec consommation CPU, mémoire et fluidité en décodage logiciel.
- [Windows x64](HISTORIQUE.md#windows-x64) et [Linux ARM64 sur Spark](HISTORIQUE.md#spark-linux-arm64), campagnes autonomes en mémoire.
- [Apple TV HD](DEMARRAGE.md), essais de démarrage et de cadence, avec les limites en 4K.
