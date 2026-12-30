| Mire | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 720p | 0.13 | 0.50 | 66.0 | 20.5 | 25.00–25.01 | 200–200 |
| H.264 720p | 0.14 | 0.46 | 66.4 | 47.2 | 24.97–25.01 | 200–200 |
| H.264 720p | libVLC | 0.46 | 139.3 | 1986.8 | 25.01–25.03 | 199–199 |
| H.265 720p | 0.13 | 0.65 | 69.9 | 28.7 | 24.99–25.01 | 200–200 |
| H.265 720p | 0.14 | 0.62 | 68.7 | 52.6 | 24.99–25.00 | 200–200 |
| H.265 720p | libVLC | 0.59 | 155.0 | 2517.4 | 25.00–25.01 | 199–199 |
| H.264 1080p | 0.13 | 1.12 | 128.2 | 52.6 | 25.00–25.01 | 200–200 |
| H.264 1080p | 0.14 | 1.10 | 128.8 | 83.8 | 24.99–25.00 | 200–200 |
| H.264 1080p | libVLC | 0.95 | 218.5 | 3229.9 | 25.00–25.01 | 199–201 |
| H.265 1080p | 0.13 | 1.33 | 140.8 | 46.7 | 25.00–25.01 | 200–200 |
| H.265 1080p | 0.14 | 1.28 | 144.8 | 96.6 | 24.99–25.02 | 200–200 |
| H.265 1080p | libVLC | 1.27 | 248.4 | 2064.4 | 25.00–25.01 | 199–199 |

| Mire | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-720.mp4 | 0 | 26.626 |
| 265-720.mp4 | 0 | 8.255 |
| 264-1080.mp4 | 0 | 15.315 |
| 265-1080.mp4 | 1 | 231.555 |

CPU médian inférieur sur 0/4 mires. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 mires.

Supériorité CPU et mémoire avec cadence tenue sur 0/4 mires.
CPU inférieur sur 2/12 passages en lecture stabilisée et 12/12 sur le processus entier.
