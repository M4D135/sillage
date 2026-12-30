| Vidéo | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 1080p | Sillage | 1.66 | 132.5 | 112.1 | 25.00–25.03 | 200–200 |
| H.264 1080p | libVLC | 1.89 | 223.3 | 719.6 | 25.00–25.02 | 200–200 |
| H.265 1080p | Sillage | 1.64 | 129.8 | 106.9 | 25.01–25.03 | 200–200 |
| H.265 1080p | libVLC | 1.94 | 255.5 | 732.0 | 24.99–25.01 | 200–200 |
| H.264 2160p | Sillage | 5.01 | 353.3 | 186.5 | 24.99–25.00 | 200–200 |
| H.264 2160p | libVLC | 3.95 | 635.2 | 774.3 | 24.99–25.02 | 200–200 |
| H.265 2160p | Sillage | 5.56 | 396.9 | 136.6 | 25.00–25.00 | 200–200 |
| H.265 2160p | libVLC | 4.69 | 771.7 | 799.6 | 25.00–25.02 | 199–200 |

| Vidéo | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-1080.mp4 | 0 | 10.041 |
| 265-1080.mp4 | 0 | 10.049 |
| 264-2160.mp4 | 0 | 10.028 |
| 265-2160.mp4 | 0 | 10.104 |

CPU médian inférieur sur 2/4 vidéos. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 vidéos.

Supériorité CPU et mémoire avec cadence tenue sur 2/4 vidéos.
CPU inférieur sur 6/12 passages en lecture stabilisée et 12/12 sur le processus entier.
