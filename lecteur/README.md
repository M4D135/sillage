# Moteur de lecture intégrable

`vibe-lib` lit un média avec Vibe Lib dans une application qui dessine elle-même les images. Il fournit les images à l’heure, le son, les sauts, la pause, le volume, le décalage du son et le choix de la piste audio. L’application fournit la source et la fenêtre.

```rust
use vibe_lib::{LocalFile, Player, Settings, Source, State};
use std::sync::Arc;

let source = Source::File(Arc::new(LocalFile("film.mkv")));
let player = Player::open(source, Settings::default(), || { /* demander un dessin */ })?;
// À chaque dessin
if let Some(picture) = player.picture() {
    let mut pixels = vec![0; picture.width() * picture.height()];
    picture.write_rgba(&mut pixels)?;
}
if player.state() == State::Failed {
    // Ouvrir le même média ailleurs, à player.position()
}
```

`Player` ne bloque jamais l’appelant. L’ouverture, le décodage et le son ont leurs propres fils. `wake` est appelée depuis l’un d’eux à chaque image et à chaque changement d’état.

## Bibliothèque seule

Après extraction du ZIP de la bibliothèque, exécuter `cargo build --release --locked -p vibe-lib` à sa racine. Pour l’utiliser depuis une application voisine, ajouter `vibe-lib = { path = "../vibe-lib-Rust/lecteur" }` sous `[dependencies]`. En Rust, le nom du module est `vibe_lib`.

## Intégration Cargo

Depuis le dépôt, compiler avec `cargo build --release --locked -p vibe-lib`. Depuis un autre projet Rust, ajouter cette dépendance à son manifeste.

```toml
[dependencies]
vibe-lib = { git = "https://github.com/M4D135/vibe-lib", tag = "v0.17.0" }
```

Le paquet 0.1.2 est livré sous forme de sources Rust. Voir [Vibe Player Lite](https://github.com/M4D135/vibe-lib/blob/v0.17.0/player/src/main.rs) pour la gestion de la fenêtre. La méthode `Picture::write_xrgb` écrit directement dans une zone redimensionnée de la fenêtre, au format 0x00RRGGBB, avec un pas exprimé en pixels. Elle réutilise la conversion par paires de lignes de `write_rgba`.

## Ce qui est lu

| | |
|---|---|
| Sources | MP4, Matroska, AVI vidéo simple, direct MPEG-TS |
| Vidéo | H.264 8 bits et HEVC 8 ou 10 bits progressifs en 4:2:0, une seule piste |
| MPEG-2 et MPEG-4 Part 2 | [Profils et limites du noyau autonome](../autonome/README.md). MPEG-2 en direct TS et MPEG-4 Visual en AVI sans son, trames I et P |
| Audio | AAC-LC, MP3, FLAC, ALAC, Vorbis et PCM, mono ou stéréo sur ordinateur. [Sorties TV](#apple-tv-et-android-tv) en 5.1 et 7.1 selon la piste |
| Sorties | CoreAudio, WASAPI, ALSA chargée à l’ouverture du son |

**Tout le reste arrête la lecture avec un motif**, avant la première image quand le fichier ou le programme l’annonce. Sont notamment refusés l’entrelacé, le H.264 10 bits, VP9, AV1, l’AC-3, le DTS, le son multicanal, un sous-titre affiché d’office et une rotation. L’application peut alors confier le média à un autre moteur à la position rendue par `position`. Les sous-titres ne sont pas dessinés. Leurs pistes figurent dans `tracks`, avec les sous-titres CEA dans `captions`.

Une lecture trop lente, un direct sans vidéo ou une piste qui change en cours de programme s’arrêtent de la même manière. `picture` ne rend jamais une image connue comme fausse. Une panne du réseau ou de la carte son se distingue par `interrupted`.

Un direct est refusé dès sa table si ses pistes ne conviennent pas, et dès son premier point de reprise H.264 s’il n’a pas d’image IDR. L’autre moteur n’attend donc pas.

## Fichiers 4K et mémoire

Sur Mac et Apple TV, les images de la puce vidéo arrivent directement dans la file du lecteur. Elle conserve deux images matérielles prêtes, en plus de celle du canal de décodage. Sur tous les systèmes, la file conserve au plus deux images prêtes à partir de 1 920 × 1 080 pixels et trois en logiciel en dessous de ce seuil. Pour les fichiers sans piste audio, la deuxième image permet de régler la cadence en tenant compte du temps déjà passé à afficher la première. En HEVC Main 10, Vibe Lib conserve les références à 10 bits en logiciel puis arrondit les échantillons vers sa sortie 8 bits. Ce chemin ne réalise pas de conversion HDR vers SDR.

Sur Windows x64 et Linux x64, un fichier HEVC de 3 840 × 2 160 peut occuper trois fils de décodage, dans la limite des cœurs disponibles. En H.264 à cette résolution, la limite est de trois fils sous Linux x64 et de cinq sous Windows x64. En H.264, la file accepte quatre images sous Linux x64 et neuf sous Windows x64. En HEVC, elle en accepte onze sur les deux plateformes. Elle partage ses places avec le premier lot. Les flux en direct, les fragments et les fichiers HD conservent leurs réglages.

La fonction Cargo optionnelle `reserve` active la réserve de Vibe Lib sous Windows et Linux. Elle choisit l’allocateur Rust du programme entier. Le lecteur garde jusqu’à 256 Mio de blocs réutilisables pendant la lecture et les libère à la fin de la dernière session. Laisser cette fonction désactivée si l’application fournit son propre allocateur.

## Décodage matériel sur Mac et Apple TV

Sur macOS et tvOS 17 ou ultérieur, VideoToolbox prend en charge les flux H.264 et HEVC compatibles avec la puce. Le profil, la profondeur des couleurs et la définition peuvent imposer un repli. Le HEVC 10 bits reste en logiciel pour préserver les arrondis. `Settings { hardware: false, .. }` garde le décodeur Rust, qui sert aussi sur les autres systèmes.

- Pour vérifier la couleur, les modes `check-auto` et `check-cpu` du banc `chambre` calculent une empreinte RGBA par image, hors chronométrage. Les modes `auto` et `rgba` mesurent les échéances avec et sans accélération.
- Sur Apple, `Picture::apple_pixel_buffer()` prête la surface à Core Image sans conversion RGBA. La référence reste valide pendant la vie de l’image. Pour la conserver plus longtemps, le client doit la retenir.
- Si la puce refuse un flux ou s’arrête en cours de lecture, le décodeur Rust reprend au dernier point d’entrée. Aucune image ne manque ni ne se répète.
- `Stats::hardware` et `Picture::from_hardware` indiquent qui a décodé. Le compteur `hardware_frames` du banc indique combien d’images proviennent réellement de la puce. La valeur `hardware_available` concerne le codec, sans garantie pour un fichier donné.

## Source de l’application

- `Origin` ouvre un fichier autant de fois que nécessaire. L’inventaire, la vidéo et le son ont chacun leur lecteur.
- `Feed` ouvre des lecteurs indépendants du même direct, tous au même octet. Une lecture vide signale la fin.
- `cancel` libère les lectures en attente. Elle est appelée à l’arrêt.

## Profil de compilation

Les réglages d’une dépendance sont ignorés par Cargo. Reprendre dans l’application ceux des versions mesurées.

```toml
[profile.release.package]
rust_h264 = { opt-level = 3, codegen-units = 1 }
rust_h265 = { opt-level = 3, codegen-units = 1 }
vibe-lib-core = { opt-level = 3, codegen-units = 1 }
```

## Licences

[LICENCES.txt](LICENCES.txt), aussi donné par la constante `LICENCES`, réunit les textes à joindre à une application qui contient ce moteur. `python3 tools/notices.py` le régénère.

## Essais

`cargo test -p vibe-lib` lit les mires du dépôt avec une horloge système, sans ouvrir de carte son. Sur Mac, `cargo test -p vibe-lib-core --features materiel hardware` compare la puce au décodeur Rust. `SILLAGE_CORPUS=1` y ajoute les longs flux du corpus.

## Apple TV et Android TV

Pour les sorties TV, utiliser une révision du dépôt qui contient les modules `tele_apple` et `tele_android`. Le paquet de bureau v0.17.0 les précède. Le moteur envoie du PCM flottant à 48 kHz en stéréo, 5.1 ou 7.1. Si la sortie multicanale refuse de démarrer, le lecteur réessaie en stéréo en conservant les dialogues et les ambiances. Le canal de graves dédié est alors omis. L’application TV conserve la responsabilité du focus audio, de l’affichage et de la mise en veille.

* Sur tvOS, AudioToolbox gère trois tampons de 10 ms. La file s’arrête avant la libération de son contexte de rappel.
* Sur Android TV, appeler `vibe_lib::install_android_vm(env.get_java_vm()?)` depuis l’activité avant la première lecture sonore. Le fil AudioTrack s’attache à la VM pendant la lecture. Il ne conserve aucune référence à l’activité.

La sortie large s’active automatiquement sur les cibles TV. L’option Cargo `tele` permet de tester le même chemin sur ordinateur. Les fichiers à une piste audio avec disposition reconnue sont pris en charge. Le banc utilise des pistes FLAC avec une impulsion distincte par enceinte. Vérifier les positions avec `cargo test -p vibe-lib-core --no-default-features --test surround`, puis le mixage et la conversion de fréquence avec `cargo test -p vibe-lib --features tele --lib`.

`Player::pcm_channels()` indique le nombre de canaux PCM soumis au système. L’amplificateur et le téléviseur peuvent ensuite les redistribuer. Le lecteur ne transmet pas de flux Dolby ou DTS brut. Le direct reste en stéréo. Les images progressives H.264 et HEVC 8 bits 4:2:0 se lisent avec `Picture::write_rgba` à leur taille d’origine. La cadence en UHD dépend de l’appareil.

En cas d’indisponibilité du périphérique ou d’interruption, l’application peut reprendre la lecture avec son moteur de secours.
