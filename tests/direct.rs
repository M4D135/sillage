use anyhow::Result;
use sillage::Input;
use std::io::{Cursor, Read};
use symphonia::core::formats::TrackType::{Audio, Video};

const TS: &[u8] = include_bytes!("flux/avc.ts");

// Une entrée sans Seek peut fractionner même l'en-tête d'un paquet.
struct Partial(Cursor<&'static [u8]>);
impl Read for Partial {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let len = buf.len().min(37);
        self.0.read(&mut buf[..len])
    }
}
#[test]
fn live_transport_without_seek_keeps_timestamps_and_pcm() -> Result<()> {
    let source = || Partial(Cursor::new(TS));
    let mut pulses = Vec::new();
    let mut n = 0;
    Input::live_ts(source(), Audio, 256)?.audio(|hz, s| {
        assert_eq!(hz, 48000);
        for f in s {
            if f[0].abs() >= 0.25 && pulses.last().is_none_or(|&prev| n - prev > 4800) {
                pulses.push(n);
            }
            n += 1;
        }
        Ok(true)
    })?;
    let mut frames = 0;
    let mut flashes = vec![];
    Input::live_ts(source(), Video, 256)?.video(|f| {
        assert_eq!(f.pts, 21334 + frames * 40000);
        if f.pixels.iter().all(|p| p & 0xe0e0e0 == 0xe0e0e0) {
            flashes.push(f.pts);
        }
        frames += 1;
        Ok(true)
    })?;
    assert_eq!((n, frames), (193536, 100));
    assert_eq!((pulses.len(), flashes.len()), (2, 2));
    for (p, f) in pulses.iter().zip(flashes) {
        assert!((sillage::micros(*p, 48000) - f).abs() <= 1);
    }
    Ok(())
}

#[test]
fn live_rejects_another_pcr_pid_and_incomplete_packets() {
    assert!(Input::live_ts(Cursor::new(TS), Audio, 257).is_err());
    let partial = Input::live_ts(Cursor::new(&TS[..TS.len() - 1]), Video, 256).unwrap();
    assert!(partial.video(|_| Ok(true)).is_err());
}
