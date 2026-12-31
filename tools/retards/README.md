# Mesure du retard sur Mac

Le lecteur Rust et VLC tournent dans des processus distincts. Les fichiers C et Objective-C de ce banc ne servent qu’à observer la référence VLC. Les deux sondes ciblent précisément l’interface des modules VLC 3.0.24. Utiliser uniquement le dossier de modules privé du banc pour ces essais. Ne pas installer les sondes dans l’application VLC.

## Reproduire les mesures

On utilise les [quatre films du banc](../../LECTURE-4K.md), la version arm64 de [VLC 3.0.24](https://download.videolan.org/pub/videolan/vlc/3.0.24/macosx/), les [sources de la même version](https://download.videolan.org/pub/videolan/vlc/3.0.24/vlc-3.0.24.tar.xz) et les [empreintes de contrôle](../../mesures/provenance-26.json). Le profil M5 a été régénéré pour la série 26 sur les séquences d’apprentissage distinctes de celles des duels. Un autre profil peut modifier les résultats.

Depuis la racine du dépôt, définir les chemins absolus vers le dossier de compilation Cargo, VLC.app, les sources extraites de VLC, FFmpeg, le dossier des films (`video`, `son`, `flux`) et un dossier vide pour les résultats. Le contrôle de session vérifie l’écran et les haut-parleurs internes du MacBook Air. Le banc ouvre des fenêtres et joue le signal audio des films.

```sh
export CARGO_TARGET_DIR
rel="$CARGO_TARGET_DIR/release"
cargo build --release --locked --example perf --bin sillage
bash tools/retards/compiler.sh "$VLC_APP" "$VLC_SRC" "$rel"
python3 tools/retards/index.py "$FFMPEG" "$FILMS"/video/*.mp4 > "$LAB/frames.jsonl"
python3 tools/retards/mesurer.py "$rel" "$FILMS" "$LAB"
python3 tools/retards/analyser.py "$LAB" > "$LAB/retards.jsonl"
python3 tools/retards/test_analyser.py
```

Pour reproduire la seule partie en mémoire, ajouter `video` à la commande `mesurer.py` et `--memoire` à la commande `analyser.py`. Ce mode requiert les douze duels et vérifie que chaque paire utilise un fichier identique. Par défaut, les deux modes restent obligatoires.

Le banc conserve les sorties de chaque lecture dans le dossier de résultats. L’analyse refuse les images inconnues, les dates incohérentes et les duels incomplets. Chaque événement publié contient le numéro d’image, le moment de sa remise puis son échéance en microsecondes. Les numéros commencent à zéro. Le résumé se recalcule avec `stats` et `group` dans [analyser.py](analyser.py). Le temps `ready_us` inclut la réception du message par le processus de mesure. Les [bancs mémoire](../comparer-perf.py) et [fenêtre](../fenetre.py) de la série 26 mesurent le démarrage et le CPU séparément, sans les sondes d’horodatage.

Les champs `fixed_max_us`, `fixed_late` et `fixed_early` mesurent le retard maximal, les retards et les avances d’au moins 40 ms à partir de la première image. Les champs `fixed_abs_median_us`, `fixed_abs_p95_us` et `fixed_abs_max_us` expriment les écarts absolus sur cette même grille. Chacun se recalcule sans exécuter les lecteurs.

```sh
PYTHONPATH=tools/retards python3 -B - <<'PYTHON'
import json
from analyser import group, stats
with open('mesures/retards-26.jsonl') as stream:
    rows = list(map(json.loads, stream))
for r in rows:
    assert stats(r['events']).items() <= r.items()
for mode in ('video', 'son'):
    for player in ('Rust', 'VLC'):
        subset = [r for r in rows if r['mode'] == mode and r['player'] == player]
        assert len(subset) == 12
        print(mode, player, group(subset))
PYTHON
```

Les [points de mesure et les limites](../../LECTURE-4K.md#série-23) distinguent le délai selon l’horloge du lecteur et le décalage selon une grille fixe de 40 ms. Les compteurs propres à chaque sortie sont conservés sans les convertir en pertes supposées.

## Vérifier la dernière image côté VLC

Le [journal de contrôle](../../mesures/fin-vlc-25.jsonl) ne participe à aucun score. Pour le reproduire, faire une copie temporaire de [perf-vlc.c](../perf-vlc.c), ajouter `if (state == libvlc_Ended) usleep(250000);` juste avant `libvlc_media_player_stop(p);`, puis reprendre la commande de compilation de `perf-chrono` de [compiler.sh](compiler.sh) avec cette copie et un autre nom de sortie. Lancer cet exécutable une fois par vidéo, avec la hauteur de la vidéo, la vitesse 1 et le même chemin privé des modules. Analyser les traces avec `decode` dans [analyser.py](analyser.py). Cette attente supplémentaire intervient après la notification de fin de libVLC. Elle ne modifie aucune date de présentation.

## Vérifier les plans YUV

La vérification s’effectue séparément des mesures de temps. Le programme externe `decoder` utilise le transcodage de libVLC pour obtenir les trois plans du filtre `plans`. Les données de l’encodeur en aval sont jetées. L’outil Python vérifie dans le journal que VLC utilise avcodec en logiciel. Le test Rust échoue à la première différence. Les champs `vlc_images` et `identiques` dénombrent respectivement les images reçues de VLC et celles dont tous les octets correspondent à FFmpeg au même rang.

```sh
cargo build --release --locked --lib -p rust_h264 -p rust_h265
for cas in film blocs; do
    python3 tools/residus/pixels.py "$FFMPEG" "$FILMS/flux" "$rel" "$rel/deps" "--$cas" --vlc
done
```

## Charge H.264 sur Mac

Conserver le même profil de compilation pour les deux versions de l’exemple Rust `chambre`. Pour le témoin, partir de la révision `2491d1b`. Les images du test sont en H.264. Pour le candidat, utiliser la révision indiquée dans [la provenance](../../mesures/provenance-26.json). Copier chaque exécutable après compilation pour que les trois tests emploient les mêmes fichiers.

Depuis la racine du dépôt, avec les chemins des deux exemplaires et le dossier contenant `son` et `video` définis dans les variables correspondantes, lancer séparément les trois essais.

```sh
python3 tools/residus/charge-avc.py "$TEMOIN" "$CANDIDAT" "$FILMS" --workers 2
python3 tools/residus/charge-avc.py "$TEMOIN" "$CANDIDAT" "$FILMS" --workers 4
python3 tools/residus/charge-avc.py "$TEMOIN" "$CANDIDAT" "$FILMS" --workers 6
```

Le [script](../residus/charge-avc.py) vérifie les empreintes des fichiers, puis contrôle le RVB sur une lecture séparée de chaque version. Pendant les quatre lectures cadencées en mémoire (A, B, B, A), chaque tâche de fond décode en boucle le H.264 1080p avec le témoin. Une première lecture complète de chaque tâche précède le départ. La colonne `background_passes` donne le nombre de lectures de fond terminées par tâche pendant le passage. Le lecteur principal doit rendre 200 images avec les dates attendues. Un retard de 40 ms reste enregistré dans le résultat. Cette épreuve mesure la robustesse de Sillage. Elle ne sert pas au classement face à VLC.

## Linux ARM64

Le [protocole Linux](../../PLATEFORMES.md#reproduire-les-duels-linux) utilise le même analyseur pour la mémoire seule. Le témoin libVLC est compilé avec les en-têtes de la distribution. Les modules macOS pour la fenêtre et le son ne sont pas chargés sous Linux. Pour recalculer le tableau publié avec les traces du dépôt, exécuter `python3 -B tools/retards/bilan-linux.py`.
