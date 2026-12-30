"""Fabriquer des signaux de test originaux. FFmpeg ne sert qu'à encoder les témoins."""
import argparse
import subprocess
import wave
from pathlib import Path
from tempfile import TemporaryDirectory

args = argparse.ArgumentParser(description=__doc__)
args.add_argument("ffmpeg", type=Path)
args.add_argument("destination", type=Path)
opt = args.parse_args()
opt.destination.mkdir(exist_ok=True, parents=True)


def encode(name, *options):
    subprocess.run([opt.ffmpeg, "-nostdin", "-v", "error", "-n", *options,
                    "-map_metadata", "-1", opt.destination / name], check=True)


with TemporaryDirectory() as work:
    src = Path(work) / "clic.wav"
    with wave.open(str(src), "wb") as w:
        w.setparams((1, 2, 48000, 0, "NONE", "NONE"))
        # Impulsions rectangulaires de 2 ms à 400 ms et 1 600 ms.
        for n in range(100):
            w.writeframes((b"\x00\x60" * 96 + bytes(1728)) if n in (20, 80) else bytes(1920))
    sound = ["-i", src]
    picture = ["-f", "lavfi", "-i", "color=black:s=160x96:r=25:d=2,"
               "drawbox=color=white:t=fill:enable='eq(n,10)+eq(n,40)'"]
    for name in ("pcm.wav", "lossless.flac", "lossless.m4a", "sample.mp3", "sample.ogg", "pcm.aiff"):
        codec = {"m4a": "alac", "mp3": "libmp3lame", "ogg": "libvorbis"}.get(name.split(".")[-1])
        encode(name, *sound, *(["-c:a", codec] if codec else []))
    avc = ["-c:v", "libx264", "-threads", "1", "-g", "25", "-bf", "3", "-sc_threshold", "0"]
    hevc = ["-c:v", "libx265", "-threads", "1", "-x265-params", "log-level=error:pools=none:frame-threads=1:bframes=3"]
    encode("avc.mp4", *picture, *sound, *avc, "-c:a", "aac", "-movflags", "+faststart")
    encode("hevc.mp4", *picture, *sound, *hevc, "-tag:v", "hvc1", "-c:a", "aac")
    encode("offset.mp4", *picture, "-itsoffset", "0.12", *sound, *avc, "-c:a", "alac")
    encode("matroska.mkv", *picture, *sound, *avc, "-c:a", "pcm_s16le")
    encode("video.mp4", "-f", "lavfi", "-i", "testsrc2=s=192x108:r=30000/1001:d=1", *avc)
    encode("dual.mkv", *picture, *sound, "-f", "lavfi", "-i", "anullsrc=r=44100:cl=stereo:d=2",
           "-map", "0:v", "-map", "1:a", "-map", "2:a", *avc, "-c:a", "flac")
    encode("minute.mp4", "-f", "lavfi", "-i", "color=black:s=160x96:r=25:d=60,"
           "drawbox=color=white:t=fill:enable='eq(n,10)+eq(n,1490)'",
           "-f", "lavfi", "-i", "aevalsrc=0.75*(between(t\\,0.4\\,0.402)+between(t\\,59.6\\,59.602)):s=44100:d=60",
           *avc, "-c:a", "aac")
