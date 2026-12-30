from pathlib import Path
import json,os,statistics,subprocess,sys
lab=Path(sys.argv[1])
for height in (720,1080):
    stream=lab/(str(height)+'.hevc')
    def crc(binary):
        return subprocess.check_output([lab/binary,stream,'check'],text=True).split()[1]
    expected=crc('reference')
    assert expected==crc('scan')
    scores={name:[] for name in ['reference','scan']}
    for i in range(6):
        order=list(scores)
        if i%2:order.reverse()
        for name in order:
            proc=subprocess.Popen([lab/name,stream],stdout=subprocess.PIPE)
            info=proc.stdout.read()
            _,status,r=os.wait4(proc.pid,0)
            proc.returncode=os.waitstatus_to_exitcode(status)
            assert not proc.returncode and info==b'200 00000000\n'
            cost=round(r.ru_utime+r.ru_stime,6)
            scores[name].append(cost)
            print(json.dumps(dict(height=height,variant=name,trial=i+1,cpu=cost,frames=200,yuv_crc32=expected)),flush=True)
    for name in scores:
        print(height,name,statistics.median(scores[name]),file=sys.stderr,flush=True)
