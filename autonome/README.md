# Noyau vidéo autonome de Vibe Lib

Le paquet `vibe-autonome` compile avec la seule bibliothèque standard Rust. Il n’appelle aucun programme externe. Le compilateur interdit le code `unsafe`. Les sources se trouvent dans [src/autonome](../src/autonome). Vibe Lib intègre les mêmes fichiers dans le moteur principal.

| Entrée | Prise en charge | Limite |
| --- | --- | --- |
| MPEG-2 vidéo | 4:2:0 progressif, trames I et P, une unité d’accès par appel | Pas de trames B, de champs ni de profil multicouche |
| MPEG-4 Visual | Profil simple rectangulaire, trames I et P avec prédiction au demi-pixel | Pas de sprites, de quatre vecteurs par bloc ni de trames B |
| RIFF AVI | Une piste vidéo MPEG-4 Visual, horloge du flux, lecture séquentielle des blocs 00dc | Pas de son, de recherche indexée ni de fichiers OpenDML à plusieurs segments |

Le décodeur conserve une image de référence. Une erreur de décodage invalide cette référence. Les trames prédites suivantes sont alors refusées tant qu’une image indépendante n’a pas rétabli la lecture. Le lecteur AVI limite chaque paquet à 16 Mio et vérifie les bornes RIFF avant allocation.

L’[intégration dans Vibe Lib](../lecteur/README.md) fournit le démultiplexage MPEG-TS et l’horloge de présentation. Le moteur intégré utilise aussi ses dépendances pour H.264, HEVC et l’audio. Le noyau autonome ne comprend pas ces décodeurs. VP9 et AV1 restent hors du périmètre pris en charge.

## Mémoire et affichage

Utiliser `decode_view` pour présenter une image avant de demander la suivante. La vue emprunte les trois plans de référence du décodeur. Ses itérateurs `rows()` donnent les lignes visibles sans copier les pixels, même lorsque la largeur ou la hauteur MPEG-4 doit être arrondie au macrobloc. L’[exemple plans](examples/plans.rs) écrit directement ces lignes. Pour remettre une image à une file asynchrone, `decode` ou `to_image` détache les pixels visibles.

Deux images intra successives de même géométrie réemploient leurs trois allocations. Une image prédite requiert encore une référence et une image en cours. À 3 840 × 2 160 en 4:2:0 sur 8 bits, une copie complète représente 12 441 600 octets. Il s’agit du volume de pixels, et non de la mémoire totale du lecteur.

## Démo pour NES

Le [générateur Rust](examples/nes.rs) décode sur l’ordinateur les 16 images MPEG-2 de notre onde originale. Il transforme la luminance en tuiles à quatre niveaux et produit une [cartouche CNROM](https://www.nesdev.org/wiki/CNROM) de 49 168 octets, en-tête compris. Depuis la racine du dépôt, exécuter la commande suivante.

```sh
cargo run --manifest-path autonome/Cargo.toml --release --locked --offline --example nes -- autonome/tests/mires/onde.m2v Vibe-NES.nes
```

Ouvrir la ROM dans un émulateur NES NTSC compatible avec le mapper 3. Appuyer sur Start pour mettre en pause ou reprendre. La fenêtre vidéo mesure 128 × 56 pixels. Chaque image reste affichée pendant quatre rafraîchissements, soit environ 15 images/s en NTSC. La console lit les tuiles préparées et ne met à jour l’affichage que lorsque l’image ou la pause change. La boucle est muette. Le décodage MPEG-2 et la conversion s’effectuent entièrement sur l’ordinateur.

## Validation hors ligne

Depuis la racine du dépôt, ces commandes compilent le noyau, affichent les dépendances et testent les images. Pour tester ensuite le lecteur complet, utiliser les commandes du [guide](../GUIDE.md).

```sh
cargo tree --manifest-path autonome/Cargo.toml --offline --locked
cargo test --manifest-path autonome/Cargo.toml --release --offline --locked --all-targets
cargo test --release --locked -p vibe-lib-core --test autonome
```

[Les tests](tests/lecture.rs) vérifient les trois plans de huit images par format, les horodatages AVI, les coupures de flux et la reprise après erreur. La transformée inverse peut différer légèrement de l’arrondi de référence. Les tests échouent au-delà de deux niveaux d’écart ou dès que la moyenne atteint 0,1 niveau par échantillon sur l’une de ces images.

Les [mires](tests/mires) de 64 × 48 à 25 images/s ont été générées avec FFmpeg 9.0, uniquement comme outil de test. Chaque mire utilise huit images de `testsrc2`, deux groupes de quatre, sans trame B ni son. Les fichiers YUV de référence sont en 4:2:0 sur 8 bits.

```sh
ffmpeg -f lavfi -i testsrc2=size=64x48:rate=25:duration=0.32 -an -c:v mpeg2video -threads 1 -g 4 -bf 0 mpeg2.ts
ffmpeg -i mpeg2.ts -map 0:v:0 -c copy -f data mpeg2.m2v
ffmpeg -i mpeg2.ts -pix_fmt yuv420p -f rawvideo mpeg2.yuv
ffmpeg -f lavfi -i testsrc2=size=64x48:rate=25:duration=0.32 -an -c:v mpeg4 -threads 1 -g 4 -bf 0 visual.avi
ffmpeg -i visual.avi -pix_fmt yuv420p -f rawvideo visual.yuv
ffmpeg -f lavfi -i testsrc2=size=64x48:rate=25:duration=0.32 -an -c:v libx265 -pix_fmt yuv420p10le -threads 1 -g 4 -bf 0 -x265-params pools=1:frame-threads=1:log-level=error main10.mkv
```

## Références techniques

Le décodage utilise les paramètres de [H.262](https://www.itu.int/rec/T-REC-H.262/en), les mots de longueur variable de [H.263](https://www.itu.int/rec/T-REC-H.263/en) et le format [MPEG-4 Visual](https://www.iso.org/standard/39259.html). Les associations de coefficients intra ont été contrôlées sur des signaux synthétiques. Les essais sur ces profils ne constituent pas une certification.

**Tous droits réservés sur le code original de ce noyau.** Les composants tiers du lecteur intégré restent soumis aux [licences de leurs auteurs](../TIERS.md).
