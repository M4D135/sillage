"""Comparer les plans des mires, des films ou des blocs synthétiques à FFmpeg."""
from pathlib import Path
import hashlib
import json
import subprocess
import sys
import tempfile

ffmpeg, lab, lib, deps = map(Path, sys.argv[1:5])
with_vlc = sys.argv[-1] == "--vlc"
if with_vlc:
    sys.argv.pop()
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "retards"))
    from comparer import compare_vlc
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

    def verify(path, n, width, height, depth=8):
        fmt = 'yuv420p10le' if depth == 10 else 'yuv420p'
        size = n * width * height * 3 // 2 * (2 if depth == 10 else 1)
        with subprocess.Popen(ff + ['-i', path, '-pix_fmt', fmt, '-threads', '1',
                                    '-f', 'rawvideo', '-'], stdout=subprocess.PIPE) as ref:
            args = [exe, path]
            if sys.platform == "darwin" and height == 1080:
                args.append("--hd")
            elif avc_parallel or height == 2160:
                args.append("--parallel")
            result = subprocess.run(args, stdin=ref.stdout, stdout=subprocess.PIPE, text=True)
            ref.stdout.close()
            result.check_returncode()
            if ref.wait() or result.stdout.strip() != f'{n} {size}':
                raise RuntimeError(f'Taille ou nombre d’images incorrect pour {path.name}')
        report = dict(flux=path.name, sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                      images=n, octets_identiques=size)
        if with_vlc:
            report.update(compare_vlc(ff, path, lib, fmt, depth, n, size // n))
        print(json.dumps(report), flush=True)

    if sys.argv[5:] == ["--blocs"]:
        for codec, ext, tag, params in [
            (264, 'h264', 'intra', 'constrained-intra=1:8x8dct=1'),
            (264, 'h264', 'quatre', 'constrained-intra=1:8x8dct=0'),
            (264, 'h264', 'cavlc', 'constrained-intra=1:cabac=0'),
            (265, 'hevc', 'coeff', 'log-level=error:pools=2:frame-threads=1'),
        ]:
            for depth in (8, 10):
                pix = 'yuv420p10le' if depth == 10 else 'yuv420p'
                path = root / f'{codec}-{tag}-{depth}.{ext}'
                subprocess.run(ff + ['-f', 'lavfi', '-i', f'testsrc2=size=320x192:rate=25,format={pix}',
                                     '-frames:v', '48', '-threads', '1', '-an', '-c:v', f'libx{codec}',
                                     '-g', '16', '-bf', '3', f'-x{codec}-params', params, '-n', path], check=True)
                verify(path, 48, 320, 192, depth)
        sys.exit(0)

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
