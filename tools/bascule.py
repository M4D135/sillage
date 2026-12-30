"""Mire de bascule AVC vers HEVC, avec une luminance distincte à chaque PTS."""
import argparse
import subprocess
import tempfile
from pathlib import Path
from pat import pat

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("ffmpeg", type=Path)
parser.add_argument("destination", type=Path)
args = parser.parse_args()
ff = args.ffmpeg.resolve()
root = args.destination.resolve()
root.mkdir(parents=True, exist_ok=True)

def run(*opts):
    subprocess.run([ff, "-nostdin", "-v", "error", "-n", *opts], check=True)

with tempfile.TemporaryDirectory() as d:
    video = Path(d) / "rampe.ts"
    run("-f", "lavfi", "-i", "nullsrc=s=160x96:r=25:d=4,geq=lum='70+N':cb=128:cr=128",
        "-f", "lavfi", "-i", r"aevalsrc=0.75*(between(t\,0.4\,0.402)+between(t\,3.6\,3.602)):s=48000:d=4",
        "-c:a", "aac", "-b:a", "64k", "-c:v", "libx265", "-threads", "1", "-x265-params",
        "pools=none:log-level=error:frame-threads=1:keyint=25:scenecut=0:bframes=2:info=0:lossless=1", video)
    run("-i", "tests/flux/avc.ts", "-i", video,
        "-map", "0:v", "-map", "0:a", "-map", "1:v", "-map", "1:a", "-c", "copy",
        "-program", "program_num=101:st=0:st=1", "-program", "program_num=202:st=2:st=3",
        "-f", "mpegts", root / "rampe.ts")

# Sur la mire, laisser entrer l'IDR AVC et le CRA HEVC à 1 s avant de
# retirer le 101. L'image HEVC de même PTS doit servir de référence muette.
raw = bytearray((root / "rampe.ts").read_bytes())
pictures = 0
for i in range(0, len(raw), 188):
    packet = memoryview(raw)[i:i+188]
    pid = int.from_bytes(packet[1:3], "big") & 8191
    if pid == 256 and packet[1] & 64:
        pictures += 1
    if pid == 0 and pictures >= 27:
        packet[5:] = pat([202], 1)
with (root / "rampe-switch.ts").open("xb") as f:
    f.write(raw)
