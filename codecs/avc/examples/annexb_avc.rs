//! Decodes the first pictures of an Annex B file, then prints how many came
//! out and a digest of their samples. There is no player around it, so it
//! builds for a bare target: to train a profile under an emulator, or to
//! check that two builds agree.
//!
//! ```sh
//! cargo run --release -p rust_h264 --example annexb_avc -- FILE THREADS PICTURES
//! ```
#![forbid(unsafe_code)]
use rust_h264::decoder::{Frame, OrderedDecoder};
use rust_h264::nal::{parse_annex_b, NalUnitType};
use rust_h264::threading::ThreadedDecoder;

/// Reordering depth of the player for the measured films.
const DEPTH: usize = 4;

#[derive(Default)]
struct Digest {
    pictures: usize,
    hash: u64,
}

impl Digest {
    fn add(&mut self, frame: &Frame) {
        self.pictures += 1;
        for bytes in [&frame.y, &frame.u, &frame.v]
            .into_iter()
            .flat_map(|plane| plane.chunks(8))
        {
            let mut word = [0; 8];
            word[..bytes.len()].copy_from_slice(bytes);
            self.hash = (self.hash ^ u64::from_le_bytes(word))
                .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                .rotate_left(29);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, threads, pictures] = args.as_slice() else {
        return Err("usage: annexb_avc FILE THREADS PICTURES".into());
    };
    let (threads, pictures): (usize, usize) = (threads.parse()?, pictures.parse()?);
    let data = std::fs::read(file)?;
    let nals = parse_annex_b(&data);
    let mut started = 0;
    let nals = nals.iter().take_while(|nal| {
        // first_mb_in_slice is 0, a single 1 bit, on the first slice only
        let slice = matches!(
            nal.nal_unit_type,
            NalUnitType::Slice | NalUnitType::SliceIdr
        );
        started += usize::from(slice && nal.rbsp.first().is_some_and(|b| b & 0x80 != 0));
        started <= pictures
    });
    let mut digest = Digest::default();
    if threads > 1 {
        let mut decoder = ThreadedDecoder::with_max_depth(threads, DEPTH);
        for nal in nals {
            decoder.decode_nal(nal)?.iter().for_each(|f| digest.add(f));
        }
        decoder.flush_checked()?.iter().for_each(|f| digest.add(f));
    } else {
        let mut decoder = OrderedDecoder::<()>::with_max_depth(DEPTH);
        for nal in nals {
            decoder.decode_nal(nal)?.iter().for_each(|f| digest.add(f));
        }
        decoder.flush().iter().for_each(|f| digest.add(f));
    }
    println!("{} {:016x}", digest.pictures, digest.hash);
    Ok(())
}
