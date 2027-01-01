use anyhow::Result;
use vibe_lib_core::{Input, micros, sample_at};
use std::path::Path;
use std::process::Command;
use symphonia::core::formats::TrackType::{Audio, Video};

fn pulses(file: &str, id: Option<u32>) -> Result<(u32, u64, Vec<i64>)> {
    let mut hz = 0;
    let mut samples = 0;
    let mut clicks = vec![];
    Input::select(Path::new(file), Audio, id)?
        .unwrap()
        .audio(|rate, block| {
            hz = rate;
            for pair in block {
                assert_eq!(pair[0], pair[1]);
                let t = micros(samples, rate);
                if pair[0].abs() > 0.25 && clicks.last().is_none_or(|&prev| t - prev > 100_000) {
                    clicks.push(t);
                }
                samples += 1;
            }
            Ok(true)
        })?;
    Ok((hz, samples, clicks))
}

#[test]
fn sound_formats() -> Result<()> {
    for name in [
        "pcm.wav",
        "pcm.aiff",
        "lossless.flac",
        "sample.mp3",
        "sample.ogg",
        "lossless.m4a",
    ] {
        let signal = pulses(&format!("tests/media/{name}"), None)?;
        assert_eq!(signal, (48000, 96000, vec![400_000, 1_600_000]), "{name}");
    }
    Ok(())
}

#[test]
fn select_tracks() -> Result<()> {
    let file = "tests/media/dual.mkv";
    assert_eq!(
        pulses(file, Some(2))?,
        (48000, 96000, vec![400_000, 1_600_000])
    );
    assert_eq!(pulses(file, Some(3))?, (44100, 88200, vec![]));
    assert!(pulses(file, Some(99)).is_err());
    Ok(())
}

#[test]
fn flashes_match_pulses() -> Result<()> {
    for (name, delay) in [
        ("avc.mp4", 0),
        ("hevc.mp4", 0),
        ("matroska.mkv", 0),
        ("offset.mp4", 120_000),
    ] {
        let file = format!("tests/media/{name}");
        let (hz, n, signal) = pulses(&file, None)?;
        assert_eq!(hz, 48000);
        assert_eq!(micros(n, hz), 2_000_000 + delay, "{name}");
        let mut count = 0;
        let mut flashes = vec![];
        Input::select(Path::new(&file), Video, None)?
            .unwrap()
            .video(|frame| {
                assert_eq!(frame.pts, count * 40_000, "{name}");
                assert_eq!((frame.width, frame.height), (160, 96));
                assert_eq!(frame.pixels.len(), 160 * 96);
                if frame.pixels.iter().all(|&p| p & 0xe0e0e0 == 0xe0e0e0) {
                    flashes.push(frame.pts);
                } else {
                    assert!(
                        frame.pixels.iter().all(|&p| p & 0xf0f0f0 == 0),
                        "{name} image {count}"
                    );
                }
                count += 1;
                Ok(true)
            })?;
        assert_eq!(count, 50, "{name}");
        assert_eq!(flashes, vec![400_000, 1_600_000], "{name}");
        assert_eq!(signal.len(), 2, "{name}");
        for (sound, image) in signal.into_iter().zip(flashes) {
            assert!(
                (sound - image - delay).abs() <= 100,
                "{name} audio={sound} vidéo={image} décalage={delay}"
            );
        }
    }
    Ok(())
}

#[test]
fn fractional_frame_rate() -> Result<()> {
    let mut n = 0i64;
    let mut video = Input::select(Path::new("tests/media/video.mp4"), Video, None)?.unwrap();
    video.grayscale = true;
    video.video(|frame| {
        assert_eq!((frame.width, frame.height), (192, 108));
        assert!((frame.pts - n * 1_001_000 / 30).abs() <= 1);
        assert!(frame.pixels.iter().all(|px| (px & 255) * 0x10101 == *px));
        n += 1;
        Ok(true)
    })?;
    assert_eq!(n, 30);
    Ok(())
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_vibe-lib"))
}

#[test]
fn wave_export_and_preservation() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let out = tmp.path().join("export.wav");
    let r = cli()
        .args(["wav", "tests/media/lossless.flac"])
        .arg(&out)
        .output()?;
    assert!(r.status.success(), "{:?}", r.stderr);
    let wave = hound::WavReader::open(&out)?;
    assert_eq!(wave.spec().channels, 2);
    assert_eq!(wave.duration(), 96000);
    let data = std::fs::read(&out)?;
    assert!(
        !cli()
            .args(["wav", "tests/media/pcm.wav"])
            .arg(&out)
            .output()?
            .status
            .success()
    );
    assert_eq!(std::fs::read(&out)?, data);
    Ok(())
}

#[test]
fn snapshot_and_subtitle() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let sub = tmp.path().join("sub.srt");
    std::fs::write(&sub, "1\n00:00:00,000 --> 00:00:00,400\nÉté\n")?;
    for (ms, visible) in [("0", true), ("400", false)] {
        let out = tmp.path().join(format!("{ms}.ppm"));
        let r = cli()
            .args(["ppm", "tests/media/avc.mp4"])
            .arg(&out)
            .args([ms, "--srt"])
            .arg(&sub)
            .output()?;
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let raw = std::fs::read(out)?;
        let pixels = raw.strip_prefix(b"P6\n160 96\n255\n").unwrap();
        assert_eq!(pixels.len(), 160 * 96 * 3);
        assert_eq!(pixels.contains(&0) && pixels.contains(&255), visible);
    }
    Ok(())
}

#[test]
fn malformed_input_is_an_error() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("truncated.mp4");
    let data = std::fs::read("tests/media/avc.mp4")?;
    for len in [0, 5, 100, data.len() / 2] {
        std::fs::write(&path, &data[..len])?;
        let r = cli().arg("check").arg(&path).output()?;
        assert_eq!(r.status.code(), Some(1), "longueur {len}");
        assert!(!String::from_utf8_lossy(&r.stderr).contains("panicked"));
    }
    Ok(())
}

#[test]
fn no_accumulated_drift() {
    for hz in [44100, 48000, 96000] {
        for n in [0, 1, 123, 100000, 48000 * 3600 * 12u64] {
            assert_eq!(sample_at(micros(n, hz), hz), n as i64);
        }
    }
}

#[test]
fn one_minute_at_44100() -> Result<()> {
    let path = "tests/media/minute.mp4";
    let (hz, n, signal) = pulses(path, None)?;
    assert_eq!((hz, n), (44100, 2646000));
    let mut flashes = vec![];
    let mut count = 0;
    Input::select(Path::new(path), Video, None)?
        .unwrap()
        .video(|frame| {
            assert_eq!(frame.pts, count * 40_000);
            if frame.pixels.iter().all(|p| p & 0xe0e0e0 == 0xe0e0e0) {
                flashes.push(frame.pts);
            }
            count += 1;
            Ok(true)
        })?;
    assert_eq!(count, 1500);
    assert_eq!(flashes, vec![400_000, 59_600_000]);
    assert_eq!(signal.len(), 2);
    for (a, v) in signal.into_iter().zip(flashes) {
        assert!(
            (a - v).abs() <= 23,
            "Décalage supérieur à un échantillon à 44,1 kHz, son {a}, image {v}"
        );
    }
    Ok(())
}

#[test]
fn emprunt_et_transfert_rendent_les_memes_images() -> Result<()> {
    for name in ["avc.mp4", "hevc.mp4", "b264.mp4", "b265.mp4"] {
        for (gray, text) in [(false, false), (true, false), (false, true)] {
            let open = || -> Result<Input> {
                let mut stream =
                    Input::select(Path::new(&format!("tests/media/{name}")), Video, None)?.unwrap();
                stream.grayscale = gray;
                if text {
                    stream.subtitles =
                        vibe_lib_core::Subtitles::parse("1\n00:00:00,120 --> 00:00:00,480\nTest\n")?;
                }
                Ok(stream)
            };
            let mut expected = Vec::new();
            open()?.video(|frame| {
                expected.push(frame);
                Ok(true)
            })?;
            let mut seen = 0;
            open()?.video_ref(|frame| {
                assert_eq!(frame, &expected[seen], "{name} {seen}");
                seen += 1;
                Ok(true)
            })?;
            assert_eq!(seen, 50);
            let mut pixels = Vec::new();
            let mut count = 0;
            open()?.video_updates(|update| {
                assert_eq!(update.pts, expected[count].pts);
                let frame = update.apply(std::mem::take(&mut pixels))?;
                assert_eq!(frame, expected[count], "{name} {count}");
                pixels = frame.pixels;
                count += 1;
                Ok(true)
            })?;
            assert_eq!(count, seen);
        }
    }
    Ok(())
}

#[test]
fn emprunt_respecte_arret_et_erreur_du_rappel() -> Result<()> {
    let open = || Input::select(Path::new("tests/media/avc.mp4"), Video, None);
    let mut count = 0;
    open()?.unwrap().video_ref(|_| {
        count += 1;
        Ok(count < 3)
    })?;
    assert_eq!(count, 3);
    let err = open()?
        .unwrap()
        .video_ref(|_| anyhow::bail!("fin du rappel"))
        .unwrap_err();
    assert_eq!(err.to_string(), "fin du rappel");
    Ok(())
}

#[test]
fn hevc_parallele_accepte_arrets_et_reprises() -> Result<()> {
    let source = vibe_lib_core::Media::new(Path::new("tests/media/b265.mp4"), None)?;
    // Arrêter pendant les premières images, au milieu d’un groupe et
    // pendant le vidage. Chaque nouvelle ouverture doit repartir du bon PTS.
    for (start, limit) in [(0, 1), (439_999, 4), (1_520_000, 11), (1_960_000, 1)] {
        let first = ((start + 39_999) / 40_000) * 40_000;
        let mut count = 0;
        source.select(Video, None, start)?.unwrap().video_ref(|f| {
            assert_eq!(f.pts, first - start + count * 40_000);
            count += 1;
            Ok(count < limit)
        })?;
        assert_eq!(count, limit);
    }
    let failure = source
        .select(Video, None, 0)?
        .unwrap()
        .video_ref(|_| anyhow::bail!("arrêt HEVC"))
        .unwrap_err();
    assert_eq!(failure.to_string(), "arrêt HEVC");
    let mut frames = 0;
    source.select(Video, None, 0)?.unwrap().video_ref(|f| {
        assert_eq!(f.pts, frames * 40_000);
        frames += 1;
        Ok(true)
    })?;
    assert_eq!(frames, 50);
    Ok(())
}

#[test]
fn arret_en_cours_de_lot_video_possedee() -> Result<()> {
    for name in ["b264.mp4", "b265.mp4"] {
        let file = format!("tests/media/{name}");
        let open = || Input::select(Path::new(&file), Video, None);
        let mut frames = Vec::new();
        open()?.unwrap().video(|frame| {
            assert_eq!(frame.pts, frames.len() as i64 * 40_000);
            frames.push(frame);
            Ok(frames.len() < 19)
        })?;
        assert_eq!(frames.len(), 19);
        let mut index = 0;
        let err = open()?
            .unwrap()
            .video_ref(|f| {
                assert_eq!(f, &frames[index]);
                index += 1;
                anyhow::ensure!(index < 19, "interruption dans un lot");
                Ok(true)
            })
            .unwrap_err();
        assert_eq!(err.to_string(), "interruption dans un lot");
        assert_eq!(index, 19);
    }
    Ok(())
}

#[test]
fn reserve_initiale_videe_meme_en_fin_de_fichier() -> Result<()> {
    for name in ["tests/media/b264.mp4", "tests/media/b265.mp4"] {
        let media = vibe_lib_core::Media::new(Path::new(name), None)?;
        let mut reference = Vec::new();
        media.select(Video, None, 0)?.unwrap().video(|frame| {
            reference.push(frame);
            Ok(true)
        })?;
        // Réserve incomplète, exactement pleine, puis premier lot suivant.
        for remaining in [1, 6, 7, 8] {
            let tail = &reference[reference.len() - remaining..];
            let start = tail[0].pts;
            let mut seen = 0;
            media.select(Video, None, start)?.unwrap().video_ref(|f| {
                assert_eq!(f.pts + start, tail[seen].pts);
                assert_eq!(f.pixels, tail[seen].pixels);
                seen += 1;
                Ok(true)
            })?;
            assert_eq!(seen, remaining);
        }
    }
    Ok(())
}
