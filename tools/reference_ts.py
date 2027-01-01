"""Comparer les pixels et les instants au décodage indépendant des deux programmes."""
import json
from pathlib import Path
from pat import pat
import struct
import subprocess
import sys
import tempfile
import zlib

root = Path("tests/segments")
ffmpeg = Path(sys.argv[1])
player = Path("target/release/vibe-lib")
pixels = 160*96

def crc(data):
    return f"{zlib.crc32(data):08x}"

def decode(name, index):
    yuv = subprocess.check_output([
        ffmpeg, "-nostdin", "-v", "error", "-protocol_whitelist", "file,pipe",
        "-i", root/name, "-map", f"0:v:{index}", "-pix_fmt", "yuv420p",
        "-fps_mode", "passthrough", "-f", "rawvideo", "-"
    ])
    stride = pixels*3//2
    assert len(yuv) == 100*stride
    out = []
    for i in range(100):
        frame = yuv[i*stride:(i+1)*stride]
        assert frame[pixels:] == b"\x80"*(pixels//2)
        assert frame[:pixels] == frame[:1]*pixels
        # Même arrondi en plage limitée pour éviter les différences de conversion de swscale.
        out.append(max(0, min(255, (298*(frame[0]-16)+128) >> 8)))
    return out

def check(name, *args):
    return json.loads(subprocess.check_output([player, "check", root/name, *args]))

def sweep(src, first, second, audio, reverse=False):
    # Retirer le service actif à chaque position possible de la PAT.
    data = (root/src).read_bytes()
    def positions(raw):
        return [i for i in range(0, len(raw), 188)
                if (int.from_bytes(raw[i+1:i+3], "big") & 8191) == 0]
    programs = [202, 101] if reverse else [101, 202]
    initial = pat(programs, 0)
    incoming = pat(programs[1:], 1)
    points = positions(data)[1:]
    cases = []
    with tempfile.TemporaryDirectory() as d:
        path = Path(d)/"bascule.ts"
        for point in points:
            raw = bytearray(data)
            for i in positions(data):
                raw[i+5:i+188] = incoming if i >= point else initial
            path.write_bytes(raw)
            result = check(path)
            v = result["video"]
            assert v["frames"] == 100 and v["pts_crc32"] == pts, (src, point, v)
            assert result["audio"] == audio
            assert result["transport"][0]["program_switches"] == 1
            assert result["transport"][0]["program"] == programs[1]
            assert result["transport"][0]["discarded_pes"] == 0
            # Reconstituer le premier indice de présentation que le service
            # sortant n'a pas transmis, même si les PES arrivent en désordre.
            sent = set()
            for i in range(0, point, 188):
                p = data[i:i+188]
                if (p[1] & 95, p[2]) != (65, 2 if reverse else 0):
                    continue
                start = 5+p[4] if p[3]&32 else 4
                a,b,c,e,f = p[start+9:start+14]
                ticks = (a&14)<<29 | b<<22 | (c&254)<<14 | e<<7 | f>>1
                sent.add((ticks-133200)//3600)
            cut = next((i for i in range(100) if i not in sent), 100)
            expected = first[:cut] + second[cut:]
            expected_rgb = crc(b"".join(bytes([x])*(pixels*3) for x in expected))
            assert v["rgb_crc32"] == expected_rgb, (src, point//188+1, cut, v)
            cases.append({"paquet": point//188+1, "premier_indice_entrant": cut, "rgb": expected_rgb})
    return cases

pts = crc(b"".join(struct.pack("<q", 21334+i*40000) for i in range(100)))
