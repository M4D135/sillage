"""Tester les deux entrées de mesure PCR avec un tube local et une capture."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import time

parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument("player", type=Path)
parser.add_argument("--reel",action="store_true",help="Tester aussi l'entrée standard pendant deux minutes")
options=parser.parse_args()
duration=120
count=duration*25+1
wrap=(1<<33)*300


def packet(i):
    ticks=(wrap-30*27000000+i*1080108)%wrap
    field=(ticks//300<<15) | 0x7e00 | (ticks%300)
    return (bytes.fromhex("47 01 2c 20 b7 10")+field.to_bytes(6,"big")).ljust(188,b"\xff")


with tempfile.TemporaryDirectory() as d:
    ts=Path(d)/"mesure.ts"
    ns=Path(d)/"arrivees.txt"
    ts.write_bytes(b"".join(packet(i) for i in range(count)))
    ns.write_text("".join(f"{i*40000000}\n" for i in range(count)))
    result=json.loads(subprocess.check_output([options.player,"pcr",ts,"300",ns]))
    assert result["samples"]==count and result["wraps"]==1
    assert abs(result["drift_ppm"]-100)<1e-6
    assert abs(result["robust_ppm"]-100)<1e-6
    print(json.dumps({"capture":result}),flush=True)
    if options.reel:
        proc=subprocess.Popen([options.player,"pcr","-","300"],stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE,bufsize=0)
        start=time.monotonic_ns()
        try:
            for i in range(count):
                deadline=start+i*40000000
                time.sleep(max(0,(deadline-time.monotonic_ns())/1e9))
                proc.stdin.write(packet(i))
        finally:
            proc.stdin.close()
        raw=proc.stdout.read()
        assert proc.wait()==0
        result=json.loads(raw)
        result["raw_ok"]=abs(result["drift_ppm"]-100)<35
        result["robust_ok"]=abs(result["robust_ppm"]-100)<35
        print(json.dumps({"tube":result}))
        assert result["samples"]==count and result["wraps"]==1
        assert result["raw_ok"] and result["robust_ok"]
