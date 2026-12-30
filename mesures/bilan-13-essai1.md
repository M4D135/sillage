| Mire | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 720p | 0.12 | 0.67 | 74.7 | 19.7 | 25.00–25.01 | 200–200 |
| H.264 720p | 0.13 | 0.58 | 68.6 | 24.5 | 24.99–25.01 | 200–200 |
| H.264 720p | libVLC | 0.52 | 142.9 | 2970.0 | 24.99–25.01 | 199–201 |
| H.265 720p | 0.12 | 0.62 | 79.8 | 22.6 | 24.98–24.99 | 200–200 |
| H.265 720p | 0.13 | 0.66 | 68.5 | 27.8 | 24.99–25.00 | 200–200 |
| H.265 720p | libVLC | 0.63 | 155.3 | 2031.5 | 25.00–25.02 | 199–199 |
| H.264 1080p | 0.12 | 1.29 | 132.4 | 65.8 | 25.00–25.01 | 200–200 |
| H.264 1080p | 0.13 | 1.28 | 129.4 | 68.4 | 24.99–24.99 | 200–200 |
| H.264 1080p | libVLC | 1.07 | 224.8 | 3178.6 | 25.00–25.00 | 199–200 |
| H.265 1080p | 0.12 | 1.42 | 162.4 | 43.0 | 24.98–25.01 | 200–200 |
| H.265 1080p | 0.13 | 1.34 | 145.6 | 57.3 | 24.99–25.01 | 200–200 |
| H.265 1080p | libVLC | 1.32 | 251.8 | 4546.2 | 25.00–25.01 | 199–199 |

| Mire | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-720.mp4 | 0 | 25.719 |
| 265-720.mp4 | 0 | 28.644 |
| 264-1080.mp4 | 0 | 14.446 |
| 265-1080.mp4 | 0 | 8.147 |

CPU médian inférieur sur 0/4 mires. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 mires.

Supériorité CPU et mémoire avec cadence tenue sur 0/4 mires.
CPU inférieur sur 2/12 passages en lecture stabilisée et 12/12 sur le processus entier.
