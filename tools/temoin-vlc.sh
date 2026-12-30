#!/bin/sh
# Référence externe facultative, sans liaison avec le lecteur Sillage.
set -eu
ulimit -c 0
root=$(cd "$1/Contents/MacOS" && pwd)
export VLC_PLUGIN_PATH="$root/plugins"
mkdir -p target/release
bin=target/release/temoin-vlc
clang -O2 -Wall -Wextra -Werror -I"$root/include" -L"$root/lib" -Wl,-rpath,"$root/lib" -o "$bin" tools/temoin-vlc.c -lvlc
if [ "${2-}" = texte ]; then
    export SILLAGE_TEXT=1
    printf 'fichier\toption\tfin\taffichages\tflashs\tmax_choix_spu\timages_avec_texte\tpremière\tdernière\tdernière_impulsion_échantillon\n'
    for f in fragment.mp4 texte.mp4 texte-mp4.mpd texte-mp4.m3u8 groupes.m3u8; do
        "$bin" "tests/segments/$f" ':sub-language=fra'
    done
    "$bin" tests/segments/texte.mp4 ':sub-language=eng'
    "$bin" tests/segments/texte.mp4 ':sub-track=0'
    "$bin" tests/segments/texte.mp4 ':sub-track=1'
    exit 0
fi
printf 'fichier\toption\tfin\tdécodées_VLC\taffichages_rappel\tflashs\timpulsions\téchantillons_par_canal\treçues\tpremier_flash_image\tdernier_flash_image\n'
if [ "${2-}" = bascule ]; then
    for f in multi.ts pat_switch.ts rampe-switch.ts; do
        "$bin" "tests/segments/$f"
    done
    "$bin" tests/segments/rampe.ts ':program=202'
    exit 0
fi
if [ "${2-}" = dash ]; then
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    python3 tools/variantes.py "$tmp"
    for f in tests/segments/video.mpd "$tmp"/*.mpd; do
        "$bin" "$f"
    done
    for f in tests/segments/video.mpd "$tmp"/bas.mpd "$tmp"/haut.mpd tests/segments/double.mpd; do
        "$bin" "$f" ':codec=avcodec,none'
    done
    for level in lowest highest; do
        "$bin" tests/segments/video.mpd ":adaptive-logic=$level"
    done
    exit 0
fi
for i in 101 202; do
    "$bin" tests/segments/multi.ts ":program=$i"
done
for f in fragment.mp4 empty.mp4 hevc.mp4 cmaf.mp4 video.m3u8 video.mpd; do
    "$bin" "tests/segments/$f"
done
