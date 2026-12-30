| Vidéo | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 1080p | Sillage | 1.66 | 138.3 | 112.6 | 24.98–25.00 | 200–200 |
| H.264 1080p | libVLC | 1.59 | 223.7 | 718.5 | 25.00–25.02 | 200–200 |
| H.265 1080p | Sillage | 1.53 | 133.9 | 103.7 | 24.99–25.03 | 200–200 |
| H.265 1080p | libVLC | 1.76 | 255.1 | 726.0 | 25.02–25.03 | 200–200 |
| H.264 2160p | Sillage | 4.62 | 334.8 | 216.2 | 25.00–25.00 | 200–200 |
| H.264 2160p | libVLC | 4.09 | 636.5 | 766.8 | 25.01–25.02 | 199–200 |
| H.265 2160p | Sillage | 5.54 | 393.0 | 125.2 | 25.00–25.00 | 200–200 |
| H.265 2160p | libVLC | 4.69 | 770.7 | 794.6 | 25.00–25.02 | 200–200 |

| Vidéo | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-1080.mp4 | 0 | 10.076 |
| 265-1080.mp4 | 0 | 10.026 |
| 264-2160.mp4 | 0 | 10.034 |
| 265-2160.mp4 | 0 | 10.063 |

CPU médian inférieur sur 1/4 vidéos. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 vidéos.

Supériorité CPU et mémoire avec cadence tenue sur 1/4 vidéos.
CPU inférieur sur 4/12 passages en lecture stabilisée et 12/12 sur le processus entier.
