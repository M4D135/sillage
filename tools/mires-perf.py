"""Mires animées sans son, mêmes pixels d'entrée pour les deux codecs."""
from pathlib import Path
import subprocess
import sys

ffmpeg, dest = sys.argv[1:]
for height in (720, 1080):
    width = height * 16 // 9
    for codec, extra in [
        ("libx264", ["-x264-params","scenecut=0"]),
        ("libx265", ["-tag:v","hvc1","-x265-params","log-level=error:pools=none:frame-threads=1:scenecut=0"])
    ]:
        subprocess.run([ffmpeg,"-v","error","-nostdin","-n","-f","lavfi","-i",
                        f"testsrc2=s={width}x{height}:r=25:d=8","-an","-c:v",codec,
                        "-threads","1","-preset","veryfast","-g","50","-bf","3","-pix_fmt","yuv420p",
                        *extra,"-map_metadata","-1",Path(dest)/f"{codec[-3:]}-{height}.mp4"],check=True)
