# Sillage

Lecteur multimédia expérimental en Rust pour **macOS arm64**, avec un banc de mesure sur Apple TV HD. Le projet indépendant vise la couverture de VLC et de libVLC. [La matrice de parité](parite/ecarts.tsv) répertorie les fonctions et les écarts. Le lecteur ne charge ni VLC, ni libVLC, ni FFmpeg. Les décodeurs vidéo intégrés travaillent en logiciel. Le rendu et le son utilisent les API du système.

[Essayer Sillage](#essayer) · [Comparatif](#comparatif) · [Fonctions et plateformes](parite/PLAN.md) · [Origines et licences](TIERS.md)

## Comparatif

Films H.264 et HEVC de 8 s, à 25 images/s. La 4K correspond à 3 840 × 2 160 pixels. Le CPU est le temps cumulé de tous les fils, en secondes. **Plus le CPU et le délai sont bas, mieux c’est.** Un retard correspond à au moins 40 ms, soit une période vidéo. Les relevés du 30 décembre 2026 incluent aussi les essais défavorables.

| Série principale | Victoires CPU stabilisé | Victoires CPU total | Images Rust livrées | Retards ou sauts |
|---|---:|---:|---:|---:|
| [Mac M5 en mémoire](#en-mémoire) | **3/12** | 11/12 | 2 400 / 2 400 | 2 retards |
| [Mac M5 avec fenêtre et son](#fenêtre-et-son) | **4/12** | 8/12 | 2 247 / 2 400 | 153 sauts |
| [Apple TV HD en 1080p](#apple-tv-hd--chambre--a8) | non comparable | non comparable | 4 200 / 4 200 | 0 retard |
| [Apple TV HD en 4K](#apple-tv-hd--chambre--a8) | non comparable | non comparable | 400 / 400 | 398 retards |

Sur Mac, **libVLC gagne les douze duels 4K en CPU stabilisé**, les deux modes confondus. Sillage utilise moins de mémoire au pic médian sur les quatre films dans les deux modes. Les sections dépliables donnent le détail des passages.

### Apple TV HD · Chambre · A8

**En 1080p, Sillage livre 4 200 images sans perte ni retard** sur le réglage retenu. Ce total comprend les six lectures courtes et un H.264 continu de deux minutes. En 4K, les 400 images sont complètes et 398 sont en retard. Le débit reste insuffisant pour une lecture fluide.

| Film | Premier RGB avant → après | Délai gagné | Débit avant → après | CPU avant → après | Retards après |
|---|---:|---:|---:|---:|---:|
| H.264 1080p | 1 602 → **1 056 ms** | 34 % | 25,00 → 25,00 i/s | 8,88 → 9,20 s | **0 / 600** |
| HEVC 1080p | 1 295 → **831 ms** | 36 % | 25,00 → 25,00 i/s | 10,15 → 9,38 s | **0 / 600** |
| H.264 4K | 2 082 → **1 663 ms** | 20 % | 6,36 → 6,55 i/s | 45,90 → 44,50 s | 199 / 200 |
| HEVC 4K | 1 377 → **665 ms** | 52 % | 7,86 → 9,34 i/s | 39,81 → 34,67 s | 199 / 200 |

Le délai commence après l’ouverture et la sélection de la piste. Le banc mesure la première image RGB prête en mémoire, sans mesurer le temps jusqu’à l’écran. CPU et débit couvrent les images 10 à 185. Les valeurs 1080p sont les médianes de trois passages. Chaque valeur 4K vient d’un seul passage. Les contrôles audio sont séparés sur tvOS.

<details>
<summary><strong>Chambre · Sillage face à libVLC 3.0.23, mémoire et démarrage compris</strong></summary>

| Film | Lecteur | Premier RGB | CPU stabilisé | CPU total | Débit central | Pic mémoire | Images ou rappels par passage |
|---|---|---:|---:|---:|---:|---:|---:|
| H.264 1080p | Sillage | 1 056 ms | 9,20 s | 11,35 s | 25,00 i/s | 139 Mio | 200 · 200 · 200 |
| | libVLC | 529 ms | 5,99 s | 7,22 s | 25,32 i/s | 161 Mio | 200 · 202 · 200 |
| HEVC 1080p | Sillage | 831 ms | 9,38 s | 11,17 s | 25,00 i/s | 153 Mio | 200 · 200 · 200 |
| | libVLC | 831 ms | 9,54 s | 11,09 s | 23,93 i/s | 170 Mio | 199 · 188 · 192 |
| H.264 4K | Sillage | 1 663 ms | 44,50 s | 51,42 s | 6,55 i/s | 217 Mio | 200 |
| | libVLC | — | — | — | — | — | 142, interrompu |
| HEVC 4K | Sillage | 665 ms | 34,67 s | 40,50 s | 9,34 i/s | 262 Mio | 200 |
| | libVLC | 1 384 ms | 18,47 s | 23,34 s | 14,18 i/s | 438 Mio | 206 |

Les témoins libVLC viennent d’une campagne antérieure sur le même appareil et les mêmes MP4. Un rappel libVLC peut être répété ou manquer. Le nombre d’images distinctes du témoin reste inconnu. Il n’y a donc **aucun score de duel certifié sur tvOS**. Sillage vérifie chaque horodatage. L’A8 ne gagne aucune capacité matérielle HEVC avec ce port.

Le passage continu H.264 1080p démarre en 1,114 s. Il livre 3 000 images en 121,076 s, démarrage inclus. Son pire retard est de 1,192 ms. Le réglage expérimental à six images de réserve démarrait en 587 ms, au prix de 135 retards sur 600. La version retenue en réserve quatorze.

[Quatre réglages et méthode](DEMARRAGE.md) · [Mesures Rust](mesures/tvos-demarrage-18.jsonl) · [Témoins libVLC](mesures/tvos-chambre-16.jsonl) · [Vérifier les résultats](tools/tvos/README.md)

</details>

### MacBook Air M5 · Sillage face à libVLC 3.0.24

Chaque film est lu trois fois par lecteur, en alternant l’ordre après l’échauffement. Les tableaux de synthèse donnent les médianes. L’écart vaut (CPU Rust / CPU libVLC − 1) × 100. Un écart négatif indique que Rust consomme moins de CPU. Les victoires sont comptées passage par passage, indépendamment de la médiane. Le CPU stabilisé couvre les rappels 10 à 185 en mémoire et l’intervalle de 0,6 à 7,4 s avec fenêtre et son. Le CPU total inclut le démarrage. La charge du Mac a varié au cours des essais. Un score CPU ne certifie pas l’absence de retards.

#### En mémoire

**3/12** en CPU stabilisé et **11/12** en CPU total. Sillage a livré **2 400 / 2 400 images**, dont **2 en retard**. Le retard maximal atteint 94,55 ms.

| Film | CPU Rust | CPU libVLC | Écart Rust | Duels gagnés | CPU total Rust / libVLC | Pic mémoire Rust / libVLC |
|---|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1,66 s | 1,41 s | +17,7 % | **1/3** | 2,03 / 3,71 s | 143 / 223 Mio |
| HEVC 1080p | 1,04 s | 1,58 s | −34,2 % | **2/3** | 1,32 / 3,17 s | 138 / 255 Mio |
| H.264 4K | 4,76 s | 3,89 s | +22,4 % | **0/3** | 5,54 / 6,20 s | 370 / 635 Mio |
| HEVC 4K | 6,94 s | 4,58 s | +51,5 % | **0/3** | 8,11 / 8,27 s | 405 / 772 Mio |

<details>
<summary><strong>En mémoire · les douze passages, démarrage et restitution</strong></summary>

| Film | N° | CPU Rust / libVLC (s) | Début Rust / libVLC (ms) | Images / rappels VLC | Pire retard Rust (ms) | Retards Rust |
|---|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 1,66 / 1,43 | 171 / 906 | 200 / 199 | 5,084 | 0 |
| H.264 1080p | 2 | 1,33 / 1,41 | 137 / 2396 | 200 / 199 | 6,047 | 0 |
| H.264 1080p | 3 | 2,01 / 1,40 | 275 / 2750 | 200 / 199 | 32,858 | 0 |
| HEVC 1080p | 1 | 0,96 / 0,87 | 114 / 840 | 200 / 199 | 94,553 | 2 |
| HEVC 1080p | 2 | 1,04 / 1,74 | 115 / 3053 | 200 / 199 | 9,922 | 0 |
| HEVC 1080p | 3 | 1,25 / 1,58 | 107 / 723 | 200 / 199 | 5,141 | 0 |
| H.264 4K | 1 | 4,83 / 3,89 | 225 / 759 | 200 / 199 | 5,036 | 0 |
| H.264 4K | 2 | 4,67 / 3,36 | 247 / 850 | 200 / 199 | 5,275 | 0 |
| H.264 4K | 3 | 4,76 / 4,03 | 270 / 764 | 200 / 199 | 5,765 | 0 |
| HEVC 4K | 1 | 6,94 / 4,25 | 195 / 1484 | 200 / 199 | 9,295 | 0 |
| HEVC 4K | 2 | 7,22 / 4,91 | 276 / 5698 | 200 / 199 | 12,146 | 0 |
| HEVC 4K | 3 | 5,64 / 4,58 | 251 / 1445 | 200 / 199 | 5,433 | 0 |

Le début correspond au premier rappel vidéo. Sur cette série libVLC renvoie 199 rappels pour chacun des douze films de 200 images. Le nombre d’images distinctes du témoin reste incertain. Les deux retards de Sillage sont sur le premier passage HEVC 1080p.

[Relevés complets](mesures/perf-18.jsonl) · [Programme de mesure](tools/comparer-perf.py)

</details>

#### Fenêtre et son

**4/12** en CPU stabilisé et **8/12** en CPU total. Sillage a livré **2 247 / 2 400 images**. Les **153 sauts** se concentrent sur deux lectures H.264 4K. Aucune sous-alimentation audio. Le [contrôle de restitution](mesures/bilan-av-18.md) valide 10/12 passages. Les quatre sources utilisent une surface de sortie de 1 920 × 1 080 et une piste stéréo à 48 kHz.

| Film | CPU Rust | CPU libVLC | Écart Rust | Duels gagnés | CPU total Rust / libVLC | Pic mémoire Rust / libVLC |
|---|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1,53 s | 1,49 s | +2,7 % | **2/3** | 2,03 / 3,44 s | 246 / 265 Mio |
| HEVC 1080p | 1,74 s | 1,81 s | −3,9 % | **2/3** | 2,50 / 5,47 s | 276 / 294 Mio |
| H.264 4K | 6,41 s | 4,16 s | +54,1 % | **0/3** | 9,51 / 7,24 s | 544 / 654 Mio |
| HEVC 4K | 6,00 s | 4,42 s | +35,7 % | **0/3** | 8,15 / 7,51 s | 600 / 772 Mio |

<details>
<summary><strong>Fenêtre et son · les douze passages, démarrage et restitution</strong></summary>

| Film | N° | CPU Rust / libVLC (s) | Début Rust / libVLC (ms) | Images Rust / compteur VLC | Pire retard Rust (ms) | Sauts / ruptures audio Rust |
|---|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1 | 1,53 / 1,49 | 286 / 917 | 200 / 167 | 0,587 | 0 / 0 |
| H.264 1080p | 2 | 1,16 / 1,22 | 292 / 910 | 200 / 167 | 0,592 | 0 / 0 |
| H.264 1080p | 3 | 1,66 / 2,06 | 294 / 778 | 200 / 167 | 0,613 | 0 / 0 |
| HEVC 1080p | 1 | 1,74 / 1,63 | 508 / 1235 | 200 / 167 | 22,938 | 0 / 0 |
| HEVC 1080p | 2 | 1,75 / 1,81 | 605 / 5469 | 200 / 167 | 0,590 | 0 / 0 |
| HEVC 1080p | 3 | 1,41 / 2,17 | 671 / 1826 | 200 / 167 | 0,774 | 0 / 0 |
| H.264 4K | 1 | 4,99 / 3,82 | 418 / 821 | 200 / 167 | 0,583 | 0 / 0 |
| H.264 4K | 2 | 6,41 / 4,16 | 767 / 859 | 137 / 167 | 1494,280 | 63 / 0 |
| H.264 4K | 3 | 7,66 / 4,91 | 708 / 1292 | 110 / 167 | 1493,485 | 90 / 0 |
| HEVC 4K | 1 | 6,00 / 3,64 | 578 / 2892 | 200 / 167 | 0,595 | 0 / 0 |
| HEVC 4K | 2 | 4,81 / 4,42 | 322 / 805 | 200 / 167 | 0,623 | 0 / 0 |
| HEVC 4K | 3 | 6,73 / 4,43 | 572 / 797 | 200 / 167 | 0,591 | 0 / 0 |

Le début correspond au signal de démarrage de chaque lecteur. Le compteur libVLC est celui des images affichées selon ses statistiques. Sillage compte les images remises au moteur de rendu. Aucun de ces compteurs ne mesure les pixels émis par la dalle.

[Relevés complets](mesures/fenetre-18.jsonl) · [Programme de mesure](tools/fenetre.py)

</details>

[Empreintes des exécutables](mesures/provenance-18.json) · [Contrôle des pixels](mesures/pixels-18.jsonl) · [Campagne précédente sur Mac](VALIDATION.md) · [Historique Apple TV](AVC-CHAMBRE.md)

## Sources et licences

Le dépôt contient le lecteur, les tests, les mires synthétiques et les outils de mesure. Les films de référence sont décrits dans [TIERS.md](TIERS.md). Il n’y a pas de licence générale pour le code original de Sillage. Les [décodeurs intégrés](codecs/ORIGINES.md) et les [autres composants tiers](TIERS.md) conservent leurs licences et leurs attributions. Sillage est indépendant de VideoLAN.

## Essayer

Si vous avez décompressé le ZIP Mac arm64, ouvrez un terminal dans son dossier et lancez directement `./sillage play tests/flux/master.m3u8 --mute`. Aucune installation ni connexion au réseau n'est nécessaire pour lire la mire. Ce paquet de développement local n'est pas notarié. Le ZIP fournit aussi `./sillage-m5`, réservé au M5. La commande `./sillage` utilise le binaire arm64 générique.

Avec Rust et la chaîne de compilation macOS, depuis la racine du dépôt, exécuter les commandes suivantes. Le premier lancement de Cargo peut télécharger les dépendances verrouillées. Les tests utilisent les médias synthétiques fournis.

```sh
cargo build --release --locked
target/release/sillage play tests/media/avc.mp4 --mute
target/release/sillage probe tests/media/dual.mkv
target/release/sillage check tests/media/offset.mp4
cargo test --release --locked
```

L’API Rust `Input::video_ref` prête chaque image complète au rappel. Elle sert à la commande `check` et à la restitution RV32 en mémoire mesurée sur les quatre mires. `Input::video` transfère la propriété des images, notamment à l’export PPM. La fenêtre appelle `Input::video_updates`. Pour conserver les pixels inchangés, appliquer chaque `VideoUpdate` dans l’ordre au tampon précédent, y compris si une présentation doit être sautée. La première livraison contient une image complète. Les trois voies partagent les mêmes décodeurs. Les mesures en mémoire excluent le son et l’affichage. Les [tests internes des décodeurs](codecs/ORIGINES.md) utilisent des corpus amont séparés.

Dans la fenêtre vidéo, utiliser **Espace** pour la pause et la reprise, **M** pour la sourdine et **Échap** pour quitter. Sans piste vidéo, la lecture audio se fait depuis le terminal. Les mires de synchro comportent deux courts flashs et deux impulsions sonores. Commencer en sourdine.

```sh
target/release/sillage play tests/media/dual.mkv --audio 3
target/release/sillage play film.mp4 --srt film.srt
target/release/sillage wav tests/media/lossless.flac extrait.wav
target/release/sillage ppm tests/media/video.mp4 image.ppm 400 --gray
```

## Essayer les réserves et les pertes

Trois essais locaux, depuis le ZIP décompressé, permettent de vérifier les changements de programme et la récupération.

```sh
./sillage check tests/segments/quatre.ts
./sillage check tests/segments/acces-double.ts --recover
./sillage check tests/segments/acces-perdu.ts --recover
```

Le premier fichier passe du 101 au 404, puis au 303 et au 202. Le second présente un paquet marqué défectueux suivi d’une copie intacte. Tous deux restituent 100 images. Le troisième contient la même perte sans la copie. Le son reste intact et la lecture attend le prochain point d’accès, pour un total de 75 images.

Dans le rapport JSON, `standby.handoffs` donne les programmes successifs, les positions et les références disponibles. `payload_peak` suit les octets compressés en réserve, paramètres de décodage conservés compris. La limite de 16 Mio par démultiplexeur exclut les frais de gestion, les capacités libres des vecteurs et les décodeurs. Les lectures audio et vidéo ont des démultiplexeurs indépendants. `recovery` indique les copies utilisées, les réordonnancements, les paramètres restaurés, la plus longue interruption observée et les PID encore en attente à la fin.

## Rejouer les cinq minutes enregistrées

Le ZIP contient la mire complète de cinq minutes et les 15 675 instants de réception du second essai local. Depuis le dossier extrait, ces commandes rejouent les horloges et décodent la mire sans attendre cinq minutes. Elles fonctionnent sans connexion.

```sh
shasum -a 256 -c mesures/mire-300-07.sha256
./sillage pcr tests/segments/continu-300.ts 256 mesures/arrivees-07.txt
./sillage check tests/segments/continu-300.ts
```

Dans le dépôt source, la mire de cinq minutes est reproductible avec `target/release/examples/continu 300 export > tests/segments/continu-300.ts`. Le [bilan des mesures](VALIDATION-07.md) décrit les limites de chaque estimation.

## Lire un MPEG-TS cadencé

La commande `direct` reçoit sur l’entrée standard des paquets TS de 188 octets livrés au rythme de la source. Pour un producteur local qui écrit sur sa sortie standard, placer `| ./sillage direct - 256 --mute` après sa commande. Remplacer 256 par le PID PCR décimal annoncé par la PMT. Un fichier lu aussi vite que possible ne fournit aucune référence de temps exploitable.

- Le programme sélectionné doit fournir une vidéo AVC ou HEVC, de l’AAC-LC ADTS et un PID PCR fixe. La sortie attend une configuration stéréo f32. Environ deux secondes d’audio sont accumulées au démarrage. La réception échoue explicitement si une des deux files de 32 768 paquets est pleine.
- La fenêtre permet **M** et **Échap**. La pause, les sauts et le changement manuel de piste restent réservés aux autres modes. Les rapports intermédiaires sont sur stderr. La fin normale du flux produit un bilan JSON sur stdout.
- La variante `--banc-local` force le silence et travaille en mémoire, sans fenêtre. Elle refuse toute sortie par défaut autre que les haut-parleurs intégrés du MacBook Air identifiés en français ou en anglais. Le [banc local](tools/direct-audio.py) mesure les écarts entre flashs vidéo et impulsions PCM synthétiques. Le [rapport de validation](VALIDATION.md) décrit les limites de ces mesures.

## Mesurer une horloge PCR

```sh
./sillage pcr capture.ts 300 arrivees.txt
./sillage pcr - 300
./sillage pcr - 300 nouveaux-instants.txt
```

La première forme attend une ligne par paquet TS de 188 octets, avec le temps de réception en nanosecondes, décimal et monotone. Le PID choisi doit porter la PCR. Pour les deux autres formes, brancher un producteur réellement cadencé sur l’entrée standard. Lire à pleine vitesse un fichier ordinaire avec cette forme mesurerait la vitesse de lecture du fichier. Avec un chemin de sortie, Sillage crée un nouveau fichier de dates en refusant tout écrasement. Conserver séparément le TS exact pour le rejouer avec la première commande. Les mesures intermédiaires sont émises sur la sortie d’erreur toutes les dix secondes, puis le bilan JSON sur la sortie standard à la fin du flux.

`drift_ppm` est la dérive moyenne depuis la dernière discontinuité. `recent_ppm` suit les 60 à 120 dernières secondes. Une pente positive signifie que le compteur émetteur avance plus vite que l’horloge de réception. `low_delay_ppm` propose une seconde estimation globale. Elle retient l’arrivée la moins retardée par seconde PCR, ce qui réduit l’effet des attentes occasionnelles. Sur les quatre dernières minutes de PCR, `robust_ppm` prend la médiane des pentes entre ces arrivées. Cette méthode réduit l’influence des blocages de quelques secondes. Elle reste sensible aux changements durables de latence. Le champ `envelope_ppm` compare le premier et le dernier tiers de cette fenêtre pour limiter l’effet de longues files d’attente. La méthode Rust `PcrMonitor::receiver_duration` convertit un intervalle local de ticks PCR en durée du récepteur avec cette pente. Chaque estimation exige au moins une minute et 32 observations retenues. La commande `pcr` sert à l’analyse. Seule la commande `direct` modifie le débit audio en fonction de la PCR.

## Tester les bascules MPEG-TS

Dans le dossier décompressé, lancer les commandes ci-dessous. La première mire contient deux éclairs blancs. La seconde passe de l’AVC noir au HEVC à niveaux de gris croissants au milieu d’un groupe d’images. La dernière lecture démarre juste après ce changement.

```sh
./sillage check tests/segments/pat_switch.ts
./sillage play tests/segments/rampe-switch.ts --mute
./sillage play tests/segments/rampe-switch.ts --start-ms 1102 --mute
```

Le contrôle complet attend 100 images, les PTS d’empreinte `078d6892`, 193 536 échantillons par canal et aucun PES écarté sur chacune des deux mires. `transport[].psi` compte les sections validées, répétées, futures, incomplètes ou rejetées en récupération. `standby` décrit la réserve et le changement de domaine PCR. `dts_pcr_min_us` et `dts_pcr_max_us` mesurent l’avance de décodage des PES sur le dernier PCR reçu. Ces valeurs ne mesurent pas la latence des sorties physiques.

Le [rapport de validation](VALIDATION-07.md) décrit aussi le balayage de toutes les PAT des deux multiplex dans les deux sens et les limites si le point d’accès est perdu.

## Autres transitions

Les sous-titres français et anglais portent volontairement les mêmes mots pour pouvoir comparer les pixels des deux formats.

```sh
./sillage check tests/segments/pat_move.ts
./sillage check tests/segments/add.ts --audio 259
./sillage play tests/segments/late.ts --mute
./sillage check tests/segments/remove.ts
./sillage play tests/segments/groupes.m3u8 --audio-lang en --mute
./sillage check tests/segments/groupes.m3u8 --max-kbps 230
./sillage probe tests/segments/texte.mp4
./sillage play tests/segments/texte.mp4 --sub-lang fra --mute
./sillage play tests/segments/texte-mp4.m3u8 --sub-lang en --mute
./sillage play tests/segments/texte-mp4.mpd --sub-lang fr --start-ms 3010 --mute
```

- **MPEG-TS**. Dans `pat_move.ts`, le programme 101 déplace sa PMT de 4096 à 4100 puis revient. Le programme voisin disparaît puis revient. Dans `pat_switch.ts`, le 101 disparaît. En mode automatique, le lecteur passe au 202. Il décode les références conservées et affiche à partir du premier instant manquant. Si la réserve est inutilisable, il attend la prochaine image autonome. Avec `--program 101`, elle s’arrête en signalant l’absence du programme. Quand la piste audio par défaut disparaît, le lecteur prend la première autre piste AAC compatible. Un choix par identifiant reste attaché à la piste logique, avec ses éventuelles réaffectations de PID.
- **Inspection**. `probe` indique les pistes initiales. `check` consigne les 64 premiers changements dans `transport[].table_events`, avec numéro de paquet, routes de programmes, PID et identifiants logiques. Les totaux continuent ensuite. Dans `add.ts`, la piste 259 est annoncée puis retirée. Dans `late.ts`, le son apparaît après la vidéo. Dans `remove.ts`, il disparaît temporairement.
- **Audio HLS**. La piste suit le groupe de la variante vidéo retenue. La seconde impulsion de la mire anglaise arrive à 5,2 s sur la variante haute et 5,8 s sur la basse. Une variante manquante permet de tester le repli dans [la suite de transitions](tests/transitions.rs).
- **Sous-titres**. Utiliser les codes `fra` (WebVTT, `wvtt`) et `eng` (TTML, `stpp`) de la piste embarquée dans `texte.mp4`. Pour les deux manifestes, utiliser `fr` ou `en`. Le repère « Raccord » traverse la frontière située à 3 s. « Reprise » se superpose de 3,1 à 3,2 s.
- **DASH en direct**. Le banc local `cargo run --release --locked --example periodes -- 600 fr` réécrit le manifeste dans un répertoire temporaire, alterne les résolutions et retire les périodes expirées. Le lecteur conserve l’origine de la session pour la vidéo, le son et les sous-titres. Il refuse un retour avant le début disponible. Remplacer `fr` par `en` pour contrôler TTML.

## Essayer les ajouts de la version 0.4

Depuis le dossier décompressé, la première mire change de résolution à 6 s. Dans la seconde, les noms de langue désignent des pistes d’essai. L’impulsion arrive à 400 ms sur la piste française et à 800 ms sur la piste anglaise. Il n’y a aucune parole enregistrée.

```sh
./sillage play tests/segments/double.mpd --mute --start-ms 5145
./sillage probe tests/segments/langues.m3u8
./sillage play tests/segments/langues.m3u8 --audio-lang en --sub-lang fr --mute
./sillage check tests/segments/langues.m3u8 --audio-lang Français
./sillage play tests/segments/legendes.mpd --sub-lang fr --mute
./sillage ppm tests/segments/langues.m3u8 texte.ppm 3120 --sub-lang fr
```

**B** change de piste audio HLS et **V** parcourt les sous-titres, y compris le choix de les désactiver. **Maj** inverse le sens. Ces touches s’appliquent aux listes à la demande qui proposent ces choix. Le lecteur rouvre les pistes au temps courant. On peut aussi passer une langue ou un nom à l’ouverture avec **`--audio-lang`** et **`--sub-lang`**. Pour DASH, la seconde option choisit le groupe de sous-titres par langue. Le rendu SRT et la sélection par langue s’excluent. Le rapport JSON détaille le groupe et la piste choisis.

Dans un TS, l’identifiant initial d’une piste reste utilisable quand la nouvelle PMT permet de retrouver son PID sans ambiguïté. Le rapport indique la dernière version de la PMT, le nombre de changements de table, les réaffectations de PID et les changements de PID de l’horloge. Les tests reconstruisent ces transitions à partir de la mire multiprogramme.

## Programmes, reprise et fragments

Les trois premières commandes utilisent le même multiplex. Le programme 101 contient de l’AVC et le 202 du HEVC. Les deux portent de l’AAC et ont leur propre horloge. Les dernières commandes ouvrent un fichier MP4 fragmenté et deux présentations segmentées.

```sh
./sillage probe tests/segments/multi.ts
./sillage play tests/segments/multi.ts --program 101 --mute
./sillage check tests/segments/multi.ts --program 202 --recover
./sillage play tests/segments/hevc.mp4 --start-ms 3050 --mute
./sillage check tests/segments/video.m3u8
./sillage play tests/segments/video.mpd --mute
./sillage check tests/segments/video.mpd --max-kbps 200
```

**P** passe au programme vidéo suivant et **Maj+P** au précédent. Chaque changement rouvre les décodeurs au temps courant avec les pistes par défaut du nouveau programme. `--program` choisit un numéro dans la PAT. `--audio` et `--video` choisissent les PID à l’intérieur de ce programme.

Par défaut une erreur de continuité arrête la lecture. **`--recover`** permet d’écarter le PES touché, d’attendre une image autonome et de reprendre le son sur une nouvelle unité audio. Pour HLS ou DASH, le lecteur essaie d’abord une variante moins coûteuse quand elle existe. Si la ressource reste illisible, ce mode permet de passer jusqu’à trois segments connus, avec conservation du temps et silence audio pendant le trou. Pour le TS, une copie intacte dans le voisinage peut remplacer un paquet signalé défectueux. Une image définitivement perdue reste absente. Le rapport JSON distingue les paquets endommagés, ruptures de continuité, octets écartés, doublons, reprises et segments sautés.

DASH accepte des périodes contiguës avec `SegmentTemplate`, `SegmentTimeline` ou `SegmentList`. Une URL DASH doit porter l’extension `.mpd`. Les autres URL HTTP(S) sont traitées comme HLS. Les deux utilisent la même politique d’accès et le même sélecteur de variante. Sur disque, après un premier segment au débit bas, le moteur choisit le débit le plus élevé autorisé et disponible. Sur HTTP(S), il utilise le débit de transfert estimé avec une marge de 20 %. `play --live` suit les mises à jour explicites d’une fenêtre HLS ou DASH dynamique. Les restrictions et tests de durée sont dans [VALIDATION.md](VALIDATION.md).

## Navigation et flux

Depuis le ZIP décompressé, ces commandes utilisent uniquement les mires incluses.

```sh
./sillage check tests/media/minute.mp4 --start-ms 59400
./sillage probe tests/flux/hevc.ts
./sillage play tests/flux/hevc.ts --mute --start-ms 1755
./sillage check tests/flux/master.m3u8
./sillage check tests/flux/master.m3u8 --max-kbps 250
./sillage ppm tests/flux/avc.ts photo.ppm 420
./sillage wav tests/flux/low.m3u8 extrait.wav --start-ms 3440
```

Dans la fenêtre, **←** et **→** déplacent de 5 s, **Maj** avec une flèche de 30 s. **Début** ou **0** revient au début. **1** à **9** choisissent de 10 à 90 % sur les médias de durée connue. Un saut rouvre les décodeurs, conserve la pause et la sourdine, puis place l’origine des mesures au temps demandé. La vidéo commence à la première image dont le temps de présentation atteint la cible. La coupe audio s’effectue à l’échantillon le plus proche. Un TS brut n’annonce pas de durée totale. Choisir une position qui laisse au moins une image à lire.

Pour HLS, fournir une liste locale `.m3u8` ou l’URL HTTP(S) explicite d’une liste de confiance sans identifiants. Le lecteur ne contacte aucun service au démarrage. Il ouvre les ressources référencées par la liste demandée, dans son dossier ou sur sa propre origine réseau. Les redirections sont désactivées. `--max-kbps` filtre le débit déclaré dans une liste maître. Une liste média simple n’annonce pas ce débit. Par défaut, la lecture utilise la fenêtre disponible à l’ouverture. `play` avec `--live` suit ses extensions par numéro de séquence. Le banc de validation utilise des fichiers locaux et des réponses HTTP en mémoire.

`check` indique les horodatages en microsecondes. Dans `transport`, les compteurs portent sur la portion parcourue par segment. `start_byte` indique la position d’ouverture, `pcr_us` l’intervalle entre le premier et le dernier PCR de la dernière période continue. `hls.decisions` donne le débit de la variante retenue, le débit de lecture mesuré, les replis et les coupures signalées.

Les identifiants de piste proviennent de `probe`. L’extraction PPM prend la première image à partir du temps fourni en millisecondes. Les exports utilisent un fichier temporaire voisin et refusent de remplacer une destination existante. Avec `cargo build --release --no-default-features --locked`, la sonde, les contrôles et les exports restent disponibles sans la sortie de bureau.

## Périmètre effectivement essayé

| Domaine | Couverture constatée |
|---|---|
| Conteneurs | MP4 classique, M4A, Matroska, Ogg audio, WAV, AIFF, FLAC et MP3 locaux, MP4 fragmenté et MPEG-TS multiprogramme |
| Vidéo | AVC/H.264 et HEVC/H.265 logiciels YUV 4:2:0 8 bits, images B, cadence fractionnaire, sortie RGB et capture PPM |
| Audio | AAC, ALAC, FLAC, MP3, Vorbis, PCM, mono ou stéréo, rééchantillonnage linéaire et export WAV stéréo 16 bits |
| Temps | Corrections MP4 de composition et d'édition simple, silence d'entrée, maintien des décalages de piste et horloge fondée sur la consommation PCM, correction guidée par la PCR en direct TS |
| Navigation | Départ en millisecondes, sauts dans la fenêtre, index MP4 et points de reprise TS en mémoire |
| Transport | PAT multisections, PMT réparties sur plusieurs paquets, extension pour PMT numérotées, versions, ajout et retrait de pistes, PES, AVC et HEVC Annex B, AAC-LC ADTS, PCR 27 MHz, PTS et DTS, retour de compteur et rupture signalée, reprise optionnelle |
| Adaptatif | HLS TS et fMP4, DASH fMP4, périodes DASH contiguës et glissantes, audio séparé DASH et groupes audio HLS variables, changement de variante, repli et suivi de fenêtres glissantes locales |
| Affichage | Fenêtre redimensionnable, niveaux de gris et SRT externe UTF-8 sans chevauchement ainsi que WebVTT segmenté et sous-titres fMP4 wvtt et stpp |
| Programmation | Bibliothèque Rust, commande locale et mesures JSON. API C de libVLC encore ouverte |

La couverture porte sur les combinaisons essayées. Les formats annoncés par les dépendances ne sont pas automatiquement qualifiés. Utiliser des médias de test ou des fichiers locaux de confiance pendant cette phase.

## Organisation

- `src/direct.rs` horodate les arrivées du direct avant décodage et ajuste la vitesse. `src/desktop.rs` rééchantillonne le PCM et présente les images d’après les dates de sortie audio.
- `src/lib.rs` sonde et lit chaque piste indépendamment avec Symphonia. Cette solution permet de borner les files et implique deux parcours du fichier en audio-vidéo.
- `src/ts/packet.rs` lit les paquets. `src/ts/psi.rs` assemble et valide les tables. `src/ts/standby.rs` gère les réserves de vidéo compressée. `src/ts/access.rs` vérifie les paramètres Annex B et `src/ts/pcr.rs` calcule la dérive sur des arrivées horodatées. `src/ts.rs` reconstitue les unités des pistes, extrait les trames AAC et projette les horodatages autour du PCR. `src/transport.rs` relie TS et HLS aux décodeurs et garde les points de reprise.
- `src/fragment.rs` lit les descriptions de piste et les tables de fragments. `src/dash.rs` résout les modèles d’URL et les chronologies de chaque groupe de représentations.
- `src/hls.rs` lit les listes, sélectionne les variantes et partage les segments entre audio et vidéo.
- `src/timing.rs` lit les tables MP4, en ignorant les données média lors de l’analyse temporelle. La vue de compatibilité x265 modifie uniquement ce que le démultiplexeur voit en mémoire.
- `src/video.rs` pilote les décodeurs Rust, associe les PTS aux images et convertit les plans YUV. `src/subtitles.rs` incruste le texte. `src/webvtt.rs` charge le segment courant, convertit les repères MPEG-TS et traite les chevauchements. `src/timed_text.rs` décode les échantillons wvtt et le sous-ensemble TTML pris en charge.
- `src/desktop.rs` pilote CPAL et la fenêtre de `src/window.rs` qui utilise winit. À taille native sur macOS, `src/macos.rs` remet les pixels BGRA opaques à Core Animation via des IOSurface. Une réserve de cinq surfaces au maximum protège les images encore utilisées par le compositeur. Chaque surface mémorise les blocs à rafraîchir depuis sa dernière présentation. Softbuffer assure le redimensionnement et prend le relais si aucune surface n’est disponible. Un tampon circulaire alimente la sortie audio. Le temps est estimé à partir du compteur d'échantillons et du délai annoncé par le pilote. Sans audio, le temps monotone prend le relais.
- `src/main.rs` gère les commandes, les contrôles et les fichiers de sortie.

## Contrôler la compilation et les mesures

```sh
cargo build --release --locked --bins --examples
cargo build --release --locked --bin sillage --message-format json | target/release/examples/audit
target/release/examples/surface
target/release/examples/bilan < mesures/perf-14.jsonl
target/release/examples/bilan_av < mesures/fenetre-14.jsonl
target/release/examples/bilan_codec < mesures/decodeurs-14.jsonl
```

Le contrôle de la surface ouvre une fenêtre invisible et simule une reprise. Les bilans de lecture acceptent `--exiger-12` et renvoient un échec si un seul duel manque le seuil CPU en lecture ou sur le processus entier, ou si les contrôles de restitution échouent. En décodage seul, `bilan_codec --exiger-hevc` impose une médiane CPU inférieure aux deux versions précédentes en 720p et en 1080p. En mémoire, `bilan` accepte `--exiger-gain` pour faire échouer le contrôle tant que Sillage ne bat pas le CPU et le pic mémoire de libVLC sur les quatre mires à cadence comparable. Les données brutes incluent les échecs. Les outils de génération et de comparaison externes restent séparés dans le dépôt de travail. Ils ne sont pas inclus dans le ZIP Rust.

## Reproduire l’inventaire

Récupérer [l’archive officielle VLC 3.0.24](https://download.videolan.org/pub/videolan/vlc/3.0.24/vlc-3.0.24.tar.xz), puis fournir son chemin. L'outil vérifie l’empreinte avant de lire l'archive et ne compile ni n’extrait VLC.

```sh
python3 tools/inventaire.py /chemin/vlc-3.0.24.tar.xz --check
```

Pour actualiser les correspondances après de nouveaux tests, modifier `parite/preuves.tsv`, relancer sans `--check`, puis examiner le diff. Un repère partiel signale un comportement commun, y compris quand son nom désigne un greffon tiers. Il ne valide ni le code de ce greffon ni son ABI.

## Prochain jalon

Traiter les en-têtes PES fractionnés, les changements de format audio et les pertes en rafale. Couvrir les groupes HLS de découpages différents et les fragments de texte DASH qui expirent au milieu d’une période. Mesurer le décalage physique entre lumière et son sur un banc autorisé, étendre la correction aux changements de PID PCR et réduire le coût CPU du décodage. Les disques, le transcodage, les menus complets, les greffons et l’API C restent dans la cible. La liste détaillée est dans le [plan](parite/PLAN.md). Le banc de mesure tvOS est séparé du lecteur macOS. Il ne distribue aucun flux.
