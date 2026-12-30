| Mire | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 720p | 0.13 | 0.50 | 72.4 | 29.0 | 24.99–25.00 | 200–200 |
| H.264 720p | 0.14 | 0.49 | 68.5 | 43.5 | 24.99–25.00 | 200–200 |
| H.264 720p | libVLC | 0.47 | 142.9 | 3282.1 | 25.01–25.01 | 199–199 |
| H.265 720p | 0.13 | 0.55 | 69.7 | 31.7 | 24.98–25.01 | 200–200 |
| H.265 720p | 0.14 | 0.51 | 67.8 | 38.7 | 24.99–25.00 | 200–200 |
| H.265 720p | libVLC | 0.57 | 152.3 | 2031.3 | 25.00–25.00 | 199–199 |
| H.264 1080p | 0.13 | 1.03 | 126.5 | 45.2 | 24.98–25.01 | 200–200 |
| H.264 1080p | 0.14 | 0.94 | 123.7 | 71.8 | 24.98–25.00 | 200–200 |
| H.264 1080p | libVLC | 0.90 | 221.7 | 1697.1 | 25.00–25.02 | 199–199 |
| H.265 1080p | 0.13 | 1.24 | 139.2 | 56.3 | 25.01–25.01 | 200–200 |
| H.265 1080p | 0.14 | 1.26 | 144.2 | 95.3 | 25.00–25.03 | 200–200 |
| H.265 1080p | libVLC | 1.24 | 247.9 | 2200.0 | 25.00–25.01 | 199–199 |

| Mire | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-720.mp4 | 0 | 8.158 |
| 265-720.mp4 | 1 | 58.979 |
| 264-1080.mp4 | 0 | 6.911 |
| 265-1080.mp4 | 0 | 10.189 |

CPU médian inférieur sur 1/4 mires. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 mires.

Supériorité CPU et mémoire avec cadence tenue sur 1/4 mires.
CPU inférieur sur 4/12 passages en lecture stabilisée et 12/12 sur le processus entier.
