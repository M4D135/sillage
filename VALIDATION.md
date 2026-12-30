# Sillage 0.15.0 · validation du 29 décembre 2026

**Sur les quatre vidéos réelles 1080p et 2160p (H.264 et HEVC à 25 images/s, 8 s), Sillage 0.15.0 réussit 24/24 contrôles de restitution sur MacBook Air M5** : 4 800/4 800 images remises, 0 retard ≥ 40 ms en mémoire, 0 image sautée ni sous-alimentation audio avec fenêtre et son, pic mémoire médian inférieur à libVLC 3.0.24 sur 4/4 vidéos (et réduit d’un facteur 2,5 à 2,8 en 4K face à Sillage 0.14), et CPU total du processus inférieur sur 12/12 duels dans chaque mode.

En **CPU stabilisé** (fenêtre de lecture stabilisée), Sillage 0.15 bat libVLC 3.0.24 en 1080p (5/12 duels en mémoire, 6/12 duels avec fenêtre et son), mais **reste au-dessus de libVLC en 4K UHD logiciel** (4,66 s vs 4,04 s en H.264 2160p et 5,32 s vs 4,51 s en HEVC 2160p en mémoire ; 4,70 s vs 4,28 s et 5,04 s vs 4,37 s avec fenêtre et son). Aucune victoire CPU globale 12/12 n’est revendiquée en 0.15 sur ces vidéos réelles 4K.

| Résultat des douze duels par mode (vidéos réelles 1080p/2160p) | Mémoire RV32 | Fenêtre et son |
|---|---:|---:|
| Restitution complète sans retard ni saut (`--exiger-restitution`) | 12/12 | 12/12 |
| CPU total (processus entier) inférieur à libVLC | 12/12 | 12/12 |
| Pic mémoire (RSS médian) inférieur à libVLC | 4/4 | — |
| CPU stabilisé inférieur à libVLC | 5/12 | 6/12 |
| Médianes de CPU stabilisé gagnées | 2/4 | 2/4 |
| Présentations Sillage | 2 400/2 400 | 2 400/2 400 |
| Images en retard ≥ 40 ms / sautées | 0 | 0 |
| Plus grand retard constaté | 5,067 ms | 0,65 ms |

[Comparatif interactif](COMPARATIF.html) · [Validation 0.14 (mires synthétiques)](VALIDATION-14.md) · [Exécutables et profils](mesures/provenance-15.json) · [Empreintes des pixels et dates](mesures/pixels-film-15.json) · [Dépendances et licences](TIERS.md)

## Mémoire RV32 (vidéos réelles)

[48 lectures](mesures/perf-15.jsonl) · [Contrôle détaillé](mesures/bilan-15.md)

| Vidéo | Sillage 0.14 (méd.) | Sillage 0.15 (méd.) | libVLC 3.0.24 (méd.) | RSS 0.15 / libVLC (Mio) | 1re image 0.15 / libVLC (ms) | Retards ≥ 40 ms (max) |
|---|---:|---:|---:|---:|---:|---:|
| H.264 1080p | 1,78 s | 1,67 s | 1,92 s | 134,7 / 222,8 | 117,8 / 735,5 | 0 (5,037 ms) |
| H.265 1080p | 1,67 s | 1,61 s | 2,04 s | 125,9 / 255,7 | 113,3 / 738,0 | 0 (5,060 ms) |
| H.264 2160p | 4,92 s | 4,66 s | 4,04 s | 345,2 / 635,3 | 223,5 / 772,7 | 0 (5,044 ms) |
| H.265 2160p | 4,59 s | 5,32 s | 4,51 s | 393,0 / 770,1 | 136,2 / 803,4 | 0 (5,067 ms) |

Les trois essais Sillage 0.15 en mémoire donnent `1,54 / 1,67 / 1,69` s (H.264 1080p), `1,58 / 1,63 / 1,61` s (H.265 1080p), `4,66 / 4,75 / 4,64` s (H.264 2160p) et `5,31 / 5,32 / 5,33` s (H.265 2160p). En 4K, le RSS médian passe de 978,8–1 003,2 Mio (0.14) à 345,2–393,0 Mio (0.15), soit près de la moitié de libVLC (635,3–770,1 Mio).

## Fenêtre et son (vidéos réelles)

[32 lectures](mesures/fenetre-15.jsonl) · [Contrôles par duel](mesures/bilan-av-15.md) · [MP4 sonorisés](mesures/film-av-15.json)

| Vidéo | Sillage 0.15 (trois essais) | libVLC 3.0.24 (trois essais) | Gains CPU stab. | Total médian Sillage / libVLC | Retard max Sillage |
|---|---:|---:|---:|---:|---:|
| H.264 1080p | 1,81 / 1,80 / 1,82 s | 2,22 / 2,26 / 2,36 s | 3/3 | 2,347 / 4,129 s | 0,62 ms |
| H.265 1080p | 1,71 / 1,76 / 1,73 s | 2,24 / 2,18 / 2,26 s | 3/3 | 2,260 / 4,102 s | 0,64 ms |
| H.264 2160p | 4,69 / 4,72 / 4,70 s | 4,28 / 4,33 / 4,26 s | 0/3 | 5,951 / 6,972 s | 0,60 ms |
| H.265 2160p | 5,04 / 5,06 / 5,04 s | 4,40 / 4,35 / 4,37 s | 0/3 | 6,337 / 7,270 s | 0,65 ms |

Sillage dessine 2 400/2 400 images sur surface partagée et remet 4 608 000 trames stéréo à 48 kHz sans aucun saut ni sous-alimentation audio. La [relecture des surfaces](mesures/readback-15.txt) vérifie séparément les 800 images des quatre vidéos réelles sur trois surfaces en rotation.

## Exactitude pixel par pixel

La [vérification octet par octet](mesures/plans-15.jsonl) compare les bibliothèques M5 compilées à la référence FFmpeg sur les quatre vidéos réelles (200 images chacune) et quatre flux complémentaires (1 088 images au total, 6 284 500 992 octets YUV 4:2:0 8 bits vérifiés identiques). Les empreintes RGB et PTS des quatre vidéos réelles figurent dans [pixels-film-15.json](mesures/pixels-film-15.json).

## Nouvelle campagne sur Chambre du 30 décembre 2026

[**Suite des essais H.264 sur Chambre**](AVC-CHAMBRE.md) · Lecture continue en 1080p et mesures 4K. Les chiffres ci-dessous décrivent la campagne précédente.

[Comparatif sur Apple TV HD](CHAMBRE.html) · [Dossier de validation](CHAMBRE.md). La campagne du 30 décembre ajoute les films en 720p, le témoin logiciel libVLC et les deux mesures 4K complètes. Les mesures de la veille sont conservées ci-dessous. Le témoin AVFoundation de cette première campagne est distinct de libVLC.

## Apple TV HD · Chambre (`AppleTV5,3`, A8, tvOS 26.6.1)

[16 mesures JSONL](mesures/tvos-chambre-15.jsonl)

Un banc autonome Rust (`sillage` en bibliothèque statique + hôte UIKit minimal hors paquet) a été compilé pour `aarch64-apple-tvos`, signé automatiquement, installé **uniquement** sur l’Apple TV Chambre, exécuté silencieusement en arrière-plan (`--no-activate`, sans réveiller l’écran), puis **désinstallé et vérifié absent**. Le témoin `AVFoundation_ref` est mesuré séparément dans le même banc ; sur Apple A8, AVFoundation dispose d’un décodage matériel H.264 et d’un décodeur système HEVC (aucun décodage matériel HEVC sur A8).

| Média | Sillage Rust (logiciel pur) | RSS Sillage | Empreinte PTS | Témoin `AVFoundation_ref` isolé |
|---|---:|---:|---|---:|
| `b264.mp4` (96×64, 50 im.) | 421,68 i/s (0,13 s CPU) | 23,5 Mio | `c1357791` | 1 407,33 i/s |
| `b265.mp4` (96×64, 50 im.) | 1 891,23 i/s (0,044 s CPU) | 23,0 Mio | `c1357791` | 917,03 i/s |
| `synth-264-720.mp4` (720p + AAC, 100 im.) | **37,56 i/s** (3,98 s CPU) | 54,1 Mio | `87aa6f39` (192 000 AAC) | 158,95 i/s |
| `synth-265-720.mp4` (720p + AAC, 100 im.) | **42,69 i/s** (3,86 s CPU) | 55,8 Mio | `87aa6f39` (192 000 AAC) | 119,60 i/s |
| `264-1080.mp4` (film 1080p + AAC, 200 im.) | **9,04 i/s** (22,13 s mur, 34,24 s CPU) | 83,8 Mio | `8e483309` (384 000 AAC) | 125,66 i/s |
| `265-1080.mp4` (film 1080p + AAC, 200 im.) | **8,37 i/s** (23,91 s mur, 33,58 s CPU) | 78,8 Mio | `8e483309` (384 000 AAC) | 65,09 i/s |
| `264-2160.mp4` (film 4K, 200 im.) | Limite arrière-plan ~30 s (`BG_EXPIRED`) | — | — | 38,61 i/s |
| `265-2160.mp4` (film 4K, 200 im.) | Limite arrière-plan ~30 s (`BG_EXPIRED`) | — | — | 22,71 i/s |

Sur Apple A8 bicœur, Sillage décode en logiciel pur au-delà du temps réel en 720p (37,6–42,7 i/s, AVC comme HEVC) avec AAC complet et empreintes PTS identiques au Mac (`8e483309` sur le film 1080p). En 1080p film réel, le logiciel plafonne à 8,4–9,0 i/s ; en 4K UHD, le budget de tâche en arrière-plan tvOS (~30 s) expire avant la fin des 200 images.

## Essais intermédiaires conservés et limites

Toutes les séries intermédiaires et échecs sont conservés distinctement dans `mesures/` :

- **Série `eta`** ([mémoire](mesures/perf-15-eta.jsonl), [fenêtre](mesures/fenetre-15-eta.jsonl)) : première série complète sur film réel ; retards 4K observés avant les optimisations NEON/CABAC/pool.
- **Série `theta`** ([mémoire](mesures/perf-15-theta.jsonl), [fenêtre](mesures/fenetre-15-theta.jsonl)) : 12/12 restitution en mémoire (6/12 CPU, max 6,0 ms), mais 149 sauts en `264-2160` fenêtre sous forte charge externe (7,6–9,1).
- **Série `iota`** ([mémoire](mesures/perf-15-iota.jsonl), [fenêtre](mesures/fenetre-15-iota.jsonl)) : intégration complète des noyaux NEON AVC (compensation de mouvement par blocs, pondérations, prédiction directe) ; 24/24 restitution parfaite (max 1,05 ms en fenêtre, `264-2160` ramené à 5,15 s sans saut), mais régression HEVC de +1,1 s sur `265-2160` (6,30 s) due à une branche conditionnelle `if coef == 0` dans la boucle NEON HEVC.
- **Série `kappa` essai 1 mémoire** ([perf-15-kappa-essai1.jsonl](mesures/perf-15-kappa-essai1.jsonl)) : suppression de la régression HEVC + optimisations issues de l’analyse Spark (`get_cabac_bypass_bits` AVC, pool persistant AVC, `QpMemo` 4 entrées et `UNIFORM_LINE_PARAMS`, masque `u64` de sous-blocs HEVC, garde RASL PTS) ; `av-kappa` atteint 12/12 restitution (max 0,65 ms, `264-2160` 4,70 s, `265-2160` 5,04 s), tandis que `mem-kappa` essai 1 a subi deux tours perturbés sur `264-2160` (41 et 190 retards sur les tours 1–2, 0 au tour 3). La re-mesure mémoire sur le **même binaire `kappa`** (empreinte SHA-256 identique) constitue la série finale [perf-15.jsonl](mesures/perf-15.jsonl) (12/12 restitution, max 5,07 ms).

## Tests, audits et contre-épreuves

- [Lecteur avec interface](mesures/desktop-15.txt) : 159 tests réussis. [Sans interface](mesures/core-15.txt) : 140 tests réussis.
- [Codecs (corpus amont inclus)](mesures/codecs-15.txt) : 531 tests réussis (267 `rust_h264` + 264 `rust_h265`).
- [Clippy avec interface](mesures/clippy-desktop-15.txt) et [sans interface](mesures/clippy-core-15.txt) : 0 alerte (`-D warnings`).
- [Liaisons M5](mesures/liaisons-15.txt) (143 cibles Rust, 17 liaisons directes toutes système) et [liaisons arm64](mesures/liaisons-15-arm64.txt) (141 cibles Rust, 17 liaisons directes toutes système).
- [Contre-épreuves 0.15](mesures/controles-15.txt) : 37 contrôles réussis (`tools/controles-15.py`) ; les 43 contrôles de la 0.14 (`tools/controles-14.py`) restent également verts.
