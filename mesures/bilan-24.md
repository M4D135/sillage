| Vidéo | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 1080p | Sillage | 1.64 | 164.1 | 189.8 | 25.00–25.00 | 200–200 |
| H.264 1080p | libVLC | 1.18 | 223.3 | 1014.2 | 25.00–25.01 | 199–200 |
| H.265 1080p | Sillage | 1.52 | 153.9 | 124.8 | 25.00–25.00 | 200–200 |
| H.265 1080p | libVLC | 1.62 | 255.9 | 818.6 | 25.00–25.02 | 199–199 |
| H.264 2160p | Sillage | 5.85 | 462.8 | 430.2 | 25.00–25.00 | 200–200 |
| H.264 2160p | libVLC | 3.86 | 635.7 | 876.3 | 25.01–25.01 | 199–199 |
| H.265 2160p | Sillage | 4.24 | 458.7 | 483.3 | 25.00–25.00 | 200–200 |
| H.265 2160p | libVLC | 4.32 | 770.2 | 960.7 | 25.00–25.01 | 199–199 |

| Vidéo | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-1080.mp4 | 0 | 10.886 |
| 265-1080.mp4 | 0 | 1.609 |
| 264-2160.mp4 | 0 | 2.348 |
| 265-2160.mp4 | 0 | 0.456 |

CPU médian inférieur sur 2/4 vidéos. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 vidéos.

Supériorité CPU et mémoire avec cadence tenue sur 2/4 vidéos.
CPU inférieur sur 4/12 passages en lecture stabilisée et 10/12 sur le processus entier.
