"""Rapporter les deux modes sur la même image et dans des processus distincts."""
import subprocess,os,json,statistics,hashlib,sys
from pathlib import Path
src=Path(sys.argv[1])
results=[]
for entry in ["copie","vue","vue","copie","vue","copie","copie","vue"]:
    proc=subprocess.Popen(["./plans4k",src,entry],stdout=subprocess.PIPE)
    _,status,usage=os.wait4(proc.pid,0)
    proc.returncode=os.waitstatus_to_exitcode(status)
    assert proc.returncode==0
    results.append(dict(mode=entry,controle=int(proc.stdout.read().strip()),cpu_s=round(usage.ru_stime+usage.ru_utime,6),rss_mio=round(usage.ru_maxrss/1048576,3)))
    proc.stdout.close()
assert len(set(x["controle"] for x in results))==1
summary={mode:{k:statistics.median(x[k] for x in results if x["mode"]==mode) for k in ("cpu_s","rss_mio")}for mode in ("copie","vue")}
print(summary)
Path('plans4k.json').write_text(json.dumps(dict(sha256=hashlib.sha256(src.read_bytes()).hexdigest(),images_par_passage=20,passages=results,medianes=summary),ensure_ascii=False,indent=2)+'\n')
