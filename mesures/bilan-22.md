| Vidéo | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 1080p | Sillage | 1.93 | 201.9 | 57.8 | 25.00–25.02 | 200–200 |
| H.264 1080p | libVLC | 1.75 | 222.7 | 890.8 | 24.99–25.00 | 199–199 |
| H.265 1080p | Sillage | 2.03 | 209.4 | 65.4 | 24.99–25.00 | 200–200 |
| H.265 1080p | libVLC | 1.68 | 255.2 | 810.2 | 25.00–25.01 | 199–199 |
| H.264 2160p | Sillage | 4.69 | 462.8 | 148.3 | 25.00–25.00 | 200–200 |
| H.264 2160p | libVLC | 3.96 | 635.7 | 782.1 | 25.00–25.02 | 199–199 |
| H.265 2160p | Sillage | 4.85 | 396.5 | 131.6 | 24.99–25.00 | 200–200 |
| H.265 2160p | libVLC | 4.06 | 772.2 | 847.8 | 25.00–25.01 | 199–199 |

| Vidéo | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-1080.mp4 | 0 | 19.825 |
| 265-1080.mp4 | 0 | 14.828 |
| 264-2160.mp4 | 0 | 5.035 |
| 265-2160.mp4 | 0 | 5.810 |

CPU médian inférieur sur 0/4 vidéos. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 vidéos.

Supériorité CPU et mémoire avec cadence tenue sur 0/4 vidéos.
CPU inférieur sur 0/12 passages en lecture stabilisée et 12/12 sur le processus entier.
