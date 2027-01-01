#!/bin/sh
# Essais en sourdine à lancer uniquement sur un écran de test local.
set -eu
player=${1:-target/release/vibe-lib}
play_mire() {
    echo "$*"
    "$player" play "$@" --mute
}
play_mire tests/segments/multi.ts --program 101
play_mire tests/segments/multi.ts --program 202
play_mire tests/segments/hevc.mp4
play_mire tests/segments/cmaf.mp4
play_mire tests/segments/video.m3u8
play_mire tests/segments/video.mpd
play_mire tests/segments/video.mpd --start-ms 5145
