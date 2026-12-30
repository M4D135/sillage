"""Multiplex synthétique à quatre programmes et horloges indépendantes."""
import argparse
from pathlib import Path
from pat import crc_mpeg

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("destination", type=Path)
args = parser.parse_args()
args.destination.mkdir(parents=True, exist_ok=True)
source = Path("tests/segments/rampe.ts").read_bytes()
wrap = 1 << 33
services = [101, 202, 303, 404]
shifts = [0, 41, -2, 13]


def table(pid, cc, tag, ident, version, body):
    head = bytes([0x47, 0x40 | (pid >> 8), pid & 255, 0x10 | (cc & 15), 0])
    data = bytes([tag, 0xb0, len(body)+9]) + ident.to_bytes(2, "big")
    data += bytes([0xc1 | version << 1, 0, 0]) + body
    return (head + data + crc_mpeg(data)).ljust(188, b"\xff")


def clocked(p, extra, delta):
    raw = bytearray(p)
    raw[2] += extra
    delta *= 90000
    adapt = p[3] & 32
    if adapt and p[4] >= 7 and p[5] & 16:
        field = int.from_bytes(p[6:12], "big")
        base = ((field >> 15) + delta) % wrap
        raw[6:12] = (base << 15 | (field & 32767)).to_bytes(6, "big")
    if p[1] & 64:
        pos = 5+p[4] if adapt else 4
        for n in range(2 if p[pos+7] & 64 else 1):
            i = pos+9+n*5
            a,b,c,d,e = raw[i:i+5]
            pts = ((a&14)<<29 | b<<22 | (c&254)<<14 | d<<7 | e>>1)
            t = (pts+delta) % wrap
            raw[i:i+5] = bytes([(a&241) | (t>>29&14), t>>22&255,
                                (t>>14&254)|1, t>>7&255, (t<<1&254)|1])
    return raw


def mux(count=4, cuts=(27, 52, 77)):
    data = bytearray()
    photos = 0
    phase = 0
    for i in range(0, len(source), 188):
        p = source[i:i+188]
        pid = int.from_bytes(p[1:3], "big")&8191
        if pid == 0:
            phase = sum(photos >= n for n in cuts)
            order = ([0,1,2,3], [3,2,1], [2,1], [1])[phase] if count==4 else range(count)
            routes = b"".join((101*(j+1)).to_bytes(2,"big")+bytes([0xf0,j]) for j in order)
            data.extend(table(0,p[3],0,1,phase,routes))
        elif pid in (4096,4097):
            for j in range(pid-4096,count,2):
                v = 2*j
                body = bytes([225,v,240,0,36 if j%2 else 27,225,v,240,0,15,225,v+1,240,0])
                data.extend(table(4096+j,p[3],2,101*(j+1),0,body))
        elif 256 <= pid <= 259:
            if pid==256 and p[1]&64:
                photos += 1
            base = (pid-256)//2
            for j in range(base,count,2):
                data.extend(clocked(p,2*(j-base),shifts[j%4]))
    return data


def write(name,raw):
    with (args.destination/name).open("xb") as file:
        file.write(raw)


write("quatre.ts",mux())
write("dix.ts",mux(10,()))
raw=bytearray(Path("tests/segments/pat_switch.ts").read_bytes())
original=raw[93*188:94*188]
assert original[2]==2 and original[1]&64 and original[5]&64
raw[93*188+1] |= 128
raw[94*188-1] ^= 0x33
write("acces-perdu.ts",raw)
# Une copie intacte arrive après un paquet du service voisin.
raw[95*188:95*188]=original
write("acces-double.ts",raw)
