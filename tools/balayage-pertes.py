"""Injecter une perte signalée à toutes les positions audio/vidéo du corpus TS."""
from pathlib import Path
import json
import subprocess
import tempfile

player = Path("target/release/vibe-lib")


def check(path):
    out = subprocess.check_output([player, "check", path, "--recover"])
    return json.loads(out)


def sweep(path, test_path):
    reference = check(path)
    data = path.read_bytes()
    counts = {"audio":0, "video":0, "acces":0}
    for i in range(0,len(data),188):
        packet = data[i:i+188]
        pid = int.from_bytes(packet[1:3],"big") & 8191
        if pid not in (256,257) or not packet[3]&16:
            continue
        bad = bytearray(packet)
        bad[1] |= 128
        bad[-1] ^= 0x5a
        for first in (True,False):
            pair = bad+packet if first else packet+bad
            test_path.write_bytes(data[:i]+pair+data[i+188:])
            result = check(test_path)
            assert result["audio"]==reference["audio"],(path,i//188+1,first)
            assert result["video"]==reference["video"],(path,i//188+1,first)
            t = result["transport"][0]
            assert t["recovery"]["repaired_packets"]==1 and t["discarded_pes"]==0
            assert t["continuity_gaps"]==0 and t["duplicates"]==1
            counts["video" if pid==256 else "audio"] += 1
            if pid==256 and packet[1]&64 and packet[3]&32 and packet[4] and packet[5]&64:
                counts["acces"] += 1
    return {"cas":counts, "video":reference["video"], "audio":reference["audio"]}


with tempfile.TemporaryDirectory() as folder:
    reports = {codec:sweep(Path("tests/flux")/(codec+".ts"),Path(folder)/"perte.ts")
               for codec in ("avc","hevc")}
    print(json.dumps(reports,indent=2))
