"""Deux pistes AAC de mesure. Les noms de langues servent à tester la sélection."""
import pathlib
import subprocess
import sys
import xml.etree.ElementTree as ET

ff=pathlib.Path(sys.argv[1]).resolve()
out=pathlib.Path(sys.argv[2])
out.mkdir(exist_ok=True,parents=True)
subprocess.run([ff,"-nostdin","-v","error","-n","-f","lavfi","-i",
                r"aevalsrc=0.75*(between(t\,0.8\,0.802)+between(t\,5.8\,5.802)):s=48000:d=6",
                "-c:a","aac","-b:a","64k","-f","dash","-seg_duration","1",
                "-init_seg_name","en-init.m4s","-media_seg_name","en-$Number%05d$.m4s",
                "en.mpd"],check=True,cwd=out)

def playlist(name, prefix, init, timeline):
    text=f'#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:2\n#EXT-X-MAP:URI="{init}.m4s"\n'
    for i, duration in enumerate(timeline):
        text += f"#EXTINF:{duration:.9f},\n{prefix}-{i+1:05d}.m4s\n"
    (out/(name+'.m3u8')).write_text(text+'#EXT-X-ENDLIST\n')
for i in [0,1]:
    playlist(f'v{i}',f'chunk-stream{i}',f'init-stream{i}',[1]*6)
for lang,mpd in [('fr','video.mpd'), ('en','en.mpd')]:
    rows=ET.parse(out/mpd).findall('.//{*}AdaptationSet[@contentType="audio"]//{*}S')
    times=[int(s.get('d'))/48000 for s in rows for _ in range(int(s.get('r','0'))+1)]
    assert abs(sum(times)-6)<1e-6
    playlist(lang, 'en' if lang=='en' else 'chunk-stream2','en-init' if lang=='en' else 'init-stream2',times)
(out/'en.mpd').unlink()
