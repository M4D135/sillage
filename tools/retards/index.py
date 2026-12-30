"""Empreintes des 200 images de chaque MP4 du banc, dérivées des plans YUV."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys


def identity(frame, w, h):
    value = 14695981039346656037
    for j in range(1, 32, 2):
        for i in range(1, 32, 2):
            value = (value ^ frame[w * (h * j // 32) + w * i // 32]) * 1099511628211 & ((1 << 64) - 1)
    return f"{value:016x}"


def reference(ff, path):
    h = int(path.stem.split("-")[1])
    w = h * 16 // 9
    size = w * h * 3 // 2
    sha = hashlib.sha256(path.read_bytes()).hexdigest()
    base = Path(__file__).resolve().parents[2] / "mesures"
    if sha != json.loads((base / "pixels-film-15.json").read_text())[path.name]["sha256"]:
        raise ValueError(f"MP4 différent de la série 22, {path.name}")
    images = {}
    cmd = [ff, "-nostdin", "-v", "error", "-threads", "2", "-i", path, "-an",
           "-pix_fmt", "yuv420p", "-threads", "1", "-fps_mode", "passthrough", "-f", "rawvideo", "-"]
    with subprocess.Popen(cmd, stdout=subprocess.PIPE) as decoder:
        while raw := decoder.stdout.read(size):
            if len(raw) != size:
                raise ValueError("Image tronquée")
            key = identity(raw, w, h)
            if key in images:
                raise ValueError(f"Identité ambiguë {key}")
            images[key] = [len(images), hashlib.sha256(raw).hexdigest()]
        if decoder.wait() or len(images) != 200:
            raise ValueError("La référence doit fournir exactement 200 images")
    return dict(media=path.name, sha256=sha, images=images)


if __name__ == "__main__":
    for video in sys.argv[2:]:
        print(json.dumps(reference(sys.argv[1], Path(video)), separators=(",", ":")), flush=True)
