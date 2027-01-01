#!/bin/sh
# Lancer sur le Mac avec écran et sortie audio de test, depuis le dépôt.
set -eu
player=${1:-target/release/vibe-lib}
play_mire() {
    echo "$*"
    "$player" play "$@" --mute
}
play_mire tests/flux/avc.ts
play_mire tests/flux/hevc.ts
play_mire tests/flux/master.m3u8
play_mire tests/flux/master.m3u8 --start-ms 1100
play_mire tests/flux/hevc.ts --start-ms 1755
play_mire tests/media/minute.mp4 --start-ms 59400
