import hashlib,re,subprocess,os,zipfile,json,sys,tempfile
from pathlib import Path
C=Path("corpus")
lab=Path(os.environ['LAB'])
def check(cmd,env,log):
 with log.open('wb') as err:
  with subprocess.Popen(cmd,stdout=subprocess.PIPE,stderr=err,env=env) as proc:
   h=hashlib.md5();n=0
   while b:=proc.stdout.read(512*1024):h.update(b);n+=len(b)
   rc=proc.wait()
 return dict(md5_yuv=h.hexdigest(),octets=n,code=rc)
def run():
 meta=json.loads(Path('sources.json').read_text())
 result={}
 Path('traces').mkdir(exist_ok=True)
 for name,rec in meta.items():
  archive=C/(name+'.zip')
  assert hashlib.sha256(archive.read_bytes()).hexdigest()==rec['sha256']
  with zipfile.ZipFile(archive) as z:
   files=[i for i in z.namelist() if not i.startswith(('__MACOSX','._')) and '/._' not in i]
   file,=[f for f in files if f.lower().endswith(('.264','.h264','.jsv','.bit','.bin','.h265','.hevc'))]
   fmt='h264' if 'AVCv1' in rec['url'] else 'hevc'
   src=C/(name+'.'+fmt)
   src.write_bytes(z.read(file))
   ref=[f for f in files if f.lower().endswith('.yuv')]
   if ref:
    expected=hashlib.md5(z.read(ref[0])).hexdigest();origin=ref[0]
   else:
    md5=[f for f in files if f.lower().endswith('.md5')]
    origin=next((x for x in md5 if 'yuv' in x.lower()),md5[0])
    expected=re.search(r'[a-fA-F0-9]{32}',z.read(origin).decode('latin1'))[0].lower()
  log=Path('traces',name+'.vibe')
  vibe=check(['./plans',src],os.environ,log)
  if vibe['code']==0:vibe['images']=int(log.read_text().strip())
  vclog=Path('traces',name+'.vlc')
  vlc=check([lab/'decoder',src.resolve(),'8'],dict(os.environ,VLC_PLUGIN_PATH=f'{lab}/qualite:{lab}/all'),vclog)
  vlc['avcodec']=b'using video decoder module "avcodec"' in vclog.read_bytes()
  for d in (vibe,vlc):d['conforme']=d['code']==0 and d['md5_yuv']==expected and d.get('avcodec',True)
  result[name]=dict(codec=fmt,url=rec['url'],archive_sha256=rec['sha256'],reference=origin,md5_attendu=expected,vibe=vibe,vlc=vlc)
  print(name,vibe['conforme'],vlc['conforme'],vibe.get('images','?'),vibe['octets'],vlc['octets'],flush=True)
  Path('conformite.json').write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n')
if __name__=='__main__':run()
