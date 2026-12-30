//! Comparer chaque plan YUV à la sortie brute d'un décodeur de référence.
#![forbid(unsafe_code)]
use rust_h265::PixelData::{U8, U16};
use std::io::{self, Read};

fn main() {
    let path = std::env::args_os().nth(1).unwrap();
    let mode = std::env::args().nth(2);
    let hd = mode.as_deref() == Some("--hd");
    let parallel = hd || mode.as_deref() == Some("--parallel");
    let data = std::fs::read(&path).unwrap();
    let mut reference = io::stdin().lock();
    let mut scratch = Vec::new();
    let mut frames = 0;
    let mut bytes = 0;
    let mut compare = |y: &[u8], u: &[u8], v: &[u8]| {
        frames += 1;
        for (i, p) in [y, u, v].into_iter().enumerate() {
            assert!(!p.is_empty());
            scratch.resize(p.len(), 0);
            reference.read_exact(&mut scratch).unwrap();
            if let Some(pos) = p.iter().zip(&scratch).position(|(a, b)| a != b) {
                panic!(
                    "image {frames}, plan {i}, octet {pos}, {} au lieu de {}",
                    p[pos], scratch[pos]
                );
            }
            bytes += p.len();
        }
    };
    if std::path::Path::new(&path).extension().unwrap() == "h264" {
        use rust_h264::{decoder::OrderedDecoder, nal::parse_annex_b};
        let mut emit = |f: rust_h264::decoder::Frame| compare(&f.y, &f.u, &f.v);
        if parallel {
            let threads = if cfg!(target_os = "macos") {
                std::thread::available_parallelism()
                    .map_or(2, |n| n.get().clamp(2, if hd { 3 } else { 5 }))
            } else {
                2
            };
            let mut d = rust_h264::threading::ThreadedDecoder::with_max_depth(threads, 4);
            for n in parse_annex_b(&data) {
                d.decode_nal(&n).unwrap().into_iter().for_each(&mut emit);
            }
            d.flush_checked().unwrap().into_iter().for_each(emit);
        } else {
            let mut d = OrderedDecoder::<()>::with_max_depth(4);
            for n in parse_annex_b(&data) {
                d.decode_nal(&n).unwrap().into_iter().for_each(&mut emit);
            }
            d.flush().into_iter().for_each(emit);
        }
    } else {
        let mut d = rust_h265::Decoder::new()
            .with_display_order()
            .with_threads(if parallel { 2 } else { 1 });
        let mut emit = |f: rust_h265::Frame| match (f.y, f.u, f.v) {
            (U8(y), U8(u), U8(v)) => compare(&y, &u, &v),
            (U16(y), U16(u), U16(v)) => {
                let bytes = |plane: Vec<u16>| {
                    plane
                        .into_iter()
                        .flat_map(u16::to_le_bytes)
                        .collect::<Vec<_>>()
                };
                compare(&bytes(y), &bytes(u), &bytes(v));
            }
            _ => panic!("Profondeurs de plans différentes"),
        };
        for n in rust_h265::parse_annex_b(&data) {
            d.decode_nal(&n).unwrap();
            while let Some(f) = d.next_output() {
                emit(f);
            }
        }
        while let Some(f) = d.flush() {
            emit(f);
        }
        assert!(d.next_error().is_none());
    }
    assert_eq!(reference.read(&mut [0]).unwrap(), 0);
    println!("{frames} {bytes}");
}
