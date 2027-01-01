"""Contrôler le démultiplexage texte et les pixels de la mire locale avec FFmpeg."""
import json
from pathlib import Path
import subprocess
import sys
import zlib

root = Path("tests/segments")
ffmpeg = Path(sys.argv[1])
player = Path("target/release/vibe-lib")


def extract(track, *args):
    return subprocess.check_output([
        ffmpeg, "-nostdin", "-v", "error", "-protocol_whitelist", "file,pipe",
        "-i", root/"texte.mp4", "-map", f"0:{track}", *args, "-"
    ])


def check(name, *args):
    return json.loads(subprocess.check_output([player, "check", root/name, *args]))


def crc(data):
    return f"{zlib.crc32(data):08x}"


samples = {}
for track, tag in [(2, "wvtt"), (3, "stpp")]:
    payload = extract(track, "-c", "copy", "-f", "data")
    expected = b"".join((root/f"{tag}-{n}.m4s").read_bytes().split(b"mdat", 1)[1] for n in (1, 2))
    assert payload and payload == expected, tag
    samples[tag] = {"octets": len(payload), "crc32": crc(payload)}

rgb = extract(0, "-pix_fmt", "rgb24", "-fps_mode", "passthrough", "-f", "rawvideo")
assert len(rgb) == 150*320*192*3
results = {}
for name, lang1, lang2 in [
    ("texte.mp4", "fra", "eng"),
    ("texte-mp4.m3u8", "fr", "en"),
    ("texte-mp4.mpd", "fr", "en")
]:
    base = check(name)
    a, b = [check(name, "--sub-lang", lang) for lang in (lang1, lang2)]
    assert a["video"] == b["video"] and a["video"]["frames"] == 150
    assert a["video"]["pts_crc32"] == base["video"]["pts_crc32"]
    assert a.get("audio") == b.get("audio") == base.get("audio")
    assert a["video"]["rgb_crc32"] != base["video"]["rgb_crc32"] == crc(rgb)
    results[name] = {
        "images": a["video"]["frames"], "pts": a["video"]["pts_crc32"],
        "rgb_sans_texte": base["video"]["rgb_crc32"],
        "rgb_wvtt": a["video"]["rgb_crc32"], "rgb_stpp": b["video"]["rgb_crc32"],
        "pcm": a.get("audio", {}).get("crc32")
    }
assert len({r["rgb_wvtt"] for r in results.values()}) == 1
print(json.dumps({"données_texte_ffmpeg": samples, "rgb_ffmpeg": crc(rgb),
                  "sillage": results}, indent=2, ensure_ascii=False))
