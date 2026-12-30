| Vidéo | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 1080p | 0.14 | 1.78 | 181.1 | 140.5 | 25.00–25.00 | 200–200 |
| H.264 1080p | 0.15 | 1.67 | 134.7 | 117.8 | 25.00–25.01 | 200–200 |
| H.264 1080p | libVLC | 1.92 | 222.8 | 735.5 | 25.01–25.02 | 199–199 |
| H.265 1080p | 0.14 | 1.67 | 166.1 | 109.2 | 25.00–25.00 | 200–200 |
| H.265 1080p | 0.15 | 1.61 | 125.9 | 113.3 | 24.99–25.00 | 200–200 |
| H.265 1080p | libVLC | 2.04 | 255.7 | 738.0 | 25.00–25.01 | 199–199 |
| H.264 2160p | 0.14 | 4.92 | 978.8 | 257.4 | 24.99–25.00 | 200–200 |
| H.264 2160p | 0.15 | 4.66 | 345.2 | 223.5 | 24.99–25.00 | 200–200 |
| H.264 2160p | libVLC | 4.04 | 635.3 | 772.7 | 24.99–25.00 | 199–200 |
| H.265 2160p | 0.14 | 4.59 | 1003.2 | 199.8 | 24.98–25.00 | 200–200 |
| H.265 2160p | 0.15 | 5.32 | 393.0 | 136.2 | 24.99–25.00 | 200–200 |
| H.265 2160p | libVLC | 4.51 | 770.1 | 803.4 | 25.01–25.01 | 199–200 |

| Vidéo | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-1080.mp4 | 0 | 5.037 |
| 265-1080.mp4 | 0 | 5.060 |
| 264-2160.mp4 | 0 | 5.044 |
| 265-2160.mp4 | 0 | 5.067 |

CPU médian inférieur sur 2/4 vidéos. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 vidéos.

Supériorité CPU et mémoire avec cadence tenue sur 2/4 vidéos.
CPU inférieur sur 5/12 passages en lecture stabilisée et 12/12 sur le processus entier.
