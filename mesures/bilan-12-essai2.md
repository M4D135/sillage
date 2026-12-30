| Mire | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 720p | 0.11 | 0.61 | 71.4 | 34.8 | 24.99–25.02 | 200–200 |
| H.264 720p | 0.12 | 0.62 | 81.9 | 28.9 | 24.99–25.01 | 200–200 |
| H.264 720p | libVLC | 0.55 | 123.8 | 5776.9 | 25.00–25.01 | 199–201 |
| H.265 720p | 0.11 | 0.88 | 67.5 | 41.2 | 25.00–25.01 | 200–200 |
| H.265 720p | 0.12 | 0.82 | 77.7 | 39.2 | 24.99–25.02 | 200–200 |
| H.265 720p | libVLC | 0.77 | 155.4 | 5776.8 | 25.01–25.02 | 199–199 |
| H.264 1080p | 0.11 | 1.38 | 126.9 | 72.6 | 24.99–25.00 | 200–200 |
| H.264 1080p | 0.12 | 1.40 | 141.4 | 48.4 | 25.00–25.02 | 200–200 |
| H.264 1080p | libVLC | 1.18 | 224.9 | 3240.3 | 25.00–25.02 | 199–200 |
| H.265 1080p | 0.11 | 1.97 | 150.8 | 70.9 | 21.67–24.99 | 200–200 |
| H.265 1080p | 0.12 | 1.85 | 139.3 | 63.4 | 14.43–25.04 | 200–200 |
| H.265 1080p | libVLC | 1.59 | 252.0 | 3587.2 | 25.00–25.02 | 199–200 |

| Mire | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-720.mp4 | 0 | 16.984 |
| 265-720.mp4 | 0 | 36.949 |
| 264-1080.mp4 | 1 | 48.463 |
| 265-1080.mp4 | 198 | 5710.191 |

CPU médian inférieur sur 0/4 mires. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 3/4 mires.

Supériorité CPU et mémoire avec cadence tenue sur 0/4 mires.
CPU inférieur sur 1/12 passages en lecture stabilisée et 12/12 sur le processus entier.
