#!/bin/bash
# Quatre extraits pour apprendre les profils, sur Mac ou Linux.
# Mêmes deux films que le banc, sur d'autres plans que les mesures, qui
# emploient 3 à 7 s et 15 à 19 s.
set -euo pipefail
ff=${1:?exécutable ffmpeg}
src=${2:?dossier de neige.webm et chicago.webm}
out=${3:?dossier vide pour les extraits}
sum="shasum -a 256"
command -v shasum > /dev/null || sum=sha256sum
printf '%s  %s\n' b4528cbe6d8121a38693e0bf54b2cd8c4592870241f5fbbe0809f7b40be35853 "$src/neige.webm" \
    6f064302dbe36b4b07898b1218e2fdf95db0f9b3aadec790b70a4dd2106c4dbe "$src/chicago.webm" | $sum -c -
mkdir -p "$out"
for h in 1080 2160; do
    # Images prises dans chacun des deux films
    n=75
    [[ $h = 1080 ]] || n=50
    for c in 264 265; do
        params=(-crf 23 -threads 3)
        if [[ $c = 265 ]]; then
            params=(-crf 26 -tag:v hvc1 -x265-params log-level=error:pools=2:frame-threads=1)
        fi
        "$ff" -nostdin -v error -n -ss 12 -threads 2 -i "$src/neige.webm" \
            -ss 23 -threads 2 -i "$src/chicago.webm" -filter_complex_threads 2 \
            -filter_complex "[0:v]fps=25,trim=end_frame=$n,setpts=PTS-STARTPTS[a];[1:v]fps=25,trim=end_frame=$n,setpts=PTS-STARTPTS[d];[a][d]concat=n=2:v=1:a=0,scale=$((h * 16 / 9)):$h:flags=bicubic,format=yuv420p" \
            -an -frames:v $((2 * n)) -c:v "libx$c" -preset fast -g 50 -bf 3 "${params[@]}" \
            -map_metadata -1 "$out/$c-$h.mp4"
    done
done
