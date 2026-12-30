# Sillage

Lecteur multimédia expérimental et indépendant en Rust pour macOS arm64. Le nom est provisoire. L'objectif est la réécriture complète du lecteur VLC et de libVLC. La version 0.15.0 décode H.264 et HEVC par logiciel. Pour les fichiers locaux, un fil prépare les images YUV pendant que le lecteur présente le lot précédent. Les sorties qui empruntent les pixels réutilisent les blocs RGB inchangés quand aucun filtre ou sous-titre ne modifie l’image. Le moteur, les codecs intégrés, les commandes et la fenêtre sont écrits en Rust. Ils utilisent les services système de macOS. Le lecteur ne charge ni VLC, ni libVLC, ni FFmpeg.

Sur le MacBook Air M5 testé avec les quatre vidéos réelles 1080p et 2160p (H.264 et HEVC à 25 images/s, 8 s), Sillage 0.15.0 réussit **24/24 contrôles de restitution** (4 800/4 800 images, 0 retard ≥ 40 ms en mémoire, 0 saut ni sous-alimentation audio avec fenêtre et son, retard maximal 5,07 ms en mémoire et 0,65 ms en fenêtre). Il consomme moins de CPU sur le processus entier dans **12/12 passages en mémoire et 12/12 avec fenêtre et son**, et divise le pic mémoire par deux face à libVLC 3.0.24 (345–393 Mio en 4K contre 635–770 Mio). En CPU stabilisé, Sillage bat libVLC en 1080p (5/12 en mémoire, 6/12 avec fenêtre et son) mais reste au-dessus de libVLC en 4K UHD logiciel (4,66–5,32 s en mémoire contre 4,04–4,51 s ; 4,70–5,04 s en fenêtre contre 4,28–4,37 s). Un banc logiciel Rust dédié a aussi été mesuré sur Apple TV HD (A8, tvOS 26.6.1) puis désinstallé : > 37 i/s en 720p (AVC/HEVC), 8,4–9,0 i/s sur film 1080p, limite arrière-plan 30 s en 4K.

[**Apple TV HD et Mac M5 · Comparatif actualisé**](CHAMBRE.html) · [Mesures H.264 et limites](AVC-CHAMBRE.md) · [Campagne initiale sur Chambre](CHAMBRE.md)

Le 30 décembre, sur Chambre, le banc H.264 1080p en mémoire a livré les 6 600 images des cinq passages retenus sans retard de 40 ms. En 4K il atteint 6,20 images/s. Le dernier [comparatif Mac en mémoire](mesures/bilan-mac-17.md) donne 4/12 passages gagnés en CPU stabilisé et 12/12 en CPU total. Les essais avec fenêtre et son restent ceux de la version 0.15.

[Résultats et limites](VALIDATION.md) · [Comparatif HTML](COMPARATIF.html) · [Validation 0.14 (mires synthétiques)](VALIDATION-14.md) · [Plan par fonction et plateforme](parite/PLAN.md) · [Matrice détaillée](parite/ecarts.tsv) · [Origines et licences](TIERS.md)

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
