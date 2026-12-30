| Mire | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 720p | 0.12 | 0.43 | 76.9 | 15.1 | 24.97–25.03 | 200–200 |
| H.264 720p | 0.13 | 0.40 | 70.9 | 17.5 | 24.99–25.03 | 200–200 |
| H.264 720p | libVLC | 0.41 | 142.9 | 1181.3 | 25.01–25.02 | 199–200 |
| H.265 720p | 0.12 | 0.81 | 82.5 | 45.9 | 24.98–25.00 | 200–200 |
| H.265 720p | 0.13 | 0.78 | 67.9 | 32.3 | 24.92–25.00 | 200–200 |
| H.265 720p | libVLC | 0.74 | 155.2 | 2435.2 | 25.00–25.01 | 199–200 |
| H.264 1080p | 0.12 | 1.24 | 135.8 | 42.5 | 24.99–25.00 | 200–200 |
| H.264 1080p | 0.13 | 1.26 | 134.6 | 42.0 | 24.99–25.00 | 200–200 |
| H.264 1080p | libVLC | 1.11 | 224.9 | 2802.6 | 25.01–25.02 | 199–200 |
| H.265 1080p | 0.12 | 1.79 | 151.6 | 101.7 | 24.98–25.20 | 200–200 |
| H.265 1080p | 0.13 | 1.81 | 126.4 | 100.8 | 24.99–25.49 | 200–200 |
| H.265 1080p | libVLC | 1.58 | 251.8 | 3875.4 | 24.99–25.00 | 199–200 |

| Mire | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-720.mp4 | 0 | 18.722 |
| 265-720.mp4 | 0 | 30.024 |
| 264-1080.mp4 | 0 | 10.603 |
| 265-1080.mp4 | 14 | 199.417 |

CPU médian inférieur sur 1/4 mires. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 mires.

Supériorité CPU et mémoire avec cadence tenue sur 1/4 mires.
CPU inférieur sur 1/12 passages en lecture stabilisée et 12/12 sur le processus entier.
