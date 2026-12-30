#!/bin/bash
# Les quatre flux vidéo restent bit à bit inchangés. Sinus de test stéréo à faible niveau.
set -euo pipefail
ff=$1
src=$2
dest=$3
mkdir "$dest"
inputs=("$src"/{264,265}-{720,1080}.mp4)
if [[ ${4:-} == film ]]; then inputs=("$src"/{264,265}-{1080,2160}.mp4); fi
if [[ ${4:-} == hd ]]; then inputs=("$src"/{264,265}-720.mp4); fi
for input in "${inputs[@]}"; do
    "$ff" -nostdin -v error -n -i "$input" -f lavfi -i "sine=frequency=375:sample_rate=48000:duration=8" \
        -map 0:v:0 -map 1:a:0 -c:v copy -af 'volume=0.012,afade=in:d=0.04,afade=out:st=7.96:d=0.04' \
        -ac 2 -c:a aac -b:a 128k -threads 1 -map_metadata -1 "$dest/$(basename "$input")"
done
