| Vidéo | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 1080p | Sillage | 1.89 | 154.4 | 205.8 | 25.01–25.01 | 200–200 |
| H.264 1080p | libVLC | 1.42 | 221.7 | 4841.2 | 25.00–25.02 | 199–201 |
| H.265 1080p | Sillage | 2.34 | 138.1 | 397.2 | 19.79–25.27 | 200–200 |
| H.265 1080p | libVLC | 1.61 | 255.7 | 4385.2 | 25.00–25.02 | 199–199 |
| H.264 2160p | Sillage | 7.06 | 490.6 | 307.3 | 24.99–25.00 | 200–200 |
| H.264 2160p | libVLC | 4.06 | 637.1 | 1991.5 | 25.00–25.01 | 199–199 |
| H.265 2160p | Sillage | 6.12 | 371.7 | 168.9 | 24.99–25.02 | 200–200 |
| H.265 2160p | libVLC | 7.08 | 771.7 | 1640.0 | 25.00–25.02 | 199–200 |

| Vidéo | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-1080.mp4 | 0 | 23.408 |
| 265-1080.mp4 | 266 | 3506.214 |
| 264-2160.mp4 | 0 | 23.710 |
| 265-2160.mp4 | 0 | 21.425 |

CPU médian inférieur sur 1/4 vidéos. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 3/4 vidéos.

Supériorité CPU et mémoire avec cadence tenue sur 1/4 vidéos.
CPU inférieur sur 2/12 passages en lecture stabilisée et 10/12 sur le processus entier.
