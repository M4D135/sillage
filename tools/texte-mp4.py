"""Fragments synthétiques wvtt et stpp. Utiliser un dossier contenant fragment.mp4."""
from pathlib import Path
from struct import pack,unpack_from
import sys

out=Path(sys.argv[1])
def u(*values):
    return b"".join(pack(">I",v) for v in values)
def box(tag,payload=b""):
    return u(8+len(payload))+tag.encode("ascii")+payload
def boxes(data):
    while data:
        n,tag=unpack_from(">I4s",data)
        assert 8<=n<=len(data)
        yield tag.decode("ascii"),data[8:n]
        data=data[n:]

base=list(boxes((out/"fragment.mp4").read_bytes()))
moov=list(boxes(dict(base)["moov"]))
mvhd=dict(moov)["mvhd"][:-4]+u(5)
ftyp=box("ftyp",dict(base)["ftyp"])
def track(codec,tid,lang):
    matrix=u(65536,0,0,0,65536,0,0,0,0x40000000)
    tkhd=box("tkhd",u(3,0,0,tid,0,0,0,0,0,0)+matrix+u(0,0))
    code=sum((ord(c)-96)<<(10-5*i) for i,c in enumerate(lang))
    mdhd=box("mdhd",u(0,0,0,1000,0,code<<16))
    hdlr=box("hdlr",u(0,0)+(b"text" if codec=="wvtt" else b"subt")+u(0,0,0)+b"Sillage\0")
    dinf=box("dinf",box("dref",u(0,1)+box("url ",u(1))))
    config=box("vttC",b"WEBVTT\n") if codec=="wvtt" else b"http://www.w3.org/ns/ttml\0\0\0"
    stsd=box("stsd",u(0,1)+box(codec,u(0,1)+config))
    stbl=box("stbl",stsd+box("stts",u(0,0))+box("stsc",u(0,0))+box("stsz",u(0,0,0))+box("stco",u(0,0)))
    minf=box("minf",box("nmhd",u(0))+dinf+stbl)
    return box("trak",tkhd+box("mdia",mdhd+hdlr+minf)),box("trex",u(0,tid,1,0,0,0))

def fragment(tid,n,samples):
    def moof(offset):
        entries=b"".join(u(d,len(b)) for d,b in samples)
        trun=box("trun",u(0x301,len(samples),offset)+entries)
        traf=box("traf",box("tfhd",u(0x20000,tid))+box("tfdt",u(0,3000*(n-1)))+trun)
        return box("moof",box("mfhd",u(0,n))+traf)
    return moof(len(moof(0))+8)+box("mdat",b"".join(b for d,b in samples))

def cue(text):
    return box("vttc",box("iden",b"1")+box("sttg",b"align:center")+box("payl",text.encode()))
empty=box("vtte")
a=cue("Été &amp; hiver")
b=cue("Raccord")
c=cue("<i>Reprise</i>")
vtt=[[(800,empty),(600,a),(1400,empty),(200,b)],[(100,b),(100,b+c),(800,c),(2000,empty)]]
docs=['<p begin="800ms" dur="0.6s">Été &amp; hiver</p><p begin="00:00:02.800" end="3.2s">Raccord</p>',
      '<p begin="2.8s" end="3.2s">Raccord</p><p begin="3.1s" end="4s"><span>Reprise</span></p>']
ttml=[[(3000,('<tt xmlns="http://www.w3.org/ns/ttml"><body><div>'+p+'</div></body></tt>').encode())] for p in docs]
tracks=b""
trex=b""
segments=[]
for codec,tid,language,rows in [("wvtt",3,"fra",vtt),("stpp",4,"eng",ttml)]:
    t,e=track(codec,tid,language)
    tracks+=t
    trex+=e
    (out/f"{codec}-init.m4s").write_bytes(ftyp+box("moov",box("mvhd",mvhd)+t+box("mvex",e)))
    for n,ss in enumerate(rows,1):
        assert sum(d for d,_ in ss)==3000
        data=fragment(tid,n,ss)
        (out/f"{codec}-{n}.m4s").write_bytes(data)
        segments.append(data)
    (out/f"{codec}.m3u8").write_text(f'#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:3\n#EXT-X-MAP:URI="{codec}-init.m4s"\n#EXTINF:3,\n{codec}-1.m4s\n#EXTINF:3,\n{codec}-2.m4s\n#EXT-X-ENDLIST\n')
combined=b"".join(box(k,mvhd if k=="mvhd" else b) for k,b in moov if k!="mvex")
combined+=tracks+box("mvex",dict(moov)["mvex"]+trex)
output=ftyp+box("moov",combined)
number=0
for tag,data in base:
    if tag=="moof":
        number+=1
        data=data[:12]+u(number)+data[16:]
    if tag in ("moof","mdat"):
        output+=box(tag,data)
    if tag=="mdat" and number in (1,6):
        for segment in segments[0 if number==1 else 1::2]:
            number+=1
            output+=segment[:20]+u(number)+segment[24:]
(out/"texte.mp4").write_bytes(output)
