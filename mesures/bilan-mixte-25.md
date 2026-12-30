| Vidéo | Lecteur | CPU (s) | RSS (Mio) | Première image (ms) | Cadence (i/s) | Images |
|---|---|---:|---:|---:|---:|---:|
| H.264 1080p | Sillage | 1.67 | 161.3 | 103.8 | 25.00–25.01 | 200–200 |
| H.264 1080p | libVLC | 1.57 | 223.1 | 727.6 | 25.00–25.02 | 200–200 |
| H.265 1080p | Sillage | 1.67 | 154.1 | 97.3 | 25.00–25.01 | 200–200 |
| H.265 1080p | libVLC | 1.65 | 255.3 | 733.8 | 25.00–25.03 | 199–200 |
| H.264 2160p | Sillage | 3.86 | 389.2 | 423.2 | 25.00–25.01 | 200–200 |
| H.264 2160p | libVLC | 3.81 | 635.2 | 760.2 | 25.01–25.02 | 200–200 |
| H.265 2160p | Sillage | 3.59 | 349.0 | 389.7 | 25.00–25.00 | 200–200 |
| H.265 2160p | libVLC | 3.59 | 770.3 | 864.0 | 25.01–25.01 | 199–199 |

| Vidéo | Images en retard d’au moins 40 ms sur 600 | Retard maximal Rust (ms) |
|---|---:|---:|
| 264-1080.mp4 | 0 | 3.021 |
| 265-1080.mp4 | 0 | 2.876 |
| 264-2160.mp4 | 0 | 3.513 |
| 265-2160.mp4 | 0 | 0.466 |

CPU médian inférieur sur 0/4 vidéos. Pic mémoire médian inférieur sur 4/4.
Cadence des deux lecteurs et restitution Rust complète sur 4/4 vidéos.

Supériorité CPU et mémoire avec cadence tenue sur 0/4 vidéos.
CPU inférieur sur 3/12 passages en lecture stabilisée et 12/12 sur le processus entier.
