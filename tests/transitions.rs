use anyhow::{Result, ensure};
#[path = "support/multiplex.rs"]
mod multiplex;
use multiplex::{TS, mux};
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn check(path: &Path, args: &[&str]) -> Result<Value> {
    let out = Command::new(env!("CARGO_BIN_EXE_vibe-lib"))
        .arg("check")
        .arg(path)
        .args(args)
        .output()?;
    assert!(
        matches!(out.status.code(), Some(0 | 1))
            && !String::from_utf8_lossy(&out.stderr).contains("panicked")
    );
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(serde_json::from_slice(&out.stdout)?)
}

#[test]
fn pat_moves_pmt_retires_and_restores_neighbour() -> Result<()> {
    let d = tempfile::tempdir()?;
    let file = d.path().join("changed.ts");
    fs::write(&file, mux("pat_move")?)?;
    let before = check(Path::new(TS), &[])?;
    let after = check(&file, &[])?;
    assert_eq!(before["video"], after["video"]);
    assert_eq!(before["audio"], after["audio"]);
    let s = &after["transport"][0];
    assert_eq!(s["pat_version"], 1);
    assert_eq!(s["pat_changes"], 2);
    assert_eq!(s["programs_removed"], 1);
    assert_eq!(s["programs_added"], 1);
    assert_eq!(s["pmt_moves"], 2);
    assert_eq!(s["table_events"][0]["routes"]["101"], 4100);
    assert_eq!(s["table_events"][2]["routes"]["101"], 4096);
    assert!(check(&file, &["--program", "202"]).is_err());
    fs::write(&file, mux("pat_bad")?)?;
    assert!(check(&file, &["--recover"]).is_err());
    Ok(())
}

#[test]
fn pat_default_follows_remaining_service_but_explicit_selection_stops() -> Result<()> {
    let d = tempfile::tempdir()?;
    let file = d.path().join("switch.ts");
    fs::write(&file, mux("pat_switch")?)?;
    let r = check(&file, &[])?;
    assert_eq!(r["transport"][0]["program_switches"], 1);
    assert_eq!(r["transport"][0]["program"], 202);
    assert_eq!(r["video"]["frames"], 100);
    assert_eq!(r["transport"][0]["discarded_pes"], 0);
    assert_eq!(r["transport"][0]["standby"]["pes"], 2);
    let reference = check(Path::new(TS), &[])?;
    assert_eq!(r["video"], reference["video"]);
    assert_eq!(r["audio"], reference["audio"]);
    assert!(check(&file, &["--program", "101"]).is_err());
    assert_eq!(check(&file, &["--program", "202"])?["video"]["frames"], 100);
    Ok(())
}

#[test]
fn pmt_adds_selectable_audio_then_removes_it() -> Result<()> {
    let d = tempfile::tempdir()?;
    let file = d.path().join("added.ts");
    fs::write(&file, mux("add")?)?;
    let before = check(Path::new(TS), &[])?;
    let r = check(&file, &[])?;
    assert_eq!(r["video"], before["video"]);
    assert_eq!(r["audio"], before["audio"]);
    assert_eq!(r["transport"][0]["tracks_added"], 1);
    assert_eq!(r["transport"][0]["tracks_removed"], 1);
    let events = &r["transport"][0]["table_events"];
    assert_eq!(events[0]["tracks"][2]["id"], 259);
    assert_eq!(events[1]["tracks"].as_array().unwrap().len(), 2);
    let late = check(&file, &["--audio", "259"])?;
    assert_eq!(late["audio"]["first_signal_us"], 3_621_333);
    assert_eq!(late["video"]["last_white_us"], 3_621_334);
    assert_eq!(late["audio"]["frames"], 174080);
    assert!(check(&file, &["--audio", "999"]).is_err());
    assert_eq!(late["video"], r["video"]);
    Ok(())
}

#[test]
fn pmt_restores_removed_audio_without_shortening_video() -> Result<()> {
    let d = tempfile::tempdir()?;
    let file = d.path().join("gap.ts");
    fs::write(&file, mux("remove")?)?;
    let r = check(&file, &[])?;
    let before = check(Path::new(TS), &[])?;
    assert_eq!(r["video"], before["video"]);
    assert_eq!(r["audio"]["frames"], before["audio"]["frames"]);
    let mut samples = Vec::new();
    vibe_lib_core::Media::new(&file, None)?
        .select(symphonia::core::formats::TrackType::Audio, None, 0)?
        .unwrap()
        .audio(|_, s| {
            samples.extend_from_slice(s);
            Ok(true)
        })?;
    assert!(samples[72000..120000].iter().all(|s| *s == [0.; 2]));
    assert_eq!(r["transport"][0]["tracks_removed"], 1);
    Ok(())
}

fn copy_segments() -> Result<tempfile::TempDir> {
    let d = tempfile::tempdir()?;
    for entry in fs::read_dir("tests/segments")? {
        let entry = entry?;
        fs::copy(entry.path(), d.path().join(entry.file_name()))?;
    }
    Ok(d)
}

fn window(start: u64, live: bool, reverse: bool) -> Result<String> {
    let xml = fs::read_to_string("tests/segments/double.mpd")?;
    let periods = xml.split("<Period id=").skip(1).collect::<Vec<_>>();
    let block = periods[usize::from(reverse)]
        .split_once('>')
        .unwrap()
        .1
        .split("</Period>")
        .next()
        .unwrap();
    let mut parts = block
        .split("<AdaptationSet")
        .skip(1)
        .map(|s| format!("<AdaptationSet{s}"))
        .collect::<Vec<_>>();
    if reverse {
        parts.reverse();
    }
    let kind = if live { "dynamic" } else { "static" };
    Ok(format!(
        r#"<MPD type="{kind}"><Period id="p{start}" start="PT{start}S" duration="PT6S">{}</Period></MPD>"#,
        parts.concat()
    ))
}

#[test]
fn dash_sliding_periods_keep_epoch_and_match_reordered_sets() -> Result<()> {
    use symphonia::core::formats::TrackType::*;
    let d = copy_segments()?;
    let path = d.path().join("live.mpd");
    for kind in [Video, Audio] {
        fs::write(&path, window(120, true, false)?)?;
        let mut m = vibe_lib_core::Media::new(&path, None)?;
        m.follow_live()?;
        let input = m.select(kind, None, 0)?.unwrap();
        let mut n = 0;
        if kind == Video {
            input.video(|f| {
                if n == 60 {
                    fs::write(&path, window(126, true, true)?)?;
                }
                if n == 210 {
                    fs::write(&path, window(132, false, false)?)?;
                }
                assert_eq!(f.width, if (150..300).contains(&n) { 320 } else { 160 });
                assert_eq!(f.pts, n * 40000);
                n += 1;
                Ok(true)
            })?;
            assert_eq!(n, 450);
            assert!(m.select(Video, None, 0).is_err());
            let mut count = 0;
            m.select(Video, None, 12_000_000)?.unwrap().video(|_| {
                count += 1;
                Ok(true)
            })?;
            assert_eq!(count, 150);
            assert_eq!(m.report()?["groups"].as_array().unwrap().len(), 2);
        } else {
            let mut pts = vec![];
            input.audio(|_, b| {
                if (100000..101024).contains(&n) {
                    fs::write(&path, window(126, true, true)?)?;
                }
                if (380000..381024).contains(&n) {
                    fs::write(&path, window(132, false, false)?)?;
                }
                for f in b {
                    if f[0].abs() >= 0.25 && pts.last().is_none_or(|p| n - p > 4800) {
                        pts.push(n);
                    }
                    n += 1;
                }
                Ok(true)
            })?;
            assert_eq!(n, 864000);
            assert_eq!(pts, [19200, 259200, 307200, 547200, 595200, 835200]);
        }
    }
    Ok(())
}

#[test]
fn dash_expired_period_rejects_missing_time() -> Result<()> {
    use symphonia::core::formats::TrackType::Video;
    let d = copy_segments()?;
    let path = d.path().join("live.mpd");
    for next in [125, 127] {
        fs::write(&path, window(120, true, false)?)?;
        let mut m = vibe_lib_core::Media::new(&path, None)?;
        m.follow_live()?;
        fs::write(&path, window(next, false, true)?)?;
        assert!(
            m.select(Video, None, 0)?
                .unwrap()
                .video(|_| Ok(true))
                .is_err()
        );
    }
    Ok(())
}

fn pulses(m: &vibe_lib_core::Media) -> Result<Vec<i64>> {
    use symphonia::core::formats::TrackType::Audio;
    let mut pts = vec![];
    let mut n = 0;
    m.select(Audio, None, 0)?.unwrap().audio(|rate, b| {
        assert_eq!(rate, 48000);
        for f in b {
            if f[0].abs() >= 0.25 && pts.last().is_none_or(|p| n - p > 4800) {
                pts.push(n);
            }
            n += 1;
        }
        Ok(true)
    })?;
    assert_eq!(n, 288000);
    Ok(pts)
}

#[test]
fn hls_groups_follow_variant_cap_and_fallback() -> Result<()> {
    let d = copy_segments()?;
    let path = d.path().join("groupes.m3u8");
    let mut m = vibe_lib_core::Media::new(&path, None)?;
    assert_eq!(pulses(&m)?, [38400, 249600]);
    let r = m.report()?;
    let decisions = &r["external_audio"]["groups"][0]["decisions"];
    assert_eq!(decisions[0]["audio_group"], "bas");
    assert_eq!(decisions[1]["audio_group"], "haut");
    assert_eq!(m.cycle_hls(false, false)?.as_deref(), Some("Français"));
    assert_eq!(pulses(&m)?, [19200, 259200]);
    let m = vibe_lib_core::Media::new(&path, Some(230000))?;
    assert_eq!(pulses(&m)?, [38400, 278400]);
    fs::remove_file(d.path().join("chunk-stream1-00006.m4s"))?;
    let m = vibe_lib_core::Media::new(&path, None)?;
    assert_eq!(pulses(&m)?, [38400, 278400]);
    let r = m.report()?;
    assert_eq!(r["groups"][0]["decisions"][5]["fallback"], true);
    assert_eq!(
        r["external_audio"]["groups"][0]["decisions"][5]["audio_group"],
        "bas"
    );
    Ok(())
}

#[test]
fn hls_missing_translation_is_not_silently_substituted() -> Result<()> {
    let d = copy_segments()?;
    let path = d.path().join("groupes.m3u8");
    let xml = fs::read_to_string(&path)?;
    fs::write(
        &path,
        xml.replace(
            "GROUP-ID=\"haut\",NAME=\"English\",LANGUAGE=\"en\"",
            "GROUP-ID=\"haut\",NAME=\"Deutsch\",LANGUAGE=\"de\"",
        ),
    )?;
    assert!(vibe_lib_core::Media::new(&path, None).is_err());
    let m = vibe_lib_core::Media::open_tracks(&path, None, Some("fr"), None)?;
    assert_eq!(pulses(&m)?, [19200, 259200]);
    Ok(())
}

fn pixels(path: &Path, language: Option<&str>, start: i64) -> Result<Vec<(i64, u32)>> {
    use symphonia::core::formats::TrackType::Video;
    let m = vibe_lib_core::Media::open_tracks(path, None, None, language)?;
    let mut frames = Vec::new();
    m.select(Video, None, start)?.unwrap().video(|f| {
        let mut h = crc32fast::Hasher::new();
        for p in &f.pixels {
            h.update(&p.to_be_bytes());
        }
        frames.push((f.pts + start, h.finalize()));
        Ok(true)
    })?;
    Ok(frames)
}

#[test]
fn wvtt_and_stpp_render_identical_intervals_in_three_containers() -> Result<()> {
    for (name, fr, en) in [
        ("texte.mp4", "fra", "eng"),
        ("texte-mp4.m3u8", "fr", "en"),
        ("texte-mp4.mpd", "fr", "en"),
    ] {
        let path = Path::new("tests/segments").join(name);
        let plain = pixels(&path, None, 0)?;
        let french = pixels(&path, Some(fr), 0)?;
        assert_eq!(french.len(), 150);
        assert!(
            pixels(&path, Some(en), 0)? == french,
            "Rendus divergents sur {name}"
        );
        for (&(t, p), &(s, q)) in plain.iter().zip(&french) {
            assert_eq!(t, s);
            let visible = (800000..1400000).contains(&t) || (2800000..4000000).contains(&t);
            assert_eq!(p != q, visible, "{name} à {t}");
        }
        let overlap = french[78].1;
        assert_ne!(overlap, french[76].1);
        assert_ne!(overlap, french[80].1);
        for lang in [fr, en] {
            let after = pixels(&path, Some(lang), 3010000)?;
            assert!(after == french[76..]);
        }
        assert!(pixels(&path, Some("absent"), 0).is_err());
    }
    Ok(())
}

#[test]
fn fmp4_captions_preserve_sound_and_reject_corrupt_selected_text() -> Result<()> {
    let d = copy_segments()?;
    let file = d.path().join("texte.mp4");
    let r = check(&file, &["--sub-lang", "fra"])?;
    let base = check(&d.path().join("fragment.mp4"), &[])?;
    assert_eq!(r["audio"], base["audio"]);
    assert_eq!(r["video"]["pts_crc32"], base["video"]["pts_crc32"]);
    assert_ne!(r["video"]["rgb_crc32"], base["video"]["rgb_crc32"]);
    let path = d.path().join("texte-mp4.mpd");
    for (name, lang, tag) in [("wvtt-2.m4s", "fr", b"payl"), ("stpp-1.m4s", "en", b"<tt ")] {
        let f = d.path().join(name);
        let mut data = fs::read(&f)?;
        let offset = data.windows(4).position(|s| s == tag).unwrap();
        data[offset] = 0xff;
        fs::write(&f, data)?;
        assert!(pixels(&path, Some(lang), 0).is_err());
        assert_eq!(pixels(&path, None, 0)?.len(), 150);
    }
    Ok(())
}

#[test]
fn hls_wvtt_respects_the_video_composition_origin() -> Result<()> {
    let d = copy_segments()?;
    let path = d.path().join("texte-mp4.m3u8");
    let list = fs::read_to_string(&path)?;
    fs::write(
        &path,
        list.replace("v1.m3u8", "video.m3u8")
            .replace("AUDIO=\"son\",", ""),
    )?;
    let first = |path: &Path| -> Result<i64> {
        let plain = pixels(path, None, 0)?;
        let text = pixels(path, Some("fr"), 0)?;
        Ok(plain
            .iter()
            .zip(text)
            .find(|(a, b)| a.1 != b.1)
            .unwrap()
            .0
            .0)
    };
    assert_eq!(first(&path)?, 720000);
    for f in ["wvtt-1.m4s", "wvtt-2.m4s"] {
        let file = d.path().join(f);
        let mut b = fs::read(&file)?;
        let i = b.windows(4).position(|w| w == b"tfdt").unwrap() + 8;
        let t = u32::from_be_bytes(b[i..i + 4].try_into()?);
        b[i..i + 4].copy_from_slice(&(t + 80).to_be_bytes());
        fs::write(file, b)?;
    }
    assert_eq!(first(&path)?, 800000);
    Ok(())
}

#[test]
fn live_audio_groups_use_their_own_media_sequences() -> Result<()> {
    let dir = copy_segments()?;
    let mut updates = Vec::new();
    for (name, seq) in [("en", 3u32), ("haut", 91), ("v0", 44), ("v1", 44)] {
        let path = dir.path().join(format!("{name}.m3u8"));
        let list = fs::read_to_string(&path)?;
        let mut parts = list.split("#EXTINF:");
        let header = parts.next().unwrap();
        let segments: Vec<_> = parts.collect();
        let playlist = |begin: usize, end: usize| {
            let mut s = format!("{header}#EXT-X-MEDIA-SEQUENCE:{}\n", seq + begin as u32);
            for seg in &segments[begin..end] {
                s.push_str("#EXTINF:");
                s.push_str(seg);
            }
            s
        };
        fs::write(&path, playlist(0, 3))?;
        let start = if name == "haut" { 2 } else { 1 };
        updates.push((path, playlist(start, segments.len())));
    }
    let mut m = vibe_lib_core::Media::new(&dir.path().join("groupes.m3u8"), None)?;
    m.follow_live()?;
    for (path, list) in updates {
        fs::write(path, list)?;
    }
    assert_eq!(pulses(&m)?, [38400, 249600]);
    assert_eq!(
        m.report()?["external_audio"]["groups"][0]["decisions"][5]["audio_group"],
        "haut"
    );
    Ok(())
}

#[test]
fn first_audio_can_arrive_after_video_without_shifting_its_epoch() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("late.ts");
    fs::write(&path, mux("late")?)?;
    let all = check(&path, &[])?;
    // La première image fixe le zéro. L'AAC initial, normalement en avance
    // de 1024 échantillons, ne figure pas dans cette première PMT.
    let before = check(Path::new(TS), &[])?;
    assert_eq!(all["video"]["first_us"], 0);
    assert_eq!(all["video"]["first_white_us"], 400000);
    assert_eq!(all["video"]["last_white_us"], 3600000);
    assert_eq!(all["audio"]["first_signal_us"], 3600000);
    assert_eq!(all["video"]["rgb_crc32"], before["video"]["rgb_crc32"]);
    assert_eq!(all["video"]["frames"], 100);
    assert_eq!(all["transport"][0]["tracks_added"], 1);
    let at = check(&path, &["--start-ms", "3000"])?;
    assert_eq!(at["audio"]["first_signal_us"], 600000);
    assert_eq!(at["video"]["last_white_us"], 600000);
    Ok(())
}

#[test]
fn packaged_transport_streams_match_the_generator() -> Result<()> {
    for mode in ["add", "remove", "pat_switch", "pat_move", "late"] {
        assert!(
            fs::read(format!("tests/segments/{mode}.ts"))? == mux(mode)?,
            "{mode}"
        );
    }
    Ok(())
}

#[test]
fn dash_overlapping_windows_retire_only_the_missing_period() -> Result<()> {
    use symphonia::core::formats::TrackType::*;
    let d = copy_segments()?;
    let path = d.path().join("live.mpd");
    let pair = |start, live, reverse| -> Result<String> {
        let a = window(start, live, reverse)?;
        let b = window(start + 6, live, !reverse)?;
        Ok(format!(
            "{}<Period {}",
            a.strip_suffix("</MPD>").unwrap(),
            b.split_once("<Period ").unwrap().1
        ))
    };
    fs::write(&path, pair(120, true, false)?)?;
    let mut m = vibe_lib_core::Media::new(&path, None)?;
    m.follow_live()?;
    let video = m.select(Video, None, 0)?.unwrap();
    let audio = m.select(Audio, None, 0)?.unwrap();
    let mut n = 0;
    video.video(|f| {
        if n == 200 {
            fs::write(&path, pair(126, false, true)?)?;
        }
        assert_eq!(f.pts, n * 40000);
        assert_eq!(f.width, if (150..300).contains(&n) { 320 } else { 160 });
        n += 1;
        Ok(true)
    })?;
    assert_eq!(n, 450);
    let mut samples = 0;
    audio.audio(|_, b| {
        samples += b.len();
        Ok(true)
    })?;
    assert_eq!(samples, 864000);
    let mut times = m.report()?["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["period_start_us"].as_i64().unwrap())
        .collect::<Vec<_>>();
    times.sort();
    assert_eq!(times, [6000000, 6000000, 12000000, 12000000]);
    assert!(m.select(Video, None, 0).is_err());
    let mut after = 0;
    m.select(Video, None, 8000000)?.unwrap().video(|f| {
        assert_eq!(f.pts, after * 40000);
        after += 1;
        Ok(true)
    })?;
    assert_eq!(after, 250);
    Ok(())
}

#[test]
fn automatic_audio_follows_the_remaining_pid_but_pinned_audio_does_not() -> Result<()> {
    use symphonia::core::formats::TrackType::Audio;
    let d = tempfile::tempdir()?;
    let path = d.path().join("fallback.ts");
    fs::write(&path, mux("fallback")?)?;
    let m = vibe_lib_core::Media::new(&path, None)?;
    let markers = |id, start| -> Result<Vec<usize>> {
        let mut pulses = vec![];
        let mut n = 0usize;
        m.select(Audio, id, start)?.unwrap().audio(|_, buf| {
            for frame in buf {
                if frame[0].abs() >= 0.25 && pulses.last().is_none_or(|&prev| n - prev > 4800) {
                    pulses.push(n);
                }
                n += 1;
            }
            Ok(true)
        })?;
        Ok(pulses)
    };
    assert_eq!(markers(None, 0)?, [20224, 173824]);
    assert_eq!(markers(Some(257), 0)?, [20224]);
    assert_eq!(markers(Some(259), 0)?, [20224, 173824]);
    assert_eq!(markers(None, 3000000)?, [29824]);
    assert_eq!(m.report()?["transport"][0]["default_audio_switches"], 1);
    Ok(())
}

#[test]
fn hls_dates_realign_audio_groups_with_independent_clocks() -> Result<()> {
    let dir = copy_segments()?;
    let path = dir.path().join("groupes.m3u8");
    // Les fragments du groupe haut portent une horloge en avance d'une seconde.
    for i in 1..=7 {
        let file = dir.path().join(format!("haut-{i:05}.m4s"));
        let mut bytes = fs::read(&file)?;
        let pos = bytes.windows(4).position(|k| k == b"tfdt").unwrap() + 8;
        let old = u64::from_be_bytes(bytes[pos..pos + 8].try_into()?);
        bytes[pos..pos + 8].copy_from_slice(&(old + 48000).to_be_bytes());
        fs::write(file, bytes)?;
    }
    assert!(pulses(&vibe_lib_core::Media::new(&path, None)?).is_err());
    for name in ["haut", "v0", "v1"] {
        let file = dir.path().join(format!("{name}.m3u8"));
        let mut time = 0f64;
        let mut tagged = String::new();
        for line in fs::read_to_string(&file)?.lines() {
            if let Some(d) = line.strip_prefix("#EXTINF:") {
                tagged.push_str(&format!(
                    "#EXT-X-PROGRAM-DATE-TIME:2020-01-01T00:00:{time:09.6}Z\n"
                ));
                time += d.trim_end_matches(',').parse::<f64>()?;
            }
            tagged.push_str(line);
            tagged.push('\n');
        }
        fs::write(file, tagged)?;
    }
    assert_eq!(pulses(&vibe_lib_core::Media::new(&path, None)?)?, [38400, 249600]);
    let file = dir.path().join("haut.m3u8");
    fs::write(
        &file,
        fs::read_to_string(&file)?.replace("00:00:00.981333", "00:00:01.981333"),
    )?;
    assert!(pulses(&vibe_lib_core::Media::new(&path, None)?).is_err());
    Ok(())
}

#[test]
fn live_dash_text_uses_the_same_sliding_epoch_as_the_video() -> Result<()> {
    use symphonia::core::formats::TrackType::Video;
    let d = copy_segments()?;
    let path = d.path().join("live.mpd");
    let base = d.path().join("texte-mp4.mpd");
    let xml = fs::read_to_string(&base)?;
    let publish = |i: i64, live: bool| -> Result<()> {
        let at = 120 + i * 6;
        let mpd = xml
            .replace("mediaPresentationDuration=\"PT6S\"", "")
            .replace(
                "type=\"static\"",
                if live {
                    "type=\"dynamic\""
                } else {
                    "type=\"static\""
                },
            )
            .replace(
                "<Period id=\"a\">",
                &format!(r#"<Period id="p{i}" start="PT{at}S" duration="PT6S">"#),
            );
        fs::write(&path, mpd)?;
        Ok(())
    };
    for lang in ["fr", "en"] {
        let expected = pixels(&base, Some(lang), 0)?;
        publish(0, true)?;
        let mut m = vibe_lib_core::Media::open_tracks(&path, None, None, Some(lang))?;
        m.follow_live()?;
        let mut n = 0usize;
        m.select(Video, None, 0)?.unwrap().video(|f| {
            if n == 60 {
                publish(1, true)?;
            }
            if n == 210 {
                publish(2, false)?;
            }
            let mut crc = crc32fast::Hasher::new();
            for px in &f.pixels {
                crc.update(&px.to_be_bytes());
            }
            assert_eq!(f.pts, n as i64 * 40000);
            assert_eq!(crc.finalize(), expected[n % 150].1, "{lang} {n}");
            n += 1;
            Ok(true)
        })?;
        assert_eq!(n, 450);
        assert_eq!(m.report()?["subtitles"][0]["start_us"], 12000000);
        let mut after = 0;
        m.select(Video, None, 15010000)?.unwrap().video(|f| {
            let mut crc = crc32fast::Hasher::new();
            for px in &f.pixels {
                crc.update(&px.to_be_bytes());
            }
            assert_eq!(crc.finalize(), expected[76 + after].1);
            after += 1;
            Ok(true)
        })?;
        assert_eq!(after, 74);
    }
    Ok(())
}
