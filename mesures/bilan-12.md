| Mire | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 720p | 0.11 | 0.54 | 70.5 | 19.5 | 25.00–25.02 | 200–200 |
| H.264 720p | 0.12 | 0.54 | 81.1 | 20.5 | 24.99–25.01 | 200–200 |
| H.264 720p | libVLC | 0.51 | 142.8 | 1772.7 | 25.00–25.00 | 199–200 |
| H.265 720p | 0.11 | 0.76 | 70.4 | 28.0 | 24.99–25.01 | 200–200 |
| H.265 720p | 0.12 | 0.66 | 83.2 | 24.6 | 24.99–25.01 | 200–200 |
| H.265 720p | libVLC | 0.60 | 155.4 | 1923.0 | 24.99–25.02 | 199–200 |
| H.264 1080p | 0.11 | 1.18 | 126.9 | 48.1 | 25.00–25.01 | 200–200 |
| H.264 1080p | 0.12 | 1.11 | 129.0 | 38.7 | 24.99–25.01 | 200–200 |
| H.264 1080p | libVLC | 1.03 | 224.8 | 1689.0 | 25.00–25.02 | 199–199 |
| H.265 1080p | 0.11 | 1.66 | 163.1 | 57.0 | 24.99–25.01 | 200–200 |
| H.265 1080p | 0.12 | 1.69 | 169.8 | 52.0 | 24.99–25.01 | 200–200 |
| H.265 1080p | libVLC | 1.48 | 251.7 | 2255.8 | 25.00–25.01 | 199–200 |

| Mire | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-720.mp4 | 0 | 13.762 |
| 265-720.mp4 | 0 | 13.182 |
| 264-1080.mp4 | 0 | 25.276 |
| 265-1080.mp4 | 0 | 19.952 |

CPU médian inférieur sur 0/4 mires. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 mires.

Supériorité CPU et mémoire avec cadence tenue sur 0/4 mires.
CPU inférieur sur 1/12 passages en lecture stabilisée et 12/12 sur le processus entier.
