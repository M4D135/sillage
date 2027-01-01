"""Recalcul des indicateurs de comparaison. Python 3, bibliothèque standard."""
import math,json,statistics,collections
from pathlib import Path
base=Path(__file__).resolve().parent
def read(name):return json.loads((base/(name+'.json')).read_text())
def format_num(num,dec=1):
 return f'{num:,.{dec}f}'.replace(',',' ').replace('.',',')
keys=['264-1080','264-2160','265-1080','265-2160']
names=['H.264 1080p','H.264 4K','HEVC 1080p','HEVC 4K']
modes=['auto','cpu']
eng=['vibe','vlc']
label=['Automatique','Logiciel']
def p95(values):
 assert values
 return sorted(values)[math.ceil(.95*len(values))-1]
def compare():
 d=[json.loads(line) for line in (base/'passages.jsonl').read_text().splitlines()]
 assert len(d)==32
 assert [x['id'] for x in d]==list(range(1,33))
 for i,x in enumerate(d):
  ts=x['timestamps_us']
  assert x['code']==0 and len(ts)==x['images'] and ts==sorted(ts)
  assert ts[0]==x['premiere_ms']*1000 or abs(ts[0]-x['premiere_ms']*1000)<.0001
  assert x['mode'] in modes and x['moteur'] in eng and x['film'] in keys
  assert x['cpu_s']>0 and x['rss_mio']>0
  if x['moteur']=='vibe':assert x['puce']==(x['images'] if x['mode']=='auto' else 0)
 for i in range(0,len(d),4):
  assert len({(x['film'],x['mode']) for x in d[i:i+4]})==1
  assert ''.join(x['moteur'][1] for x in d[i:i+4]) in ('illi','liil')
 rows=[]
 for mode in modes:
  for key in keys:
   item=dict(mode=mode,film=key)
   for e in eng:
    r=[x for x in d if (x['film'],x['mode'],x['moteur'])==(key,mode,e)]
    assert len(r)==2
    intervals=[(b-a)/1000 for x in r for a,b in zip(x['timestamps_us'],x['timestamps_us'][1:])]
    total=lambda field:sum(x[field] for x in r)
    item[e]=dict(cpu_s=total('cpu_s')/2,rss_mio=total('rss_mio')/2,debut_ms=total('premiere_ms')/2,images=total('images'),p95_ms=p95([abs(i-40) for i in intervals]),longs=sum(i>=80 for i in intervals),max_ms=max(intervals))
   rows.append(item)
 def total(m,e,k):return sum(x[e][k] for x in rows if x['mode']==m)
 sums={}
 for m in modes:
  group={}
  for e in eng:
   xs=[i for i in d if i['mode']==m and i['moteur']==e]
   group[e]=dict(cpu_s=2*total(m,e,'cpu_s'),images=total(m,e,'images'),ouverture_mediane_ms=statistics.median(i['premiere_ms'] for i in xs),pic_median_mio=statistics.median(i['rss_mio'] for i in xs),longs=total(m,e,'longs'))
  group['ecart_cpu_pct']=100*(group['vibe']['cpu_s']/group['vlc']['cpu_s']-1)
  group['ecart_cpu_par_image_pct']=100*((group['vibe']['cpu_s']/group['vibe']['images'])/(group['vlc']['cpu_s']/group['vlc']['images'])-1)
  sums[m]=group
 return rows,sums
def seek():
 nav=read('navigation')
 out={}
 for e in eng:
  rows=[r['etapes'] for k in ('264','265') for r in nav[k][e] if r['code']==0]
  assert len(rows)==4 and all([t[0] for t in r]==[-1,-2,-3,-4,-5,70,130,25] for r in rows)
  hits=[t[3]/1000 for r in rows for t in r[5:] if t[3]]
  resume=[r[4][3]/1000 for r in rows if r[4][3]]
  out[e]=dict(pauses=sum(r[3][-1]==0 and r[1][-1]>0 for r in rows),reprises=len(resume),reprise_ms=statistics.median(resume) if resume else None,sauts=len(hits),saut_ms=statistics.median(hits) if hits else None,premiere_exacte=sum(t[0]==t[1] for r in rows for t in r[5:]))
 return out
if __name__=='__main__':
 rows,s=compare()
 print(json.dumps(s,indent=2))
 print(seek())
