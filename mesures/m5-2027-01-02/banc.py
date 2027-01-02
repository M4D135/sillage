import hashlib,json,time,os,subprocess,pathlib,math,sys
from pathlib import Path
C=Path("vibe-lib")
films=json.loads((C/'mesures/duels-dock.json').read_text())['films_sha256']
def readload():
 return [round(os.getloadavg()[0],2),round(sum(map(float,subprocess.check_output(['ps','-Ao','%cpu='],text=True).split())),2)]
def bench(i,engine,mode,k):
 f=Path(os.environ['FILMS'])/(k+'.mp4')
 assert hashlib.sha256(f.read_bytes()).hexdigest()==films[k]
 res=Path("releves",str(i))
 env=dict(os.environ,VLC_PLUGIN_PATH=os.environ['LAB']+'/all')
 before=readload()
 start=time.monotonic()
 with res.open('wb') as out, res.with_suffix('.log').open('wb') as err:
  proc=subprocess.Popen(['./'+engine,f,mode,k[-4:]],stdout=out,stderr=err,env=env)
  _,status,usage=os.wait4(proc.pid,0)
  proc.returncode=os.waitstatus_to_exitcode(status)
 duration=time.monotonic()-start
 lines=res.read_text().splitlines()
 report=dict(id=i,moteur=engine,mode=mode,film=k,code=proc.returncode,charge=before,fin=readload(),duree_s=round(duration,4),cpu_s=round(usage.ru_utime+usage.ru_stime,6),rss_mio=round(usage.ru_maxrss/1048576,3))
 if lines:
  n,show,lost,hw,sz=map(int,lines[0].split())
  frames=list(map(int,lines[1:]))
  assert len(frames)==n and sz==int(k[-4:])**2*16//9
  gap=sorted(abs(y-x-40000) for x,y in zip(frames,frames[1:]))
  report.update(images=n,annoncees=show,pertes_signalees=lost,puce=hw,premiere_ms=frames[0]/1000 if n else None,p95_ms=gap[math.ceil(.95*len(gap))-1]/1000 if gap else None,intervalles_80ms=sum(y-x>=80000 for x,y in zip(frames,frames[1:])),timestamps_us=frames)
 return report
def run():
 Path('releves').mkdir(exist_ok=True)
 result=Path('passages.jsonl')
 q=[]
 for idx,k in enumerate(films):
  for j,mode in enumerate((['auto','cpu'] if idx%2==0 else ['cpu','auto'])):
   seq=['vibe','vlc','vlc','vibe'] if (idx+j)%2==0 else ['vlc','vibe','vibe','vlc']
   for engine in seq:q.append((engine,mode,k))
 prior=[json.loads(line) for line in result.read_text().splitlines()] if result.exists() else []
 for i,(engine,mode,k) in enumerate(q,1):
  if i<=len(prior):
   assert [prior[i-1][x] for x in ('moteur','mode','film')]==[engine,mode,k]
   continue
  import fcntl
  while True:
   subprocess.run(['python3','-B',C/'tools/retards/repos.py'],stderr=open('charge.log','a'),check=True)
   with open("exclusif.lock","a") as lock:
    try:fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
    except BlockingIOError:continue
    if Path('reserve-tv').exists():continue
    d=bench(i,engine,mode,k)
    break
  with result.open('a') as out: print(json.dumps(d,separators=(',',':')),file=out)
  print(time.strftime('%T'),i,engine,mode,k,d['code'],d.get('images'),round(d['cpu_s'],3),round(d['rss_mio']),d.get('puce'),flush=True)
if __name__=='__main__':run()
