| Vidéo | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 1080p | Sillage | 1.63 | 140.0 | 117.3 | 24.99–25.01 | 200–200 |
| H.264 1080p | libVLC | 1.86 | 223.3 | 729.7 | 25.01–25.02 | 199–199 |
| H.265 1080p | Sillage | 1.28 | 134.2 | 103.1 | 25.00–25.02 | 200–200 |
| H.265 1080p | libVLC | 1.48 | 255.6 | 737.0 | 25.00–25.01 | 199–199 |
| H.264 2160p | Sillage | 5.01 | 465.5 | 169.3 | 25.00–25.00 | 200–200 |
| H.264 2160p | libVLC | 3.65 | 635.4 | 787.6 | 25.00–25.01 | 199–199 |
| H.265 2160p | Sillage | 4.18 | 380.8 | 141.8 | 24.98–25.00 | 200–200 |
| H.265 2160p | libVLC | 3.87 | 769.6 | 830.6 | 25.01–25.01 | 199–200 |

| Vidéo | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-1080.mp4 | 0 | 5.078 |
| 265-1080.mp4 | 0 | 5.102 |
| 264-2160.mp4 | 0 | 16.177 |
| 265-2160.mp4 | 0 | 5.088 |

CPU médian inférieur sur 2/4 vidéos. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 vidéos.

Supériorité CPU et mémoire avec cadence tenue sur 2/4 vidéos.
CPU inférieur sur 6/12 passages en lecture stabilisée et 11/12 sur le processus entier.
