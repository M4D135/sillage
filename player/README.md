# Vibe Player Lite

Un lecteur de vidéos et de listes locales fourni avec le moteur Vibe Lib. Pas de compte, de catalogue, de serveur ni de dépendance à VLC. La playlist n’est pas enregistrée à la fermeture.

[Télécharger Vibe Player Lite](https://flux.estrasse.fr/vibe-lib/) · [Voir les mesures par machine](../README.md#vibe-lib-dans-vibe-player)

![Accueil de Vibe Player Lite avec le logo lecture et la double commande pour ouvrir une vidéo ou lire la démo](accueil.png)

## Démarrer

Extraire le ZIP. Sur macOS Apple Silicon, ouvrir **Vibe Player Lite.app** (signature locale, sans notarisation). Sur Windows x64, lancer **Vibe Player Lite.exe**. Sous Linux x64 ou ARM64, lancer **vibe-player-lite** dans une session X11 ou XWayland. Le sélecteur Linux utilise Zenity ou KDialog. Le glisser-déposer et le lancement avec des chemins de fichiers restent disponibles sans ces outils.

Choisir **Lire la démo** pour tester le moteur avec une animation muette de 12 secondes intégrée au programme. **Ouvrir une vidéo** permet de choisir un ou plusieurs films ou une liste M3U ou M3U8. On peut aussi les glisser dans la fenêtre. Une nouvelle sélection remplace la précédente. Le bouton **Liste** affiche les titres et permet de choisir une vidéo. La lecture enchaîne les vidéos puis s’arrête à la fin de la liste.

Les listes locales utilisent du texte UTF-8 et un chemin par ligne, absolu ou relatif au dossier de la liste. Les lignes qui commencent par `#` sont des commentaires. Les listes imbriquées, le streaming HLS et les URL réseau sont exclus. Les listes sont limitées à 2 Mio et 10 000 titres.

```m3u
#EXTM3U
vacances/Port.mp4
vacances/Traversée.mkv
```

## Commandes

| Commande | Effet |
| --- | --- |
| Espace ou clic sur la vidéo | Pause, reprise ou relecture après la fin |
| ← et → | Reculer ou avancer de cinq secondes |
| ↑ et ↓, M | Volume et coupure du son |
| P, N | Vidéo précédente et suivante |
| L, O | Afficher la liste et ouvrir des fichiers |
| F ou F11, Échap | Plein écran et retour à la fenêtre |

La barre de progression permet de se déplacer dans la vidéo. En plein écran, fermer la liste pour masquer les commandes après trois secondes.

## Compatibilité

Fichiers MP4 et Matroska, H.264 ou HEVC progressif 8 bits 4:2:0, piste vidéo unique. Audio mono ou stéréo selon les formats acceptés par Vibe Lib. Pour les chaînes, le réseau ou les fichiers qui nécessitent le relais VLC, utiliser Vibe Player complet.

## Depuis les sources

```sh
cargo run --locked --release -p vibe-player-lite
cargo test --locked --release -p vibe-player-lite
cargo run --locked --release -p vibe-player-lite -- --self-test
```

Le contrôle sans écran ouvre le véritable clip de démo, lit une image, vérifie la pause et la navigation puis dessine la fenêtre et la liste en mémoire. Le script facultatif `tools/traversee.py` produit le clip à partir de formes vectorielles originales. Il nécessite FFmpeg avec librsvg et libx264 pour recréer le fichier. Le lecteur ne lance jamais FFmpeg.
