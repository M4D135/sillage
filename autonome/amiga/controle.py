"""Contrôle externe des disquettes de test dans PUAE. Aucun code de cette sonde n'est embarqué."""

import hashlib
import io
import json
import os
import struct
import sys
from ctypes import (
    CDLL,
    CFUNCTYPE,
    POINTER,
    Structure,
    byref,
    c_bool,
    c_char_p,
    c_double,
    c_float,
    c_int,
    c_short,
    c_size_t,
    c_uint,
    c_void_p,
    cast,
    string_at,
)
from pathlib import Path

here = Path.cwd()
model = sys.argv[1]
src = Path(sys.argv[2]).resolve()
last = int(sys.argv[3])
if model not in ("A500", "A1200OG", "A500OG", "A500ECS"):
    raise ValueError(model)
local = here / "local" / model
local.mkdir(parents=True, exist_ok=True)
os.chdir(local)
os.environ["HOME"] = str(local)
C = CDLL(os.environ["PUAE"])
VOID = c_void_p
U = c_uint
B = c_bool


class Game(Structure):
    _fields_ = [
        ("path", c_char_p),
        ("data", VOID),
        ("size", c_size_t),
        ("meta", c_char_p),
    ]


class Var(Structure):
    _fields_ = [("key", c_char_p), ("value", c_char_p)]


opts = {
    b"puae_model": model.encode(),
    b"puae_kickstart": b"auto",
    b"puae_floppy_speed": b"0",
    b"puae_floppy_write_protection": b"enabled",
    b"puae_floppy_sound": b"0",
    b"puae_video_standard": b"PAL",
    b"puae_video_resolution": b"lores",
    b"puae_video_vresolution": b"single",
    b"puae_floppy_multidrive": b"disabled",
}
dirs = str(local).encode()
fmt = 0


@CFUNCTYPE(None, c_int, c_char_p)
def log(level, msg):
    if level >= 2:
        print(level, msg[:110], flush=True)


@CFUNCTYPE(B, U, VOID)
def env(q, p):
    global fmt
    q &= 0xFFFF
    if q == 27:
        cast(p, POINTER(VOID))[0] = cast(log, VOID).value
        return True
    if q == 16:
        variables = cast(p, POINTER(Var))
        n = 0
        while variables[n].key:
            opt = variables[n]
            n += 1
            opts.setdefault(opt.key, opt.value.split(b"; ")[-1].split(b"|")[0])
        print("options", len(opts), flush=True)
        return True
    if q in (9, 30, 31):
        cast(p, POINTER(c_char_p))[0] = dirs
        return True
    if q == 10:
        fmt = cast(p, POINTER(U))[0]
        return fmt in (1, 2)
    if q == 15:
        req = cast(p, POINTER(Var)).contents
        if req.key in opts:
            req.value = opts[req.key]
            return True
        return False
    if q in (3, 17):
        cast(p, POINTER(B))[0] = False
        return True
    if q == 52:
        cast(p, POINTER(U))[0] = 0
        return True
    if q == 51:
        return True
    return q in (8, 13, 16, 18, 32, 35, 37, 44, 55)


fh = io.StringIO()
capture = False


@CFUNCTYPE(None, VOID, U, U, c_size_t)
def video(buf, w, h, pitch):
    global capture
    if not buf or buf == 2**64 - 1:
        return
    data = string_at(buf, pitch * h)
    crop = data[pitch * (h // 2 - 40) : pitch * (h // 2 + 40)]
    print(
        frame, w, h, pitch, fmt, hashlib.sha256(crop).hexdigest(), file=fh, flush=True
    )
    if capture:
        Path("ecran.bgra").write_bytes(data)
        capture = False


@CFUNCTYPE(None, c_short, c_short)
def audio(a, b):
    pass


@CFUNCTYPE(c_size_t, VOID, c_size_t)
def batch(a, n):
    return n


@CFUNCTYPE(None)
def poll():
    pass


@CFUNCTYPE(c_short, U, U, U, U)
def inp(a, b, c, d):
    return 0


for k, f in [
    ("environment", env),
    ("video_refresh", video),
    ("audio_sample", audio),
    ("audio_sample_batch", batch),
    ("input_poll", poll),
    ("input_state", inp),
]:
    getattr(C, "retro_set_" + k)(f)
frame = 0
C.retro_init()
C.retro_load_game.restype = B
game = Game(str(src).encode(), None, 0, None)
if not C.retro_load_game(byref(game)):
    raise RuntimeError("load")
print("loaded", model, src.name, flush=True)


class Av(Structure):
    _fields_ = [
        ("size", c_uint * 4),
        ("aspect", c_float),
        ("fps", c_double),
        ("sound", c_double),
    ]


av = Av()
C.retro_get_system_av_info(byref(av))
C.retro_get_memory_data.argtypes = [U]
C.retro_get_memory_data.restype = VOID
C.retro_get_memory_size.argtypes = [U]
C.retro_get_memory_size.restype = c_size_t
disk = src.read_bytes()
stream = disk[32772 : 32772 + 5353]
assert (
    hashlib.sha256(stream).hexdigest()
    == "e33c930bf806749efb02f01bb5495327c484ca92115528e1bc441a29bb1b2928"
)
ref = (here / "ref.yuv").read_bytes()
screens = (here / "ref.planes").read_bytes()
if not (len(screens) == 61440 and len(ref) == 36864):
    raise RuntimeError("references")
base = 0
lastbuf = 0
previous = None
times = []
out = []
for frame in range(last):
    C.retro_run()
    if frame % 5 == 1 and not base:
        addr = C.retro_get_memory_data(2)
        size = C.retro_get_memory_size(2)
        if addr:
            k = string_at(addr, size).find(stream[:120])
            if (
                k >= 31748
                and k - 31748 + 81920 <= size
                and string_at(addr + k - 31748, 256) == disk[1024:1280]
                and string_at(addr + k, len(stream)) == stream
            ):
                base = addr + k - 31748
                origin = k - 31748
                print("charge", frame, origin, size, flush=True)
    if base:
        # La disposition ci-dessous est spécifique à cette révision de rustc.
        # On lit l'image de référence avant sa réutilisation par la trame suivante.
        state = string_at(base + 39936, 6144)
        if state[:2] == bytes((0, 1)) and state[4610:4618] == struct.pack(
            ">II", 64, 48
        ):
            previous = state[2:4610]
        copper = string_at(base + 27648, 36)
        slot = int.from_bytes(copper[6:8] + copper[10:12], "big") - origin
        if slot != lastbuf and slot in (46080, 46080 + 7680):
            n = len(times) % 8
            bitmap = string_at(base + slot, 7680)
            assert previous is not None, (frame, n)
            expected = ref[n * 4608 : n * 4608 + 4608]
            err = sum(x != y for x, y in zip(previous, expected))
            ecran = sum(
                x != y for x, y in zip(bitmap, screens[n * 7680 : n * 7680 + 7680])
            )
            out.append(
                [
                    frame,
                    n + 1,
                    err,
                    ecran,
                    hashlib.sha256(previous).hexdigest(),
                    hashlib.sha256(bitmap).hexdigest(),
                ]
            )
            print(frame, n + 1, err, ecran, flush=True)
            previous = None
            if len(times) == 4:
                capture = True
            times.append(frame)
            lastbuf = slot
            if len(times) == 17:
                break


def write():
    rate = av.fps
    elapsed = (times[-1] - times[0]) / rate if len(times) > 1 else None
    res = {
        "model": model,
        "chip": C.retro_get_memory_size(2),
        "pal_hz": rate,
        "temps_s": elapsed,
        "images_s": (len(times) - 1) / elapsed if elapsed else None,
        "sha256": hashlib.sha256(disk).hexdigest(),
        "mesures": out,
    }
    Path("mesure.json").write_text(json.dumps(res, indent=2) + "\n")
    print(
        model,
        rate,
        elapsed,
        res["images_s"],
        [str(v) for v in opts.items() if b"cpu" in v[0]],
        flush=True,
    )


write()
Path("trace.tsv").write_text(fh.getvalue())
fh.close()
C.retro_unload_game()
C.retro_deinit()
if len(times) != 17 or any(v[2] or v[3] for v in out):
    raise RuntimeError("image incohérente ou lecture incomplète")
