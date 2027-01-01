#!/bin/sh
# Banc local macOS. Vérifier les sorties à chaque mire et forcer la sourdine.
set -eu
player=${1:-target/release/vibe-lib}
play_mire() {
    system_profiler SPDisplaysDataType SPAudioDataType -json | python3 -c '
import json,sys
info=json.load(sys.stdin)
d=[x.get("_name") for g in info["SPDisplaysDataType"] for x in g.get("spdisplays_ndrvs",[])]
a=[x.get("_name") for g in info["SPAudioDataType"] for x in g.get("_items",[]) if x.get("coreaudio_default_audio_output_device")]
if d!=["Color LCD"] or a!=["Haut-parleurs MacBook Air"]:
    sys.exit("Sorties locales de référence indisponibles")'
    echo "$* --mute"
    "$player" play "$@" --mute
}
play_mire tests/segments/video.mpd
play_mire tests/segments/double.mpd
play_mire tests/segments/double.mpd --start-ms 5985
play_mire tests/segments/langues.m3u8 --audio-lang en --sub-lang fr
play_mire tests/segments/legendes.mpd --sub-lang fr --start-ms 5900
