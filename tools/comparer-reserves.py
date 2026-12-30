"""Oracles des quatre services et de la perte de référence, sans réseau."""
from itertools import permutations
import json
from pathlib import Path
import tempfile
from reference_ts import root, crc, decode, check, pixels, pts
from pat import crc_mpeg

source = (root/"quatre.ts").read_bytes()
levels = [decode("rampe.ts", index) for index in range(2)]
pcm = check("rampe.ts")["audio"]
shifts = [0,41,-2,13]


def build(order):
    raw = bytearray(source)
    available = [set() for _ in range(4)]
    expected = []
    cuts = []
    accesses = []
    previous = 0
    for i in range(0,len(raw),188):
        p = raw[i:i+188]
        pid = int.from_bytes(p[1:3],"big") & 8191
        if pid == 0:
            phase = (p[10]>>1)&31
            if phase != previous:
                old = order[previous]
                end = next(t for t in range(100) if t not in available[old])
                cuts.append(end)
                expected += levels[old%2][len(expected):end]
                previous = phase
            routes = b"".join((101*(j+1)).to_bytes(2,"big")+bytes([240,j]) for j in order[phase:])
            pat = bytes(p[5:13])+routes
            raw[i+5:i+188] = (pat+crc_mpeg(pat)).ljust(183,b"\xff")
        elif pid in (256,258,260,262) and p[1]&64:
            j = (pid-256)//2
            if j in order[previous:] and p[3]&32 and p[4] and p[5]&64:
                accesses.append((i, j==order[previous]))
            start = 5+p[4] if p[3]&32 else 4
            a,b,c,d,e = p[start+9:start+14]
            ticks = (a&14)<<29 | b<<22 | (c&254)<<14 | d<<7 | e>>1
            index = ((ticks-shifts[j]*90000-133200)%(1<<33))//3600
            available[j].add(index)
    expected += levels[order[-1]%2][len(expected):]
    return raw, cuts, accesses, crc(b"".join(bytes([x])*(pixels*3) for x in expected))


def verify_copies(path, raw, selected, clean_first, reference):
    # Remplacer chaque entrée choisie par une paire intacte / TEI.
    # Descendre dans le fichier évite tout recalcul des positions restantes.
    data = raw.copy()
    for pos, _ in reversed(selected):
        good = raw[pos:pos+188]
        damaged = good.copy()
        damaged[1] |= 128
        damaged[-1] ^= 0x5a
        data[pos:pos+188] = good+damaged if clean_first else damaged+good
    path.write_bytes(data)
    result = check(path,"--recover")
    assert result["audio"] == reference["audio"] and result["video"] == reference["video"]
    t = result["transport"][0]
    assert t["continuity_gaps"] == 0 and t["discarded_pes"] == 0
    assert t["standby"]["losses"] == 0 and t["standby"]["pcr_handoffs"] == 3
    assert t["recovery"]["repaired_packets"] == len(selected), (selected,clean_first,t)


cases=[]
losses = {"single_active":0, "single_standby":0, "combined":0, "repairs":0}
with tempfile.TemporaryDirectory() as d:
    path=Path(d)/"quatre.ts"
    for order in permutations(range(4)):
        raw,cuts,accesses,rgb=build(order)
        path.write_bytes(raw)
        r=check(path)
        v,t=r["video"],r["transport"][0]
        assert v["frames"]==100 and v["pts_crc32"]==pts, (order,v)
        assert v["rgb_crc32"]==rgb,(order,cuts,rgb,v)
        assert r["audio"]==pcm and t["discarded_pes"]==0
        assert t["standby"]["pcr_handoffs"]==3
        assert [x["program"] for x in t["standby"]["handoffs"]]==[101*(j+1) for j in order[1:]]
        assert len(accesses)==13
        for clean_first in (True,False):
            for entry in accesses:
                verify_copies(path,raw,[entry],clean_first,r)
                losses["single_active" if entry[1] else "single_standby"] += 1
                losses["repairs"] += 1
            verify_copies(path,raw,accesses,clean_first,r)
            losses["combined"] += 1
            losses["repairs"] += len(accesses)
        cases.append({"programmes":[101*(j+1) for j in order],"indices":cuts,"rgb":rgb})
samples={file:check(file,"--recover") for file in ("quatre.ts","dix.ts","acces-double.ts","acces-perdu.ts")}
assert samples["acces-double.ts"]["video"]==check("multi.ts")["video"]
assert samples["acces-perdu.ts"]["video"]["frames"]==75
assert all(v["audio"]==pcm for v in samples.values())
print(json.dumps({"permutations":cases,"copies":losses,"pts":pts,"pcm":pcm,"mires":samples},indent=2,ensure_ascii=False))
