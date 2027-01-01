use anyhow::Result;
use serde_json::Value;
use vibe_lib_core::{Media, micros};
use std::fs;
use std::path::Path;
use symphonia::core::formats::TrackType::{Audio, Video};

fn source(path: &str) -> Result<Media> {
    Media::new(Path::new(path), None)
}

fn images(media: &Media, start: i64) -> Result<Vec<(i64, usize, bool)>> {
    let mut frames = vec![];
    media.select(Video, None, start)?.unwrap().video(|frame| {
        frames.push((
            frame.pts,
            frame.width,
            frame.pixels.iter().all(|px| px & 0xe0e0e0 == 0xe0e0e0),
        ));
        Ok(true)
    })?;
    Ok(frames)
}

fn audio(media: &Media, start: i64) -> Result<(u64, Vec<i64>)> {
    let mut clicks = vec![];
    let mut n = 0;
    media
        .select(Audio, None, start)?
        .unwrap()
        .audio(|rate, block| {
            for sample in block {
                let at = micros(n, rate);
                if sample[0].abs() >= 0.25 && clicks.last().is_none_or(|&prev| at - prev > 100_000)
                {
                    clicks.push(at);
                }
                n += 1;
            }
            Ok(true)
        })?;
    Ok((n, clicks))
}

#[test]
fn forward_reverse_seek_keeps_pts_and_samples() -> Result<()> {
    let m = source("tests/media/minute.mp4")?;
    for (start, count, delay) in [
        (59_400_000, 15, 200_000),
        (345_000, 1491, 55_000),
        (59_560_000, 11, 40_000),
        (0, 1500, 400_000),
    ] {
        let v = images(&m, start)?;
        assert_eq!(v.len(), count);
        let (samples, sound) = audio(&m, start)?;
        assert_eq!(samples, 2646000 - vibe_lib_core::sample_at(start, 44100) as u64);
        assert_eq!(v.iter().find(|f| f.2).unwrap().0, delay);
        assert!((sound[0] - delay).abs() <= 23);
    }
    let delayed = source("tests/media/offset.mp4")?;
    let v = images(&delayed, 1_520_000)?;
    assert_eq!(v.iter().find(|v| v.2).unwrap().0, 80_000);
    assert_eq!(audio(&delayed, 1_520_000)?, (28_800, vec![200_000]));
    assert!(delayed.select(Video, None, 2_050_000)?.is_none());
    assert_eq!(audio(&delayed, 2_050_000)?.0, 3360);
    Ok(())
}

#[test]
fn seek_inside_gop_matches_continuous_color_decode() -> Result<()> {
    let m = source("tests/media/video.mp4")?;
    let mut full = vec![];
    m.select(Video, None, 0)?.unwrap().video(|f| {
        full.push(f);
        Ok(true)
    })?;
    for target in [900_000, 110_000, 834_166, 0] {
        let mut remaining = full.iter().filter(|f| f.pts >= target);
        m.select(Video, None, target)?.unwrap().video(|f| {
            let orig = remaining.next().unwrap();
            assert_eq!(orig.pts - target, f.pts);
            assert_eq!(orig.pixels, f.pixels);
            Ok(true)
        })?;
        assert!(remaining.next().is_none());
    }
    Ok(())
}

#[test]
fn ts_avc_hevc_timestamps_and_seeking() -> Result<()> {
    for name in ["tests/flux/avc.ts", "tests/flux/hevc.ts"] {
        let m = source(name)?;
        let info = m.probe_transport()?;
        assert_eq!(info["pcr_pid"], 256);
        assert!(m.select(Audio, Some(256), 0).is_err());
        assert!(m.select(Audio, Some(257), 0)?.is_some());
        assert!(m.select(Video, Some(256), 0)?.is_some());
        let frames = images(&m, 0)?;
        assert_eq!(frames.len(), 100, "{name}");
        let flashes = frames
            .iter()
            .filter(|f| f.2)
            .map(|f| f.0)
            .collect::<Vec<_>>();
        let (_, signals) = audio(&m, 0)?;
        assert_eq!(signals.len(), 2);
        assert_eq!(flashes.len(), 2);
        for (a, v) in signals.into_iter().zip(flashes) {
            assert!((v - a).abs() <= 25, "{name} audio={a} vidéo={v}");
        }
        let stats = m.report()?;
        let ts = &stats["transport"][0];
        assert_eq!(ts["pcr_count"], 52);
        assert_eq!(ts["pcr_us"], 3_920_000);
        assert_eq!(ts["wraps"], 0);
        let tail = images(&m, 3_210_000)?;
        let expected = frames
            .into_iter()
            .filter(|f| f.0 >= 3_210_000)
            .map(|f| (f.0 - 3_210_000, f.1, f.2))
            .collect::<Vec<_>>();
        assert_eq!(tail, expected);
    }
    Ok(())
}

#[test]
fn adaptive_ladder_and_ceiling() -> Result<()> {
    let p = Path::new("tests/flux/master.m3u8");
    let m = Media::new(p, None)?;
    let v = images(&m, 0)?;
    assert_eq!(v.len(), 100);
    for (i, f) in v.iter().enumerate() {
        assert_eq!(f.0, i as i64 * 40_000);
        assert_eq!(f.1, if i < 25 { 160 } else { 320 });
    }
    assert_eq!(audio(&m, 0)?, (192000, vec![400000, 3600000]));
    let r = m.report()?;
    assert_eq!(r["hls"]["decisions"].as_array().unwrap().len(), 4);
    assert_eq!(r["transport"].as_array().unwrap().len(), 4);
    let low = Media::new(p, Some(250_000))?;
    assert!(images(&low, 0)?.iter().all(|f| f.1 == 160));
    assert!(Media::new(p, Some(50_000)).is_err());
    Ok(())
}

#[test]
fn hls_direct_seek_avoids_earlier_segments() -> Result<()> {
    let list = source("tests/flux/low.m3u8")?;
    let v = images(&list, 3_440_000)?;
    assert_eq!(v.len(), 14);
    assert_eq!(v[4], (160_000, 160, true));
    let report = list.report()?;
    assert_eq!(report["hls"]["decisions"][0]["index"], 3);
    assert_eq!(report["hls"]["decisions"].as_array().unwrap().len(), 1);
    assert_eq!(audio(&list, 3_440_000)?, (26880, vec![160000]));
    assert!(list.select(Video, None, 4_000_000).is_err());
    Ok(())
}

fn ladder() -> Result<tempfile::TempDir> {
    let tmp = tempfile::tempdir()?;
    for file in fs::read_dir("tests/flux")? {
        let file = file?;
        fs::copy(file.path(), tmp.path().join(file.file_name()))?;
    }
    Ok(tmp)
}

#[test]
fn lost_variant_falls_back_without_hole() -> Result<()> {
    let tmp = ladder()?;
    fs::remove_file(tmp.path().join("high1.ts"))?;
    let session = Media::new(&tmp.path().join("master.m3u8"), None)?;
    let v = images(&session, 0)?;
    assert_eq!(v.len(), 100);
    assert_eq!(v[25], (1_000_000, 160, false));
    assert_eq!(session.report()?["hls"]["decisions"][1]["fallback"], true);
    Ok(())
}

#[test]
fn sliding_live_window_and_discontinuity() -> Result<()> {
    let tmp = ladder()?;
    let p = tmp.path().join("rolling.m3u8");
    let header = "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:";
    fs::write(
        &p,
        format!("{header}80\n#EXTINF:1,\nlow0.ts\n#EXTINF:1,\nlow1.ts\n"),
    )?;
    let mut m = Media::new(&p, None)?;
    m.follow_live()?;
    fs::write(
        &p,
        format!(
            "{header}81\n#EXTINF:1,\nlow1.ts\n#EXT-X-DISCONTINUITY\n#EXTINF:1,\nlow0.ts\n#EXT-X-ENDLIST\n"
        ),
    )?;
    let v = images(&m, 0)?;
    assert_eq!(v.len(), 75);
    assert_eq!(v[60], (2_400_000, 160, true));
    let report = m.report()?;
    assert_eq!(report["hls"]["decisions"][2]["discontinuity"], true);
    assert_eq!(report["hls"]["end_list"], true);
    Ok(())
}

#[test]
fn malformed_and_unsupported_streams_fail_cleanly() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let p = tmp.path().join("bad.m3u8");
    for extra in [
        "#EXT-X-KEY:METHOD=AES-128,URI=\"absent\"",
        "#EXT-X-MAP:URI=\"init.mp4\"",
        "#EXT-X-BYTERANGE:188@0",
    ] {
        fs::write(
            &p,
            format!(
                "#EXTM3U\n#EXT-X-TARGETDURATION:1\n{extra}\n#EXTINF:1,\n0.ts\n#EXT-X-ENDLIST\n"
            ),
        )?;
        assert!(Media::new(&p, None).is_err());
    }
    let f = tmp.path().join("broken.ts");
    let mut raw = fs::read("tests/flux/avc.ts")?;
    raw.truncate(raw.len() - 17);
    fs::write(&f, &raw)?;
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_vibe-lib"))
        .arg("check")
        .arg(f)
        .output()?;
    assert_eq!(output.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("panicked"));
    Ok(())
}

#[test]
fn command_line_position() -> Result<()> {
    let cmd = std::process::Command::new(env!("CARGO_BIN_EXE_vibe-lib"))
        .args(["check", "tests/media/avc.mp4", "--start-ms", "1545"])
        .output()?;
    assert!(cmd.status.success());
    let data: Value = serde_json::from_slice(&cmd.stdout)?;
    assert_eq!(data["audio"]["frames"], 21840);
    assert_eq!(data["video"]["first_white_us"], 55000);
    assert_eq!(data["audio"]["first_signal_us"], 55000);
    Ok(())
}

#[path = "support/timestamps.rs"]
mod timestamps;
use timestamps::shift_transport;

#[test]
fn explicit_pcr_reset_preserves_program_timeline() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let dst = dir.path().join("reset.ts");
    let mut raw = fs::read("tests/flux/avc.ts")?;
    let cut = raw
        .chunks_exact(188)
        .enumerate()
        .filter(|(_, p)| p[1] & 31 == 1 && p[2] == 0 && p[3] & 32 != 0 && p[5] & 0x50 == 0x50)
        .nth(2)
        .unwrap()
        .0
        * 188;
    // Le troisième GOP repart 2 secondes en arrière sur toutes les pistes.
    shift_transport(&mut raw[cut..], (1u64 << 33) - 2 * 90000);
    fs::write(&dst, &raw)?;
    assert!(images(&Media::new(&dst, None)?, 0).is_err());
    raw[cut + 5] |= 128;
    fs::write(&dst, &raw)?;
    let normal = source("tests/flux/avc.ts")?;
    let reset = Media::new(&dst, None)?;
    assert_eq!(images(&normal, 0)?, images(&reset, 0)?);
    assert_eq!(audio(&normal, 0)?, audio(&reset, 0)?);
    let r = reset.report()?;
    let ts = &r["transport"][0];
    assert_eq!(ts["discontinuities"], 1);
    assert_eq!(ts["wraps"], 0);
    assert_eq!(ts["max_gap_us"], 80_000);
    Ok(())
}

#[test]
fn transport_wrap_keeps_audio_and_reordered_video() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dst = tmp.path().join("wrap.ts");
    let mut raw = fs::read("tests/flux/avc.ts")?;
    let delta = (1u64 << 33) - 2 * 90000;
    shift_transport(&mut raw, delta);
    fs::write(&dst, raw)?;
    let normal = source("tests/flux/avc.ts")?;
    let wrapped = Media::new(&dst, None)?;
    assert_eq!(images(&normal, 0)?, images(&wrapped, 0)?);
    assert_eq!(audio(&normal, 0)?, audio(&wrapped, 0)?);
    assert_eq!(wrapped.report()?["transport"][0]["wraps"], 1);
    Ok(())
}

#[test]
fn continuity_loss_is_reported() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dst = tmp.path().join("gap.ts");
    let mut raw = fs::read("tests/flux/avc.ts")?;
    let packet = raw
        .chunks_exact_mut(188)
        .filter(|p| p[1] & 31 == 1 && p[2] == 0 && p[3] & 16 != 0)
        .nth(10)
        .unwrap();
    packet[3] ^= 2;
    fs::write(&dst, raw)?;
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_vibe-lib"))
        .arg("check")
        .arg(dst)
        .output()?;
    assert_eq!(result.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&result.stderr).contains("panicked"));
    Ok(())
}

#[test]
fn local_playlist_cannot_escape_its_directory() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let folder = tmp.path().join("list");
    fs::create_dir(&folder)?;
    fs::copy("tests/flux/low0.ts", tmp.path().join("outside.ts"))?;
    let p = folder.join("bad.m3u8");
    fs::write(
        &p,
        "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\n../outside.ts\n#EXT-X-ENDLIST\n",
    )?;
    assert!(Media::new(&p, None)?.probe_transport().is_err());
    Ok(())
}

#[test]
fn repeated_ts_seek_uses_index_and_reproduces_cold_seek() -> Result<()> {
    for name in ["tests/flux/avc.ts", "tests/flux/hevc.ts"] {
        let session = source(name)?;
        let reference = images(&session, 0)?;
        let full = session.report()?["transport"][0]["packets"]
            .as_u64()
            .unwrap();
        for at in [3_231_000, 1_755_000, 3_123_456] {
            let video = images(&session, at)?;
            let audio_result = audio(&session, at)?;
            let stats = &session.report()?["transport"][0];
            assert!(stats["start_byte"].as_u64().unwrap() > 188);
            assert!(stats["packets"].as_u64().unwrap() < full);
            assert_eq!(video, images(&source(name)?, at)?);
            assert_eq!(
                video,
                reference
                    .iter()
                    .filter(|x| x.0 >= at)
                    .map(|x| (x.0 - at, x.1, x.2))
                    .collect::<Vec<_>>()
            );
            assert_eq!(audio_result, audio(&source(name)?, at)?);
        }
    }
    Ok(())
}

#[test]
fn transport_refuses_scrambled_or_incomplete_pes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let dst = dir.path().join("bad.ts");
    for failure in ["TEI", "scrambled", "length", "no_pcr"] {
        let mut raw = fs::read("tests/flux/avc.ts")?;
        let first = &mut raw[188 * 3..188 * 4];
        match failure {
            "TEI" => first[1] |= 0x80,
            "scrambled" => first[3] |= 0x80,
            "length" => {
                let p = raw
                    .chunks_exact_mut(188)
                    .find(|p| p[1] & 31 == 1 && p[2] == 1 && p[1] & 64 != 0)
                    .unwrap();
                let start = 5 + p[4] as usize;
                p[start + 5] ^= 2;
            }
            _ => {
                first[5] &= !0x10;
                first[6..12].fill(0xff);
            }
        }
        fs::write(&dst, raw)?;
        assert!(
            Media::new(&dst, None)?.probe_transport().is_err(),
            "{failure}"
        );
    }
    Ok(())
}

#[test]
fn live_window_gap_fails_instead_of_skipping_a_segment() -> Result<()> {
    let tmp = ladder()?;
    let path = tmp.path().join("rolling.m3u8");
    let list = |seq| {
        format!(
            "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:{seq}\n#EXTINF:1,\nlow0.ts\n"
        )
    };
    fs::write(&path, list(80))?;
    let mut m = Media::new(&path, None)?;
    m.follow_live()?;
    fs::write(&path, list(82))?;
    let error = images(&m, 0).unwrap_err();
    assert!(error.to_string().contains("segments manquants"));
    Ok(())
}

#[test]
fn reordered_gops_match_independent_pixels_and_seek_dates() -> Result<()> {
    // Référence obtenue par décodage logiciel indépendant en YUV puis BT.601 entier.
    for (name, expected) in [
        ("tests/media/b264.mp4", 0xbe082fbe),
        ("tests/media/b265.mp4", 0xd5b75e5b),
    ] {
        let media = source(name)?;
        let mut full = vec![];
        let mut hash = crc32fast::Hasher::new();
        media.select(Video, None, 0)?.unwrap().video(|frame| {
            assert_eq!(frame.pts, full.len() as i64 * 40_000);
            for p in &frame.pixels {
                hash.update(&p.to_be_bytes()[1..]);
            }
            full.push(frame);
            Ok(true)
        })?;
        assert_eq!(full.len(), 50);
        assert_eq!(hash.finalize(), expected);
        for at in [1, 439_999, 480_000, 480_001, 917_200, 1_520_000, 1_960_000] {
            let mut reference = full.iter().filter(|p| p.pts >= at);
            media.select(Video, None, at)?.unwrap().video(|frame| {
                let orig = reference.next().unwrap();
                assert_eq!(frame.pts, orig.pts - at, "{name} à {at}");
                assert!(
                    frame.pixels == orig.pixels,
                    "{name} à {at} image {}",
                    orig.pts
                );
                Ok(true)
            })?;
            assert!(reference.next().is_none(), "{name} à {at}");
        }
    }
    Ok(())
}
