"""Corpus synthétique TS et HLS. Nécessite le binaire FFmpeg de génération."""
import argparse
import subprocess
from pathlib import Path

args = argparse.ArgumentParser(description=__doc__)
args.add_argument("ffmpeg", type=Path)
args.add_argument("destination", type=Path)
opt = args.parse_args()
root = opt.destination.resolve()
root.mkdir(parents=True, exist_ok=True)
sound = "aevalsrc=0.75*(between(t\\,0.4\\,0.402)+between(t\\,3.6\\,3.602)):s=48000:d=4"
avc = ["-c:v", "libx264", "-threads", "1", "-flags", "+cgop", "-sc_threshold", "0", "-g", "25", "-bf", "2"]


def generate(size, *options):
    source = f"color=black:s={size}:r=25:d=4,drawbox=color=white:t=fill:enable='eq(n,10)+eq(n,90)'"
    subprocess.run([opt.ffmpeg.resolve(), "-nostdin", "-v", "error", "-n", "-f", "lavfi", "-i", source,
                    "-f", "lavfi", "-i", sound, "-c:a", "aac", "-b:a", "64k", *options], cwd=root, check=True)


generate("160x96", *avc, "-f", "mpegts", "avc.ts")
generate("160x96", "-c:v", "libx265", "-threads", "1", "-x265-params",
         "pools=none:log-level=error:frame-threads=1:keyint=25:scenecut=0:bframes=2:info=0",
         "-f", "mpegts", "hevc.ts")
for label, size in [("low", "160x96"), ("high", "320x192")]:
    generate(size, *avc, "-f", "hls", "-hls_time", "1", "-hls_list_size", "0", "-hls_playlist_type", "vod",
             "-hls_flags", "independent_segments", "-hls_segment_filename", label+"%d.ts", label+".m3u8")
(root/"master.m3u8").write_text("""#EXTM3U
#EXT-X-VERSION:6
#EXT-X-INDEPENDENT-SEGMENTS
#EXT-X-STREAM-INF:BANDWIDTH=160000,RESOLUTION=160x96
low.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=500000,RESOLUTION=320x192
high.m3u8
""")
