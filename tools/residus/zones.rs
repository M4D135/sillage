//! Fraction de pixels couverte par les groupes modifiés sur 199 transitions YUV420p.
#![forbid(unsafe_code)]
use std::io::Read;
fn main() {
    let h: usize = std::env::args().nth(1).unwrap().parse().unwrap();
    assert!(matches!(h, 720 | 1080));
    let w = h * 16 / 9;
    let mut prev = vec![0u8; w * h * 3 / 2];
    let mut cur = prev.clone();
    let mut input = std::io::stdin().lock();
    input.read_exact(&mut prev).unwrap();
    let mut stats = vec![];
    for _ in 1..200 {
        input.read_exact(&mut cur).unwrap();
        let mut dirty = [0usize; 3];
        for y in 0..h / 2 {
            for x in (0..w).step_by(64) {
                let mut mask = 0u32;
                for i in 0..4 {
                    let y1 = y * w * 2 + x + i * 16;
                    let u = w * h + y * w / 2 + x / 2 + i * 8;
                    let v = u + w * h / 4;
                    if [(y1, 16), (y1 + w, 16), (u, 8), (v, 8)]
                        .iter()
                        .any(|&(p, n)| cur[p..p + n] != prev[p..p + n])
                    {
                        mask |= 1 << i
                    }
                }
                dirty[0] += mask.count_ones() as usize;
                dirty[1] += 2 * (usize::from(mask & 3 != 0) + usize::from(mask & 12 != 0));
                dirty[2] += 4 * usize::from(mask != 0);
            }
        }
        stats.push(dirty);
        std::mem::swap(&mut cur, &mut prev);
    }
    for i in 0..3 {
        stats.sort_by_key(|s| s[i]);
        let k = 3200.0 / (w * h) as f64;
        println!(
            "{} {:.1} {:.1} {:.1} {:.1} {:.1}",
            16 << i,
            k * stats[0][i] as f64,
            k * stats[99][i] as f64,
            k * stats[185][i] as f64,
            k * stats[198][i] as f64,
            k * stats.iter().map(|s| s[i]).sum::<usize>() as f64 / 199.0
        );
    }
}
