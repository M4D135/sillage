"""Clip muet de Vibe Player Lite. Recréation facultative avec FFmpeg et librsvg."""
import math
import subprocess
import tempfile
from pathlib import Path


def scene(t):
    sin = math.sin
    x = 68 + t * 38
    y = 282 + 2.5 * sin(2.4 * t)
    parts = ['''<svg xmlns="http://www.w3.org/2000/svg" width="640" height="360">
<defs>
<linearGradient id="sky" x2="0" y2="1">
 <stop stop-color="#6e79ce"/><stop offset=".52" stop-color="#ffc995"/><stop offset="1" stop-color="#ff9072"/>
</linearGradient>
<linearGradient id="sea" x2="0" y2="1">
 <stop stop-color="#799ed0"/><stop offset=".6" stop-color="#235c89"/><stop offset="1" stop-color="#103350"/>
</linearGradient>
</defs>
<rect width="640" height="360" fill="url(#sky)"/>
<circle cx="430" cy="151" r="52" fill="#fff3bb"/>
<path fill="#a087b0" d="M0 124l80 20 57-21 94 51 84-23 84 41 56-10 110-53 75 7v100H0Z"/>
<path fill="#66669b" d="M0 125l96 38 31-4 93 41 36-6 68 18 98-5 75-29 36 2 107-57v120H0Z"/>
<path fill="#35487b" d="M0 146l32 12 50 42 100 19 245 5 54-22 75-16 84-44v89H0Z"/>
<rect y="224" width="640" height="136" fill="url(#sea)"/>''']
    for i in range(3):
        a = 125 + 51*i + 16*t
        b = 91 + i*11 + 12*sin(0.65*t + i)
        r = 6*sin(3*t+i)
        parts.append(f'<path d="M{a:.1f} {b:.1f}q6 0 9 {r:.1f}q3 {-r:.1f} 9 {-r:.1f}" '
                     'fill="none" stroke="#483e6d" stroke-width="1.8"/>')
    for i in range(22):
        a = 420 + 17*sin(i*7+t)
        length = 58-2*i + 12*sin(i+t*2)
        parts.append(f'<rect x="{a-length/2:.1f}" y="{226+i*4}" width="{length:.1f}" height="2" '
                     'rx="1" fill="#ffdb9a" opacity=".65"/>')
    parts.append(f'''<g transform="translate({x:.1f} {y:.1f})">
<ellipse cy="5" rx="46" ry="3" fill="#123a5d" opacity=".75"/>
<g transform="rotate({sin(t*2.4)*2:.1f})">
<path d="M-1 -124V-7" stroke="#233259" stroke-width="2.5"/>
<path fill="#fff5dc" d="M-6 -117Q-64 -48 -45 -19H-6Z"/>
<path fill="#fc705c" d="M3 -101Q51 -47 47 -19H3Z"/>
<path fill="#ffe2b0" d="M-6 -124l-23 6 23 5Z"/>
<path fill="#263154" d="M-48 -13H55L33 0H-37Z"/>
<path fill="#fff7db" d="M-48 -14H55L48 -10H-45Z"/>
</g></g>''')
    for i in range(28):
        a = ((173*i - t*6) % 755)-60
        b = 233 + (i*37) % 126 + 1.8*sin(t*2 + i)
        parts.append(f'<path d="M{a:.1f} {b:.1f}h{12+(i*29)%45}" stroke="#c1eef0" opacity=".5" stroke-width="1.6"/>')
    return ''.join(parts) + '</svg>'


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        for i in range(300):
            (Path(tmp) / f"{i:03}.svg").write_text(scene(i / 25), encoding="utf-8")
        subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-n", "-framerate", "25", "-i", f"{tmp}/%03d.svg",
                        "-c:v", "libx264", "-threads", "3", "-pix_fmt", "yuv420p", "-crf", "21",
                        "-movflags", "+faststart", "traversee.mp4"], check=True)
