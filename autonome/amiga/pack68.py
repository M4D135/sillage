"""Emballe le programme relogeable, la liste Copper et le flux original pour PUAE."""

import hashlib
import struct
import sys
from pathlib import Path

if not __debug__:
    raise SystemExit("Les contrôles doivent rester actifs")


def be(n):
    return struct.pack(">I", n)


def word(a, b):
    return struct.pack(">HH", a, b)


code = Path("programme.bin").read_bytes()
assert len(code) <= 27648 - 1024
fixups = []
for line in Path("relocs.txt").read_text().splitlines():
    t = line.split()
    if len(t) < 3 or not t[2].startswith("R_68K"):
        continue
    assert t[2] in ("R_68K_32", "R_68K_PC32", "R_68K_PC16")
    if t[2] == "R_68K_32":
        pos = int(t[0], 16)
        assert pos % 2 == 0 and 0 <= pos <= len(code) - 4
        fixups.append(pos)
assert len(fixups) == len(set(fixups)) and 0 < len(fixups) < 256
payload = bytearray(39936)
reloc = be(len(fixups)) + b"".join(map(be, fixups))
payload[: len(reloc)] = reloc
payload[1024 : 1024 + len(code)] = code
copper = word(0x2D01, 0xFFFE)
for i in range(8):
    copper += word(0xE0 + i * 2, 0)
for i in range(16):
    value = 0
    for b in range(3):
        value |= ((15 if i & 8 else 7) if i & (1 << b) else 0) << (8 - b * 4)
    if i == 8:
        value = 0x333
    copper += word(0x180 + 2 * i, value)
copper += word(0x100, 0x4200)
for i in range(192):
    modulo = 0 if i % 4 == 3 else 65536 - 40
    copper += (
        word(((60 + i) << 8) + 7, 0xFFFE) + word(0x108, modulo) + word(0x10A, modulo)
    )
copper += word(0xFFFF, 0xFFFE)
assert len(copper) <= 4096
payload[27648 : 27648 + len(copper)] = copper
source = Path(sys.argv[1]).read_bytes()
assert 0 < len(source) <= 8188
payload[31744:31748] = be(len(source))
payload[31748 : 31748 + len(source)] = source
boot = bytearray(Path("boot.bin").read_bytes())
assert len(boot) <= 1024
boot.extend(bytes(1024 - len(boot)))


def check(buf):
    total = 0
    for (n,) in struct.iter_unpack(">I", buf):
        total += n
        if total > 0xFFFFFFFF:
            total -= 0xFFFFFFFF
    return total


boot[4:8] = be(0xFFFFFFFF - check(boot))
assert check(boot) == 0xFFFFFFFF
disk = (boot + payload).ljust(901120, b"\0")
assert len(disk) == 901120 and disk[32772 : 32772 + len(source)] == source
Path(sys.argv[2]).write_bytes(disk)
print(
    "Code",
    len(code),
    "Relocations",
    len(fixups),
    "Flux",
    len(source),
    "SHA256",
    hashlib.sha256(source).hexdigest(),
)
