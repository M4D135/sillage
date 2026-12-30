| Mire | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 720p | 0.13 | 0.45 | 69.1 | 8.3 | 24.98–25.01 | 200–200 |
| H.264 720p | 0.14 | 0.44 | 69.7 | 29.6 | 25.00–25.00 | 200–200 |
| H.264 720p | libVLC | 0.97 | 143.0 | 661.8 | 25.01–25.03 | 200–200 |
| H.265 720p | 0.13 | 0.25 | 62.0 | 8.7 | 25.00–25.01 | 200–200 |
| H.265 720p | 0.14 | 0.24 | 61.2 | 16.9 | 25.00–25.00 | 200–200 |
| H.265 720p | libVLC | 0.29 | 155.0 | 686.1 | 25.02–25.02 | 199–199 |
| H.264 1080p | 0.13 | 0.51 | 98.4 | 18.1 | 25.00–25.00 | 200–200 |
| H.264 1080p | 0.14 | 0.48 | 99.5 | 33.5 | 24.99–25.00 | 200–200 |
| H.264 1080p | libVLC | 0.52 | 224.5 | 722.6 | 25.02–25.02 | 199–199 |
| H.265 1080p | 0.13 | 0.63 | 137.4 | 19.8 | 24.98–25.00 | 200–200 |
| H.265 1080p | 0.14 | 0.58 | 132.3 | 37.6 | 25.00–25.00 | 200–200 |
| H.265 1080p | libVLC | 0.97 | 251.7 | 734.6 | 24.99–25.02 | 199–200 |

| Mire | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-720.mp4 | 0 | 10.049 |
| 265-720.mp4 | 0 | 5.014 |
| 264-1080.mp4 | 0 | 5.024 |
| 265-1080.mp4 | 0 | 15.912 |

CPU médian inférieur sur 4/4 mires. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 mires.

Supériorité CPU et mémoire avec cadence tenue sur 4/4 mires.
CPU inférieur sur 12/12 passages en lecture stabilisée et 12/12 sur le processus entier.
