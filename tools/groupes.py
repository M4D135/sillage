"""Fabriquer la seconde variante de la mire audio HLS sans réseau."""
from pathlib import Path
import subprocess
import sys
import tempfile

ff=Path(sys.argv[1]).resolve()
out=Path(sys.argv[2])
with tempfile.TemporaryDirectory() as tmp:
    subprocess.run([ff,"-nostdin","-v","error","-n","-f","lavfi","-i",
                    r"aevalsrc=0.75*(between(t\,0.8\,0.802)+between(t\,5.2\,5.202)):s=48000:d=6",
                    "-c:a","aac","-b:a","64k","-f","dash","-seg_duration","1",
                    "-init_seg_name","haut-init.m4s","-media_seg_name","haut-$Number%05d$.m4s",
                    "haut.mpd"],check=True,cwd=tmp)
    for p in Path(tmp).glob("haut-*.m4s"):
        (out/p.name).write_bytes(p.read_bytes())
(out/"haut.m3u8").write_text((out/"en.m3u8").read_text().replace("en-","haut-"))
