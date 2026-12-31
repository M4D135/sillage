| Vidéo | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 1080p | Sillage | 1.96 | 144.2 | 190.1 | 25.00–25.02 | 200–200 |
| H.264 1080p | libVLC | 1.57 | 223.0 | 3613.7 | 25.01–25.01 | 199–200 |
| H.265 1080p | Sillage | 1.71 | 142.0 | 213.5 | 25.00–25.01 | 200–200 |
| H.265 1080p | libVLC | 1.43 | 255.4 | 1847.7 | 25.01–25.01 | 199–199 |
| H.264 2160p | Sillage | 7.88 | 878.9 | 1542.0 | 25.00–25.00 | 200–200 |
| H.264 2160p | libVLC | 7.35 | 638.2 | 8333.9 | 25.00–25.01 | 199–200 |
| H.265 2160p | Sillage | 10.06 | 407.2 | 733.1 | 25.00–26.73 | 200–200 |
| H.265 2160p | libVLC | 7.40 | 772.2 | 2058.9 | 24.99–25.01 | 199–200 |

| Vidéo | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-1080.mp4 | 0 | 30.596 |
| 265-1080.mp4 | 0 | 31.184 |
| 264-2160.mp4 | 0 | 19.973 |
| 265-2160.mp4 | 416 | 1898.747 |

CPU médian inférieur sur 0/4 vidéos. Pic mémoire médian inférieur sur 3/4.
Cadence des deux lecteurs et restitution Rust complète sur 3/4 vidéos.

Supériorité CPU et mémoire avec cadence tenue sur 0/4 vidéos.
CPU inférieur sur 2/12 passages en lecture stabilisée et 11/12 sur le processus entier.
