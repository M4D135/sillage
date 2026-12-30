"""Chronométrer les flux élémentaires avec les bibliothèques liées aux lecteurs."""
from pathlib import Path
import hashlib
import json
import os
import subprocess
import sys
import time
import zlib

if sys.argv[1] == '--versions-12-13':
    lab, ffmpeg, mires, crc, avc12, hevc12, avc13, hevc13 = map(Path, sys.argv[2:])
    libraries = {'0.12-M5': (avc12, hevc12), '0.13-M5': (avc13, hevc13)}
    versions = [(tag, 1) for tag in libraries]
elif sys.argv[1] == '--versions-12-14':
    lab, ffmpeg, mires, crc, avc12, hevc12, avc13, hevc13, avc14, hevc14 = map(Path, sys.argv[2:])
    libraries = {'0.12-M5': (avc12, hevc12), '0.13-M5': (avc13, hevc13), '0.14-M5': (avc14, hevc14)}
    versions = [(tag, 1) for tag in libraries]
elif sys.argv[1] == '--versions-10-12':
    lab, ffmpeg, mires, crc, avc10, hevc10, avc11, hevc11, avc12, hevc12 = map(Path, sys.argv[2:])
    libraries = {'0.10-M5': (avc10, hevc10), '0.11-M5': (avc11, hevc11), '0.12-M5': (avc12, hevc12)}
    versions = [(tag, 1) for tag in libraries]
elif sys.argv[1] == '--versions-10-11':
    lab, ffmpeg, mires, crc, avc10, hevc10, avc11, hevc11 = map(Path, sys.argv[2:])
    libraries = {'0.10-M5': (avc10, hevc10), '0.11-M5': (avc11, hevc11)}
    versions = [(tag, count) for tag in libraries for count in (1, 2)]
else:
    (lab, ffmpeg, mires, crc, avc09, hevc09, avc10, hevc10,
     avc32, hevc32, avc64, hevc64) = map(Path, sys.argv[1:])
    libraries = {'0.9': (avc09, hevc09), '0.10-M5': (avc10, hevc10),
                 '0.10-arm64-32': (avc32, hevc32), '0.10-arm64-64': (avc64, hevc64)}
    versions = [('0.9', 1), ('0.10-M5', 1), ('0.10-M5', 2),
                ('0.10-arm64-32', 1), ('0.10-arm64-64', 1)]
here = Path(__file__).resolve().parent
reference = json.loads((here.parents[1] / 'mesures/pixels-09.json').read_text())
lab.mkdir()


def compile_driver(codec, source, tag, library):
    exe = lab / f'{codec}-{tag}'
    subprocess.run(['rustc', '--edition', '2024', '-O', '-L', f'dependency={crc.parent}',
                    '-L', f'dependency={library.parent}', '--extern', f'crc32fast={crc}',
                    '--extern', f'rust_h{codec}={library}', here / source, '-o', exe], check=True)


def decode(codec, height, stream, version, trial, expected):
    tag, threads = version
    exe = lab / f'{codec}-{tag}'
    env = dict(os.environ, SILLAGE_LAB_THREADS=str(threads))
    if trial == 0:
        actual = subprocess.check_output([exe, stream, 'check'], env=env, text=True).strip()
        if actual != f'200 {expected}':
            raise RuntimeError((exe.name, threads, stream.name, actual, expected))
        return
    load = os.getloadavg()[0]
    start = time.monotonic()
    proc = subprocess.Popen([exe, stream], env=env, stdout=subprocess.PIPE)
    info = proc.stdout.read()
    _, status, usage = os.wait4(proc.pid, 0)
    elapsed = time.monotonic() - start
    proc.returncode = os.waitstatus_to_exitcode(status)
    if proc.returncode or info != b'200 00000000\n':
        raise RuntimeError((exe.name, threads, stream.name, info, proc.returncode))
    print(json.dumps(dict(codec=codec, height=height, version=tag, threads=threads, trial=trial,
                          cpu_s=round(usage.ru_utime + usage.ru_stime, 6), frames=200,
                          elapsed_s=round(elapsed, 6), rss_bytes=usage.ru_maxrss,
                          load=round(load, 2), yuv_crc32=expected)), flush=True)


def prepare(codec, height, fmt):
    mp4 = mires / f'{codec}-{height}.mp4'
    if hashlib.sha256(mp4.read_bytes()).hexdigest() != reference[mp4.name]['sha256']:
        raise RuntimeError(f'Mire modifiée {mp4}')
    stream = lab / f'{codec}-{height}.{fmt}'
    before = [ffmpeg, '-nostdin', '-v', 'error', '-threads', '1', '-i', mp4, '-an']
    subprocess.run(before + ['-n', '-c:v', 'copy', '-bsf:v', f'{fmt}_mp4toannexb', stream], check=True)
    total = checksum = 0
    with subprocess.Popen(before + ['-pix_fmt', 'yuv420p', '-threads', '1', '-f', 'rawvideo', '-'],
                          stdout=subprocess.PIPE) as proc:
        while chunk := proc.stdout.read(1024 * 1024):
            checksum = zlib.crc32(chunk, checksum)
            total += len(chunk)
        if proc.wait() or total != 200 * (height * 16 // 9) * height * 3 // 2:
            raise RuntimeError(f'Sortie de référence incomplète {mp4}')
    return stream, f'{checksum:08x}'


for index, (codec, src, fmt) in enumerate([(264, 'avc-flux.rs', 'h264'), (265, 'hevc.rs', 'hevc')]):
    for tag, pair in libraries.items():
        compile_driver(codec, src, tag, pair[index])
    for height in (720, 1080):
        stream, checksum = prepare(codec, height, fmt)
        repeats = {2: 12, 3: 12, 4: 8, 5: 5}[len(versions)]
        for trial in range(1 + repeats):
            pos = trial % len(versions)
            order = versions[pos:] + versions[:pos]
            if len(versions) == 3 and trial % 6 >= 3:
                order.reverse()
            for version in order:
                decode(codec, height, stream, version, trial, checksum)
