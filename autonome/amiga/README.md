# Vibe Lib sur Amiga en émulation

Les disquettes de test lisent le [flux MPEG-2 du banc](../tests/mires/mpeg2.m2v) sur le processeur émulé. Les 5 353 octets du fichier figurent à l’identique à l’octet 32 772 de chaque ADF. Aucun pixel, plan YUV ou résultat du décodeur sur Mac n’entre dans la fabrication des disquettes.

Le flux muet contient huit images de mire 64 × 48 à 25 images/s, dont deux images I et six P. Il est lu en boucle sans sauter d’image. Le programme adapte les pixels décodés à la palette de 16 couleurs de l’écran PAL et double deux fois chaque dimension pour afficher 256 × 192 pixels. Maintenir le bouton gauche de la souris pour figer l’affichage. Réinitialiser l’émulateur pour quitter.

## Résultats

| Modèle PUAE en PAL | Mémoire du modèle | 16 intervalles | Images/s | Écarts avec Rust sur Mac, YUV et écran |
| --- | --- | ---: | ---: | --- |
| [A500](A500.json) · 68000 | 512 Kio Chip + 512 Kio Slow | 31,24 s | 0,51 | 0 octet sur les 17 présentations |
| [A1200OG](A1200OG.json) · 68020 | 2 Mio Chip | 6,00 s | 2,67 | 0 octet sur les 17 présentations |
| A500OG · 68000 | 512 Kio Chip | — | — | Aucune image du lecteur après 1 700 rafraîchissements sous AROS |

Les temps sont ceux de la machine émulée. Le calcul compte les rafraîchissements PAL à 50 Hz entre la première présentation et la dix-septième, soit deux cycles complets. L’amorçage est exclu. Les deux configurations qui ont démarré restent sous la cadence du flux. Aucune mesure sur Amiga physique, aucune lecture de film HEVC 4K et aucun duel libVLC ne sont revendiqués ici.

La [sonde](controle.py) lit le flux dans la mémoire de l’émulateur, les 4 608 octets YUV de chaque image et les 7 680 octets du tampon présenté. Les mesures JSON indiquent le numéro du rafraîchissement, le numéro d’image, les deux nombres d’octets différents puis les deux empreintes SHA-256. Le test vérifie les sorties avant de passer à l’image suivante. La [référence Rust](reference.rs) contrôle aussi les 36 864 échantillons des huit images par rapport à la [référence YUV indépendante](../tests/mires/mpeg2.yuv). L’écart absolu maximal atteint deux niveaux sur 255. Le [relevé](reference.txt) indique pour chaque image sa position de fin, la somme et le maximum des écarts. Un essai négatif a mis à zéro le premier octet de largeur dans une copie de l’ADF A1200. Le lecteur a signalé l’erreur MPEG-2 par un écran rouge.

## Essayer les disquettes

Utiliser exclusivement un émulateur avec les disquettes montées en lecture seule. Dans [PUAE](https://docs.libretro.com/library/puae/), sélectionner le modèle indiqué dans le tableau et ouvrir `Vibe-A500.adf` ou `Vibe-A1200.adf` dans DF0. Le test utilise AROS intégré, sans ROM commerciale. L’ADF est une image amorçable brute. Le [chargeur](boot.s) demande 80 Kio de mémoire Chip et lit 39 936 octets après le bloc initial. Il n’écrit pas sur la disquette. Le [pilote](driver.s) appelle le noyau et affiche alternativement deux tampons. Il prend le contrôle de l’affichage jusqu’à la réinitialisation.

Le [module compact](../../src/autonome/compact.rs) et le [décodeur MPEG-2](../../src/autonome/mpeg2.rs) sont écrits en Rust sûr, sans allocation dynamique ni calcul flottant sur cette cible. Le profil de ce test accepte uniquement les flux élémentaires MPEG-2 progressifs 4:2:0 de 64 × 48, images I/P, de 8 188 octets au maximum. Il ne contient aucun décodeur multimédia tiers. Les routines de copie de rust-src et d’arithmétique entière de libgcc proviennent des compilateurs.

## Reproduire

Environnement utilisé sur Mac Apple Silicon, avec rustc 1.96.1 et ses sources rust-src, LLVM 22.1.8 (`opt`), [llvm-cbe](https://github.com/JuliaHubOSS/llvm-cbe/tree/a13fcf3) en mode Release, GCC m68k-elf 16.2.0, binutils m68k-elf 2.47 et Python 3. La génération directe de code m68k par LLVM a échoué sur ce flux. Le [script](construire.sh) envoie donc le code intermédiaire de rustc à LLVM-CBE puis GCC. Le fichier C généré sert seulement à la compilation. Les outils de compilation ne traitent jamais le flux vidéo. Les sources du lecteur interdisent Rust `unsafe`. Les appels natifs du banc Python restent sur la machine de test.

Depuis la racine du dépôt avec les outils dans le PATH et la variable PUAE définie sur le chemin absolu du cœur Libretro, utiliser un répertoire de travail dédié.

```sh
D="$PWD/autonome/amiga"
mkdir -p autonome/target/amiga
cd autonome/target/amiga
bash "$D/construire.sh"
bash "$D/verifier.sh"
```

La variable optionnelle `RUST_LIBRARY` désigne le dossier `library` de rust-src et `B68` celui des binutils contenant `as`. Pour reproduire la vérification, utiliser un dossier sans ROM externe et laisser les contrôles Python activés. La sonde dépend de la disposition mémoire de cette compilation. Le cœur PUAE arm64 utilisé a pour SHA-256 `5be46d1df63f3690a414f86b69a039b0fc3a2c43616992f719ef84612ba5b7dc`.

Le script de construction peut aussi recevoir en argument un autre flux compatible. La vérification automatique publiée est spécifique à la mire du banc. Le fichier MPEG-2 original de cette mire a pour SHA-256 `e33c930bf806749efb02f01bb5495327c484ca92115528e1bc441a29bb1b2928`.
