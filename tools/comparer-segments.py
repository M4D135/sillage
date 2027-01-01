"""Contrôle du décodage RGB sur les mires de Sillage 0.3 sans connexion réseau."""
import argparse
import json
from pathlib import Path
import subprocess
import zlib

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("ffmpeg", type=Path)
ff = parser.parse_args().ffmpeg
exe = Path("target/release/vibe-lib")
root = Path("tests/segments")
results = {}


def compare(name, args=(), track="0:v:0", parts=None):
    info = json.loads(subprocess.check_output([exe, "check", root/name, *args]))
    video = info["video"]
    source = "pipe:0" if parts else str(root/name)
    rgb = subprocess.check_output([ff, "-nostdin", "-v", "error", "-protocol_whitelist", "file,pipe",
                                   "-i", source, "-map", track, "-pix_fmt", "rgb24", "-fps_mode",
                                   "passthrough", "-f", "rawvideo", "-"], input=parts)
    w, h = video["size"]
    crc = f"{zlib.crc32(rgb):08x}"
    if len(rgb) != video["frames"]*w*h*3 or video["rgb_crc32"] != crc:
        raise SystemExit(f"Écart RGB {name}, {len(rgb)} octets, {crc}")
    video["ffmpeg_crc32"] = crc
    results[" ".join([name, *args])] = info


for file in ["fragment.mp4", "empty.mp4", "hevc.mp4", "cmaf.mp4", "video.m3u8"]:
    compare(file)
compare("multi.ts", ["--program", "101"])
compare("multi.ts", ["--program", "202"], "0:v:1")
# Fixer le niveau bas, puis décoder indépendamment ses fragments dans leur ordre.
level = (root/"init-stream0.m4s").read_bytes()
level += b"".join(p.read_bytes() for p in sorted(root.glob("chunk-stream0-*.m4s")))
compare("video.mpd", ["--max-kbps", "200"], parts=level)
results["video.mpd"] = json.loads(subprocess.check_output([exe, "check", root/"video.mpd"]))
print(json.dumps(results, indent=2))
