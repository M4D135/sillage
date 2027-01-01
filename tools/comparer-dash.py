"""Contrôle du séquencement DASH et du changement de taille avec un décodage indépendant."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import zlib

ff = Path(sys.argv[1])
player = Path("target/release/vibe-lib")
src = Path("tests/segments")
parts = {}
for i, (w,h) in enumerate([(160,96),(320,192)]):
    data = (src/f"init-stream{i}.m4s").read_bytes()
    data += b"".join(p.read_bytes() for p in sorted(src.glob(f"chunk-stream{i}-*.m4s")))
    rgb = subprocess.check_output([ff, "-nostdin","-v","error","-protocol_whitelist","pipe",
                                   "-i","pipe:0","-pix_fmt","rgb24","-fps_mode","passthrough",
                                   "-f","rawvideo","-"],input=data)
    size=3*w*h
    assert len(rgb)==150*size
    parts[i]=[rgb[p:p+size] for p in range(0,len(rgb),size)]

def verify(path,identical=False):
    r=json.loads(subprocess.check_output([player,"check",path]))
    expected=[]
    decisions=[]
    for group in r["groups"]:
        if group["tracks"][0]["codec"]!="Avc":
            continue
        for d in group["decisions"]:
            number=d["index"]
            rate=d["variant_bps"]
            level=int(rate==500000 and not identical)
            expected.extend(parts[level][25*number:25*number+25])
            decisions.append(rate)
    v=r["video"]
    crc=0
    flashes=[]
    for i,frame in enumerate(expected,1):
        crc=zlib.crc32(frame,crc)
        if min(frame)>220:
            flashes.append(i)
    assert len(expected)==v["frames"] and f"{crc:08x}"==v["rgb_crc32"],path.name
    assert len(flashes)==v["white_transitions"] and len(flashes)==len(expected)//75
    assert v["first_white_us"]==(flashes[0]-1)*40000
    assert v["last_white_us"]==(flashes[-1]-1)*40000
    return {"fichier":path.name,"débits":decisions,"images":len(expected),"flashs":flashes,
            "crc32_rgb_ffmpeg":f"{crc:08x}","crc32_rgb_sillage":v["rgb_crc32"],
            "échantillons":r.get("audio",{}).get("frames")}

with tempfile.TemporaryDirectory() as tmp:
    subprocess.run([sys.executable,"tools/variantes.py",tmp],check=True)
    records=[verify(src/"video.mpd")]
    for mpd in sorted(Path(tmp).glob("*.mpd")):
        records.append(verify(mpd,mpd.stem=="identique"))
    print(json.dumps(records,ensure_ascii=False,indent=2))
