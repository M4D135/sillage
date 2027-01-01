#!/bin/sh
# Lancer depuis la racine sur le Mac à tester. Fenêtres locales, son coupé.
set -eu
FF=${1:?Indiquer le chemin de FFmpeg pour les mires supplémentaires}
work=$(mktemp -d)
trap 'rm -f "$work/mire-640x360.mp4" "$work/mire-1920x1080.mp4" "$work/hevc-1280x720.mp4"; rmdir "$work"' EXIT
for dim in 640x360 1920x1080; do
  "$FF" -nostdin -loglevel error -n -f lavfi -i "testsrc2=size=$dim:rate=50:duration=3" \
      -f lavfi -i "anullsrc=r=48000:cl=stereo:d=3" -c:v libx264 -preset veryfast -threads 3 \
      -bf 3 -g 50 -c:a aac "$work/mire-$dim.mp4"
done
"$FF" -nostdin -loglevel error -n -f lavfi -i "testsrc2=size=1280x720:rate=25:duration=3" \
    -f lavfi -i "anullsrc=r=48000:cl=stereo:d=3" -c:v libx265 -preset ultrafast -threads 2 \
    -x265-params "log-level=error:pools=2:info=0:bframes=3" -tag:v hvc1 -c:a aac "$work/hevc-1280x720.mp4"
for f in tests/media/avc.mp4 tests/media/hevc.mp4 tests/media/offset.mp4 "$work"/mire-*.mp4 "$work"/hevc-1280x720.mp4; do
  echo "${f##*/}"
  /usr/bin/time -lp target/release/vibe-lib play "$f" --mute
done
