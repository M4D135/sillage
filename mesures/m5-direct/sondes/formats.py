import subprocess,os,hashlib,time,json
from pathlib import Path
src=Path('vlc.c').read_text().replace('height=atoi(argv[3]);','height=atoi(argv[3]);').replace('height!=1080 && height!=2160','height!=360').replace('30000000000ULL','7000000000ULL')
Path('formats.c').write_text(src)
v=os.environ['VLC']
subprocess.run(['clang','-O3','-I'+v+'/include','-L'+v+'/lib','-Wl,-rpath,'+v+'/lib','formats.c','-lvlc','-lvlccore','-o','vlc-fmt'],check=True)
raw=Path('vibe.rs').read_text()
raw=raw.replace('fn main()',"""struct Feed(PathBuf);
impl vibe_lib::Feed for Feed {
    fn reader(&self)->vibe_lib::Result<Box<dyn std::io::Read+Send>> {Ok(Box::new(std::fs::File::open(&self.0)?))}
    fn cancel(&self){}
}
fn main()""").replace('let p=Player::open(Source::File(Arc::new(LocalFile(PathBuf::from(&args[1])))),',"""let path=PathBuf::from(&args[1]);
    let input=if path.extension().unwrap()=="ts"{Source::Live(Arc::new(Feed(path)))}else{Source::File(Arc::new(LocalFile(path)))};
    let p=Player::open(input,""").replace('from_secs(30)','from_secs(7)')
Path('formats.rs').write_text(raw)
subprocess.run(['rustc','--edition','2024','-O','formats.rs','-L','dependency=cargo/release/deps','--extern','vibe_lib=cargo/release/libvibe_lib.rlib','-o','vibe-fmt'],check=True)
tests=[
('avc.mp4','H.264 / MP4','libx264',[]),
('hevc.mp4','HEVC / MP4','libx265',['-tag:v','hvc1']),
('avc.mkv','H.264 / MKV','libx264',[]),
('hevc.mkv','HEVC / MKV','libx265',[]),
('avc.ts','H.264 / MPEG-TS','libx264',[]),
('hevc10.mkv','HEVC 10 bits / MKV','libx265',['-pix_fmt','yuv420p10le']),
('vp9.webm','VP9 / WebM','libvpx-vp9',['-deadline','realtime','-cpu-used','7']),
('av1.mp4','AV1 / MP4','libaom-av1',['-cpu-used','8','-row-mt','0']),
('mpeg4.avi','MPEG-4 Part 2 / AVI','mpeg4',[]),
('mpeg2.ts','MPEG-2 / MPEG-TS','mpeg2video',[])]
out=[]
for k,title,encoder,opts in tests:
 f=Path('formats',k).resolve();f.parent.mkdir(exist_ok=True)
 if encoder=='libx265':opts+=['-x265-params','pools=1:frame-threads=1:log-level=error']
 subprocess.run([os.environ['FF'],'-v','error','-y','-f','lavfi','-i','testsrc2=size=640x360:rate=25:duration=1.6','-nostdin','-an','-c:v',encoder,'-threads','2','-g','20',*opts,f],check=True)
 rec=dict(fichier=k,format=title,sha256=hashlib.sha256(f.read_bytes()).hexdigest())
 for label in ('vibe','vlc'):
  try:
   p=subprocess.run(['./'+label+'-fmt',f,'auto','360'],capture_output=True,env=dict(os.environ,VLC_PLUGIN_PATH=os.environ['LAB']+'/all'),timeout=11)
   n=int(p.stdout.split()[0]) if p.stdout else 0
   rec[label]=dict(images=n,code=p.returncode,lisible=n>0 and p.returncode==0)
   if p.returncode:print(k,label,'code',p.returncode,p.stderr[:90],flush=True)
  except subprocess.TimeoutExpired:rec[label]=dict(images=0,code=124,lisible=False)
 print(k,rec['vibe']['images'],rec['vlc']['images'],flush=True)
 out.append(rec)
 Path('formats.json').write_text(json.dumps(out,indent=2,ensure_ascii=False)+'\n')
