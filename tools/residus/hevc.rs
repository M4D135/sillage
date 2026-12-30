#![forbid(unsafe_code)]
use rust_h265::{Decoder, Frame, PixelData, parse_annex_b};
use std::hint::black_box;
fn main() {
    let path = std::env::args_os().nth(1).unwrap();
    let check = std::env::args_os().nth(2).is_some();
    let data = std::fs::read(path).unwrap();
    let threads = std::env::var("SILLAGE_LAB_THREADS").map_or(1, |s| s.parse::<usize>().unwrap());
    assert!((1..=4).contains(&threads));
    let mut dec = Decoder::new().with_display_order().with_threads(threads);
    let mut count = 0;
    let mut crc = crc32fast::Hasher::new();
    let mut emit = |frame: Frame| {
        if check {
            for plane in [&frame.y, &frame.u, &frame.v] {
                let PixelData::U8(data) = plane else { panic!() };
                crc.update(data);
            }
        }
        count += 1;
        black_box(frame);
    };
    for n in parse_annex_b(&data) {
        dec.decode_nal(&n).unwrap();
        while let Some(f) = dec.next_output() {
            emit(f);
        }
    }
    while let Some(f) = dec.flush() {
        emit(f);
    }
    assert!(dec.next_error().is_none());
    assert_eq!(count, 200);
    println!("{count} {:08x}", crc.finalize());
}
