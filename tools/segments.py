"""Générer le corpus sans capturer de contenu externe."""
import argparse
import subprocess
from pathlib import Path

args = argparse.ArgumentParser(description=__doc__)
args.add_argument("ffmpeg", type=Path)
args.add_argument("destination", type=Path)
opt = args.parse_args()
root = opt.destination.resolve()
root.mkdir(parents=True, exist_ok=True)
ffmpeg = opt.ffmpeg.resolve()
video = "color=black:s=320x192:r=25:d=6,drawbox=color=white:t=fill:enable='eq(n,10)+eq(n,135)'"
audio = r"aevalsrc=0.75*(between(t\,0.4\,0.402)+between(t\,5.4\,5.402)):s=48000:d=6"
source = ["-f","lavfi","-i",video,"-f","lavfi","-i",audio]
enc = ["-c:v","libx264","-threads","1","-g","25","-flags","+cgop","-sc_threshold","0","-bf","2",
       "-c:a","aac","-b:a","64k"]

def run(*opts):
    subprocess.run([ffmpeg,"-nostdin","-v","error","-n",*opts],cwd=root,check=True)

run(*source,*enc,"-movflags","+frag_keyframe+default_base_moof+delay_moov","fragment.mp4")
run(*source,*enc,"-movflags","+frag_keyframe+default_base_moof+empty_moov","empty.mp4")
run(*source,*enc,"-f","hls","-hls_time","1","-hls_playlist_type","vod","-hls_segment_type","fmp4",
    "-hls_flags","independent_segments","video.m3u8")
run(*source,"-map","0:v","-map","0:v","-map","1:a",*enc,
    "-filter:v:0","scale=160:96","-b:v:0","160k","-b:v:1","500k",
    "-f","dash","-seg_duration","1","-use_timeline","1","-use_template","1",
    "-adaptation_sets","id=0,streams=v id=1,streams=a","video.mpd")
run("-i",str(Path("tests/flux/avc.ts").resolve()),"-i",str(Path("tests/flux/hevc.ts").resolve()),
    "-map","0:v","-map","0:a","-map","1:v","-map","1:a","-c","copy",
    "-program","program_num=101:st=0:st=1","-program","program_num=202:st=2:st=3",
    "-f","mpegts","multi.ts")
run(*source,"-c:v","libx265","-threads","1","-x265-params",
    "pools=none:log-level=error:frame-threads=1:keyint=25:scenecut=0:bframes=2:open-gop=0:info=0",
    "-tag:v","hvc1","-c:a","aac","-b:a","64k","-movflags","+frag_keyframe+default_base_moof+delay_moov","hevc.mp4")
run(*source,*enc,"-movflags","+cmaf+delay_moov","cmaf.mp4")
