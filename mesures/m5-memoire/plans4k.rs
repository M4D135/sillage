//! Mesure isolée sur une image intra 4K. Le décodeur est conservé pendant les vingt passages.
#![forbid(unsafe_code)]
use std::{env, fs, hint::black_box};
use vibe_autonome::Mpeg2;
fn checksum(lines: impl Iterator<Item = impl AsRef<[u8]>>) -> u64 {
    lines
        .map(|r| r.as_ref().iter().map(|&x| u64::from(x)).sum::<u64>())
        .sum()
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let bytes = fs::read(args.next().unwrap())?;
    let mode = args.next().unwrap();
    let mut decoder = Mpeg2::default();
    let mut sum = 0;
    for _ in 0..20 {
        let value = if mode == "vue" {
            let frame = decoder.decode_view(&bytes)?;
            assert_eq!((frame.width(), frame.height()), (3840, 2160));
            checksum(frame.rows().into_iter().flatten())
        } else {
            assert_eq!(mode, "copie");
            let frame = decoder.decode(&bytes)?;
            assert_eq!((frame.width, frame.height), (3840, 2160));
            checksum(frame.planes.iter())
        };
        sum += black_box(value);
    }
    println!("{sum}");
    Ok(())
}
