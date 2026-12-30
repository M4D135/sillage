"""Contrôle hors chronométrage des quatre mires et de quatre flux complémentaires."""
from pathlib import Path
import hashlib
import json
import subprocess
import sys
import tempfile

ffmpeg, lab, lib, deps = map(Path, sys.argv[1:5])
avc_parallel = sys.argv[5:] == ["--film", "--avc-parallele"]
film = avc_parallel or sys.argv[5:] == ["--film"]
ff = [ffmpeg, '-nostdin', '-v', 'error', '-threads', '1']
with tempfile.TemporaryDirectory(dir=lab) as name:
    root = Path(name)
    exe = root / 'pixels'
    subprocess.run(['rustc', '--edition', '2024', '-O', '-L', f'dependency={deps}',
                    '-L', f'dependency={lib}', '--extern', f'rust_h264={lib}/librust_h264.rlib',
                    '--extern', f'rust_h265={lib}/librust_h265.rlib', Path(__file__).with_suffix('.rs'),
                    '-o', exe], check=True)

    def verify(path, n, width, height):
        with subprocess.Popen(ff + ['-i', path, '-pix_fmt', 'yuv420p', '-threads', '1',
                                    '-f', 'rawvideo', '-'], stdout=subprocess.PIPE) as ref:
            args = [exe, path] + (["--parallel"] if avc_parallel or height == 2160 else [])
            result = subprocess.run(args, stdin=ref.stdout, stdout=subprocess.PIPE, text=True)
            ref.stdout.close()
            result.check_returncode()
            if ref.wait() or result.stdout.strip() != f'{n} {n * width * height * 3 // 2}':
                raise RuntimeError(f'Taille ou nombre d’images incorrect pour {path.name}')
        print(json.dumps(dict(flux=path.name, sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                              images=n, octets_identiques=n * width * height * 3 // 2)), flush=True)

    for codec, fmt in [(264, 'h264'), (265, 'hevc')]:
        if avc_parallel and codec != 264:
            continue
        for h in ((1080, 2160) if film else (720, 1080)):
            verify(lab / f'{codec}-{h}.{fmt}', 200, h * 16 // 9, h)
        for tag, src, bframes in [('tranches', 'testsrc2', 3), ('fixe', 'smptebars', 0)]:
            path = root / f'{codec}-{tag}.{fmt}'
            settings = (['-x264-params', 'slices=4'] if codec == 264 else
                        ['-x265-params', 'log-level=error:pools=2:frame-threads=1:slices=2'])
            subprocess.run(ff + ['-f', 'lavfi', '-i', f'{src}=size=512x288:rate=30',
                                 '-frames:v', '72', '-pix_fmt', 'yuv420p', '-threads', '1', '-an',
                                 '-c:v', f'libx{codec}', '-g', '24', '-bf', str(bframes),
                                 *settings, '-n', path], check=True)
            verify(path, 72, 512, 288)
