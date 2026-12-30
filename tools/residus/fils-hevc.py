"""Comparer les modes du décodeur seul, sans RV32, affichage ni temporisation."""
from pathlib import Path
import json
import os
import subprocess
import sys
import time

lab = Path(sys.argv[1])
binary = lab/'reference'
stream = lab/'1080.hevc'
threads = [1,2,4]
crc = None
for n in threads:
    env = dict(os.environ, SILLAGE_LAB_THREADS=str(n))
    got = subprocess.check_output([binary,stream,'check'],env=env,text=True).split()
    assert got[0] == '200' and (crc is None or crc == got[1])
    crc = got[1]
for i in range(len(threads)):
    for n in threads[i:] + threads[:i]:
        env = dict(os.environ, SILLAGE_LAB_THREADS=str(n))
        start=time.monotonic()
        proc = subprocess.Popen([binary,stream],env=env,stdout=subprocess.PIPE)
        info = proc.stdout.read()
        _,status,r = os.wait4(proc.pid,0)
        wall = time.monotonic()-start
        proc.returncode = os.waitstatus_to_exitcode(status)
        assert not proc.returncode and info == b'200 00000000\n'
        print(json.dumps(dict(threads=n,trial=i+1,cpu=round(r.ru_utime+r.ru_stime,6),
                              wall=round(wall,4),fps=round(200/wall,2),rss=r.ru_maxrss,
                              frames=200,yuv_crc32=crc)),flush=True)
