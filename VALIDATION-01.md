# Validation de Sillage 0.1.0 du 28 décembre 2026

**Environnement** — Apple M5, macOS 27.2.1 arm64, rustc 1.96.1, Cargo 1.96.1, profil release. Tests locaux sur médias synthétiques. Aucun essai sur TV ou abonnement.

## Décodage et synchro sur les données

- [17 tests réussis](mesures/tests.txt) en configuration de bureau, dont 9 tests d’intégration. [15 tests réussis](mesures/tests-sans-interface.txt) sans la sortie de bureau, les 2 tests de cette sortie étant exclus. Ces deux configurations partagent les mêmes tests de cœur. Formatage et Clippy avec avertissements bloquants réussis. Aucune mesure de couverture de lignes.
- Sur les mires AVC/AAC, HEVC/AAC et AVC/PCM, les deux images blanches sont attendues à 400 et 1 600 ms. Le test exige deux impulsions correspondantes avec une tolérance de 100 µs. Les 50 images de chaque mire ont des PTS strictement ordonnés espacés de 40 ms.
- Pour le MP4 AVC/ALAC avec retard audio intentionnel de 120 ms, le premier signal apparaît à 520 ms. La fin de piste est à 2 120 ms. Le calcul conserve donc le retard au lieu de recaler chaque piste séparément à zéro.
- Sur une minute de contenu AVC/AAC à 44,1 kHz, le test décode 1 500 images et 2 646 000 échantillons par canal. À 0,4 s et 59,6 s l’écart son-image est inférieur ou égal à 23 µs, soit environ un échantillon. Ce test s’effectue hors temps réel.
- [Comparaison avec FFmpeg 9.0](mesures/reference.json) sur 13 fichiers originaux de test. Pour les six vidéos noir et blanc, les sommes CRC32 des images RGB concordent. Sur la mire couleur à 30 000/1 001 images par seconde, les sommes diffèrent. Comparaison des 1 866 240 composantes des 30 images exportées, écart maximal 1 sur 255 et écart moyen absolu 0,178. Aucune conclusion de fidélité HDR ou de conformité universelle.
- Les autres contrôles couvrent la sélection de pistes, le rééchantillonnage, le SRT, les sorties WAV et PPM, la protection des destinations existantes et quatre troncatures MP4. Les suites automatisées de VLC et un comparatif direct avec son exécutable restent à réaliser.

## Restitution sur le Mac

Sortie stéréo intégrée en sourdine dans l'application, fenêtre sur l’écran interne, sans changement du volume système. Le retard ci-dessous est celui de la décision de présentation face à l’horloge du lecteur. L’instant d’affichage de la dalle et l’arrivée acoustique ne sont pas instrumentés.

| Mire | Lectures | Images soumises / attendues | Retard maximal observé |
|---|---:|---:|---:|
| AVC/AAC 160 × 96 à 25 i/s | 1 | 50 / 50 | 5,072 ms |
| HEVC/AAC 160 × 96 à 25 i/s | 3 | 150 / 150 | 4,983 ms |
| AVC/ALAC avec retard de 120 ms | 1 | 50 / 50 | 6,184 ms |
| AVC 640 × 360 à 50 i/s | 1 | 150 / 150 | 10,543 ms |
| AVC 1 920 × 1 080 à 50 i/s | 1 | 150 / 150 | 7,575 ms |
| HEVC 1 280 × 720 à 25 i/s | 1 | 75 / 75 | 8,869 ms |

[Mesures finales](mesures/restitution.txt) — 625 images soumises sur 625, aucune sous-alimentation audio comptée. Maximum résident observé de 383 025 152 octets pour le processus en 1080p50. Les essais sont courts, de deux à trois secondes par fichier. [Premier essai avant préparation de la surface](mesures/avant-preparation.txt) — 4 images HEVC sautées sur 50. Depuis, le moteur maintient le compteur PCM à zéro pendant la préparation de la surface. Les reprises n'ont pas reproduit cette perte. Les touches et le rendu acoustique n'ont pas été contrôlés manuellement.

## Limites techniques

- Décodage logiciel. Aucun moteur matériel HEVC ajouté sur A8. Aucune mesure de compatibilité, de température ni de performance tvOS.
- MP4 classique avec une édition média à vitesse normale et au plus une édition vide initiale. MP4 fragmenté et éditions complexes refusés. Limites de 32 Mio pour `moov` et deux millions d’entrées pour `ctts`. Pour l’en-tête HEVC de plus de 1 Kio testé, la vue en lecture seule masque le dernier tableau d’identification x265 devant Symphonia. Les autres grands en-têtes restent susceptibles d'être refusés.
- Matrice de couleur BT.601 limitée fixe. Gestion HDR, 10 bits, autres matrices et plages, entrelacement, changements de résolution et pistes complexes non qualifiés. Seize images RGB peuvent être retenues pour le réordonnancement HEVC, avec un coût mémoire notable à haute résolution.
- Horodatages limités à sept jours, écart audio positif de plus de 60 s refusé, pas de recherche interactive, ni de changement de piste en cours de lecture. L’export PPM parcourt la vidéo depuis le début. Les très longues durées, les fichiers endommagés et les changements de périphérique nécessitent davantage d'essais.
- Son mono ou stéréo, fréquence fixe par piste de 8 à 384 kHz, sortie de bureau stéréo f32. L'interpolation linéaire ne remplace pas un rééchantillonneur filtré. SRT simple à police bitmap latine, sans mise en forme avancée.

## Reproduction

```sh
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
cargo test --locked --release --no-default-features
cargo build --locked --release
python3 tools/comparer.py /chemin/ffmpeg
sh tools/restitution.sh /chemin/ffmpeg
```

Le dernier script ouvre des fenêtres locales en sourdine, une fois par mire. Pour le protocole de répétition HEVC, lancer deux fois de plus `target/release/sillage play tests/media/hevc.mp4 --mute`. Les valeurs dépendent de la charge de la machine. Pour recréer les médias dans un dossier vide, utiliser `python3 tools/mires.py /chemin/ffmpeg /chemin/dossier-vide`. La comparaison exige les encodeurs et décodeurs indiqués dans [TIERS.md](TIERS.md) pour la génération et le contrôle. Les tests Rust seuls emploient les témoins versionnés.
