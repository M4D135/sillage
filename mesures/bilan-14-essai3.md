| Mire | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 720p | 0.13 | 0.40 | 68.1 | 14.8 | 25.00–25.01 | 200–200 |
| H.264 720p | 0.14 | 0.40 | 69.0 | 30.6 | 24.98–25.00 | 200–200 |
| H.264 720p | libVLC | 0.41 | 143.0 | 1054.5 | 25.01–25.02 | 199–199 |
| H.265 720p | 0.13 | 0.83 | 69.7 | 28.6 | 24.99–25.00 | 200–200 |
| H.265 720p | 0.14 | 0.77 | 67.3 | 56.8 | 24.99–25.00 | 200–200 |
| H.265 720p | libVLC | 0.73 | 155.2 | 2787.2 | 25.00–25.01 | 199–199 |
| H.264 1080p | 0.13 | 1.32 | 133.5 | 63.6 | 24.99–25.00 | 200–200 |
| H.264 1080p | 0.14 | 1.11 | 124.8 | 85.4 | 24.99–25.00 | 200–200 |
| H.264 1080p | libVLC | 1.09 | 224.7 | 2021.0 | 25.00–25.01 | 199–199 |
| H.265 1080p | 0.13 | 1.04 | 150.8 | 31.0 | 25.00–25.03 | 200–200 |
| H.265 1080p | 0.14 | 1.64 | 140.2 | 121.5 | 24.97–25.01 | 200–200 |
| H.265 1080p | libVLC | 1.64 | 251.6 | 2950.6 | 25.00–25.01 | 199–200 |

| Mire | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-720.mp4 | 0 | 6.046 |
| 265-720.mp4 | 0 | 27.496 |
| 264-1080.mp4 | 0 | 8.567 |
| 265-1080.mp4 | 0 | 18.145 |

CPU médian inférieur sur 1/4 mires. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 mires.

Supériorité CPU et mémoire avec cadence tenue sur 1/4 mires.
CPU inférieur sur 5/12 passages en lecture stabilisée et 12/12 sur le processus entier.
