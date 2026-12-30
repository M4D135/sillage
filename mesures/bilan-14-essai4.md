| Mire | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 720p | 0.13 | 0.25 | 52.8 | 8.8 | 24.99–25.02 | 200–200 |
| H.264 720p | 0.14 | 0.24 | 52.8 | 16.5 | 24.97–25.03 | 200–200 |
| H.264 720p | libVLC | 0.26 | 142.8 | 761.4 | 24.99–25.01 | 199–200 |
| H.265 720p | 0.13 | 0.27 | 62.3 | 9.4 | 24.98–25.02 | 200–200 |
| H.265 720p | 0.14 | 0.25 | 61.3 | 16.9 | 24.98–25.02 | 200–200 |
| H.265 720p | libVLC | 0.31 | 155.1 | 851.2 | 24.99–25.03 | 200–200 |
| H.264 1080p | 0.13 | 0.67 | 117.7 | 18.2 | 24.99–25.03 | 200–200 |
| H.264 1080p | 0.14 | 0.54 | 108.2 | 42.7 | 24.98–25.03 | 200–200 |
| H.264 1080p | libVLC | 0.65 | 224.6 | 911.7 | 25.00–25.02 | 200–200 |
| H.265 1080p | 0.13 | 0.58 | 136.2 | 17.7 | 24.99–25.00 | 200–200 |
| H.265 1080p | 0.14 | 0.56 | 142.2 | 43.7 | 24.99–25.00 | 200–200 |
| H.265 1080p | libVLC | 0.67 | 251.8 | 726.1 | 24.99–25.03 | 200–200 |

| Mire | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-720.mp4 | 0 | 14.162 |
| 265-720.mp4 | 0 | 10.022 |
| 264-1080.mp4 | 0 | 10.039 |
| 265-1080.mp4 | 0 | 10.029 |

CPU médian inférieur sur 4/4 mires. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 mires.

Supériorité CPU et mémoire avec cadence tenue sur 4/4 mires.
CPU inférieur sur 10/12 passages en lecture stabilisée et 12/12 sur le processus entier.
