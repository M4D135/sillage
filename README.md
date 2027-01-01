# Vibe Lib

**Vibe Lib** est le moteur vidéo Rust de [Vibe Player](https://github.com/M4D135/vibe-player). Pour l’essayer, lancez **Vibe Player Lite** et choisissez **Lire la démo**. Vous pouvez aussi déposer une vidéo, plusieurs fichiers ou une playlist locale M3U ou M3U8. Le lecteur fonctionne sans compte ni installation de VLC.

[Téléchargements](https://github.com/M4D135/vibe-lib/releases) · [Résultats par machine](#vibe-lib-dans-vibe-player) · [Commandes de Lite](player/README.md) · [Bibliothèque Rust](lecteur/README.md) · [Licences](TIERS.md)

## Télécharger Vibe Lib 0.17.0

| Système | Vibe Player Lite | À ouvrir après extraction | Outils en terminal |
| --- | --- | --- | --- |
| Windows x64 | [ZIP Windows](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-player-lite-Windows-x64.zip) | `Vibe Player Lite.exe` | [Vibe Lib](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-lib-tools-Windows-x64.zip) |
| macOS sur puce Apple | [ZIP Mac](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-player-lite-macOS-arm64.zip) | `Vibe Player Lite.app` | [Vibe Lib](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-lib-tools-macOS-arm64.zip) |
| Linux x64 | [ZIP Linux x64](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-player-lite-Linux-x64.zip) | `vibe-player-lite` | [Vibe Lib](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-lib-tools-Linux-x64.zip) |
| Linux ARM64 | [ZIP Linux ARM64](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-player-lite-Linux-arm64.zip) | `vibe-player-lite` | [Vibe Lib](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-lib-tools-Linux-arm64.zip) |

**Pour les développeurs** · [Sources de vibe-lib 0.1.2 et de son espace Cargo](https://github.com/M4D135/vibe-lib/releases/latest/download/vibe-lib-Rust.zip) · [Intégration dans une application](lecteur/README.md)

Le ZIP de la bibliothèque se compile indépendamment de Lite, sans interface graphique. La démo de Lite dure 12 secondes et reste muette. Les fichiers MP4 et Matroska en H.264 ou HEVC progressif 8 bits 4:2:0 sont pris en charge dans les [limites du moteur](lecteur/README.md#ce-qui-est-lu). Les outils en terminal incluent cinq contrôles hors ligne avec leurs mires. Les versions Linux sont construites sur Ubuntu 24.04 pour X11 ou XWayland. La signature macOS est locale, sans notarisation. [Empreintes SHA-256 des téléchargements](https://github.com/M4D135/vibe-lib/releases/latest/download/SHA256SUMS.txt)

## Utiliser Vibe Lib

- **Lire un fichier** · Depuis les sources, lancer `cargo run --release --locked --bin vibe-lib -- film.mp4` avec les prérequis du [guide](GUIDE.md).
- **Intégrer le moteur** · Le paquet `vibe-lib` fournit les images, le son et les commandes de lecture à une autre application. Son [guide d’intégration](lecteur/README.md) décrit les formats et la réserve mémoire facultative.
- **Comparer les versions** · Les [mesures 4K](LECTURE-4K.md) et les [résultats par plateforme](PLATEFORMES.md) identifient les révisions, les conditions et les limites de chaque série.

## Vibe Lib dans Vibe Player

**1ᵉʳ janvier 2027** · [Dock Player 0.3.2](https://github.com/M4D135/vibe-player/releases/tag/v0.3.2) et [Sillage 0.16.1](https://github.com/M4D135/vibe-lib/releases/tag/v0.16.1). Le moteur portait le nom Sillage dans cette version. En mode Automatique, Dock essaie Vibe Lib en premier sur ordinateur. Les utilisateurs qui ont choisi VLC conservent leur réglage. VLC reste disponible pour les formats et fonctions qui nécessitent un relais.

**Lire les résultats** · Un écart négatif indique que Vibe Lib utilise moins de temps processeur. Le point vert exige une comparaison des images et des pistes réussie, un temps CPU strictement inférieur et aucune perte des deux côtés. Une égalité, une perte ou une lecture incomplète ne vaut jamais une victoire.

<!-- duels-dock -->

### VPS · Linux x64 · 4/4

Ubuntu 24.04 en machine virtuelle KVM, huit processeurs virtuels. Dock 0.3.2 et VLC 3.0.20, décodage logiciel.

| Vidéo | CPU Vibe Lib | CPU VLC | Écart CPU | Pertes Vibe Lib / VLC | Verdict |
| --- | ---: | ---: | ---: | ---: | --- |
| H.264 1080p | 5,48 s | 7,03 s | −22,0 % | 0 / 0 | 🟢 Vibe Lib |
| H.264 4K | 22,23 s | 26,51 s | −16,1 % | 0 / 0 | 🟢 Vibe Lib |
| HEVC 1080p | 6,76 s | 8,20 s | −17,6 % | 0 / 0 | 🟢 Vibe Lib |
| HEVC 4K | 27,96 s | 30,88 s | −9,4 % | 0 / 0 | 🟢 Vibe Lib |

Avec [Dock 0.3.1](https://github.com/M4D135/Dock-Player/releases/tag/v0.3.1), le H.264 4K perdait cinq images côté Sillage. Le HEVC 4K était à égalité. Les résultats du VPS ne prédisent pas ceux de tous les PC Linux.

### Mac M5 · macOS ARM64 · 4/4

Apple Silicon, Dock 0.3.2 et VLCKit 3.0.23. Sillage utilise la puce vidéo.

| Vidéo | CPU Vibe Lib | CPU VLC | Écart CPU | Pertes Vibe Lib / VLC | Verdict |
| --- | ---: | ---: | ---: | ---: | --- |
| H.264 1080p | 0,36 s | 1,01 s | −64,2 % | 0 / 0 | 🟢 Vibe Lib |
| H.264 4K | 0,62 s | 2,75 s | −77,2 % | 0 / 0 | 🟢 Vibe Lib |
| HEVC 1080p | 0,30 s | 1,05 s | −71,5 % | 0 / 0 | 🟢 Vibe Lib |
| HEVC 4K | 0,93 s | 2,95 s | −68,5 % | 0 / 0 | 🟢 Vibe Lib |

**Sans la puce vidéo**, le passage logiciel supplémentaire de Sillage donne +48,3 %, +70,0 %, +59,5 %, +106,1 % face à la moyenne des deux passages VLC, dans l’ordre du tableau. Ce diagnostic ne force pas VLC à décoder en logiciel. Le [banc autonome avec les deux lecteurs en logiciel](LECTURE-4K.md#série-32) utilise une autre méthode.

### HP · Windows x64 · 4/4

Windows 11, Intel Core Ultra 5 325. Dock 0.3.2 et VLC 3.0.21.

| Vidéo | CPU Vibe Lib | CPU VLC | Écart CPU | Pertes Vibe Lib / VLC | Verdict |
| --- | ---: | ---: | ---: | ---: | --- |
| H.264 1080p | 4,86 s | 5,80 s | −16,2 % | 0 / 0 | 🟢 Vibe Lib |
| H.264 4K | 20,69 s | 23,39 s | −11,6 % | 0 / 0 | 🟢 Vibe Lib |
| HEVC 1080p | 4,85 s | 7,15 s | −32,3 % | 0 / 0 | 🟢 Vibe Lib |
| HEVC 4K | 21,85 s | 26,59 s | −17,9 % | 0 / 0 | 🟢 Vibe Lib |

[Mesures de la version 0.3.1](HISTORIQUE.md#bibliothèque-sillage-dans-dock-player)

<!-- fin-duels-dock -->

### Méthode

Les deux moteurs lisent les mêmes extraits muets de huit secondes à 25 images/s. Le banc de Dock mesure 175 images par passage, de la dixième à la 185ᵉ, conversion pour l’interface comprise. Les colonnes CPU additionnent les temps affichés des deux passages de chaque moteur, dans l’ordre Vibe Lib, VLC, VLC puis Vibe Lib. Le banc calcule l’écart avant arrondi. Les pertes sont celles signalées par chaque moteur pendant ces passages. Les résultats dépendent du matériel et de sa charge.

Pour reproduire un duel, lancer `dock-iptv --verify-engines film.mp4` avec le programme de Dock adapté au système. Pour vérifier les tableaux, lancer `python3 -B tools/duels-dock.py --check` à la racine de Vibe Lib.

[Mesures et empreintes des programmes](mesures/duels-dock.json) · [Contrôles de Dock](https://github.com/M4D135/vibe-player/actions/runs/53142488386)

## Mémoire du lecteur

Sur le VPS Linux x64, le passage de neuf à quatre images en attente pour le H.264 4K réduit le pic de mémoire résidente de **415,7 à 355,6 Mio** dans une sonde isolée de la bibliothèque, soit 14,5 %. Le fichier de 200 images est lu en entier sans perte dans les deux cas. Il s’agit du pic du processus de test, conversion RGBA comprise. Les duels ci-dessus portent sur la version de Dock publiée avec Vibe Lib 0.16.1.

Le HEVC 4K conserve onze places. À six places, un second essai a perdu 12 images sur 200. Pour limiter la mémoire d’affichage de Lite, la conversion vers la fenêtre traite deux lignes à la fois, sans réserver une seconde image RVB 4K complète.

## Lecteur autonome

Le [lecteur 0.16.1](https://github.com/M4D135/vibe-lib/releases/tag/v0.16.1) a réussi les [20 contrôles hors ligne](https://github.com/M4D135/vibe-lib/actions/runs/53142302874) des quatre archives, cinq par système. Les mires couvrent H.264, HEVC, HLS et DASH. Ces contrôles vérifient la lecture et les empreintes des médias. Les tableaux ci-dessus mesurent la bibliothèque utilisée dans Dock.

## Historique et autres matériels

- [Mesures précédentes de Dock et du lecteur autonome](HISTORIQUE.md), avec les essais incomplets et les résultats défavorables.
- [Mac M5 avec fenêtre et son](LECTURE-4K.md#série-32), avec consommation CPU, mémoire et fluidité en décodage logiciel.
- [Windows x64](HISTORIQUE.md#windows-x64) et [Linux ARM64 sur Spark](HISTORIQUE.md#spark-linux-arm64), campagnes autonomes en mémoire.
- [Apple TV HD](DEMARRAGE.md), essais de démarrage et de cadence, avec les limites en 4K.
