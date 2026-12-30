| Mire | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 720p | 0.11 | 0.38 | 68.9 | 25.2 | 24.98–25.02 | 200–200 |
| H.264 720p | 0.12 | 0.46 | 71.5 | 19.4 | 24.98–25.00 | 200–200 |
| H.264 720p | libVLC | 0.42 | 143.0 | 1532.0 | 24.99–25.03 | 200–200 |
| H.265 720p | 0.11 | 0.63 | 71.5 | 21.5 | 24.99–25.03 | 200–200 |
| H.265 720p | 0.12 | 0.58 | 72.9 | 20.2 | 24.97–25.00 | 200–200 |
| H.265 720p | libVLC | 0.57 | 155.0 | 2239.6 | 25.00–25.03 | 199–200 |
| H.264 1080p | 0.11 | 1.07 | 131.0 | 45.7 | 25.00–25.03 | 200–200 |
| H.264 1080p | 0.12 | 1.07 | 119.0 | 43.8 | 24.98–25.02 | 200–200 |
| H.264 1080p | libVLC | 0.97 | 221.7 | 2170.4 | 25.00–25.03 | 199–199 |
| H.265 1080p | 0.11 | 1.44 | 161.2 | 53.9 | 24.99–25.00 | 200–200 |
| H.265 1080p | 0.12 | 1.29 | 162.5 | 40.5 | 24.99–25.00 | 200–200 |
| H.265 1080p | libVLC | 1.29 | 251.8 | 2078.9 | 25.01–25.02 | 200–200 |

| Mire | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-720.mp4 | 0 | 10.057 |
| 265-720.mp4 | 0 | 15.034 |
| 264-1080.mp4 | 0 | 16.537 |
| 265-1080.mp4 | 0 | 19.365 |

CPU médian inférieur sur 0/4 mires. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 mires.

Supériorité CPU et mémoire avec cadence tenue sur 0/4 mires.
CPU inférieur sur 1/12 passages en lecture stabilisée et 12/12 sur le processus entier.
