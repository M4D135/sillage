//! Decodes the first pictures of an Annex B file, then prints how many came
//! out and a digest of their samples. There is no player around it, so it
//! builds for a bare target: to train a profile under an emulator, or to
//! check that two builds agree.
//!
//! ```sh
//! cargo run --release -p rust_h265 --example annexb_hevc -- FILE THREADS PICTURES
//! ```
#![forbid(unsafe_code)]
use rust_h265::{Decoder, Frame, PixelData, parse_annex_b};

#[derive(Default)]
struct Digest {
    pictures: usize,
    hash: u64,
}

impl Digest {
    fn word(&mut self, word: u64) {
        self.hash = (self.hash ^ word)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(29);
    }

    fn add(&mut self, frame: &Frame) {
        self.pictures += 1;
        for plane in [&frame.y, &frame.u, &frame.v] {
            match plane {
                PixelData::U8(samples) => {
                    for bytes in samples.chunks(8) {
                        let mut word = [0; 8];
                        word[..bytes.len()].copy_from_slice(bytes);
                        self.word(u64::from_le_bytes(word));
                    }
                }
                PixelData::U16(samples) => samples.iter().for_each(|&s| self.word(s.into())),
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, threads, pictures] = args.as_slice() else {
        return Err("usage: annexb_hevc FILE THREADS PICTURES".into());
    };
    let (threads, pictures): (usize, usize) = (threads.parse()?, pictures.parse()?);
    let data = std::fs::read(file)?;
    let mut decoder = Decoder::new().with_display_order().with_threads(threads);
    let mut digest = Digest::default();
    let mut started = 0;
    for nal in &parse_annex_b(&data) {
        // The first bit is first_slice_segment_in_pic_flag
        let first = nal.rbsp.first().is_some_and(|b| b & 0x80 != 0);
        started += usize::from(nal.nal_unit_type.is_vcl() && first);
        if started > pictures {
            break;
        }
        decoder.decode_nal(nal)?;
        while let Some(frame) = decoder.next_output() {
            digest.add(&frame);
        }
    }
    while let Some(frame) = decoder.flush() {
        digest.add(&frame);
    }
    println!("{} {:016x}", digest.pictures, digest.hash);
    Ok(())
}
