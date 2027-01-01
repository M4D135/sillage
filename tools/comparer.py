"""Comparer le rendu RGB à un décodage de contrôle sur les mires versionnées."""
import argparse
import json
import subprocess
import tempfile
import zlib
from pathlib import Path

args = argparse.ArgumentParser(description=__doc__)
args.add_argument("ffmpeg", type=Path)
ff = args.parse_args().ffmpeg
exe = Path("target/release/vibe-lib")
results = {}
samples = sorted(Path("tests/media").iterdir())
samples.extend(Path("tests/flux") / name for name in ("avc.ts", "hevc.ts", "low.m3u8", "high.m3u8"))
for src in samples:
    info = json.loads(subprocess.check_output([exe, "check", src]))
    results[src.name] = info
    if "video" not in info:
        continue
    video = info["video"]
    rgb = subprocess.check_output([ff, "-v", "error", "-protocol_whitelist", "file", "-i", src, "-map", "0:v:0", "-pix_fmt", "rgb24",
                                   "-f", "rawvideo", "-"])
    w, h = video["size"]
    if len(rgb) != video["frames"] * 3 * w * h:
        raise SystemExit(f"Nombre de pixels différent {src}")
    video["ffmpeg_crc32"] = f"{zlib.crc32(rgb):08x}"
    if src.name != "video.mp4":
        if video["ffmpeg_crc32"] != video["rgb_crc32"]:
            raise SystemExit(f"Sommes RGB différentes {src}")
        continue
    with tempfile.TemporaryDirectory() as work:
        pixels = bytearray()
        for n in range(video["frames"]):
            out = Path(work) / f"{n}.ppm"
            subprocess.run([exe, "ppm", src, out, str(n * 1001 // 30)], check=True)
            pixels.extend(out.read_bytes().split(b"\n", 3)[3])
    diff = [abs(a-b) for a, b in zip(pixels, rgb, strict=True)]
    video["rgb_abs_max"] = max(diff)
    video["rgb_abs_mean"] = sum(diff)/len(diff)
    if max(diff) > 1:
        raise SystemExit(f"Écart de couleur excessif {src}")
print(json.dumps(results, indent=2))
