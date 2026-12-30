"""Gardez les mêmes fragments et isolez une variable du manifeste pour chaque essai."""
import copy
import pathlib
import sys
import xml.etree.ElementTree as ET

src = pathlib.Path('tests/segments')
out = pathlib.Path(sys.argv[1])
out.mkdir(exist_ok=True, parents=True)
for path in src.glob('*.m4s'):
    (out/path.name).write_bytes(path.read_bytes())
ns = "urn:mpeg:dash:schema:mpd:2011"
ET.register_namespace("", ns)
ET.register_namespace("xsi", "http://www.w3.org/2001/XMLSchema-instance")
for kind in ["bas", "haut", "muet", "duree", "double", "identique"]:
    tree = ET.parse(src/'video.mpd')
    root = tree.getroot()
    p = root.find('{*}Period')
    v, a = p.findall('{*}AdaptationSet')
    if kind in ["bas", "haut"]:
        v.remove(v.findall('{*}Representation')[kind == "bas"])
    if kind == "muet":
        p.remove(a)
    if kind == "duree":
        for t in v.iter('{'+ns+'}SegmentTemplate'):
            t.remove(t.find('{*}SegmentTimeline'))
            t.set('duration','12800')
    if kind == "identique":
        high=v[1]
        high.attrib.update({k:v[0].get(k) for k in ("width","height","codecs")})
        for rep in v:
            t=rep.find("{*}SegmentTemplate")
            for key in ["initialization","media"]:
                t.set(key,t.get(key).replace("$RepresentationID$","0"))
    if kind == "double":
        root.set('mediaPresentationDuration','PT12S')
        q=copy.deepcopy(p)
        q.set('id','1')
        q.set('start','PT6S')
        v.remove(v[1])
        v2=q.find('{*}AdaptationSet')
        v2.remove(v2[0])
        root.append(q)
    tree.write(out/(kind+'.mpd'),encoding="utf-8",xml_declaration=True)
