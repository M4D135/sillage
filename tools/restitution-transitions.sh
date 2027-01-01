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
if [ "${2-}" = reserves ]; then
    play_mire tests/segments/quatre.ts
    play_mire tests/segments/acces-double.ts --recover
    play_mire tests/segments/acces-perdu.ts --recover
    exit 0
fi
if [ "${2-}" = bascule ]; then
    play_mire tests/segments/pat_switch.ts
    play_mire tests/segments/rampe-switch.ts
    play_mire tests/segments/rampe-switch.ts --start-ms 1102
    exit 0
fi
play_mire tests/segments/pat_move.ts
play_mire tests/segments/late.ts
play_mire tests/segments/add.ts --audio 259
play_mire tests/segments/groupes.m3u8 --audio-lang en
play_mire tests/segments/texte.mp4 --sub-lang fra
play_mire tests/segments/texte-mp4.m3u8 --sub-lang en
play_mire tests/segments/texte-mp4.mpd --sub-lang fr --start-ms 3010
