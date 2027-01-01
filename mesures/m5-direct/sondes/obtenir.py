import hashlib,re,subprocess,zipfile,os,json
from pathlib import Path
C=Path("corpus")
sets=[
('https://www.itu.int/wftp3/av-arch/jvt-site/draft_conformance/AVCv1/','h264','BA1_Sony_D BA3_SVA_C BASQP1_Sony_C CABA1_SVA_B CABA2_SVA_B MR1_BT_A NL1_Sony_D SL1_SVA_B'),
('https://www.itu.int/wftp3/av-arch/jctvc-site/bitstream_exchange/draft_conformance/HEVC_v1/','hevc','AMP_A_Samsung_7 AMVP_A_MTK_4 CIP_A_Panasonic_3 DBLK_A_SONY_3 RPS_A_docomo_5 SAO_A_MediaTek_4 TILES_A_Cisco_2 WPP_D_ericsson_MAIN_2')]
def run():
 meta={}
 for url,suffix,files in sets:
  for name in files.split():
   archive=C/(name+'.zip')
   if not archive.exists():
    subprocess.run(['curl','-fsSL','--proto','=https','--retry','2','--max-time','60',url+archive.name,'-o',archive],check=True)
   with zipfile.ZipFile(archive) as z:
    print(name, [(i.filename,i.file_size) for i in z.infolist() if not i.is_dir() and not 'trace' in i.filename.lower()][:7],flush=True)
    records=dict(url=url+archive.name,sha256=hashlib.sha256(archive.read_bytes()).hexdigest())
    meta[name]=records
    for target,exts in [('stream',('.264','.h264','.jsv','.bit','.bin','.h265','.hevc')),('md5',('.md5',)),('yuv',('.yuv',))]:
     ns=[i for i in z.infolist() if not i.is_dir() and i.filename.lower().endswith(exts)]
     if len(ns)!=1:continue
     member=ns[0]
     assert member.file_size<500_000_000
     fname=name+'.'+(suffix if target=='stream' else target)
     records[target]=fname
     if target=='yuv':continue
     (C/fname).write_bytes(z.read(member))
 Path('sources.json').write_text(json.dumps(meta,indent=2)+'\n')
if __name__=='__main__':run()
