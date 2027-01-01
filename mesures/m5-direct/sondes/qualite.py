from conformite import *
result=json.loads(Path('conformite.json').read_text())
for name,rec in result.items():
 src=(C/(name+'.'+rec['codec'])).resolve()
 log=Path('traces',name+'.format')
 vlc=check(['./yuv',src,'8'],dict(os.environ,VLC_PLUGIN_PATH=f'{lab}/qualite:{lab}/all'),log)
 text=log.read_bytes()
 vlc['avcodec']=b'using video decoder module "avcodec"' in text
 vlc['demux']=b'using demux module "h26x"' in text
 vlc['conforme']=vlc['code']==0 and vlc['md5_yuv']==rec['md5_attendu'] and vlc['avcodec'] and vlc['demux']
 rec['vlc_format_impose']=vlc
 print(name,rec['vibe']['conforme'],vlc['conforme'],vlc['octets'],flush=True)
 Path('qualite.json').write_text(json.dumps(result,ensure_ascii=False,indent=2)+'\n')
