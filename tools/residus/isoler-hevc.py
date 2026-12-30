"""Comparer le recadrage et CABAC avec le même compilateur M5, sans profil."""
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys

lab, streams, crc = map(Path, sys.argv[1:])
root = Path(__file__).resolve().parents[2]
src = root / 'codecs/hevc'
lab.mkdir()
for license_file in src.glob('LICENSE-*'):
    shutil.copy(license_file, lab)
shutil.copytree(src / 'src', lab / 'src')
cases = ('origine', 'cabac', 'recadrage', 'ensemble')
for name in cases:
    for module, tag in [('cabac.rs', 'cabac'), ('decoder.rs', 'recadrage')]:
        path = lab / 'src' / module
        if name in (tag, 'ensemble'):
            shutil.copyfile(src / 'src' / module, path)
        else:
            path.write_bytes(subprocess.check_output(
                ['git', 'show', '74b0a65:codecs/hevc/src/' + module], cwd=root))
    library = lab / ('lib' + name + '.rlib')
    rustc = ['rustc', '--edition=2024', '-O', '-Ctarget-cpu=apple-m5']
    subprocess.run(rustc + ['-Ccodegen-units=1', '--crate-name=rust_h265', '--crate-type=rlib',
                           lab / 'src/lib.rs', '-o', library], check=True)
    subprocess.run(rustc + [root / 'tools/residus/hevc.rs', '-L', f'dependency={crc.parent}',
                           '--extern', f'crc32fast={crc}', '--extern', f'rust_h265={library}',
                           '-o', lab / name], check=True)

env = dict(os.environ, SILLAGE_LAB_THREADS='1')
for height, expected in [(720, '3975daf9'), (1080, 'de6be7cb')]:
    stream = streams / f'265-{height}.hevc'
    for name in cases:
        out = subprocess.check_output([lab / name, stream, 'check'], env=env, text=True)
        if out.strip() != f'200 {expected}':
            raise ValueError((name, height, out))
    scores = {name: [] for name in cases}
    # Each group of four trials balances position and preceding variant.
    for i in range(12):
        for step in (0, 1, 3, 2):
            name = cases[(i + step) % 4]
            load = os.getloadavg()[0]
            with subprocess.Popen([lab / name, stream], env=env, stdout=subprocess.PIPE) as proc:
                output = proc.stdout.read()
                _, status, usage = os.wait4(proc.pid, 0)
                proc.returncode = os.waitstatus_to_exitcode(status)
            if proc.returncode or output != b'200 00000000\n':
                raise RuntimeError((name, height, proc.returncode))
            cpu = round(usage.ru_utime + usage.ru_stime, 6)
            scores[name].append(cpu)
            print(json.dumps(dict(height=height, variant=name, trial=i+1, cpu_s=cpu, frames=200,
                                  yuv_crc32=expected, load=round(load,2))), flush=True)
    for name in cases:
        print(height, name, statistics.median(scores[name]), file=sys.stderr, flush=True)
