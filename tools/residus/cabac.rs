#![allow(dead_code)]
#[path = "cabac_tables.rs"]
mod cabac_tables;
mod mask;
#[path = "cabac.rs"]
mod reference;
mod wide;

use std::hint::black_box;

fn rnd(r: &mut u32) -> u8 {
    *r = r.wrapping_mul(1664525).wrapping_add(1013904223);
    (*r >> 24) as u8
}
fn main() {
    let mut seed = 42;
    let data: Vec<_> = (0..1 << 19).map(|_| rnd(&mut seed)).collect();
    let sizes = [(0, 16), (1, 15), (2, 16), (3, 4), (3, 8), (4, 15), (5, 64)];
    for i in 0..8192 {
        let v = &data[..if i % 3 == 0 { i % 40 } else { data.len() }];
        let mut a = reference::CabacReader::new(v, i % 10);
        let mut b = mask::CabacReader::new(v, i % 10);
        let mut s: [u8; 1024] = std::array::from_fn(|_| rnd(&mut seed) & 127);
        let mut t = s;
        let mut u = s;
        let mut c = wide::CabacReader::new(v, i % 10);
        for j in 0..32 {
            let (cat, n) = sizes[(j + i) % 7];
            let field = i % 2 == 1;
            let x = a.decode_residual_cabac_field(&mut s, cat, n, field);
            assert_eq!(x, c.decode_residual_cabac_field(&mut u, cat, n, field));
            assert_eq!(s, u);
            assert_eq!(x, b.decode_residual_cabac_field(&mut t, cat, n, field));
            assert_eq!(s, t);
        }
    }
    println!("ok 262144");
    macro_rules! run {
        ($mod:ident) => {{
            let start = std::time::Instant::now();
            let mut sum = 0u64;
            for i in 0..32usize {
                let mut a = $mod::CabacReader::new(black_box(&data), i * 32);
                let mut s = [29u8; 1024];
                for j in 0..4096 {
                    let (cat, n) = sizes[(i + j) % 7];
                    let (out, count) = a.decode_residual_cabac_field(&mut s, cat, n, false);
                    black_box(out);
                    sum += count as u64;
                }
            }
            println!(
                "{} {} {}",
                stringify!($mod),
                sum,
                start.elapsed().as_nanos()
            );
        }};
    }
    for i in 0..36 {
        if i % 3 == 0 {
            run!(wide);
            run!(reference);
            run!(mask);
        } else if i % 3 == 1 {
            run!(reference);
            run!(mask);
            run!(wide);
        } else {
            run!(mask);
            run!(wide);
            run!(reference);
        }
    }
}
