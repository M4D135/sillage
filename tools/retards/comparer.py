"""Contrôle logiciel indépendant de la cadence, aligné sur les sorties FFmpeg."""
import os
import subprocess
import tempfile


def compare_vlc(ff, path, lib, fmt, depth, n, size):
    env = dict(os.environ, VLC_PLUGIN_PATH=f"{lib}/qualite:{lib}/all")
    source = path.parent.parent/"video"/(path.stem + ".mp4")
    if not source.exists():
        source = path
    command = ff + ["-i", path, "-pix_fmt", fmt, "-threads", "1", "-f", "rawvideo", "-"]
    with tempfile.TemporaryFile() as logs, \
         subprocess.Popen([lib/"decoder", source.resolve(), str(depth)], env=env,
                          stdout=subprocess.PIPE, stderr=logs) as vlc, \
         subprocess.Popen(command, stdout=subprocess.PIPE) as ref:
        count = identical = 0
        for _ in range(n):
            a = ref.stdout.read(size)
            if len(a) != size:
                raise RuntimeError("Référence incomplète")
            b = vlc.stdout.read(size)
            if b and len(b) != size:
                raise RuntimeError("Image VLC tronquée")
            count += int(bool(b))
            identical += int(a == b)
        if ref.stdout.read(1) or vlc.stdout.read(1) or ref.wait() or vlc.wait():
            raise RuntimeError(f"Flux inattendu {path.name}")
        logs.seek(0)
        data = logs.read()
        if b'using video decoder module "avcodec"' not in data or b'using video decoder module "videotoolbox"' in data:
            raise RuntimeError(f"Décodeur logiciel non confirmé pour {path.name}")
    return dict(vlc_source=source.name, vlc_images=count, identiques=identical)
