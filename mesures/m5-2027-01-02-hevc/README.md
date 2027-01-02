# Comparaison directe des bibliothèques sur M5

Le 2 janvier 2027 sur MacBook Air M5, [Vibe Lib 030a5d6](https://github.com/M4D135/vibe-lib/tree/030a5d6eb951a59a94c25c26f08d69a0d74dd2cd) a consommé **73,3 % de temps CPU en moins par image en automatique** et **48,8 % de moins en logiciel** que libVLC 3.0.24. Sur les huit comparaisons, Vibe Lib a aussi un pic mémoire moyen, un délai de première image et un écart P95 inférieurs.

**Vibe Lib / libVLC** dans chaque case. Deux lectures de huit secondes par moteur et par ligne. Les pics de mémoire résidente et les délais de première image sont des moyennes. Le P95 mesure l’écart absolu à la cadence de 40 ms. La dernière colonne compte les intervalles d’au moins 80 ms.

| Mode | Vidéo | CPU (ms/image) | Pic (Mio) | Début (ms) | Rappels / 400 | Écart P95 (ms) | ≥ 80 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Automatique | H.264 1080p | 1,68 / 10,47 | 50,1 / 105,3 | 65,7 / 2157,5 | 400 / 388 | 1,80 / 4,51 | 0 / 2 |
| Automatique | H.264 4K | 3,93 / 13,17 | 148,4 / 262,4 | 76,2 / 1493,8 | 400 / 388 | 3,14 / 4,28 | 0 / 1 |
| Automatique | HEVC 1080p | 1,18 / 8,86 | 49,9 / 103,7 | 55,2 / 1725,1 | 400 / 387 | 1,48 / 3,69 | 0 / 0 |
| Automatique | HEVC 4K | 5,58 / 13,81 | 149,7 / 259,8 | 72,1 / 785,8 | 400 / 386 | 1,96 / 2,32 | 0 / 0 |
| Logiciel | H.264 1080p | 4,96 / 14,74 | 87,3 / 223,4 | 34,9 / 1368,0 | 400 / 400 | 1,49 / 4,55 | 0 / 0 |
| Logiciel | H.264 4K | 16,63 / 31,00 | 237,7 / 636,4 | 106,1 / 1370,8 | 400 / 400 | 1,81 / 4,24 | 0 / 0 |
| Logiciel | HEVC 1080p | 9,28 / 17,98 | 107,5 / 255,3 | 48,9 / 1383,3 | 400 / 398 | 0,95 / 2,75 | 0 / 0 |
| Logiciel | HEVC 4K | 19,81 / 35,23 | 252,3 / 769,7 | 144,0 / 796,5 | 400 / 398 | 0,75 / 1,87 | 0 / 0 |

Les 32 lectures donnent 3 200 rappels pour Vibe Lib et 3 145 pour libVLC. Un rappel peut contenir une image répétée. Les intervalles d’au moins 80 ms sont au nombre de 0 pour Vibe Lib et 3 pour libVLC. Le temps CPU inclut le démarrage du processus et de ses modules. Les vidéos de huit secondes favorisent un démarrage rapide. La sortie en mémoire peut limiter l’accélération de libVLC en automatique. Les résultats ne mesurent ni l’autonomie, ni la sortie audio ou vidéo à l’écran.

## Recalcul

Les [32 passages](passages.jsonl) contiennent les dates de livraison en microsecondes. Depuis la racine du dépôt, ces commandes utilisent le même [calcul](../m5-memoire/resultats.py) que le banc M5.

```sh
cd mesures/m5-2027-01-02-hevc
python3 -B - <<'PY'
import sys
from pathlib import Path
sys.path.insert(0, '../m5-memoire')
import resultats
resultats.base = Path.cwd()
rows, totals = resultats.compare()
for row in rows:
    print(row['mode'], row['film'])
    for name in ('vibe', 'vlc'):
        r = row[name]
        print(name, 2000 * r['cpu_s'] / r['images'], r)
print(totals)
PY
```

## Conditions

- [Machine, versions et empreintes](provenance.json). Fichiers MP4 H.264 et HEVC de 200 images à 25 images/s, en 1 920 × 1 080 et 3 840 × 2 160. Chaque passage contrôle le SHA-256 du MP4.
- [Sonde Vibe Lib](../m5-direct/sondes/vibe.rs) copiée dans `lecteur/examples/mesure46.rs` sur la révision mesurée. La commande de compilation figure dans la provenance. L’option `reserve` n’active pas l’allocateur sur macOS. [Sonde libVLC](../m5-direct/sondes/vlc.c) compilée avec la commande clang de [build.sh](../m5-direct/sondes/build.sh). Le répertoire `LAB/all` contient des liens vers les 335 modules de VLC.app.
- [Lanceur](../m5-2027-01-02/banc.py) dans un répertoire contenant le dépôt `vibe-lib`, les exécutables `vibe` et `vlc`. Définir `FILMS` et `LAB` puis lancer `python3 -B banc.py` dans un dossier de mesures neuf. Deux relevés calmes avant chaque passage. Le verrou empêche une compilation simultanée du banc tvOS. Si le verrou est pris, le lanceur attend une nouvelle fenêtre, ce qui explique les fenêtres supplémentaires dans le [journal de charge](charge.txt).
- Ordres alternés ABBA ou BAAB. Un processus neuf par lecture, sans fenêtre et sans audio. Sorties 32 bits RGBA ou RV32. Le temps utilisateur et système et le maximum de mémoire résidente viennent de wait4. Le démarrage va de l’initialisation du moteur au premier rappel vidéo exploité. Pour Vibe Lib, les 1 600 images automatiques viennent de la puce. Avec libVLC, le mode automatique laisse la décision au moteur. Deux passages ne permettent pas d’estimer une variabilité à long terme.
