//! Banc isolé sur plans préalloués. Aucun lien avec les décodeurs ou le lecteur.
#![forbid(unsafe_code)]
use std::{hint::black_box, time::Instant};

#[inline(always)]
fn px(y: u8, rv: i32, gd: i32, bu: i32) -> u32 {
    let c = 298 * (i32::from(y) - 16) + 128;
    let clip = |v: i32| (v >> 8).clamp(0, 255) as u32;
    (clip(c + rv) << 16) | (clip(c - gd) << 8) | clip(c + bu)
}

fn blocks(w: usize, y: &[u8], u: &[u8], v: &[u8], out: &mut [u32]) {
    let cw = w.div_ceil(2);
    for (by, orows) in out.chunks_mut(2 * w).enumerate() {
        let (o0, o1) = orows.split_at_mut(w);
        let y0 = &y[2 * by * w..][..w];
        let y1 = if o1.is_empty() {
            y0
        } else {
            &y[(2 * by + 1) * w..][..w]
        };
        let (ur, vr) = (&u[by * cw..][..cw], &v[by * cw..][..cw]);
        for cx in 0..cw {
            let (d, e) = (i32::from(ur[cx]) - 128, i32::from(vr[cx]) - 128);
            let (rv, gd, bu) = (409 * e, 100 * d + 208 * e, 516 * d);
            let x = 2 * cx;
            o0[x] = px(y0[x], rv, gd, bu);
            let right = x + 1 < w;
            if right {
                o0[x + 1] = px(y0[x + 1], rv, gd, bu)
            }
            if !o1.is_empty() {
                o1[x] = px(y1[x], rv, gd, bu);
                if right {
                    o1[x + 1] = px(y1[x + 1], rv, gd, bu)
                }
            }
        }
    }
}

fn median(v: &mut [u128]) -> u128 {
    v.sort_unstable();
    v[v.len() / 2]
}
fn main() {
    let mut seed = 0x9ab8u64;
    let mut make = |count: usize| -> Vec<u8> {
        (0..count)
            .map(|_| {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                (seed >> 56) as u8
            })
            .collect()
    };
    for (w, h) in [
        (1usize, 1usize),
        (1, 17),
        (37, 1),
        (3, 7),
        (317, 238),
        (319, 241),
        (1280, 720),
        (1920, 1080),
    ] {
        let uv = w.div_ceil(2) * h.div_ceil(2);
        let (y, u, v) = (make(w * h), make(uv), make(uv));
        let mut a = vec![0; w * h];
        let mut b = vec![0; w * h];
        let mut ta = Vec::new();
        let mut tb = Vec::new();
        let count = if h >= 720 { 175 } else { 1 };
        for i in 0..count + 4 {
            for j in [0, 1] {
                let first = (i + j) % 2 == 0;
                let start = Instant::now();
                if first {
                    rows(
                        w,
                        black_box(&y),
                        black_box(&u),
                        black_box(&v),
                        black_box(&mut a),
                    );
                    black_box(&a);
                } else {
                    blocks(
                        w,
                        black_box(&y),
                        black_box(&u),
                        black_box(&v),
                        black_box(&mut b),
                    );
                    black_box(&b);
                }
                let ns = start.elapsed().as_nanos();
                if i >= 4 {
                    if first { ta.push(ns) } else { tb.push(ns) }
                }
            }
            assert_eq!(a, b, "non concordant {w}x{h}");
        }
        let (ma, mb) = (median(&mut ta), median(&mut tb));
        let mad = |v: &[u128], center: u128| {
            median(&mut v.iter().map(|x| x.abs_diff(center)).collect::<Vec<_>>())
        };
        println!(
            "{w}x{h}\t{count}\t{ma}\t{}\t{mb}\t{}\tidentique",
            mad(&ta, ma),
            mad(&tb, mb)
        );
    }
}
fn rows(w: usize, y: &[u8], u: &[u8], v: &[u8], pixels: &mut [u32]) {
    let cw = w.div_ceil(2);
    for (row, (luma, rgb)) in y
        .chunks_exact(w)
        .zip(pixels.chunks_exact_mut(w))
        .enumerate()
    {
        let start = row / 2 * cw;
        let cb = &u[start..start + cw];
        let cr = &v[start..start + cw];
        let (ys, tail) = luma.as_chunks::<2>();
        let (pairs, last) = rgb.as_chunks_mut::<2>();
        for (((pair, ys), &u), &v) in pairs.iter_mut().zip(ys).zip(cb).zip(cr) {
            *pair = ys.map(|y| pixel(y, u, v));
        }
        if let [y] = tail {
            last[0] = pixel(*y, cb[cw - 1], cr[cw - 1]);
        }
    }
}
#[inline]
fn pixel(y: u8, u: u8, v: u8) -> u32 {
    let c = 298 * (i32::from(y) - 16) + 128;
    let d = i32::from(u) - 128;
    let e = i32::from(v) - 128;
    let channel = |value: i32| (value >> 8).clamp(0, 255) as u32;
    (channel(c + 409 * e) << 16) | (channel(c - 100 * d - 208 * e) << 8) | channel(c + 516 * d)
}
