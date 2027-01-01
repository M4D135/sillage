use anyhow::{Result, ensure};
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn run(args: &[&str]) -> Result<Value> {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe-lib"))
        .args(args)
        .output()?;
    assert!(
        matches!(out.status.code(), Some(0 | 1))
            && !String::from_utf8_lossy(&out.stderr).contains("panicked"),
        "Panique"
    );
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(serde_json::from_slice(&out.stdout)?)
}

const MULTI: &str = "tests/segments/multi.ts";
#[test]
fn programs_isolate_clocks_and_codecs() -> Result<()> {
    let catalog = run(&["probe", MULTI])?;
    assert_eq!(catalog["programs"].as_array().unwrap().len(), 2);
    assert_eq!(catalog["program"], 101);
    for (number, pid, name) in [
        ("101", 256, "tests/flux/avc.ts"),
        ("202", 258, "tests/flux/hevc.ts"),
    ] {
        let v = run(&["check", MULTI, "--program", number])?;
        let original = run(&["check", name])?;
        assert_eq!(v["transport"][0]["pcr_pid"], pid);
        assert_eq!(v["video"], original["video"]);
        assert_eq!(v["audio"], original["audio"]);
    }
    assert!(run(&["check", MULTI, "--program", "303"]).is_err());
    assert!(run(&["check", MULTI, "--program", "202", "--audio", "257"]).is_err());
    Ok(())
}

fn damaged(pid: u16, op: &str, path: &Path) -> Result<()> {
    let mut b = fs::read(MULTI)?;
    let index = b
        .chunks_exact(188)
        .enumerate()
        .filter(|(_, p)| u16::from_be_bytes([p[1] & 31, p[2]]) == pid && p[3] & 16 != 0)
        .nth(if pid.is_multiple_of(2) { 17 } else { 8 })
        .unwrap()
        .0
        * 188;
    match op {
        "tei" => b[index + 1] |= 128,
        "dup" => {
            let data = b[index..index + 188].to_vec();
            b.splice(index..index, data);
        }
        _ => {
            b.drain(index..index + 188);
        }
    }
    fs::write(path, b)?;
    Ok(())
}

#[test]
fn recovery_waits_for_clean_unit_and_keeps_other_program() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dst = tmp.path().join("drop.ts");
    let path = dst.to_str().unwrap();
    let normal = run(&["check", MULTI])?;
    for (pid, op) in [(256, "drop"), (257, "drop"), (256, "tei"), (256, "dup")] {
        damaged(pid, op, &dst)?;
        assert!(run(&["check", path]).is_err());
        let v = run(&["check", path, "--recover"])?;
        let ts = &v["transport"][0];
        let key = match op {
            "tei" => "damaged_packets",
            "dup" => "duplicates",
            _ => "continuity_gaps",
        };
        assert_eq!(ts[key], 1);
        assert_eq!(ts["resumed"], i32::from(op != "dup"));
        assert_eq!(v["video"]["last_us"], normal["video"]["last_us"]);
        assert_eq!(v["audio"]["frames"], normal["audio"]["frames"]);
        if op == "dup" || pid == 257 {
            assert_eq!(v["video"], normal["video"]);
        } else {
            assert!(v["video"]["frames"].as_u64().unwrap() < 100);
        }
        let other = run(&["check", path, "--program", "202"])?;
        assert_eq!(other["video"]["frames"], 100);
        assert_eq!(other["transport"][0]["continuity_gaps"], 0);
    }
    Ok(())
}

const FILE: &str = "tests/segments/fragment.mp4";
const HLS: &str = "tests/segments/video.m3u8";
const MPD: &str = "tests/segments/video.mpd";

#[test]
fn fragmented_edit_lists_and_empty_moov() -> Result<()> {
    let normal = run(&["check", FILE])?;
    assert_eq!(normal["fragmented"]["fragments"], 6);
    let empty = run(&["check", "tests/segments/empty.mp4"])?;
    for (v, t) in [(&normal, 400000), (&empty, 480000)] {
        assert_eq!(v["audio"]["first_signal_us"], t);
        assert_eq!(v["video"]["first_white_us"], t);
        assert_eq!(v["video"]["frames"], 150);
    }
    assert_eq!(normal["video"]["rgb_crc32"], empty["video"]["rgb_crc32"]);
    Ok(())
}

#[test]
fn hls_map_and_dash_match_file_timing_and_sound() -> Result<()> {
    let file = run(&["check", FILE])?;
    for name in [HLS, MPD] {
        let v = run(&["check", name])?;
        assert_eq!(v["audio"], file["audio"]);
        assert_eq!(v["video"]["pts_crc32"], file["video"]["pts_crc32"]);
        assert_eq!(v["video"]["first_white_us"], 400000);
        if name == HLS {
            assert_eq!(v["video"], file["video"]);
        }
        for group in v["groups"].as_array().unwrap() {
            assert_eq!(group["duration_us"], 6000000);
        }
    }
    Ok(())
}

#[test]
fn fragmented_seek_lands_on_second_pulse() -> Result<()> {
    for name in [FILE, HLS, MPD] {
        let v = run(&["check", name, "--start-ms", "5145"])?;
        assert_eq!(v["audio"]["frames"], 41040);
        assert_eq!(v["video"]["frames"], 21);
        assert_eq!(v["video"]["first_white_us"], 255000);
        assert_eq!(v["audio"]["first_signal_us"], 255000);
        if name == MPD {
            assert_eq!(v["groups"][0]["decisions"][0]["index"], 5);
        }
    }
    Ok(())
}

fn ladder() -> Result<tempfile::TempDir> {
    let d = tempfile::tempdir()?;
    for item in fs::read_dir("tests/segments")? {
        let item = item?;
        fs::copy(item.path(), d.path().join(item.file_name()))?;
    }
    Ok(d)
}

#[test]
fn dash_changes_video_rate_and_falls_back() -> Result<()> {
    let v = run(&["check", MPD])?;
    let decisions = &v["groups"][0]["decisions"];
    assert_eq!(decisions[0]["variant_bps"], 160000);
    assert_eq!(decisions[1]["variant_bps"], 500000);
    let low = run(&["check", MPD, "--max-kbps", "200"])?;
    assert_eq!(low["video"]["size"][0], 160);
    assert_eq!(v["video"]["size"][0], 320);
    let tmp = ladder()?;
    fs::remove_file(tmp.path().join("chunk-stream1-00002.m4s"))?;
    let v = run(&["check", tmp.path().join("video.mpd").to_str().unwrap()])?;
    assert_eq!(v["groups"][0]["decisions"][1]["fallback"], true);
    assert_eq!(v["video"]["frames"], 150);
    Ok(())
}

fn dynamic(number: u64, t: u64, repeat: i32, kind: &str) -> String {
    format!(
        r#"<MPD type="{kind}"><Period><AdaptationSet mimeType="video/mp4">
        <SegmentTemplate timescale="12800" startNumber="{number}" initialization="init-stream$RepresentationID$.m4s" media="chunk-stream$RepresentationID$-$Number%05d$.m4s">
        <SegmentTimeline><S t="{t}" d="12800" r="{repeat}"/></SegmentTimeline></SegmentTemplate>
        <Representation id="0" bandwidth="160000"/></AdaptationSet></Period></MPD>"#
    )
}

#[test]
fn dynamic_dash_follows_sliding_manifest() -> Result<()> {
    use symphonia::core::formats::TrackType::Video;
    let tmp = ladder()?;
    let path = tmp.path().join("live.mpd");
    fs::write(&path, dynamic(1, 0, 1, "dynamic"))?;
    let mut m = vibe_lib_core::Media::new(&path, None)?;
    m.follow_live()?;
    fs::write(&path, dynamic(2, 12800, 4, "static"))?;
    let mut frames = 0;
    m.select(Video, None, 0)?.unwrap().video(|f| {
        assert_eq!(f.pts, frames * 40000);
        frames += 1;
        Ok(true)
    })?;
    assert_eq!(frames, 150);
    assert_eq!(m.report()?["groups"][0]["end_list"], true);
    Ok(())
}

#[test]
fn dash_time_template_inheritance_and_repeats() -> Result<()> {
    let tmp = ladder()?;
    let path = tmp.path().join("time.mpd");
    for i in 0..6 {
        fs::copy(
            tmp.path().join(format!("chunk-stream0-{:05}.m4s", i + 1)),
            tmp.path().join(format!("v{}.m4s", i * 12800)),
        )?;
    }
    let xml = dynamic(1, 0, -1, "static")
        .replace("<Period>", r#"<Period duration="PT6S">"#)
        .replace("chunk-stream$RepresentationID$-$Number%05d$", "v$Time$");
    fs::write(&path, &xml)?;
    assert_eq!(
        run(&["check", path.to_str().unwrap()])?["video"]["frames"],
        150
    );
    let constant = xml
        .replace(
            "<SegmentTimeline><S t=\"0\" d=\"12800\" r=\"-1\"/></SegmentTimeline>",
            "",
        )
        .replace("timescale=", "duration=\"12800\" timescale=");
    fs::write(&path, constant)?;
    assert_eq!(
        run(&["check", path.to_str().unwrap()])?["video"]["frames"],
        150
    );
    Ok(())
}

#[test]
fn invalid_fragment_offsets_and_manifests_are_rejected() -> Result<()> {
    let tmp = ladder()?;
    let p = tmp.path().join("bad.mp4");
    let raw = fs::read(FILE)?;
    for (tag, offset, val) in [
        (b"trun", 12, u32::MAX),
        (b"trun", 8, u32::MAX),
        (b"tfhd", 8, 99),
        (b"tfdt", 4, 0x02000000),
    ] {
        let mut b = raw.clone();
        let pos = b.windows(4).position(|s| s == tag).unwrap() + offset;
        b[pos..pos + 4].copy_from_slice(&val.to_be_bytes());
        fs::write(&p, b)?;
        assert!(vibe_lib_core::Media::new(&p, None).is_err());
    }
    let path = tmp.path().join("bad.mpd");
    for xml in [
        dynamic(1, 0, 100001, "static"),
        dynamic(1, 0, 1, "static").replace("<Period>", "<Period><ContentProtection/>"),
        dynamic(1, 0, 1, "static").replace("init-stream", "../init-stream"),
        dynamic(1, 0, 1, "static").replace("12800", "0"),
        dynamic(1, 0, 1, "static").replace("%05d", "%099d"),
    ] {
        fs::write(&path, xml)?;
        assert!(vibe_lib_core::Media::new(&path, None).is_err());
    }
    Ok(())
}

#[test]
fn switch_program_keeps_time_and_resets_decoders() -> Result<()> {
    use symphonia::core::formats::TrackType::Video;
    let mut m = vibe_lib_core::Media::new(Path::new(MULTI), None)?;
    for (number, at) in [(101, 0), (202, 1456000), (101, 3084000), (202, 350000)] {
        m.change_program(number)?;
        let input = m.select(Video, None, at)?.unwrap();
        assert_eq!(input.programs(), Some((number, vec![101, 202])));
        let mut first = None;
        input.video(|f| {
            first = Some(f.pts);
            Ok(false)
        })?;
        assert_eq!(first, Some((21334 - at).rem_euclid(40000)));
    }
    Ok(())
}

#[test]
fn gap_recovery_hls_ts_and_fragmented() -> Result<()> {
    for (folder, list, drop, remaining, last) in [
        ("flux", "low.m3u8", "low1.ts", 75, 3960000),
        ("segments", "video.m3u8", "video1.m4s", 125, 5960000),
    ] {
        let tmp = tempfile::tempdir()?;
        for entry in fs::read_dir(Path::new("tests").join(folder))? {
            let file = entry?;
            if file.file_name() != drop {
                fs::copy(file.path(), tmp.path().join(file.file_name()))?;
            }
        }
        let path = tmp.path().join(list);
        let name = path.to_str().unwrap();
        assert!(run(&["check", name]).is_err());
        let v = run(&["check", name, "--recover"])?;
        assert_eq!(v["video"]["frames"], remaining);
        assert_eq!(v["video"]["last_us"], last);
        assert_eq!(v["audio"]["duration_us"], last + 40000);
        let group = if folder == "flux" {
            &v["hls"]
        } else {
            &v["groups"][0]
        };
        assert_eq!(group["skipped_segments"], serde_json::json!([1]));
    }
    Ok(())
}

#[test]
fn missing_dash_video_segment_preserves_audio_and_clock() -> Result<()> {
    let tmp = ladder()?;
    for level in 0..2 {
        fs::remove_file(tmp.path().join(format!("chunk-stream{level}-00003.m4s")))?;
    }
    let v = run(&[
        "check",
        tmp.path().join("video.mpd").to_str().unwrap(),
        "--recover",
    ])?;
    assert_eq!(v["video"]["frames"], 125);
    assert_eq!(v["video"]["last_us"], 5960000);
    assert_eq!(v["groups"][0]["skipped_segments"], serde_json::json!([2]));
    assert_eq!(v["audio"], run(&["check", FILE])?["audio"]);
    Ok(())
}

#[test]
fn segment_list_and_base_url() -> Result<()> {
    let tmp = ladder()?;
    let path = tmp.path().join("explicit.mpd");
    let mut xml=r#"<MPD><BaseURL>./</BaseURL><Period><AdaptationSet mimeType="video/mp4"><Representation id="0" bandwidth="160000"><SegmentList timescale="25" duration="25"><Initialization sourceURL="init-stream0.m4s"/>"#.to_string();
    for i in 1..=6 {
        xml.push_str(&format!(
            r#"<SegmentURL media="chunk-stream0-{i:05}.m4s"/>"#
        ));
    }
    xml.push_str("</SegmentList></Representation></AdaptationSet></Period></MPD>");
    fs::write(&path, xml)?;
    assert_eq!(
        run(&["check", path.to_str().unwrap()])?["video"]["frames"],
        150
    );
    Ok(())
}

#[test]
fn cmaf_signed_offsets_and_hevc_fragments() -> Result<()> {
    for file in ["tests/segments/cmaf.mp4", "tests/segments/hevc.mp4"] {
        for target in ["0", "1070", "3300", "5195"] {
            let v = run(&["check", file, "--start-ms", target])?;
            let reference = run(&["check", FILE, "--start-ms", target])?;
            assert_eq!(v["audio"], reference["audio"]);
            assert_eq!(v["video"], reference["video"]);
        }
    }
    Ok(())
}

#[test]
fn byte_resync_uses_repeated_sync_and_recovers_video() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dst = tmp.path().join("partial.ts");
    let path = dst.to_str().unwrap();
    let mut b = fs::read(MULTI)?;
    let index = b
        .chunks_exact(188)
        .enumerate()
        .filter(|(_, p)| u16::from_be_bytes([p[1] & 31, p[2]]) == 256 && p[3] & 16 != 0)
        .nth(17)
        .unwrap()
        .0
        * 188;
    b.drain(index + 42..index + 59);
    fs::write(&dst, b)?;
    assert!(run(&["check", path]).is_err());
    let v = run(&["check", path, "--recover"])?;
    assert_eq!(v["transport"][0]["unaligned_bytes"], 171);
    assert_eq!(v["transport"][0]["resumed"], 1);
    assert_eq!(v["video"]["last_us"], 3981334);
    let mut b = vec![0, 255, 1, 2, 3];
    b.extend(fs::read(MULTI)?);
    fs::write(&dst, b)?;
    let v = run(&["check", path, "--recover"])?;
    assert_eq!(v["transport"][0]["unaligned_bytes"], 5);
    assert_eq!(v["video"]["frames"], 100);
    Ok(())
}

#[test]
fn markers_on_reference_corpus() -> Result<()> {
    use symphonia::core::formats::TrackType::{Audio, Video};
    for (name, program) in [
        (MULTI, Some(101)),
        (MULTI, Some(202)),
        (FILE, None),
        ("tests/segments/empty.mp4", None),
        ("tests/segments/hevc.mp4", None),
        ("tests/segments/cmaf.mp4", None),
        (HLS, None),
        (MPD, None),
    ] {
        let m = vibe_lib_core::Media::new(Path::new(name), None)?.with_transport(program, false)?;
        let mut images = 0;
        let mut flashes = vec![];
        m.select(Video, None, 0)?.unwrap().video(|frame| {
            if frame.pixels.iter().all(|p| p & 0xe0e0e0 == 0xe0e0e0) {
                flashes.push(frame.pts);
            }
            images += 1;
            Ok(true)
        })?;
        let mut clicks = vec![];
        let mut samples = 0;
        m.select(Audio, None, 0)?.unwrap().audio(|hz, block| {
            for frame in block {
                let t = vibe_lib_core::micros(samples, hz);
                if frame[0].abs() >= 0.25 && clicks.last().is_none_or(|&before| t - before > 100000)
                {
                    clicks.push(t);
                }
                samples += 1;
            }
            Ok(true)
        })?;
        assert_eq!(images, if program.is_some() { 100 } else { 150 });
        assert_eq!((clicks.len(), flashes.len()), (2, 2), "{name}");
        for (f, c) in flashes.iter().zip(clicks) {
            assert!((f - c).abs() <= 25, "{name} flash={f} clic={c}");
        }
    }
    Ok(())
}

const DOUBLE: &str = "tests/segments/double.mpd";

#[test]
fn dash_periods_clip_aac_and_seek_by_presentation_time() -> Result<()> {
    use symphonia::core::formats::TrackType::*;
    let media = vibe_lib_core::Media::new(Path::new(DOUBLE), None)?;
    let mut pulses = Vec::new();
    let mut frames = 0;
    let input = media.select(Video, None, 0)?.unwrap();
    assert_eq!(input.duration_us, Some(12_000_000));
    input.video(|f| {
        assert_eq!(f.width, if frames < 150 { 160 } else { 320 });
        assert_eq!(f.pts, frames * 40_000);
        if f.pixels[(f.height / 2) * f.width + f.width / 2] & 255 > 220
            && pulses.last().is_none_or(|t| f.pts - t > 500_000)
        {
            pulses.push(f.pts);
        }
        frames += 1;
        Ok(true)
    })?;
    assert_eq!(frames, 300);
    assert_eq!(pulses, [400000, 5400000, 6400000, 11400000]);
    let mut pcm = Vec::new();
    media.select(Audio, None, 0)?.unwrap().audio(|hz, s| {
        assert_eq!(hz, 48000);
        pcm.extend_from_slice(s);
        Ok(true)
    })?;
    assert_eq!(pcm.len(), 576000);
    assert!(pcm[..288000] == pcm[288000..]);
    for at in [5985, 6000, 6097, 11145] {
        let r = run(&["check", DOUBLE, "--start-ms", &at.to_string()])?;
        assert_eq!(r["audio"]["frames"], (12000 - at) * 48);
        assert_eq!(r["video"]["frames"], (12000 - at) / 40);
        let flash = if at > 6400 { 11400 } else { 6400 };
        assert_eq!(r["video"]["first_white_us"], (flash - at) * 1000);
        assert_eq!(r["audio"]["first_signal_us"], (flash - at) * 1000);
        if at >= 6000 {
            assert_eq!(r["groups"][0]["decisions"], serde_json::json!([]));
        }
    }
    Ok(())
}

#[test]
fn dash_periods_infer_starts_and_reject_gaps() -> Result<()> {
    let dir = ladder()?;
    let dst = dir.path().join("test.mpd");
    let xml = fs::read_to_string(DOUBLE)?.replace("start=\"PT0.0S\"", "duration=\"PT6S\"");
    let path = dst.to_str().unwrap();
    fs::write(&dst, xml.replace("start=\"PT6S\"", ""))?;
    assert_eq!(run(&["check", path])?["video"]["frames"], 300);
    for bad in ["PT5S", "PT7S"] {
        fs::write(
            &dst,
            xml.replace("start=\"PT6S\"", &format!("start=\"{bad}\"")),
        )?;
        assert!(run(&["check", path]).is_err());
    }
    Ok(())
}

// Réécrire uniquement les PMT avec le constructeur de la bibliothèque TS
// (qui actualise le CRC) et les PID des paquets du programme 101.
fn moved_pids(change_version: bool, remap: bool) -> Result<Vec<u8>> {
    use mpeg2ts::ts::*;
    let mut bytes = fs::read(MULTI)?;
    let third = bytes
        .chunks_exact(188)
        .enumerate()
        .filter(|(_, t)| t[1] & 31 == 1 && t[2] == 0 && t[3] & 32 != 0 && t[5] & 0x50 == 0x50)
        .nth(2)
        .unwrap()
        .0;
    let original = bytes.clone();
    let mut reader = TsPacketReader::new(&original[..]);
    for (index, t) in bytes.chunks_exact_mut(188).enumerate() {
        let mut packet = reader.read_ts_packet()?.unwrap();
        let pid = u16::from_be_bytes([t[1] & 31, t[2]]);
        let changed = index >= third - 2;
        if pid == 4096 {
            let Some(TsPayload::Pmt(pmt)) = &mut packet.payload else {
                panic!()
            };
            pmt.version_number =
                VersionNumber::from_u8(if changed && change_version { 0 } else { 31 })?;
            if changed && remap {
                pmt.pcr_pid = Some(Pid::new(300)?);
                for es in &mut pmt.es_info {
                    es.elementary_pid = Pid::new(es.elementary_pid.as_u16() + 44)?;
                }
            }
            TsPacketWriter::new(t).write_ts_packet(&packet)?;
        } else if changed && remap && (256..=257).contains(&pid) {
            t[2] += 44;
        }
    }
    Ok(bytes)
}
#[test]
fn pmt_rollover_remaps_pids_and_pcr_without_crossing_programs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let dst = dir.path().join("switch.ts");
    let path = dst.to_str().unwrap();
    let reference = run(&["check", MULTI])?;
    for remap in [false, true] {
        fs::write(&dst, moved_pids(true, remap)?)?;
        let r = run(&["check", path, "--video", "256", "--audio", "257"])?;
        let stats = &r["transport"][0];
        assert_eq!(stats["pmt_changes"], 1);
        assert_eq!(stats["pmt_version"], 0);
        assert_eq!(stats["pid_changes"], if remap { 2 } else { 0 });
        assert_eq!(stats["pcr_pid_changes"], u32::from(remap));
        assert_eq!(stats["pcr_count"], reference["transport"][0]["pcr_count"]);
        for k in ["video", "audio"] {
            assert_eq!(r[k], reference[k]);
        }
        let other = run(&["check", path, "--program", "202"])?;
        assert_eq!(other["transport"][0]["pmt_changes"], 0);
        assert_eq!(
            other["video"],
            run(&["check", MULTI, "--program", "202"])?["video"]
        );
        assert_eq!(
            run(&["check", path, "--start-ms", "2520"])?["video"],
            run(&["check", MULTI, "--start-ms", "2520"])?["video"]
        );
    }
    fs::write(&dst, moved_pids(false, true)?)?;
    assert!(run(&["check", path, "--recover"]).is_err());
    Ok(())
}

const LANG: &str = "tests/segments/langues.m3u8";
const TEXT: &str = "tests/segments/legendes.mpd";

#[test]
fn hls_language_selects_real_audio_without_changing_video() -> Result<()> {
    let default = run(&["check", LANG])?;
    assert_eq!(default["groups"][0]["audio_selected"], "Français");
    assert_eq!(
        default["groups"][0]["renditions"].as_array().unwrap().len(),
        3
    );
    assert_eq!(default["audio"], run(&["check", MPD])?["audio"]);
    let en = run(&["check", LANG, "--audio-lang", "EN"])?;
    assert_eq!(en["audio"]["frames"], 288000);
    assert_eq!(en["audio"]["first_signal_us"], 800000);
    assert_ne!(default["audio"]["crc32"], en["audio"]["crc32"]);
    assert_eq!(default["video"], en["video"]);
    let seek = run(&[
        "check",
        LANG,
        "--audio-lang",
        "English",
        "--start-ms",
        "5145",
        "--max-kbps",
        "225",
    ])?;
    assert_eq!(seek["video"]["size"][0], 160);
    assert_eq!(seek["audio"]["first_signal_us"], 655000);
    assert_eq!(seek["audio"]["frames"], 41040);
    assert!(run(&["check", LANG, "--audio-lang", "de"]).is_err());
    assert!(run(&["check", LANG, "--sub-lang", "de"]).is_err());
    assert!(run(&["check", LANG, "--srt", "ignored", "--sub-lang", "fr"]).is_err());
    Ok(())
}

#[test]
fn webvtt_segments_are_synchronous_across_seeks_and_periods() -> Result<()> {
    use symphonia::core::formats::TrackType::Video;
    for (name, start) in [(LANG, 0), (LANG, 3010000), (TEXT, 0), (TEXT, 8990000)] {
        let one = |sub| -> Result<Vec<_>> {
            let m = vibe_lib_core::Media::open_tracks(Path::new(name), None, None, sub)?;
            let mut hashes = Vec::new();
            m.select(Video, None, start)?.unwrap().video(|f| {
                let mut h = crc32fast::Hasher::new();
                for p in &f.pixels {
                    h.update(&p.to_be_bytes());
                }
                hashes.push((f.pts + start, h.finalize()));
                Ok(true)
            })?;
            Ok(hashes)
        };
        let plain = one(None)?;
        let with = one(Some("fr"))?;
        assert_eq!(with.len(), plain.len());
        for ((t, p), (u, q)) in plain.into_iter().zip(with) {
            assert_eq!(t, u);
            let at = t % 6_000_000;
            let visible = (800000..1400000).contains(&at) || (2800000..4000000).contains(&at);
            assert_eq!(p != q, visible, "{name} à {t}");
        }
    }
    Ok(())
}

#[test]
fn hls_webvtt_map_seek_is_lazy_and_confined() -> Result<()> {
    check_webvtt_map("\n")?;
    check_webvtt_map("\r\n")
}

fn check_webvtt_map(eol: &str) -> Result<()> {
    let dir = ladder()?;
    // Exercise both checkouts. The source and the detached cues retain
    // their line endings when the WebVTT header moves into EXT-X-MAP.
    for name in ["premier.vtt", "second.vtt"] {
        let path = dir.path().join(name);
        let source = fs::read_to_string(&path)?.replace("\r\n", "\n");
        fs::write(&path, source.replace('\n', eol))?;
    }
    let master = dir.path().join("langues.m3u8");
    let file = master.to_str().unwrap();
    let map = dir.path().join("texte.m3u8");
    let text = fs::read_to_string(&map)?;
    let vtt = dir.path().join("premier.vtt");
    let baseline = run(&["check", file, "--sub-lang", "fr"])?;
    let body = fs::read_to_string(&vtt)?;
    let cues = body
        .strip_prefix(&format!("WEBVTT{eol}{eol}"))
        .ok_or_else(|| anyhow::anyhow!("Missing first WebVTT header"))?;
    fs::write(&vtt, cues)?;
    fs::write(dir.path().join("init.vtt"), format!("WEBVTT{eol}"))?;
    fs::write(
        &map,
        text.replacen("#EXTINF", "#EXT-X-MAP:URI=\"init.vtt\"\n#EXTINF", 1),
    )?;
    let second = dir.path().join("second.vtt");
    fs::write(
        &second,
        fs::read_to_string(&second)?
            .strip_prefix(&format!(
                "WEBVTT{eol}X-TIMESTAMP-MAP=LOCAL:00:00:01.000,MPEGTS:270000{eol}{eol}"
            ))
            .ok_or_else(|| anyhow::anyhow!("Missing second WebVTT header"))?
            .replace("00:00:00.800", "00:00:02.800")
            .replace("00:00:01.200", "00:00:03.200")
            .replace("00:00:01.100", "00:00:03.100")
            .replace("00:00:02.000", "00:00:04.000"),
    )?;
    assert_eq!(
        run(&["check", file, "--sub-lang", "fr"])?["video"],
        baseline["video"]
    );
    fs::remove_file(&vtt)?;
    assert!(run(&["check", file, "--sub-lang", "fr"]).is_err());
    assert!(run(&["check", file, "--sub-lang", "fr", "--start-ms", "3000"]).is_ok());
    fs::write(&map, text.replace("premier.vtt", "../hors-dossier.vtt"))?;
    assert!(run(&["check", file, "--sub-lang", "fr"]).is_err());
    let xml = fs::read_to_string(&master)?;
    fs::write(&master, xml.replace("fr.m3u8", "../fr.m3u8"))?;
    assert!(run(&["probe", file]).is_err());
    fs::write(&master, xml.replace("DEFAULT=NO", "DEFAULT=YES"))?;
    assert!(run(&["check", file]).is_err());
    Ok(())
}

#[test]
fn hls_live_webvtt_slides_by_media_sequence() -> Result<()> {
    use symphonia::core::formats::TrackType::Video;
    let dir = ladder()?;
    let path = dir.path().join("texte.m3u8");
    let prefix = "#EXTM3U\n#EXT-X-TARGETDURATION:3\n";
    fs::write(
        &path,
        format!("{prefix}#EXT-X-MEDIA-SEQUENCE:251\n#EXTINF:3,\npremier.vtt\n"),
    )?;
    let media =
        vibe_lib_core::Media::open_tracks(&dir.path().join("langues.m3u8"), None, None, Some("fr"))?;
    let mut frames = 0;
    media.select(Video, None, 0)?.unwrap().video(|f| {
        if f.pts == 2960000 {
            fs::write(
                &path,
                format!(
                    "{prefix}#EXT-X-MEDIA-SEQUENCE:252\n#EXTINF:3,\nsecond.vtt\n#EXT-X-ENDLIST\n"
                ),
            )?;
        }
        if (3000000..4000000).contains(&f.pts) {
            assert!(f.pixels.contains(&0xffffff));
        }
        frames += 1;
        Ok(true)
    })?;
    assert_eq!(frames, 150);
    Ok(())
}

#[test]
fn dynamic_dash_discovers_period_after_playback_starts() -> Result<()> {
    use symphonia::core::formats::TrackType::*;
    let d = ladder()?;
    let path = d.path().join("live.mpd");
    let full = fs::read_to_string(DOUBLE)?;
    let first = full
        .split("<Period id=\"1\"")
        .next()
        .unwrap()
        .replace("type=\"static\"", "type=\"dynamic\"")
        .replace("mediaPresentationDuration=\"PT12S\"", "")
        .replace("start=\"PT0.0S\"", "duration=\"PT6S\"");
    for start in [
        first + "</MPD>",
        full.replace("type=\"static\"", "type=\"dynamic\""),
    ] {
        fs::write(&path, start)?;
        let mut m = vibe_lib_core::Media::new(&path, None)?;
        m.follow_live()?;
        let video = m.select(Video, None, 0)?.unwrap();
        let audio = m.select(Audio, None, 0)?.unwrap();
        let mut count = 0;
        video.video(|f| {
            if count == 70 {
                fs::write(&path, &full)?;
            }
            assert_eq!(f.width, if count < 150 { 160 } else { 320 });
            assert_eq!(f.pts, count * 40_000);
            count += 1;
            Ok(true)
        })?;
        assert_eq!(count, 300);
        let mut samples = Vec::new();
        audio.audio(|_, b| {
            samples.extend_from_slice(b);
            Ok(true)
        })?;
        assert_eq!(samples.len(), 576000);
        assert!(samples[..288000] == samples[288000..]);
        assert_eq!(m.report()?["groups"].as_array().unwrap().len(), 4);
        let mut after = 0;
        m.select(Video, None, 6_000_000)?.unwrap().video(|f| {
            assert_eq!(f.pts, after * 40_000);
            after += 1;
            Ok(true)
        })?;
        assert_eq!(after, 150);
    }
    Ok(())
}

#[test]
fn pmt_avc_to_hevc_resets_decoder_on_random_access() -> Result<()> {
    use mpeg2ts::{es::StreamType, ts::*};
    let d = tempfile::tempdir()?;
    let path = d.path().join("codec.ts");
    let mut bytes = fs::read(MULTI)?;
    let original = bytes.clone();
    let mut reader = TsPacketReader::new(&original[..]);
    let mut frames = 0;
    for t in bytes.chunks_exact_mut(188) {
        let mut packet = reader.read_ts_packet()?.unwrap();
        if packet.header.pid.as_u16() == 256
            && matches!(packet.payload, Some(TsPayload::PesStart(_)))
        {
            frames += 1;
        }
        if frames >= 50
            && let Some(TsPayload::Pmt(pmt)) = &mut packet.payload
            && pmt.program_num == 101
        {
            pmt.version_number.increment();
            pmt.pcr_pid = Some(Pid::new(258)?);
            pmt.es_info[0].elementary_pid = Pid::new(258)?;
            pmt.es_info[0].stream_type = StreamType::H265;
            TsPacketWriter::new(t).write_ts_packet(&packet)?;
        }
    }
    fs::write(&path, bytes)?;
    let path = path.to_str().unwrap();
    let r = run(&["check", path])?;
    assert_eq!(r["transport"][0]["pmt_changes"], 1);
    assert_eq!(r["transport"][0]["pcr_pid"], 258);
    let avc = run(&["check", MULTI])?;
    assert_eq!(r["video"]["frames"], 100);
    assert_eq!(r["video"]["pts_crc32"], avc["video"]["pts_crc32"]);
    assert_eq!(r["audio"], avc["audio"]);
    let after = ["--start-ms", "2520"];
    assert_eq!(
        run(&["check", path, after[0], after[1]])?["video"],
        run(&["check", MULTI, "--program", "202", after[0], after[1]])?["video"]
    );
    Ok(())
}

#[test]
fn hls_external_audio_and_captions_share_nonzero_epoch() -> Result<()> {
    let dir = ladder()?;
    let a = ["check", LANG, "--audio-lang", "en", "--sub-lang", "fr"];
    let normal = run(&a)?;
    for item in fs::read_dir(dir.path())? {
        let item = item?;
        let name = item.file_name();
        let name = name.to_str().unwrap();
        let hz = if name.starts_with("chunk-stream0-") || name.starts_with("chunk-stream1-") {
            12800
        } else if name.starts_with("en-0") {
            48000
        } else {
            continue;
        };
        let mut b = fs::read(item.path())?;
        let pos = b.windows(4).position(|v| v == b"tfdt").unwrap() + 8;
        let old = u64::from_be_bytes(b[pos..pos + 8].try_into()?);
        b[pos..pos + 8].copy_from_slice(&(old + 41 * hz).to_be_bytes());
        fs::write(item.path(), b)?;
    }
    let one = dir.path().join("premier.vtt");
    let two = dir.path().join("second.vtt");
    fs::write(
        &one,
        fs::read_to_string(&one)?.replace(
            "WEBVTT",
            "WEBVTT\nX-TIMESTAMP-MAP=LOCAL:00:00:00.000,MPEGTS:3690000",
        ),
    )?;
    fs::write(&two, fs::read_to_string(&two)?.replace("270000", "3960000"))?;
    let path = dir.path().join("langues.m3u8");
    let shifted = run(&[
        "check",
        path.to_str().unwrap(),
        "--audio-lang",
        "en",
        "--sub-lang",
        "fr",
    ])?;
    for k in ["audio", "video"] {
        assert_eq!(normal[k], shifted[k]);
    }
    Ok(())
}

#[test]
fn hls_cycles_audio_and_text_at_current_position() -> Result<()> {
    use symphonia::core::formats::TrackType::*;
    let d = ladder()?;
    let mut m = vibe_lib_core::Media::new(&d.path().join("langues.m3u8"), None)?;
    assert_eq!(m.hls_controls()?, [true, true]);
    let first = |m: &vibe_lib_core::Media| -> Result<u64> {
        let mut n = 0;
        m.select(Audio, None, 5_000_000)?.unwrap().audio(|_, pcm| {
            for [sample, _] in pcm {
                if sample.abs() >= 0.25 {
                    return Ok(false);
                }
                n += 1;
            }
            Ok(true)
        })?;
        Ok(n)
    };
    assert_eq!(first(&m)?, 19200);
    assert_eq!(m.cycle_hls(false, false)?.as_deref(), Some("English"));
    assert_eq!(first(&m)?, 38400);
    fs::remove_file(d.path().join("fr.m3u8"))?;
    assert!(m.cycle_hls(false, true).is_err());
    assert_eq!(first(&m)?, 38400);
    let visible = |m: &vibe_lib_core::Media| -> Result<bool> {
        let mut ink = false;
        m.select(Video, None, 3_120_000)?.unwrap().video(|f| {
            ink = f.pixels.contains(&0xffffff);
            Ok(false)
        })?;
        Ok(ink)
    };
    assert!(!visible(&m)?);
    assert_eq!(m.cycle_hls(true, true)?.as_deref(), Some("Français"));
    assert!(visible(&m)?);
    assert!(m.cycle_hls(true, false)?.is_none());
    assert!(!visible(&m)?);
    Ok(())
}

#[test]
fn dynamic_dash_trims_aac_padding_at_the_final_manifest() -> Result<()> {
    use symphonia::core::formats::TrackType::Audio;
    let d = ladder()?;
    let path = d.path().join("live.mpd");
    let full = fs::read_to_string(MPD)?.replace("mediaPresentationDuration=\"PT6.0S\"", "");
    let initial = full
        .replace("type=\"static\"", "type=\"dynamic\"")
        .replace("d=\"48128\" r=\"3\"", "d=\"48128\" r=\"1\"")
        .replace("<S d=\"3328\" />", "");
    fs::write(&path, initial)?;
    let mut m = vibe_lib_core::Media::new(&path, None)?;
    m.follow_live()?;
    let input = m.select(Audio, None, 0)?.unwrap();
    assert_eq!(input.duration_us, None);
    fs::write(&path, full)?;
    let mut samples = 0;
    input.audio(|_, b| {
        samples += b.len();
        Ok(true)
    })?;
    assert_eq!(samples, 288000);
    Ok(())
}

#[path = "support/timestamps.rs"]
mod timestamps;
#[test]
fn moved_pcr_pid_reanchors_a_new_epoch_to_the_prior_dts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let dst = dir.path().join("clock.ts");
    let reference = run(&["check", MULTI])?;
    for delta in [90_000 * 41, (1u64 << 33) - 180_000] {
        let mut data = moved_pids(true, true)?;
        for p in data.chunks_exact_mut(188) {
            if matches!(u16::from_be_bytes([p[1] & 31, p[2]]), 300 | 301) {
                timestamps::shift_transport(p, delta);
            }
        }
        fs::write(&dst, data)?;
        let result = run(&["check", dst.to_str().unwrap()])?;
        assert_eq!(result["transport"][0]["pcr_reanchors"], 1);
        assert_eq!(result["video"], reference["video"]);
        assert_eq!(result["audio"], reference["audio"]);
    }
    Ok(())
}

#[test]
fn fixed_live_clock_rejects_midstream_pcr_remap_on_both_tracks() -> Result<()> {
    use symphonia::core::formats::TrackType::{Audio, Video};
    for kind in [Video, Audio] {
        let data = std::io::Cursor::new(moved_pids(true, true)?);
        let input = vibe_lib_core::Input::live_ts(data, kind, 256)?;
        let result = if kind == Video {
            input.video(|_| Ok(true))
        } else {
            input.audio(|_, _| Ok(true))
        };
        let err = result.unwrap_err();
        assert!(format!("{err:#}").contains("PID PCR du direct a changé"));
    }
    Ok(())
}
