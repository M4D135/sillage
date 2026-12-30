| Vidéo | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 1080p | Sillage | 1.85 | 139.9 | 219.7 | 24.99–25.01 | 200–200 |
| H.264 1080p | libVLC | 1.38 | 222.5 | 4272.6 | 25.00–25.02 | 199–200 |
| H.265 1080p | Sillage | 1.40 | 137.5 | 226.3 | 24.99–25.01 | 200–200 |
| H.265 1080p | libVLC | 1.40 | 255.1 | 4036.0 | 25.01–25.01 | 199–199 |
| H.264 2160p | Sillage | 8.86 | 490.6 | 375.7 | 25.00–25.01 | 200–200 |
| H.264 2160p | libVLC | 4.65 | 634.8 | 2225.7 | 25.00–25.01 | 199–199 |
| H.265 2160p | Sillage | 5.27 | 389.2 | 138.5 | 25.00–25.00 | 200–200 |
| H.265 2160p | libVLC | 3.54 | 771.1 | 1252.5 | 25.00–25.00 | 199–199 |

| Vidéo | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-1080.mp4 | 0 | 8.579 |
| 265-1080.mp4 | 0 | 5.650 |
| 264-2160.mp4 | 1 | 60.004 |
| 265-2160.mp4 | 0 | 5.234 |

CPU médian inférieur sur 0/4 vidéos. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 vidéos.

Supériorité CPU et mémoire avec cadence tenue sur 0/4 vidéos.
CPU inférieur sur 2/12 passages en lecture stabilisée et 9/12 sur le processus entier.
