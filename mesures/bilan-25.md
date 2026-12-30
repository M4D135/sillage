| Vidéo | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 1080p | Sillage | 1.56 | 157.0 | 103.2 | 25.00–25.00 | 200–200 |
| H.264 1080p | libVLC | 1.84 | 223.1 | 733.4 | 25.01–25.01 | 199–199 |
| H.265 1080p | Sillage | 1.56 | 142.0 | 93.3 | 25.00–25.00 | 200–200 |
| H.265 1080p | libVLC | 1.86 | 255.4 | 754.9 | 25.00–25.01 | 199–199 |
| H.264 2160p | Sillage | 3.91 | 389.1 | 419.2 | 25.00–25.00 | 200–200 |
| H.264 2160p | libVLC | 3.83 | 634.9 | 785.8 | 25.00–25.01 | 199–199 |
| H.265 2160p | Sillage | 3.68 | 321.8 | 254.6 | 25.00–25.00 | 200–200 |
| H.265 2160p | libVLC | 4.55 | 770.8 | 820.8 | 25.00–25.01 | 199–199 |

| Vidéo | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-1080.mp4 | 0 | 0.316 |
| 265-1080.mp4 | 0 | 0.906 |
| 264-2160.mp4 | 0 | 0.233 |
| 265-2160.mp4 | 0 | 0.070 |

CPU médian inférieur sur 3/4 vidéos. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 vidéos.

Supériorité CPU et mémoire avec cadence tenue sur 3/4 vidéos.
CPU inférieur sur 9/12 passages en lecture stabilisée et 12/12 sur le processus entier.
