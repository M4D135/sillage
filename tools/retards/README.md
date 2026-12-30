# Mesure du retard sur Mac

Le lecteur Rust et VLC tournent dans des processus distincts. Les fichiers C et Objective-C de ce banc ne servent qu’à observer la référence VLC. Les deux sondes ciblent précisément l’interface des modules VLC 3.0.24. Utiliser uniquement le dossier de modules privé du banc pour ces essais. Ne pas installer les sondes dans l’application VLC.

## Reproduire les mesures

On utilise les [quatre films du banc](../../LECTURE-4K.md), la version arm64 de [VLC 3.0.24](https://download.videolan.org/pub/videolan/vlc/3.0.24/macosx/), les [sources de la même version](https://download.videolan.org/pub/videolan/vlc/3.0.24/vlc-3.0.24.tar.xz) et les [empreintes de contrôle](../../mesures/provenance-23.json). La campagne publiée réutilise le profil M5 de la série 22. Un autre profil peut modifier les résultats.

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

Le banc conserve les sorties de chaque lecture dans le dossier de résultats. L’analyse refuse les images inconnues, les dates incohérentes et les duels incomplets. Chaque événement publié contient le numéro d’image, le moment de sa remise puis son échéance en microsecondes. Les numéros commencent à zéro. Le résumé se recalcule avec `stats` et `group` dans [analyser.py](analyser.py). Le temps `ready_us` inclut la réception du message par le processus de mesure. Le comparatif du démarrage et du CPU reste celui de la série 22.

Les [points de mesure et les limites](../../LECTURE-4K.md#série-23) distinguent le délai selon l’horloge du lecteur et le décalage selon une grille fixe de 40 ms. Les compteurs propres à chaque sortie sont conservés sans les convertir en pertes supposées.

## Vérifier les plans YUV

La vérification s’effectue séparément des mesures de temps. Le programme externe `decoder` utilise le transcodage de libVLC pour obtenir les trois plans du filtre `plans`. Les données de l’encodeur en aval sont jetées. L’outil Python vérifie dans le journal que VLC utilise avcodec en logiciel. Le test Rust échoue à la première différence. Les champs `vlc_images` et `identiques` dénombrent respectivement les images reçues de VLC et celles dont tous les octets correspondent à FFmpeg au même rang.

```sh
cargo build --release --locked --lib -p rust_h264 -p rust_h265
for cas in film blocs; do
    python3 tools/residus/pixels.py "$FFMPEG" "$FILMS/flux" "$rel" "$rel/deps" "--$cas" --vlc
done
```
