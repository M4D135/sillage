//! Entrées publiques du moteur, sur trois mires sans piste audio.
use std::io::Cursor;
use std::path::Path;
use vibe_lib_core::{Input, Inventory, LocalFile, TrackKind};

fn check(mut input: Input) {
    input.strict = true;
    input.hardware = true;
    let mut frames = 0;
    let mut first = None;
    input
        .pictures(|p| {
            assert_eq!((p.width(), p.height()), (64, 48));
            assert_eq!(p.pts, frames * 40_000);
            assert!(!p.from_hardware());
            let mut pixels = vec![0; 64 * 48];
            p.write_rgba(&mut pixels)?;
            assert!(pixels.iter().any(|&v| v != pixels[0]));
            if frames == 0 {
                first = Some(pixels);
            } else if frames == 7 {
                assert_ne!(first.as_ref(), Some(&pixels));
            }
            frames += 1;
            Ok(true)
        })
        .unwrap();
    assert_eq!(frames, 8);
}

#[test]
fn direct_mpeg2() {
    let stream = Cursor::new(include_bytes!("../autonome/tests/mires/mpeg2.ts").as_slice());
    let (inventory, input) = Input::direct_video(stream).unwrap();
    inventory.playable().unwrap();
    check(input);
}

#[test]
fn local_visual_and_main10() {
    for name in ["visual.avi", "main10.mkv"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("autonome/tests/mires")
            .join(name);
        let source = LocalFile(path);
        let id = Inventory::read(&source).unwrap().playable().unwrap();
        check(
            Input::seekable(&source, TrackKind::Video, id, 0)
                .unwrap()
                .unwrap(),
        );
    }
}
