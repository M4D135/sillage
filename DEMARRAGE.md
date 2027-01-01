# Première image et cadence sur Apple TV HD

Le 30 décembre 2026, sur l’Apple TV HD de test (A8 bicœur, tvOS 26.6.1), Vibe Lib a livré **4 200 images 1080p dans l’ordre sans retard de 40 ms** sur le réglage retenu. Les deux films 4K sont complets mais trop lents. Le logiciel n’ajoute aucun décodeur matériel HEVC à l’A8.

[Comparaison avec libVLC](HISTORIQUE.md#apple-tv-hd--chambre) · [45 relevés](mesures/tvos-demarrage-18.jsonl) · [Empreintes et dépendances système](mesures/provenance-18.json) · [Protocole](tools/tvos/README.md) · [Médias et licences](TIERS.md)

## Quatre configurations sur le même appareil

Première image RGB en mémoire, en millisecondes depuis le début de la mesure vidéo. Entre parenthèses figurent les retards d’au moins 40 ms. Chaque case 1080p rassemble trois lectures de huit secondes et chaque case 4K une seule lecture. La première mesure 1080p H.264 du témoin a commencé après le redémarrage de l’appareil. Ses 169 retards ne se reproduisent pas aux deux passages suivants. Les variantes ont été mesurées successivement. Ces résultats ne permettent pas d’isoler l’effet de chaque modification.

| Configuration | H.264 1080p | HEVC 1080p | H.264 4K | HEVC 4K |
|---|---:|---:|---:|---:|
| Initiale · `base` | 1 602 (169) | 1 295 (0) | 2 082 (197) | 1 377 (198) |
| Réserve 12 / 16 · `court` | 1 048 (0) | 1 182 (0) | 1 888 (198) | 844 (199) |
| Réserve 6 / 8 · `rapide` | 587 (135) | 791 (0) | 1 663 (199) | 798 (199) |
| Réserve 14 / 8 · `long18` | **1 056 (0)** | **831 (0)** | 1 663 (199) | 665 (199) |

Les réserves indiquent les plafonds initiaux H.264 et HEVC en 1080p. Le plafond en octets et le délai restent actifs. En 4K, les trois variantes après le témoin envoient les images une par une dès que possible. Elles utilisent le profil de compilation décrit dans le protocole. Les deux dernières permettent aussi la sortie immédiate du tout premier PTS s’il est égal à la borne basse fixe d’un fichier. Les PTS suivants gardent la profondeur de réordonnancement du flux. Le transport et les fragments gardent leur fonctionnement initial.

En 1080p H.264, la réserve de six images réduit le délai mais introduit 11, 47 puis 77 retards. Le choix de quatorze conserve une marge pour le premier changement de plan. La lecture continue de deux minutes utilise quinze répétitions, une seule horloge et aucun redémarrage du décodeur. Elle démarre à 1,114 s. Les 3 000 dates avancent de 40 ms, le pire retard atteint 1,192 ms et le CPU du processus atteint 164,89 s sur 121,08 s écoulées. Le CPU additionne les fils.

## Ce que mesure le banc

L’application tvOS au premier plan rend des pixels RGB en mémoire. Le délai exclut le lancement de l’application, l’ouverture du média et la sélection de piste. Il ne mesure pas le délai jusqu’à l’écran. Le contrôle distinct de chaque film court vérifie les empreintes des pixels, les 200 PTS et les 384 000 couples stéréo à 48 kHz. La lecture chronométrée sur TV ne joue pas le son. Aucune conclusion sur la synchronisation physique du téléviseur ne peut en être tirée.

Le filtre HEVC accéléré par NEON est décrit dans [les modifications des codecs](codecs/ORIGINES.md). Les essais de déblocage anticipé, de seconde passe vectorielle et de masque de coefficients AVC ne sont pas intégrés. Les mesures de bout en bout utilisent la version retenue, sans instrumentation de profilage. Sur le Mac, le contrôle YUV a comparé [1 088 images et 6 284 500 992 octets](mesures/pixels-18.jsonl) à la sortie de référence de FFmpeg. Le [contrôle AVC parallèle](mesures/pixels-avc-18.jsonl) rejoue 544 images sur une partie des mêmes sources.

Les essais Rust comptent 141 succès sans les fonctionnalités par défaut, 160 avec l’interface macOS, 269 pour le décodeur H.264 et 265 pour le décodeur HEVC. Les deux configurations de Vibe Lib partagent des tests. Les 22 tests Python de relecture des mesures passent. Le contrôle strict `--exiger-25` échoue en 4K. L’application temporaire a été désinstallée et son absence vérifiée.
