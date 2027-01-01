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
