import subprocess,os,json,hashlib
from pathlib import Path
out={}
def generate(k):
 y=bytes([128])*(640*360//2)
 f=Path('index'+k+'.mp4').resolve()
 opts=['-x264-params','scenecut=0:threads=1'] if k=='264' else ['-x265-params','pools=1:frame-threads=1:scenecut=0:log-level=error']
 p=subprocess.Popen([os.environ['FF'],'-v','error','-y','-f','rawvideo','-pix_fmt','yuv420p','-s','640x360','-framerate','25','-i','-','-an','-c:v','libx'+k,'-preset','veryfast','-crf','15','-g','50','-bf','2',*opts,f],stdin=subprocess.PIPE)
 for i in range(200):
  line=b''.join(bytes([235 if bit else 16])*64 for bit in [0,*[(i>>k)&1 for k in range(8)],1])
  p.stdin.write(line*360+y)
 p.stdin.close();assert p.wait()==0
 return f
for k in ['264','265']:
 file=generate(k)
 out[k]={'sha256':hashlib.sha256(file.read_bytes()).hexdigest(),'vibe':[],'vlc':[]}
 for n in range(2):
  for key in (('vibe','vlc') if n==0 else ('vlc','vibe')):
   r=subprocess.run(['./'+key+'-nav',file],capture_output=True,timeout=27,env=dict(os.environ,VLC_PLUGIN_PATH=os.environ['LAB']+'/all'))
   vals=[list(map(int,l.split())) for l in r.stdout.decode().splitlines()]
   print(k,n,key,r.returncode,vals,flush=True)
   out[k][key].append(dict(code=r.returncode,etapes=vals))
   Path('navigation.json').write_text(json.dumps(out,indent=2)+'\n')
