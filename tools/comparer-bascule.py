"""Balayage des positions des PAT pour deux programmes."""
import json
from reference_ts import crc, decode, check, sweep, pixels, pts

results = {}
for src, dst, cut in [("multi.ts", "pat_switch.ts", 25), ("rampe.ts", "rampe-switch.ts", 27)]:
    first, second = [decode(src, i) for i in range(2)]
    if src == "rampe.ts":
        assert len(set(second)) == 100
    expected = first[:cut] + second[cut:]
    result = check(dst)
    video = result["video"]
    audio = result["audio"]
    assert video["frames"] == 100 and video["pts_crc32"] == pts
    rgb = crc(b"".join(bytes([x])*(pixels*3) for x in expected))
    assert video["rgb_crc32"] == rgb, (dst, rgb, video)
    assert audio == check(src)["audio"]
    assert result["transport"][0]["discarded_pes"] == 0
    results[dst] = {"images": 100, "premier_indice_HEVC": cut, "gris_par_image": expected,
                    "rgb_ffmpeg": rgb, "rgb_sillage": video["rgb_crc32"], "pts": pts,
                    "pcm_sillage": audio["crc32"], "transport": result["transport"][0],
                    "AVC_vers_HEVC": sweep(src, first, second, audio),
                    "HEVC_vers_AVC": sweep(src, second, first, audio, reverse=True)}
print(json.dumps(results, indent=2, ensure_ascii=False))
