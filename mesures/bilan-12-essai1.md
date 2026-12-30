| Mire | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 720p | 0.11 | 0.64 | 73.2 | 23.4 | 25.00–25.03 | 200–200 |
| H.264 720p | 0.12 | 0.61 | 82.0 | 27.3 | 25.01–25.02 | 200–200 |
| H.264 720p | libVLC | 0.55 | 142.9 | 2399.8 | 25.00–25.02 | 200–200 |
| H.265 720p | 0.11 | 0.80 | 75.0 | 28.7 | 24.97–25.02 | 200–200 |
| H.265 720p | 0.12 | 0.75 | 84.9 | 21.8 | 24.99–25.02 | 200–200 |
| H.265 720p | libVLC | 0.70 | 155.3 | 2451.2 | 24.99–25.02 | 199–200 |
| H.264 1080p | 0.11 | 1.30 | 134.8 | 48.4 | 24.97–25.03 | 200–200 |
| H.264 1080p | 0.12 | 1.38 | 145.3 | 55.6 | 24.99–25.04 | 200–200 |
| H.264 1080p | libVLC | 1.18 | 224.8 | 2107.5 | 25.00–25.03 | 200–200 |
| H.265 1080p | 0.11 | 1.81 | 160.8 | 65.0 | 25.00–25.01 | 200–200 |
| H.265 1080p | 0.12 | 1.38 | 175.6 | 47.1 | 25.00–25.02 | 200–200 |
| H.265 1080p | libVLC | 1.34 | 252.0 | 1816.9 | 25.02–25.02 | 199–200 |

| Mire | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-720.mp4 | 0 | 16.667 |
| 265-720.mp4 | 0 | 20.256 |
| 264-1080.mp4 | 0 | 14.965 |
| 265-1080.mp4 | 0 | 21.824 |

CPU médian inférieur sur 0/4 mires. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 mires.

Supériorité CPU et mémoire avec cadence tenue sur 0/4 mires.
CPU inférieur sur 2/12 passages en lecture stabilisée et 12/12 sur le processus entier.
