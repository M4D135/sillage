use vibe_lib_core::{Input, Inventory, LocalFile, TrackKind};

#[test]
fn flac_51_and_71_keep_every_speaker_and_refuse_invalid_buses() {
    for channels in [6, 8] {
        let file = LocalFile(format!("tests/media/impulsions-{channels}.mkv"));
        let (media, width) = Inventory::read_for_tv(&file).unwrap();
        assert_eq!(width, channels);
        let id = media.choice(TrackKind::Audio).unwrap().id;
        assert!(
            Inventory::read(&file)
                .unwrap()
                .choice(TrackKind::Audio)
                .unwrap()
                .refusal
                .is_some()
        );
        let open = || {
            Input::seekable(&file, TrackKind::Audio, id, 0)
                .unwrap()
                .unwrap()
        };
        let mut frames = Vec::new();
        open()
            .audio_bus::<8>(width, |hz, data| {
                assert_eq!(hz, 48000);
                frames.extend_from_slice(data);
                Ok(frames.len() < 4800)
            })
            .unwrap();
        assert!(frames.len() >= 4800);
        for (i, frame) in frames[..4800].iter().enumerate() {
            for (lane, &sample) in frame.iter().enumerate() {
                let expected = if lane < channels && i == 240 + lane * 480 {
                    0.0625
                } else {
                    0.
                };
                assert!(
                    (sample - expected).abs() < 0.0001,
                    "{width} voies, position {i}, canal {lane}, échantillon {sample}"
                );
            }
        }
        assert!(open().audio_bus::<2>(width, |_, _| Ok(false)).is_err());
        assert!(
            open()
                .audio_bus::<8>(if width == 6 { 8 } else { 6 }, |_, _| Ok(false))
                .is_err()
        );
    }
}

// Le groupe Matroska commence avec de l’audio avant l’image clé. Son horloge
// diffère de CueTime et CueRelativePosition pointe au-delà de Timestamp.
#[test]
fn matroska_seek_matches_the_continuous_picture_in_two_groups() {
    let file = LocalFile("tests/media/repere.mkv");
    let (media, width) = Inventory::read_for_tv(&file).unwrap();
    assert_eq!(width, 6);
    let id = media.playable().unwrap();
    let decode = |start: i64| {
        let mut frames = Vec::new();
        Input::seekable(&file, TrackKind::Video, id, start)
            .unwrap()
            .unwrap()
            .pictures(|pic| {
                let mut px = vec![0; pic.width() * pic.height()];
                pic.write_rgba(&mut px)?;
                frames.push((start + pic.pts, px));
                Ok(start == 0 || frames.len() < 3)
            })
            .unwrap();
        frames
    };
    let all = decode(0);
    for start in [1_100_000, 2_100_000] {
        let seek = decode(start);
        assert_eq!(seek.len(), 3);
        assert!((seek[0].0 - start).abs() < 42_000);
        for (ts, frame) in seek {
            let at = all.iter().find(|f| f.0 == ts).expect("date connue");
            assert!(at.1 == frame, "image différente à {ts}");
        }
        let audio = media.choice(TrackKind::Audio).unwrap().id;
        let mut pcm = Vec::new();
        Input::seekable(&file, TrackKind::Audio, audio, start)
            .unwrap()
            .unwrap()
            .audio_bus::<8>(6, |_, samples| {
                pcm.extend_from_slice(samples);
                Ok(pcm.len() < 4800)
            })
            .unwrap();
        for lane in 0..6 {
            let first = pcm.iter().position(|f| f[lane] > 0.05).unwrap();
            assert!(
                first.abs_diff(240 + lane * 480) <= 48,
                "voie {lane}, échantillon {first}"
            );
        }
    }
}
