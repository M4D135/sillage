# Comparaison directe des bibliothèques sur M5

Le 2 janvier 2027, sur MacBook Air M5, [Vibe Lib 5d3841f](https://github.com/M4D135/vibe-lib/tree/5d3841f475cd5c03eb8f3a0eafbbc0d8cf53b403) a consommé **71,5 % de temps CPU en moins par image en automatique** et **44,4 % de moins en logiciel** que libVLC 3.0.24. Sur les huit comparaisons, le pic moyen de mémoire résidente, le délai de première image et l’écart P95 sont plus bas pour Vibe Lib.

**Vibe Lib / libVLC** dans chaque cellule. Deux lectures par moteur et par ligne. Le temps CPU est rapporté aux images livrées. Le pic mémoire et le délai sont moyennés. Les images et les intervalles d’au moins 80 ms sont cumulés. Le P95 porte sur l’écart absolu à la cadence de 40 ms.

| Mode | Vidéo | CPU (ms/image) | Pic (Mio) | Début (ms) | Images / 400 | Écart P95 (ms) | ≥ 80 ms |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Automatique | H.264 1080p | 1,47 / 9,24 | 50,1 / 104,4 | 70,5 / 2304,6 | 400 / 386 | 0,74 / 2,27 | 0 / 0 |
| Automatique | H.264 4K | 6,04 / 15,34 | 149,0 / 266,3 | 74,9 / 767,7 | 400 / 388 | 3,71 / 5,01 | 0 / 1 |
| Automatique | HEVC 1080p | 2,22 / 9,70 | 50,2 / 103,7 | 51,8 / 765,4 | 400 / 388 | 1,84 / 4,22 | 0 / 1 |
| Automatique | HEVC 4K | 3,52 / 12,14 | 150,3 / 260,6 | 64,3 / 1143,8 | 400 / 388 | 2,79 / 4,35 | 0 / 2 |
| Logiciel | H.264 1080p | 8,19 / 15,75 | 109,8 / 223,4 | 34,3 / 1378,1 | 400 / 398 | 0,73 / 2,45 | 0 / 0 |
| Logiciel | H.264 4K | 17,55 / 32,02 | 226,5 / 637,4 | 92,6 / 1115,2 | 400 / 400 | 1,75 / 5,44 | 0 / 0 |
| Logiciel | HEVC 1080p | 9,91 / 16,39 | 106,2 / 255,6 | 45,7 / 836,2 | 400 / 400 | 1,80 / 4,48 | 0 / 0 |
| Logiciel | HEVC 4K | 19,12 / 34,29 | 252,1 / 774,0 | 134,0 / 1133,3 | 400 / 400 | 1,44 / 5,28 | 0 / 0 |

Sur les 32 lectures, Vibe Lib livre 3 200 images et libVLC 3 148. Un rappel peut contenir une image répétée. Aucun intervalle n’atteint 80 ms chez Vibe Lib, contre quatre chez libVLC. Ces mesures incluent l’initialisation de chaque processus et de ses modules. Les vidéos de huit secondes et la sortie en mémoire favorisent les démarrages rapides. Le mode automatique de libVLC peut limiter l’accélération avec cette sortie. Le banc ne mesure ni la consommation électrique, ni le son, ni l’affichage à l’écran.

## Recalcul

Les [32 passages](passages.jsonl) contiennent les dates de livraison en microsecondes. Depuis la racine du dépôt, ces commandes utilisent le même [calcul](../m5-memoire/resultats.py) que le banc M5.

```sh
cd mesures/m5-2027-01-02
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
- [Sonde Vibe Lib](../m5-direct/sondes/vibe.rs) copiée dans `lecteur/examples/mesure45.rs` sur la révision mesurée. La commande de compilation figure dans la provenance. L’option `reserve` n’active pas l’allocateur sur macOS. [Sonde libVLC](../m5-direct/sondes/vlc.c) compilée avec la commande clang de [build.sh](../m5-direct/sondes/build.sh). Le répertoire `LAB/all` contient des liens vers les 335 modules de VLC.app.
- [Lanceur](banc.py) dans un répertoire contenant le dépôt `vibe-lib`, les exécutables `vibe` et `vlc`. Définir `FILMS` et `LAB` puis lancer `python3 -B banc.py` dans un dossier de mesures neuf. Deux relevés calmes avant chaque passage. Le verrou empêche une compilation simultanée du banc tvOS. Si le verrou est pris, le lanceur attend une nouvelle fenêtre, ce qui explique les fenêtres supplémentaires dans le [journal de charge](charge.txt).
- Ordres alternés ABBA ou BAAB. Un processus neuf par lecture, sans fenêtre et sans audio. Sorties 32 bits RGBA ou RV32. Le temps utilisateur et système et le maximum de mémoire résidente viennent de wait4. Le démarrage va de l’initialisation du moteur au premier rappel vidéo exploité. Pour Vibe Lib, les 1 600 images automatiques viennent de la puce. Avec libVLC, le mode automatique laisse la décision au moteur. Deux passages ne permettent pas d’estimer une variabilité à long terme.
