#!/bin/bash
# Préparer les deux plans filmés et les deux définitions sans agrandissement.
set -euo pipefail
ff=$1
src=$2
dest=$3
printf '%s  %s\n' b4528cbe6d8121a38693e0bf54b2cd8c4592870241f5fbbe0809f7b40be35853 "$src/neige.webm" \
    6f064302dbe36b4b07898b1218e2fdf95db0f9b3aadec790b70a4dd2106c4dbe "$src/chicago.webm" | shasum -a 256 -c -
mkdir "$dest" "$dest/video" "$dest/flux"
heights=(1080 2160)
if [[ ${4:-} == hd ]]; then heights=(720); fi
for h in "${heights[@]}"; do
    # Une transition franche, deux fois cent images. Aucun son source.
    filt="fps=25,trim=end_frame=100,setpts=PTS-STARTPTS"
    "$ff" -nostdin -v error -n -ss 3 -threads 3 -i "$src/neige.webm" -ss 15 -threads 3 -i "$src/chicago.webm" \
        -filter_complex_threads 2 -filter_complex "[0:v]$filt[a];[1:v]$filt[b];[a][b]concat=n=2:v=1:a=0,scale=-2:$h:flags=lanczos,format=yuv420p" \
        -an -frames:v 200 -threads 1 -f rawvideo "$dest/pixels.yuv"
    test "$(stat -f %z "$dest/pixels.yuv")" -eq "$((h * 16 / 9 * h * 3 / 2 * 200))"
    for codec in 264 265; do
        params=(-crf 23 -threads 4)
        fmt=h264
        if [ "$codec" = 265 ]; then
            params=(-crf 26 -tag:v hvc1 -x265-params log-level=error:pools=4:frame-threads=1)
            fmt=hevc
        fi
        name=$codec-$h
        file="$dest/video/$name.mp4"
        "$ff" -nostdin -v error -n -f rawvideo -video_size "$((h*16/9))x$h" -pixel_format yuv420p -framerate 25 \
            -i "$dest/pixels.yuv" -an -c:v "libx$codec" -preset fast -g 50 -bf 3 "${params[@]}" -map_metadata -1 "$file"
        "$ff" -nostdin -v error -n -i "$file" -an -c:v copy -bsf:v "${fmt}_mp4toannexb" "$dest/flux/$name.$fmt"
        shasum -a 256 "$file"
    done
    rm "$dest/pixels.yuv"
done
bash tools/mires-av.sh "$ff" "$dest/video" "$dest/son" "${4:-film}"
