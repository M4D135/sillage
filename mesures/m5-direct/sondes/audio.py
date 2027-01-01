import subprocess,os,array,struct,json
from pathlib import Path
ff=os.environ['FF']
def check():
 out={}
 for ch in [2,6,8]:
  f=Path('vibe-lib/tests/media',f'impulsions-{ch}.mkv').resolve()
  if ch==2:
   f=Path('impulsions-2.mkv').resolve()
   bits=bytearray(15360*4)
   for i in range(2):struct.pack_into('<h',bits,(240+480*i)*4+i*2,2048)
   subprocess.run([ff,'-v','error','-y','-f','s16le','-ar','48000','-ac','2','-i','-','-c:a','flac',f],input=bits,check=True)
  out[ch]={}
  for label,cmd in [('vibe',['./vibe-pcm',f]),('vlc',['./vlc-pcm',f,str(ch)])]:
   cp=subprocess.run(cmd,capture_output=True,env=dict(os.environ,VLC_PLUGIN_PATH=os.environ['LAB']+'/all'),timeout=16)
   if cp.returncode:print(label,cp.returncode,cp.stderr[:110])
   assert cp.returncode==0
   if label=='vlc':assert cp.stderr.startswith(b'3.0.24 Vetinari')
   samples=array.array('h',cp.stdout) if label=='vlc' else array.array('h',(round(x*32768) for x in array.array('f',cp.stdout)))
   ref=array.array('h',subprocess.check_output([ff,'-v','error','-i',f,'-map','0:a:0','-f','s16le','-']))
   assert len(ref)==len(samples)==15360*ch
   order=list(range(ch)) if label=='vibe' or ch==2 else ([0,1,4,5,2,3] if ch==6 else [0,1,6,7,4,5,2,3])
   counts=[sum(a!=b for a,b in zip(samples[j::ch],ref[i::ch])) for i,j in enumerate(order)]
   for i in range(ch):assert ref[ch*(240+480*i)+i]==2048
   print(label,ch,'canaux',counts,'erreurs')
   out[ch][label]=dict(trames=len(samples)//ch,canaux_valides=counts.count(0),ordre=order,code=cp.returncode,ecarts_par_canal=counts)
 Path('audio.json').write_text(json.dumps(out,indent=2)+'\n')
if __name__=='__main__':check()
