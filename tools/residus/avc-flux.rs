//! Flux Annex B de laboratoire. L’ordre vient du POC, sans métadonnées MP4.
#![forbid(unsafe_code)]
use rust_h264::{
    decoder::{Frame, OrderedDecoder},
    nal::parse_annex_b,
    threading::ThreadedDecoder,
};
use std::hint::black_box;

fn main() {
    let path = std::env::args_os().nth(1).unwrap();
    let check = std::env::args_os().nth(2).is_some();
    let data = std::fs::read(path).unwrap();
    let threads: usize = std::env::var("SILLAGE_LAB_THREADS")
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=2).contains(&threads));
    let mut count = 0;
    let mut crc = crc32fast::Hasher::new();
    let mut emit = |frame: Frame| {
        if check {
            for plane in [&frame.y, &frame.u, &frame.v] {
                crc.update(plane);
            }
        }
        count += 1;
        black_box(frame);
    };
    let nals = parse_annex_b(&data);
    // Les mires ont au plus trois images B entre deux références.
    if threads == 1 {
        let mut decoder = OrderedDecoder::<()>::with_max_depth(4);
        for n in &nals {
            decoder
                .decode_nal(n)
                .unwrap()
                .into_iter()
                .for_each(&mut emit);
        }
        decoder.flush().into_iter().for_each(&mut emit);
    } else {
        let mut decoder = ThreadedDecoder::with_max_depth(threads, 4);
        for n in &nals {
            decoder
                .decode_nal(n)
                .unwrap()
                .into_iter()
                .for_each(&mut emit);
        }
        decoder.flush().into_iter().for_each(&mut emit);
    }
    assert_eq!(count, 200);
    println!("{count} {:08x}", crc.finalize());
}
