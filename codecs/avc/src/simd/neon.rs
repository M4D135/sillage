//! Hand-written NEON (aarch64) motion-compensation kernels.
//!
//! Covers the luma half-pel and quarter-pel filters, chroma bilinear
//! interpolation, bi-prediction averaging, and the deblocking filters
//! with the transposes for vertical edges. Kernels not implemented here
//! (explicit bi-prediction) re-export the scalar reference. Luma
//! kernels process 8 pixels per iteration with a scalar tail. All are
//! bit-exact with `scalar.rs` (checked against it on random input in
//! `mod.rs`, and by the golden corpus digest test).

#![allow(dead_code)]

use core::arch::aarch64::*;

use crate::inter_pred::{avg, clip_u8, fir6};

use super::scalar::hv_sample;

/// Blocks of an MB whose motion vector differs from that of the block on
/// their left (first mask) or above them (second one): by 4 or more
/// horizontally, or by `limit_y` or more vertically. One bit per 4x4 block,
/// in raster order.
///
/// Each array holds the 16 vectors of an MB in block order. Those of `cur`
/// are compared with those of `across` inside the MB, and with those of
/// `left` and `top` beyond its edges.
#[inline]
pub fn mv_edges(
    cur: &[[i16; 2]; 16],
    across: &[[i16; 2]; 16],
    left: &[[i16; 2]; 16],
    top: &[[i16; 2]; 16],
    limit_y: u16,
) -> [u16; 2] {
    // SAFETY: NEON is part of this target. Each `vld2q_s64` reads 32 bytes of
    // one half of a 64-byte array.
    unsafe {
        // Two rows of blocks: vectors 0 1 4 5, then 2 3 6 7
        let half = |mb: &[[i16; 2]; 16], i: usize| {
            let rows = vld2q_s64(mb.as_ptr().add(8 * i).cast());
            [rows.0, rows.1].map(|row| vreinterpretq_s16_s64(row))
        };
        let rows = |mb| {
            let ([a, b], [c, d]) = (half(mb, 0), half(mb, 1));
            [a, b, c, d]
        };
        let limit = vreinterpretq_u16_u32(vdupq_n_u32(u32::from(limit_y) << 16 | 4));
        // Components too far apart. The difference is exact as a u16.
        let far = |a, b| vcgeq_u16(vreinterpretq_u16_s16(vabdq_s16(a, b)), limit);
        // One byte per block, 0xff if either component is too far, keeping
        // the bit of the block in each half
        let bits = vreinterpretq_u8_u64(vdupq_n_u64(0x8040_2010_0804_0201));
        let blocks = |rows: [uint16x8_t; 4]| {
            let [a, b] = [vpmaxq_u16(rows[0], rows[1]), vpmaxq_u16(rows[2], rows[3])];
            let bytes = vuzp1q_u8(vreinterpretq_u8_u16(a), vreinterpretq_u8_u16(b));
            vandq_u8(bytes, bits)
        };

        let (q, p, l) = (rows(cur), rows(across), rows(left));
        let [_, t] = half(top, 1);
        let beside = blocks([0, 1, 2, 3].map(|r| far(q[r], vextq_s16::<6>(l[r], p[r]))));
        let above = blocks([
            far(q[0], t),
            far(q[1], p[0]),
            far(q[2], p[1]),
            far(q[3], p[2]),
        ]);
        let sums = vpaddq_u8(beside, above);
        let sums = vpaddq_u8(sums, sums);
        let masks = vreinterpretq_u16_u8(vpaddq_u8(sums, sums));
        [vgetq_lane_u16::<0>(masks), vgetq_lane_u16::<1>(masks)]
    }
}

/// Apply explicit weighted prediction in place (spec 8.4.2.3.1).
#[inline]
pub fn weighted_uni(pred: &mut [u8], denom: u32, weight: i32, offset: i32) {
    if offset == 0 && denom <= 7 && weight == (1 << denom) {
        return;
    }
    if denom <= 7 && (-128..=127).contains(&weight) && (-128..=127).contains(&offset) {
        let n = pred.len();
        let mut i = 0;
        let round: i16 = if denom == 0 { 0 } else { 1i16 << (denom - 1) };
        let neg_shift: i16 = -(denom as i16);
        let w = weight as i16;
        let o = offset as i16;
        // SAFETY: `i + 16 <= n` / `i + 8 <= n` stays within `pred`.
        // Range check: p in 0..=255, w in -128..=127, round in 0..=64, o in -128..=127:
        // - denom == 0: p*w + o in -32768..=32512 (fits in i16)
        // - denom >= 1: p*w + round in -32576..=32449 (fits in i16), then >> denom + o in -16416..=16351 (fits in i16).
        unsafe {
            let vround = vdupq_n_s16(round);
            let vshift = vdupq_n_s16(neg_shift);
            let voff = vdupq_n_s16(o);
            let apply8 = |x: uint8x8_t| -> uint8x8_t {
                let mut acc = vmulq_n_s16(vreinterpretq_s16_u16(vmovl_u8(x)), w);
                if denom > 0 {
                    acc = vshlq_s16(vaddq_s16(acc, vround), vshift);
                }
                vqmovun_s16(vaddq_s16(acc, voff))
            };
            while i + 16 <= n {
                let p = pred.as_mut_ptr().add(i);
                let v = vld1q_u8(p);
                let res = vcombine_u8(apply8(vget_low_u8(v)), apply8(vget_high_u8(v)));
                vst1q_u8(p, res);
                i += 16;
            }
            if i + 8 <= n {
                let p = pred.as_mut_ptr().add(i);
                vst1_u8(p, apply8(vld1_u8(p)));
                i += 8;
            }
        }
        if i < n {
            super::scalar::weighted_uni(&mut pred[i..], denom, weight, offset);
        }
        return;
    }
    super::scalar::weighted_uni(pred, denom, weight, offset);
}

/// Apply explicit weighted bi-prediction (spec 8.4.2.3.2).
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn weighted_bi(
    pred_l0: &[u8],
    pred_l1: &[u8],
    output: &mut [u8],
    log2_denom: u32,
    w0: i32,
    o0: i32,
    w1: i32,
    o1: i32,
) {
    let offset = (o0 + o1 + 1) >> 1;
    if log2_denom <= 7 && offset == 0 && w0 == (1 << log2_denom) && w1 == (1 << log2_denom) {
        return bi_pred_avg(pred_l0, pred_l1, output);
    }
    if log2_denom <= 7
        && (-128..=127).contains(&w0)
        && (-128..=127).contains(&w1)
        && (-128..=127).contains(&o0)
        && (-128..=127).contains(&o1)
    {
        let n = output.len().min(pred_l0.len()).min(pred_l1.len());
        let mut i = 0;
        let round = 1i32 << log2_denom;
        let neg_shift = -((log2_denom + 1) as i32);
        // SAFETY: all loads and stores stay within `n`.
        unsafe {
            let vround = vdupq_n_s32(round);
            let vshift = vdupq_n_s32(neg_shift);
            let voff = vdupq_n_s32(offset);
            while i + 8 <= n {
                let va = vreinterpretq_s16_u16(vmovl_u8(vld1_u8(pred_l0.as_ptr().add(i))));
                let vb = vreinterpretq_s16_u16(vmovl_u8(vld1_u8(pred_l1.as_ptr().add(i))));
                let lo = vmlal_n_s16(
                    vmlal_n_s16(vround, vget_low_s16(va), w0 as i16),
                    vget_low_s16(vb),
                    w1 as i16,
                );
                let hi = vmlal_n_s16(
                    vmlal_n_s16(vround, vget_high_s16(va), w0 as i16),
                    vget_high_s16(vb),
                    w1 as i16,
                );
                let lo = vaddq_s32(vshlq_s32(lo, vshift), voff);
                let hi = vaddq_s32(vshlq_s32(hi, vshift), voff);
                let res = vqmovn_u16(vcombine_u16(vqmovun_s32(lo), vqmovun_s32(hi)));
                vst1_u8(output.as_mut_ptr().add(i), res);
                i += 8;
            }
        }
        if i < n {
            super::scalar::weighted_bi(
                &pred_l0[i..n],
                &pred_l1[i..n],
                &mut output[i..n],
                log2_denom,
                w0,
                o0,
                w1,
                o1,
            );
        }
        return;
    }
    super::scalar::weighted_bi(pred_l0, pred_l1, output, log2_denom, w0, o0, w1, o1);
}

#[inline]
pub fn weighted_bi_implicit(a: &[u8], b: &[u8], out: &mut [u8], w0: i32, w1: i32) {
    if (w0, w1) == (32, 32) {
        return bi_pred_avg(a, b, out);
    }
    let n = out.len().min(a.len()).min(b.len());
    if (0..=64).contains(&w0) && w1 == 64 - w0 {
        let mut i = 0;
        // SAFETY: all loads and stores stay within `n`.
        // Convex weights sum to 64, so `a*w0 + b*w1 <= 16320` fits in u16
        // and `vrshrn_n_u16::<6>` computes `(sum + 32) >> 6` in 0..=255.
        unsafe {
            let vw0 = vdup_n_u8(w0 as u8);
            let vw1 = vdup_n_u8(w1 as u8);
            while i + 16 <= n {
                let va = vld1q_u8(a.as_ptr().add(i));
                let vb = vld1q_u8(b.as_ptr().add(i));
                let lo = vmlal_u8(vmull_u8(vget_low_u8(va), vw0), vget_low_u8(vb), vw1);
                let hi = vmlal_u8(vmull_u8(vget_high_u8(va), vw0), vget_high_u8(vb), vw1);
                vst1q_u8(
                    out.as_mut_ptr().add(i),
                    vcombine_u8(vrshrn_n_u16::<6>(lo), vrshrn_n_u16::<6>(hi)),
                );
                i += 16;
            }
            if i + 8 <= n {
                let va = vld1_u8(a.as_ptr().add(i));
                let vb = vld1_u8(b.as_ptr().add(i));
                let acc = vmlal_u8(vmull_u8(va, vw0), vb, vw1);
                vst1_u8(out.as_mut_ptr().add(i), vrshrn_n_u16::<6>(acc));
                i += 8;
            }
        }
        while i < n {
            out[i] = ((u16::from(a[i]) * w0 as u16 + u16::from(b[i]) * w1 as u16 + 32) >> 6) as u8;
            i += 1;
        }
    } else if (-64..=128).contains(&w0) && (-64..=128).contains(&w1) && w0 + w1 == 64 {
        let mut i = 0;
        // SAFETY: all loads and stores stay within `n`.
        // `a*w0 + b*w1` is in -16320..=32640, fits in i16, and `vqrshrun_n_s16`
        // computes `clamp((acc + 32) >> 6, 0, 255)`.
        unsafe {
            while i + 8 <= n {
                let va = vreinterpretq_s16_u16(vmovl_u8(vld1_u8(a.as_ptr().add(i))));
                let vb = vreinterpretq_s16_u16(vmovl_u8(vld1_u8(b.as_ptr().add(i))));
                let acc = vmlaq_n_s16(vmulq_n_s16(va, w0 as i16), vb, w1 as i16);
                vst1_u8(out.as_mut_ptr().add(i), vqrshrun_n_s16(acc, 6));
                i += 8;
            }
        }
        if i < n {
            super::scalar::weighted_bi_implicit(&a[i..n], &b[i..n], &mut out[i..n], w0, w1);
        }
    } else {
        super::scalar::weighted_bi_implicit(a, b, out, w0, w1);
    }
}

#[test]
fn sillage_implicit_weights_cover_rounding_and_short_tails() {
    let a: alloc::vec::Vec<_> = (0..=65535).map(|i| (i >> 8) as u8).collect();
    let b: alloc::vec::Vec<_> = (0..=65535).map(|i| i as u8).collect();
    let mut dst = alloc::vec![0;65537];
    let mut expected = dst.clone();
    for w in -1..=65 {
        weighted_bi_implicit(&a, &b, &mut dst, w, 64 - w);
        super::scalar::weighted_bi_implicit(&a, &b, &mut expected, w, 64 - w);
        assert_eq!(dst, expected);
    }
    weighted_bi_implicit(&a[1..], &b, &mut dst, 32, 32);
    super::scalar::weighted_bi_implicit(&a[1..], &b, &mut expected, 32, 32);
    assert_eq!(dst, expected);
}

/// Unrounded 6-tap FIR of six u8x8 vectors as i16x8 (`-2550..=10710`).
#[inline(always)]
unsafe fn fir6_raw_u8x8(
    s0: uint8x8_t,
    s1: uint8x8_t,
    s2: uint8x8_t,
    s3: uint8x8_t,
    s4: uint8x8_t,
    s5: uint8x8_t,
) -> int16x8_t {
    let sum_pos1 = vaddl_u8(s0, s5);
    let sum_20 = vaddl_u8(s2, s3);
    let sum_neg5 = vaddl_u8(s1, s4);
    let mut acc = vreinterpretq_s16_u16(sum_pos1);
    acc = vmlaq_n_s16(acc, vreinterpretq_s16_u16(sum_20), 20);
    vmlsq_n_s16(acc, vreinterpretq_s16_u16(sum_neg5), 5)
}

/// 6-tap FIR of six u8x8 vectors, rounded and clipped to u8x8:
/// `clip((s0 - 5*s1 + 20*s2 + 20*s3 - 5*s4 + s5 + 16) >> 5)`.
#[inline(always)]
unsafe fn fir6_round_clip(
    s0: uint8x8_t,
    s1: uint8x8_t,
    s2: uint8x8_t,
    s3: uint8x8_t,
    s4: uint8x8_t,
    s5: uint8x8_t,
) -> uint8x8_t {
    vqrshrun_n_s16(fir6_raw_u8x8(s0, s1, s2, s3, s4, s5), 5)
}

/// Unrounded 6-tap FIR of six u8x16 vectors as `(lo, hi)` i16x8 pairs.
#[inline(always)]
unsafe fn fir6_raw_u8x16(
    s0: uint8x16_t,
    s1: uint8x16_t,
    s2: uint8x16_t,
    s3: uint8x16_t,
    s4: uint8x16_t,
    s5: uint8x16_t,
) -> (int16x8_t, int16x8_t) {
    let lo = fir6_raw_u8x8(
        vget_low_u8(s0),
        vget_low_u8(s1),
        vget_low_u8(s2),
        vget_low_u8(s3),
        vget_low_u8(s4),
        vget_low_u8(s5),
    );
    let hi = fir6_raw_u8x8(
        vget_high_u8(s0),
        vget_high_u8(s1),
        vget_high_u8(s2),
        vget_high_u8(s3),
        vget_high_u8(s4),
        vget_high_u8(s5),
    );
    (lo, hi)
}

/// Rounded and clipped 6-tap FIR of six u8x16 vectors.
#[inline(always)]
unsafe fn fir6_round_clip_16(
    s0: uint8x16_t,
    s1: uint8x16_t,
    s2: uint8x16_t,
    s3: uint8x16_t,
    s4: uint8x16_t,
    s5: uint8x16_t,
) -> uint8x16_t {
    let (lo, hi) = fir6_raw_u8x16(s0, s1, s2, s3, s4, s5);
    vcombine_u8(vqrshrun_n_s16(lo, 5), vqrshrun_n_s16(hi, 5))
}

#[inline(always)]
unsafe fn load_u8x4(p: *const u8) -> uint8x8_t {
    vcreate_u8(u32::from_le_bytes(core::ptr::read_unaligned(p as *const [u8; 4])) as u64)
}

#[inline(always)]
unsafe fn store_u8x4(dst: *mut u8, px: uint8x8_t) {
    vst1_lane_u32::<0>(dst as *mut u32, vreinterpret_u32_u8(px));
}

/// Extract 6 overlapping 16-byte tap vectors from 21 bytes at `p` using 2 loads.
#[inline(always)]
unsafe fn load_h16_taps(p: *const u8) -> [uint8x16_t; 6] {
    let v0 = vld1q_u8(p);
    let v5 = vld1q_u8(p.add(5));
    let v16 = vextq_u8::<11>(v5, v5);
    [
        v0,
        vextq_u8::<1>(v0, v16),
        vextq_u8::<2>(v0, v16),
        vextq_u8::<3>(v0, v16),
        vextq_u8::<4>(v0, v16),
        v5,
    ]
}

/// Extract 6 overlapping 8-byte tap vectors from 13 bytes at `p` using 2 loads.
#[inline(always)]
unsafe fn load_h8_taps(p: *const u8) -> [uint8x8_t; 6] {
    let v0 = vld1_u8(p);
    let v5 = vld1_u8(p.add(5));
    let v8 = vext_u8::<3>(v5, v5);
    [
        v0,
        vext_u8::<1>(v0, v8),
        vext_u8::<2>(v0, v8),
        vext_u8::<3>(v0, v8),
        vext_u8::<4>(v0, v8),
        v5,
    ]
}

/// Extract 6 overlapping tap vectors (valid in low 4 lanes) from 9 bytes at `p`
/// using 2 loads.
#[inline(always)]
unsafe fn load_h4_taps(p: *const u8) -> [uint8x8_t; 6] {
    let v0 = vld1_u8(p);
    let v1 = vld1_u8(p.add(1));
    [
        v0,
        v1,
        vext_u8::<1>(v1, v1),
        vext_u8::<2>(v1, v1),
        vext_u8::<3>(v1, v1),
        vext_u8::<4>(v1, v1),
    ]
}

/// Horizontal half-pel for 8 pixels starting at `src[i]` (`src` must have
/// `i + 13` accessible bytes).
#[inline(always)]
unsafe fn hfir6_8(src: &[u8], i: usize) -> uint8x8_t {
    let t = load_h8_taps(src.as_ptr().add(i));
    fir6_round_clip(t[0], t[1], t[2], t[3], t[4], t[5])
}

/// Vertical half-pel for 8 pixels at column `i` across six rows.
#[inline(always)]
unsafe fn vfir6_8(rows: &[&[u8]; 6], i: usize) -> uint8x8_t {
    fir6_round_clip(
        vld1_u8(rows[0].as_ptr().add(i)),
        vld1_u8(rows[1].as_ptr().add(i)),
        vld1_u8(rows[2].as_ptr().add(i)),
        vld1_u8(rows[3].as_ptr().add(i)),
        vld1_u8(rows[4].as_ptr().add(i)),
        vld1_u8(rows[5].as_ptr().add(i)),
    )
}

#[inline(always)]
fn scalar_vfir6(rows: &[&[u8]; 6], i: usize) -> u8 {
    let val =
        rows[0][i] as i32 - 5 * rows[1][i] as i32 + 20 * rows[2][i] as i32 + 20 * rows[3][i] as i32
            - 5 * rows[4][i] as i32
            + rows[5][i] as i32;
    clip_u8((val + 16) >> 5)
}

/// Row-based horizontal half-pel filter for in-bounds blocks.
/// Reads `w` output pixels from row at `src` (which must have `w + 5` accessible bytes).
#[inline(never)]
pub fn row_half_pel_h(src: &[u8], out: &mut [u8], w: usize) {
    debug_assert!(src.len() >= w + 5 && out.len() >= w);
    let mut i = 0;
    while i + 8 <= w {
        // SAFETY: src has w + 5 bytes, so src[i..i + 13] is in bounds for
        // i + 8 <= w; out has at least w bytes.
        unsafe {
            vst1_u8(out.as_mut_ptr().add(i), hfir6_8(src, i));
        }
        i += 8;
    }
    while i < w {
        out[i] = clip_u8((fir6(src, i) + 16) >> 5);
        i += 1;
    }
}

/// Row-based vertical half-pel filter for in-bounds blocks.
/// `rows` contains 6 row slices (y-2..y+3), each at least `w` bytes.
#[inline(never)]
pub fn row_half_pel_v(rows: [&[u8]; 6], out: &mut [u8], w: usize) {
    debug_assert!(rows.iter().all(|r| r.len() >= w) && out.len() >= w);
    let mut i = 0;
    while i + 8 <= w {
        // SAFETY: every row has at least w bytes, so rows[k][i..i + 8] is in
        // bounds for i + 8 <= w; out has at least w bytes.
        unsafe {
            vst1_u8(out.as_mut_ptr().add(i), vfir6_8(&rows, i));
        }
        i += 8;
    }
    while i < w {
        out[i] = scalar_vfir6(&rows, i);
        i += 1;
    }
}

/// Average an integer row with a vertical half-pel row.
#[inline(never)]
pub fn row_avg_int_v(int_row: &[u8], rows: [&[u8]; 6], out: &mut [u8], w: usize) {
    debug_assert!(int_row.len() >= w && rows.iter().all(|r| r.len() >= w) && out.len() >= w);
    let mut i = 0;
    while i + 8 <= w {
        // SAFETY: as in row_half_pel_v, plus int_row has at least w bytes.
        unsafe {
            let int_val = vld1_u8(int_row.as_ptr().add(i));
            let hp = vfir6_8(&rows, i);
            vst1_u8(out.as_mut_ptr().add(i), vrhadd_u8(int_val, hp));
        }
        i += 8;
    }
    while i < w {
        out[i] = avg(int_row[i], scalar_vfir6(&rows, i));
        i += 1;
    }
}

/// Average horizontal and vertical half-pel rows.
#[inline(never)]
pub fn row_avg_h_v(src_h: &[u8], rows_v: [&[u8]; 6], out: &mut [u8], w: usize) {
    debug_assert!(src_h.len() >= w + 5 && rows_v.iter().all(|r| r.len() >= w) && out.len() >= w);
    let mut i = 0;
    while i + 8 <= w {
        // SAFETY: src_h has w + 5 bytes (see row_half_pel_h) and every row
        // in rows_v has at least w bytes (see row_half_pel_v).
        unsafe {
            let h_val = hfir6_8(src_h, i);
            let v_val = vfir6_8(&rows_v, i);
            vst1_u8(out.as_mut_ptr().add(i), vrhadd_u8(h_val, v_val));
        }
        i += 8;
    }
    while i < w {
        let h_val = clip_u8((fir6(src_h, i) + 16) >> 5);
        out[i] = avg(h_val, scalar_vfir6(&rows_v, i));
        i += 1;
    }
}

/// Unrounded horizontal 6-tap of 8 pixels at `src[i]` as i16 (the sum fits:
/// -2550..=10710).
#[inline(always)]
unsafe fn hfir6_raw_8(src: &[u8], i: usize) -> int16x8_t {
    let t = load_h8_taps(src.as_ptr().add(i));
    fir6_raw_u8x8(t[0], t[1], t[2], t[3], t[4], t[5])
}

/// Vertical 6-tap on six i16x8 horizontal intermediates, rounded and clipped to
/// u8x8: `clip((v + 512) >> 10)`, without leaving i16 lanes.
///
/// With `a = h0 + h5`, `b = h1 + h4` and `c = h2 + h3`, each in
/// -5100..=21420, the sum is `v = a - 5b + 20c`. Floor divisions nest, so
/// `v >> 4 == ((((a - b) >> 2) - b + c) >> 2) + c` exactly, and
/// `((v >> 4) + 32) >> 6 == (v + 512) >> 10`. Every step fits in i16 but the
/// first `+ c`, whose magnitude reaches 33150. Where that one saturates, `c`
/// is above 21037 or below -4718 and the sample is 255 or 0 either way.
#[inline(always)]
unsafe fn vfir6_i16_to_u8(h: [int16x8_t; 6]) -> uint8x8_t {
    let a = vaddq_s16(h[0], h[5]);
    let b = vaddq_s16(h[1], h[4]);
    let c = vaddq_s16(h[2], h[3]);
    let t = vsubq_s16(vshrq_n_s16::<2>(vsubq_s16(a, b)), b);
    let t = vqaddq_s16(t, c);
    vqrshrun_n_s16::<6>(vsraq_n_s16::<2>(c, t))
}

/// Diagonal half-pel for 8 pixels at column `i`: horizontal 6-tap of each
/// of the six rows (each with `i + 13` accessible bytes), then vertical
/// 6-tap in i32, `clip((v + 512) >> 10)`.
#[inline(always)]
unsafe fn hvfir6_8(rows: &[&[u8]; 6], i: usize) -> uint8x8_t {
    let h: [int16x8_t; 6] = core::array::from_fn(|k| hfir6_raw_8(rows[k], i));
    vfir6_i16_to_u8(h)
}

/// Row-based diagonal half-pel (hv) for in-bounds blocks.
/// `rows` contains 6 row slices (y-2..y+3), each with `w + 5` accessible bytes.
#[inline(never)]
pub fn row_half_pel_hv(rows: [&[u8]; 6], out: &mut [u8], w: usize) {
    debug_assert!(rows.iter().all(|r| r.len() >= w + 5) && out.len() >= w);
    let mut i = 0;
    while i + 8 <= w {
        // SAFETY: every row has w + 5 bytes, so rows[k][i..i + 13] is in
        // bounds for i + 8 <= w; out has at least w bytes.
        unsafe {
            vst1_u8(out.as_mut_ptr().add(i), hvfir6_8(&rows, i));
        }
        i += 8;
    }
    while i < w {
        out[i] = hv_sample(&rows, i);
        i += 1;
    }
}

/// Quarter-pel `avg(integer_row, h_half_pel)` (arm (1,0)).
#[inline(never)]
pub fn row_avg_int_h(int_row: &[u8], src_h: &[u8], out: &mut [u8], w: usize) {
    debug_assert!(int_row.len() >= w && src_h.len() >= w + 5 && out.len() >= w);
    let mut i = 0;
    while i + 8 <= w {
        // SAFETY: as in row_half_pel_h, plus int_row has at least w bytes.
        unsafe {
            let int_val = vld1_u8(int_row.as_ptr().add(i));
            vst1_u8(
                out.as_mut_ptr().add(i),
                vrhadd_u8(int_val, hfir6_8(src_h, i)),
            );
        }
        i += 8;
    }
    while i < w {
        out[i] = avg(int_row[i], clip_u8((fir6(src_h, i) + 16) >> 5));
        i += 1;
    }
}

/// Quarter-pel `avg(h_half_pel, integer_row)` (arm (3,0), integer row at +1).
#[inline(never)]
pub fn row_avg_h_int(src_h: &[u8], int_row: &[u8], out: &mut [u8], w: usize) {
    row_avg_int_h(int_row, src_h, out, w);
}

/// Quarter-pel `avg(h_half_pel, hv_half_pel)` (arms (2,1) and (2,3)).
#[inline(never)]
pub fn row_avg_h_hv(src_h: &[u8], rows_hv: [&[u8]; 6], out: &mut [u8], w: usize) {
    debug_assert!(src_h.len() >= w + 5 && rows_hv.iter().all(|r| r.len() >= w + 5));
    let mut i = 0;
    while i + 8 <= w {
        // SAFETY: src_h and every row of rows_hv have w + 5 bytes (see
        // row_half_pel_h and row_half_pel_hv); out has at least w bytes.
        unsafe {
            let hv = hvfir6_8(&rows_hv, i);
            vst1_u8(out.as_mut_ptr().add(i), vrhadd_u8(hfir6_8(src_h, i), hv));
        }
        i += 8;
    }
    while i < w {
        out[i] = avg(clip_u8((fir6(src_h, i) + 16) >> 5), hv_sample(&rows_hv, i));
        i += 1;
    }
}

/// Quarter-pel `avg(v_half_pel, hv_half_pel)` (arms (1,2) and (3,2)).
#[inline(never)]
pub fn row_avg_v_hv(rows_v: [&[u8]; 6], rows_hv: [&[u8]; 6], out: &mut [u8], w: usize) {
    debug_assert!(rows_v.iter().all(|r| r.len() >= w) && rows_hv.iter().all(|r| r.len() >= w + 5));
    let mut i = 0;
    while i + 8 <= w {
        // SAFETY: rows_v have w bytes (see row_half_pel_v), rows_hv w + 5
        // (see row_half_pel_hv); out has at least w bytes.
        unsafe {
            let hv = hvfir6_8(&rows_hv, i);
            vst1_u8(out.as_mut_ptr().add(i), vrhadd_u8(vfir6_8(&rows_v, i), hv));
        }
        i += 8;
    }
    while i < w {
        out[i] = avg(scalar_vfir6(&rows_v, i), hv_sample(&rows_hv, i));
        i += 1;
    }
}

/// Chroma interpolation of `h` rows: `load(r, c)` gives the samples of row
/// `r` from column `c` on, `store(r, _)` takes the result.
///
/// # Safety
///
/// Rows 0 to `h` can be loaded from columns 0 and 1 on.
#[inline(always)]
unsafe fn chroma_rows(
    h: usize,
    weights: [u8; 4],
    load: impl Fn(usize, usize) -> uint8x8_t,
    store: impl Fn(usize, uint8x8_t),
) {
    let [c00, c01, c10, c11] = weights;
    let [k00, k01, k10, k11] = weights.map(|k| vdup_n_u8(k));
    // One nonzero fractional axis needs only two source vectors.
    // Keep the original /64 weights and rounding, including at ties.
    if (c10 | c11) == 0 {
        if c01 == 0 {
            for r in 0..h {
                store(r, load(r, 0));
            }
        } else if c00 == 32 {
            for r in 0..h {
                store(r, vrhadd_u8(load(r, 0), load(r, 1)));
            }
        } else {
            for r in 0..h {
                let acc = vmlal_u8(vmull_u8(load(r, 0), k00), load(r, 1), k01);
                store(r, vrshrn_n_u16::<6>(acc));
            }
        }
        return;
    }
    let mut top = load(0, 0);
    if (c01 | c11) == 0 {
        for r in 0..h {
            let bot = load(r + 1, 0);
            if c00 == 32 {
                store(r, vrhadd_u8(top, bot));
            } else {
                let acc = vmlal_u8(vmull_u8(top, k00), bot, k10);
                store(r, vrshrn_n_u16::<6>(acc));
            }
            top = bot;
        }
        return;
    }
    let mut top1 = load(0, 1);
    for r in 0..h {
        let (bot, bot1) = (load(r + 1, 0), load(r + 1, 1));
        let mut acc = vmull_u8(top, k00);
        acc = vmlal_u8(acc, top1, k01);
        acc = vmlal_u8(acc, bot, k10);
        acc = vmlal_u8(acc, bot1, k11);
        // (val + 32) >> 6; the weights sum to 64, so it fits in u8
        store(r, vrshrn_n_u16::<6>(acc));
        (top, top1) = (bot, bot1);
    }
}

/// Chroma bilinear interpolation for an in-bounds block: each output
/// sample reads its own and the next column of its row and the row below.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub fn chroma_bilinear_block(
    ref_plane: &[u8],
    top_off: usize,
    ref_width: usize,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
    out_off: usize,
    out_stride: usize,
    weights: [u8; 4],
) {
    if !matches!(block_w, 4 | 8) || block_h == 0 {
        super::scalar::chroma_bilinear_block(
            ref_plane, top_off, ref_width, block_w, block_h, output, out_off, out_stride, weights,
        );
        return;
    }
    assert!(block_end(block_h, ref_width, top_off, block_w + 1) <= ref_plane.len());
    assert!(block_end(block_h - 1, out_stride, out_off, block_w) <= output.len());
    // SAFETY: rows 0 to block_h of the source, the row below the last one
    // included, hold block_w + 1 samples from top_off on, and rows 0 to
    // block_h - 1 of the output block_w of them.
    unsafe {
        let src = ref_plane.as_ptr().add(top_off);
        let out = output.as_mut_ptr().add(out_off);
        if block_w == 8 {
            let load = |r: usize, c: usize| vld1_u8(src.add(r * ref_width + c));
            let store = |r: usize, px| vst1_u8(out.add(r * out_stride), px);
            chroma_rows(block_h, weights, load, store);
        } else {
            let load = |r: usize, c: usize| load_u8x4(src.add(r * ref_width + c));
            let store = |r: usize, px| store_u8x4(out.add(r * out_stride), px);
            chroma_rows(block_h, weights, load, store);
        }
    }
}

/// The first byte past `cols` ones on row `last` of a plane, or the largest
/// `usize` if there is no such byte.
#[inline(always)]
fn block_end(last: usize, stride: usize, first: usize, cols: usize) -> usize {
    last.saturating_mul(stride)
        .saturating_add(first)
        .saturating_add(cols)
}

/// Chroma interpolation of a `w` x `h` block in both planes; see
/// `scalar::chroma_planes`.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub fn chroma_planes<const MEAN: bool>(
    src: [&[u8]; 2],
    first: usize,
    stride: usize,
    (w, h): (usize, usize),
    weights: [u8; 4],
    dst: [&mut [u8]; 2],
    dst_off: usize,
    dst_stride: usize,
) {
    if !matches!(w, 4 | 8) || h == 0 {
        return super::scalar::chroma_planes::<MEAN>(
            src,
            first,
            stride,
            (w, h),
            weights,
            dst,
            dst_off,
            dst_stride,
        );
    }
    let last = block_end(h, stride, first, w + 1);
    assert!(src.iter().all(|plane| last <= plane.len()));
    let last = block_end(h - 1, dst_stride, dst_off, w);
    assert!(dst.iter().all(|plane| last <= plane.len()));
    // SAFETY: rows 0 to h of both sources, the row below the last one
    // included, hold w + 1 samples from `first` on, and rows 0 to h - 1 of
    // both destinations w of them from `dst_off` on.
    unsafe {
        let src = src.map(|plane| plane.as_ptr().add(first));
        let dst = dst.map(|plane| plane.as_mut_ptr().add(dst_off));
        if w == 8 {
            for (src, dst) in src.into_iter().zip(dst) {
                let load = |r: usize, c: usize| vld1_u8(src.add(r * stride + c));
                let store = |r: usize, px| {
                    let out = dst.add(r * dst_stride);
                    let px = if MEAN {
                        vrhadd_u8(vld1_u8(out), px)
                    } else {
                        px
                    };
                    vst1_u8(out, px);
                };
                chroma_rows(h, weights, load, store);
            }
            return;
        }
        // Four samples of each plane fit one register
        let both = |u: *const u8, v: *const u8| {
            let u = vld1_lane_u32::<0>(u.cast(), vdup_n_u32(0));
            vreinterpret_u8_u32(vld1_lane_u32::<1>(v.cast(), u))
        };
        let load = |r: usize, c: usize| {
            let at = r * stride + c;
            both(src[0].add(at), src[1].add(at))
        };
        let store = |r: usize, px| {
            let [u, v] = dst.map(|plane| plane.add(r * dst_stride));
            let px = if MEAN { vrhadd_u8(both(u, v), px) } else { px };
            let px = vreinterpret_u32_u8(px);
            vst1_lane_u32::<0>(u.cast(), px);
            vst1_lane_u32::<1>(v.cast(), px);
        };
        chroma_rows(h, weights, load, store);
    }
}

/// Bi-prediction averaging (spec 8.4.2.3.2): `(a + b + 1) >> 1`.
#[inline(never)]
pub fn bi_pred_avg(pred_l0: &[u8], pred_l1: &[u8], output: &mut [u8]) {
    let n = output.len().min(pred_l0.len()).min(pred_l1.len());
    let mut i = 0;
    while i + 16 <= n {
        // SAFETY: all three slices have at least n bytes and i + 16 <= n.
        unsafe {
            let a = vld1q_u8(pred_l0.as_ptr().add(i));
            let b = vld1q_u8(pred_l1.as_ptr().add(i));
            vst1q_u8(output.as_mut_ptr().add(i), vrhaddq_u8(a, b));
        }
        i += 16;
    }
    if i + 8 <= n {
        // SAFETY: all three slices have at least n bytes and i + 8 <= n.
        unsafe {
            let a = vld1_u8(pred_l0.as_ptr().add(i));
            let b = vld1_u8(pred_l1.as_ptr().add(i));
            vst1_u8(output.as_mut_ptr().add(i), vrhadd_u8(a, b));
        }
        i += 8;
    }
    while i < n {
        output[i] = ((pred_l0[i] as u16 + pred_l1[i] as u16 + 1) >> 1) as u8;
        i += 1;
    }
}

/// Bi-prediction averaging writing directly into a strided destination buffer.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub fn bi_pred_avg_strided(
    pred_l0: &[u8],
    pred_l1: &[u8],
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
    w: usize,
    h: usize,
) {
    if h == 0 || w == 0 {
        return;
    }
    let n = w * h;
    assert!(pred_l0.len() >= n && pred_l1.len() >= n);
    assert!(dst_off + (h - 1) * dst_stride + w <= dst.len());
    // SAFETY: bounds checked by the asserts above.
    unsafe {
        let p0 = pred_l0.as_ptr();
        let p1 = pred_l1.as_ptr();
        let out = dst.as_mut_ptr().add(dst_off);
        match w {
            16 => {
                for r in 0..h {
                    let a = vld1q_u8(p0.add(r * 16));
                    let b = vld1q_u8(p1.add(r * 16));
                    vst1q_u8(out.add(r * dst_stride), vrhaddq_u8(a, b));
                }
                return;
            }
            8 => {
                for r in 0..h {
                    let a = vld1_u8(p0.add(r * 8));
                    let b = vld1_u8(p1.add(r * 8));
                    vst1_u8(out.add(r * dst_stride), vrhadd_u8(a, b));
                }
                return;
            }
            4 => {
                for r in 0..h {
                    let a = load_u8x4(p0.add(r * 4));
                    let b = load_u8x4(p1.add(r * 4));
                    store_u8x4(out.add(r * dst_stride), vrhadd_u8(a, b));
                }
                return;
            }
            _ => {}
        }
    }
    for r in 0..h {
        let src = r * w..r * w + w;
        let out = dst_off + r * dst_stride..dst_off + r * dst_stride + w;
        bi_pred_avg(&pred_l0[src.clone()], &pred_l1[src], &mut dst[out]);
    }
}

/// Implicit weighted bi-prediction writing directly into a strided destination buffer.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub fn weighted_bi_implicit_strided(
    pred_l0: &[u8],
    pred_l1: &[u8],
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
    w: usize,
    h: usize,
    w0: i32,
    w1: i32,
) {
    if h == 0 || w == 0 {
        return;
    }
    if (w0, w1) == (32, 32) {
        return bi_pred_avg_strided(pred_l0, pred_l1, dst, dst_off, dst_stride, w, h);
    }
    let n = w * h;
    assert!(pred_l0.len() >= n && pred_l1.len() >= n);
    assert!(dst_off + (h - 1) * dst_stride + w <= dst.len());
    if (0..=64).contains(&w0) && w1 == 64 - w0 && matches!(w, 4 | 8 | 16) {
        // SAFETY: bounds checked above; convex weights sum to 64 so sum <= 16320 fits in u16.
        unsafe {
            let vw0 = vdup_n_u8(w0 as u8);
            let vw1 = vdup_n_u8(w1 as u8);
            let p0 = pred_l0.as_ptr();
            let p1 = pred_l1.as_ptr();
            let out = dst.as_mut_ptr().add(dst_off);
            match w {
                16 => {
                    for r in 0..h {
                        let va = vld1q_u8(p0.add(r * 16));
                        let vb = vld1q_u8(p1.add(r * 16));
                        let lo = vmlal_u8(vmull_u8(vget_low_u8(va), vw0), vget_low_u8(vb), vw1);
                        let hi = vmlal_u8(vmull_u8(vget_high_u8(va), vw0), vget_high_u8(vb), vw1);
                        vst1q_u8(
                            out.add(r * dst_stride),
                            vcombine_u8(vrshrn_n_u16::<6>(lo), vrshrn_n_u16::<6>(hi)),
                        );
                    }
                    return;
                }
                8 => {
                    for r in 0..h {
                        let acc = vmlal_u8(
                            vmull_u8(vld1_u8(p0.add(r * 8)), vw0),
                            vld1_u8(p1.add(r * 8)),
                            vw1,
                        );
                        vst1_u8(out.add(r * dst_stride), vrshrn_n_u16::<6>(acc));
                    }
                    return;
                }
                4 => {
                    for r in 0..h {
                        let acc = vmlal_u8(
                            vmull_u8(load_u8x4(p0.add(r * 4)), vw0),
                            load_u8x4(p1.add(r * 4)),
                            vw1,
                        );
                        store_u8x4(out.add(r * dst_stride), vrshrn_n_u16::<6>(acc));
                    }
                    return;
                }
                _ => unreachable!(),
            }
        }
    }
    for r in 0..h {
        let src = r * w..r * w + w;
        let out = dst_off + r * dst_stride..dst_off + r * dst_stride + w;
        weighted_bi_implicit(&pred_l0[src.clone()], &pred_l1[src], &mut dst[out], w0, w1);
    }
}

/// Explicit weighted bi-prediction writing directly into a strided destination buffer.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub fn weighted_bi_strided(
    pred_l0: &[u8],
    pred_l1: &[u8],
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
    w: usize,
    h: usize,
    log2_denom: u32,
    w0: i32,
    o0: i32,
    w1: i32,
    o1: i32,
) {
    if h == 0 || w == 0 {
        return;
    }
    let offset = (o0 + o1 + 1) >> 1;
    if log2_denom <= 7 && offset == 0 && w0 == (1 << log2_denom) && w1 == (1 << log2_denom) {
        return bi_pred_avg_strided(pred_l0, pred_l1, dst, dst_off, dst_stride, w, h);
    }
    for r in 0..h {
        let src = r * w..r * w + w;
        let out = dst_off + r * dst_stride..dst_off + r * dst_stride + w;
        weighted_bi(
            &pred_l0[src.clone()],
            &pred_l1[src],
            &mut dst[out],
            log2_denom,
            w0,
            o0,
            w1,
            o1,
        );
    }
}

/// Block-level 16-wide NEON luma MC for all 16 fractional positions.
/// With `MEAN`, the block is averaged with the samples of `dst`, rounding up.
/// `block` is its first sample, moved by whole samples. Caller guarantees all
/// source margins and destination rows are in bounds and `1 <= h <= 16`.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
unsafe fn luma_mc_block_16<const MEAN: bool>(
    block: *const u8,
    src_stride: usize,
    h: usize,
    (frac_x, frac_y): (i32, i32),
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
) {
    let dst_ptr = dst.as_mut_ptr().add(dst_off);
    let store = |p: *mut u8, px: uint8x16_t| {
        vst1q_u8(
            p,
            if MEAN {
                vrhaddq_u8(vld1q_u8(p), px)
            } else {
                px
            },
        );
    };
    match (frac_x, frac_y) {
        (0, 0) => {
            let src_ptr = block;
            for r in 0..h {
                store(
                    dst_ptr.add(r * dst_stride),
                    vld1q_u8(src_ptr.add(r * src_stride)),
                );
            }
        }
        (2, 0) | (1, 0) | (3, 0) => {
            let src_base = block.sub(2);
            for r in 0..h {
                let t = load_h16_taps(src_base.add(r * src_stride));
                let hp = fir6_round_clip_16(t[0], t[1], t[2], t[3], t[4], t[5]);
                let out = match frac_x {
                    2 => hp,
                    1 => vrhaddq_u8(t[2], hp),
                    _ => vrhaddq_u8(hp, t[3]),
                };
                store(dst_ptr.add(r * dst_stride), out);
            }
        }
        (0, 2) | (0, 1) | (0, 3) => {
            let src_base = block.sub(2 * src_stride);
            let mut r0 = vld1q_u8(src_base);
            let mut r1 = vld1q_u8(src_base.add(src_stride));
            let mut r2 = vld1q_u8(src_base.add(2 * src_stride));
            let mut r3 = vld1q_u8(src_base.add(3 * src_stride));
            let mut r4 = vld1q_u8(src_base.add(4 * src_stride));
            for r in 0..h {
                let r5 = vld1q_u8(src_base.add((r + 5) * src_stride));
                let vp = fir6_round_clip_16(r0, r1, r2, r3, r4, r5);
                let out = match frac_y {
                    2 => vp,
                    1 => vrhaddq_u8(r2, vp),
                    _ => vrhaddq_u8(vp, r3),
                };
                store(dst_ptr.add(r * dst_stride), out);
                r0 = r1;
                r1 = r2;
                r2 = r3;
                r3 = r4;
                r4 = r5;
            }
        }
        (2, 2) | (2, 1) | (2, 3) => {
            let src_base = block.sub(2 * src_stride + 2);
            // Unrounded horizontal sums of source row `r`; the vertical pass
            // needs only the six most recent rows
            let sums = |r: usize| {
                let t = load_h16_taps(src_base.add(r * src_stride));
                fir6_raw_u8x16(t[0], t[1], t[2], t[3], t[4], t[5])
            };
            // Horizontal half-pel samples of a row of sums
            let hpel = |s: (int16x8_t, int16x8_t)| {
                vcombine_u8(vqrshrun_n_s16(s.0, 5), vqrshrun_n_s16(s.1, 5))
            };
            let (mut s0, mut s1, mut s2, mut s3, mut s4) =
                (sums(0), sums(1), sums(2), sums(3), sums(4));
            for r in 0..h {
                let s5 = sums(r + 5);
                let hv = vcombine_u8(
                    vfir6_i16_to_u8([s0.0, s1.0, s2.0, s3.0, s4.0, s5.0]),
                    vfir6_i16_to_u8([s0.1, s1.1, s2.1, s3.1, s4.1, s5.1]),
                );
                let out = match frac_y {
                    2 => hv,
                    1 => vrhaddq_u8(hpel(s2), hv),
                    _ => vrhaddq_u8(hv, hpel(s3)),
                };
                store(dst_ptr.add(r * dst_stride), out);
                (s0, s1, s2, s3, s4) = (s1, s2, s3, s4, s5);
            }
        }
        (1, 2) | (3, 2) => {
            let src_base = block.sub(2 * src_stride + 2);
            // Integer column the vertical half-pel starts from
            let v_base = src_base.add(if frac_x == 1 { 2 } else { 3 });
            // Unrounded horizontal sums of source row `r`, and its samples
            // for the vertical half-pel
            let sums = |r: usize| {
                let t = load_h16_taps(src_base.add(r * src_stride));
                let (lo, hi) = fir6_raw_u8x16(t[0], t[1], t[2], t[3], t[4], t[5]);
                (lo, hi, vld1q_u8(v_base.add(r * src_stride)))
            };
            let (mut s0, mut s1, mut s2, mut s3, mut s4) =
                (sums(0), sums(1), sums(2), sums(3), sums(4));
            for r in 0..h {
                let s5 = sums(r + 5);
                let hv = vcombine_u8(
                    vfir6_i16_to_u8([s0.0, s1.0, s2.0, s3.0, s4.0, s5.0]),
                    vfir6_i16_to_u8([s0.1, s1.1, s2.1, s3.1, s4.1, s5.1]),
                );
                let vv = fir6_round_clip_16(s0.2, s1.2, s2.2, s3.2, s4.2, s5.2);
                store(dst_ptr.add(r * dst_stride), vrhaddq_u8(vv, hv));
                (s0, s1, s2, s3, s4) = (s1, s2, s3, s4, s5);
            }
        }
        (1, 1) | (3, 1) | (1, 3) | (3, 3) => {
            let v_dx = if frac_x == 3 { 1usize } else { 0usize };
            let h_dy = if frac_y == 3 { 1usize } else { 0usize };
            let v_base = block.sub(2 * src_stride).add(v_dx);
            let h_base = block.add(h_dy * src_stride).sub(2);
            let mut r0 = vld1q_u8(v_base);
            let mut r1 = vld1q_u8(v_base.add(src_stride));
            let mut r2 = vld1q_u8(v_base.add(2 * src_stride));
            let mut r3 = vld1q_u8(v_base.add(3 * src_stride));
            let mut r4 = vld1q_u8(v_base.add(4 * src_stride));
            for r in 0..h {
                let r5 = vld1q_u8(v_base.add((r + 5) * src_stride));
                let vp = fir6_round_clip_16(r0, r1, r2, r3, r4, r5);
                let t = load_h16_taps(h_base.add(r * src_stride));
                let hp = fir6_round_clip_16(t[0], t[1], t[2], t[3], t[4], t[5]);
                store(dst_ptr.add(r * dst_stride), vrhaddq_u8(hp, vp));
                r0 = r1;
                r1 = r2;
                r2 = r3;
                r3 = r4;
                r4 = r5;
            }
        }
        _ => unreachable!(),
    }
}

/// Block-level 8-wide or 4-wide NEON luma MC for all 16 fractional positions.
/// `W` must be `8` or `4`; caller guarantees all bounds and `1 <= h <= 16`.
/// `MEAN` is as for [`luma_mc_block_16`].
#[allow(clippy::too_many_arguments)]
#[inline(never)]
unsafe fn luma_mc_block_narrow<const W: usize, const MEAN: bool>(
    block: *const u8,
    src_stride: usize,
    h: usize,
    (frac_x, frac_y): (i32, i32),
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
) {
    let dst_ptr = dst.as_mut_ptr().add(dst_off);
    let load_v = |p: *const u8| -> uint8x8_t {
        if W == 8 {
            vld1_u8(p)
        } else {
            load_u8x4(p)
        }
    };
    let load_h = |p: *const u8| -> [uint8x8_t; 6] {
        if W == 8 {
            load_h8_taps(p)
        } else {
            load_h4_taps(p)
        }
    };
    let store = |p: *mut u8, px: uint8x8_t| {
        let px = if MEAN { vrhadd_u8(load_v(p), px) } else { px };
        if W == 8 {
            vst1_u8(p, px);
        } else {
            store_u8x4(p, px);
        }
    };

    match (frac_x, frac_y) {
        (0, 0) => {
            let src_ptr = block;
            for r in 0..h {
                store(
                    dst_ptr.add(r * dst_stride),
                    load_v(src_ptr.add(r * src_stride)),
                );
            }
        }
        (2, 0) | (1, 0) | (3, 0) => {
            let src_base = block.sub(2);
            for r in 0..h {
                let t = load_h(src_base.add(r * src_stride));
                let hp = fir6_round_clip(t[0], t[1], t[2], t[3], t[4], t[5]);
                let out = match frac_x {
                    2 => hp,
                    1 => vrhadd_u8(t[2], hp),
                    _ => vrhadd_u8(hp, t[3]),
                };
                store(dst_ptr.add(r * dst_stride), out);
            }
        }
        (0, 2) | (0, 1) | (0, 3) => {
            let src_base = block.sub(2 * src_stride);
            let mut r0 = load_v(src_base);
            let mut r1 = load_v(src_base.add(src_stride));
            let mut r2 = load_v(src_base.add(2 * src_stride));
            let mut r3 = load_v(src_base.add(3 * src_stride));
            let mut r4 = load_v(src_base.add(4 * src_stride));
            for r in 0..h {
                let r5 = load_v(src_base.add((r + 5) * src_stride));
                let vp = fir6_round_clip(r0, r1, r2, r3, r4, r5);
                let out = match frac_y {
                    2 => vp,
                    1 => vrhadd_u8(r2, vp),
                    _ => vrhadd_u8(vp, r3),
                };
                store(dst_ptr.add(r * dst_stride), out);
                r0 = r1;
                r1 = r2;
                r2 = r3;
                r3 = r4;
                r4 = r5;
            }
        }
        (2, 2) | (2, 1) | (2, 3) => {
            let src_base = block.sub(2 * src_stride + 2);
            let mut tmp = [vdupq_n_s16(0); 21];
            for (r, slot) in tmp.iter_mut().enumerate().take(h + 5) {
                let t = load_h(src_base.add(r * src_stride));
                *slot = fir6_raw_u8x8(t[0], t[1], t[2], t[3], t[4], t[5]);
            }
            for r in 0..h {
                let hv = vfir6_i16_to_u8([
                    tmp[r],
                    tmp[r + 1],
                    tmp[r + 2],
                    tmp[r + 3],
                    tmp[r + 4],
                    tmp[r + 5],
                ]);
                let out = match frac_y {
                    2 => hv,
                    1 => vrhadd_u8(vqrshrun_n_s16(tmp[r + 2], 5), hv),
                    _ => vrhadd_u8(hv, vqrshrun_n_s16(tmp[r + 3], 5)),
                };
                store(dst_ptr.add(r * dst_stride), out);
            }
        }
        (1, 2) | (3, 2) => {
            let src_base = block.sub(2 * src_stride + 2);
            let mut tmp = [vdupq_n_s16(0); 21];
            let mut v_src = [vdup_n_u8(0); 21];
            let tap_idx = if frac_x == 1 { 2 } else { 3 };
            for r in 0..h + 5 {
                let t = load_h(src_base.add(r * src_stride));
                tmp[r] = fir6_raw_u8x8(t[0], t[1], t[2], t[3], t[4], t[5]);
                v_src[r] = t[tap_idx];
            }
            for r in 0..h {
                let hv = vfir6_i16_to_u8([
                    tmp[r],
                    tmp[r + 1],
                    tmp[r + 2],
                    tmp[r + 3],
                    tmp[r + 4],
                    tmp[r + 5],
                ]);
                let vv = fir6_round_clip(
                    v_src[r],
                    v_src[r + 1],
                    v_src[r + 2],
                    v_src[r + 3],
                    v_src[r + 4],
                    v_src[r + 5],
                );
                store(dst_ptr.add(r * dst_stride), vrhadd_u8(vv, hv));
            }
        }
        (1, 1) | (3, 1) | (1, 3) | (3, 3) => {
            let v_dx = if frac_x == 3 { 1usize } else { 0usize };
            let h_dy = if frac_y == 3 { 1usize } else { 0usize };
            let v_base = block.sub(2 * src_stride).add(v_dx);
            let h_base = block.add(h_dy * src_stride).sub(2);
            let mut r0 = load_v(v_base);
            let mut r1 = load_v(v_base.add(src_stride));
            let mut r2 = load_v(v_base.add(2 * src_stride));
            let mut r3 = load_v(v_base.add(3 * src_stride));
            let mut r4 = load_v(v_base.add(4 * src_stride));
            for r in 0..h {
                let r5 = load_v(v_base.add((r + 5) * src_stride));
                let vp = fir6_round_clip(r0, r1, r2, r3, r4, r5);
                let t = load_h(h_base.add(r * src_stride));
                let hp = fir6_round_clip(t[0], t[1], t[2], t[3], t[4], t[5]);
                store(dst_ptr.add(r * dst_stride), vrhadd_u8(hp, vp));
                r0 = r1;
                r1 = r2;
                r2 = r3;
                r3 = r4;
                r4 = r5;
            }
        }
        _ => unreachable!(),
    }
}

/// Block-level in-bounds luma motion compensation writing directly to a strided
/// destination buffer, or with `MEAN` averaging the block with what is there.
/// `first` is the sample the block starts from, moved by whole samples. Uses
/// separable 2D HV, sliding-window V, and 2-load H NEON kernels for
/// standard H.264 block widths (`w ∈ {4, 8, 16}`, `h <= 16`).
#[allow(clippy::too_many_arguments)]
#[inline]
pub fn luma_mc_block<const MEAN: bool>(
    ref_y: &[u8],
    first: usize,
    src_stride: usize,
    (w, h): (usize, usize),
    (frac_x, frac_y): (i32, i32),
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
) {
    if w == 0 || h == 0 {
        return;
    }
    if h <= 16 && matches!(w, 4 | 8 | 16) {
        let (before, after) = if frac_x != 0 { (2, 3) } else { (0, 0) };
        let (above, below) = if frac_y != 0 { (2, 3) } else { (0, 0) };
        assert!(block_end(h - 1 + below, src_stride, first, w + after) <= ref_y.len());
        // Fewer rows than those just found to fit in `ref_y`
        assert!(first >= above * src_stride + before);
        assert!(block_end(h - 1, dst_stride, dst_off, w) <= dst.len());
        let frac = (frac_x, frac_y);
        // SAFETY: all source margins and destination writes are verified by the
        // asserts above and `1 <= h <= 16`.
        unsafe {
            let block = ref_y.as_ptr().add(first);
            match w {
                16 => {
                    luma_mc_block_16::<MEAN>(block, src_stride, h, frac, dst, dst_off, dst_stride)
                }
                8 => luma_mc_block_narrow::<8, MEAN>(
                    block, src_stride, h, frac, dst, dst_off, dst_stride,
                ),
                _ => luma_mc_block_narrow::<4, MEAN>(
                    block, src_stride, h, frac, dst, dst_off, dst_stride,
                ),
            }
        }
        return;
    }
    super::scalar::luma_mc_block::<MEAN>(
        ref_y,
        first,
        src_stride,
        (w, h),
        (frac_x, frac_y),
        dst,
        dst_off,
        dst_stride,
    );
}

/// Which filters an edge needs, from its strengths (one byte per line): the
/// normal one for bS 1 to 3, the strong one for bS 4.
#[inline(always)]
fn deblock_filters(bs: u128) -> (bool, bool) {
    // Bit 2 is set in 4 alone, bit 0 or 1 in 1 to 3 alone
    let any = |bits: u8| bs & u128::from_ne_bytes([bits; 16]) != 0;
    (any(3), any(4))
}

/// Luma deblocking of the 16 lines of one edge, in place; see
/// `scalar::deblock_luma_edge`. All 16 lines are processed at once, the
/// per-line decisions applied as lane masks (as FFmpeg's NEON filter).
///
/// Real edges have bS 4 everywhere or nowhere, so only the filter that is
/// needed runs: the usual one works on bytes throughout and writes back the
/// four samples it can change. Nothing is written when no line passes the
/// sample test.
#[inline(never)]
pub fn deblock_luma_edge<const VERTICAL: bool>(
    edge: &mut [u8],
    stride: usize,
    bs: u128,
    tc0: u128,
    alpha: i32,
    beta: i32,
) {
    // Check the entire footprint before forming pointers, including
    // strides that would wrap (rows - 1) * stride in release builds.
    let (rows, width) = if VERTICAL { (16, 8) } else { (8, 16) };
    let len = edge.len();
    assert!(len >= width && stride <= (len - width) / (rows - 1));
    let (any_normal, any_strong) = deblock_filters(bs);
    // SAFETY: the assert covers every load and store: 8 bytes in each of 16
    // rows for a vertical edge, 16 bytes in each of 8 for a horizontal one.
    unsafe {
        let base = edge.as_mut_ptr();
        let row = |i: usize| base.add(i * stride);
        let [p3, p2, p1, p0, q0, q1, q2, q3] = if VERTICAL {
            transpose_8x8_pair(core::array::from_fn(|i| {
                vcombine_u8(vld1_u8(row(i)), vld1_u8(row(8 + i)))
            }))
        } else {
            core::array::from_fn(|k| vld1q_u8(row(k)))
        };
        let lanes = |v: u128| vcombine_u8(vcreate_u8(v as u64), vcreate_u8((v >> 64) as u64));
        let (bsv, tc0v) = (lanes(bs), lanes(tc0));
        let alpha_v = vdupq_n_u8(alpha.clamp(0, 255) as u8);
        let beta_v = vdupq_n_u8(beta.clamp(0, 255) as u8);

        // Line test: bS > 0, |p0 - q0| < alpha, |p1 - p0| < beta, |q1 - q0| < beta
        let gap = vabdq_u8(p0, q0);
        let mut filt = vcgtq_u8(bsv, vdupq_n_u8(0));
        filt = vandq_u8(filt, vcltq_u8(gap, alpha_v));
        filt = vandq_u8(filt, vcltq_u8(vabdq_u8(p1, p0), beta_v));
        filt = vandq_u8(filt, vcltq_u8(vabdq_u8(q1, q0), beta_v));
        if vmaxvq_u8(filt) == 0 {
            return;
        }
        let ap = vcltq_u8(vabdq_u8(p2, p0), beta_v);
        let aq = vcltq_u8(vabdq_u8(q2, q0), beta_v);
        let strong = vandq_u8(filt, vceqq_u8(bsv, vdupq_n_u8(4)));

        let (mut np1, mut np0, mut nq0, mut nq1) = (p1, p0, q0, q1);
        if any_normal {
            // --- Normal filter (bS 1..3) ---
            // The other lines get limits of 0, which leave them as they are
            let normal = vbicq_u8(filt, strong);
            let tc0v = vandq_u8(tc0v, normal);
            // p1' = clamp((p2 + avg) >> 1, p1 - tc0, p1 + tc0), avg = (p0 + q0 + 1) >> 1
            let avg = vrhaddq_u8(p0, q0);
            let toward_avg = |x2: uint8x16_t, x1: uint8x16_t, close: uint8x16_t| {
                let limit = vandq_u8(tc0v, close);
                vminq_u8(
                    vmaxq_u8(vhaddq_u8(x2, avg), vqsubq_u8(x1, limit)),
                    vqaddq_u8(x1, limit),
                )
            };
            np1 = toward_avg(p2, p1, ap);
            nq1 = toward_avg(q2, q1, aq);
            // tc = tc0 + ap + aq (a true mask is -1)
            let tc = vandq_u8(vsubq_u8(vsubq_u8(tc0v, ap), aq), normal);
            // delta = (((q0 - p0) << 2) + (p1 - q1) + 4) >> 3, clamped to
            // -tc..=tc. With a = q0 - p0 and b = p1 - q1 it is
            //   (a >> 1) + (((a & 1) + (b >> 2) + 1) >> 1)
            // and averaging a sample with the complement of another halves
            // their difference, offset by 128. So bytes are enough for
            // d = 161 + delta, which saturates only for a delta above 94,
            // well past any tc (27 at most).
            let half_a = vrhaddq_u8(q0, vmvnq_u8(p0)); // 128 + (a >> 1)
            let half_b = vrhaddq_u8(p1, vmvnq_u8(q1)); // 128 + (b >> 1)
            let quarter_b = vrhaddq_u8(half_b, vdupq_n_u8(3)); // 66 + (b >> 2)
            let odd_a = vandq_u8(veorq_u8(p0, q0), vdupq_n_u8(1)); // a & 1
            let d = vqaddq_u8(half_a, vrhaddq_u8(quarter_b, odd_a));
            let zero = vdupq_n_u8(161);
            let up = vminq_u8(vqsubq_u8(d, zero), tc); // a positive delta
            let down = vminq_u8(vqsubq_u8(zero, d), tc); // a negative one
            np0 = vqsubq_u8(vqaddq_u8(p0, up), down);
            nq0 = vqsubq_u8(vqaddq_u8(q0, down), up);
        }
        if !any_strong {
            if VERTICAL {
                // p1, p0, q0 and q1 of each row
                let a = vtrnq_u8(np1, np0);
                let b = vtrnq_u8(nq0, nq1);
                let u16x = vreinterpretq_u16_u8;
                let even = vtrnq_u16(u16x(a.0), u16x(b.0));
                let odd = vtrnq_u16(u16x(a.1), u16x(b.1));
                // `v` holds rows i, i + 4, i + 8 and i + 12
                let put = |i: usize, v: uint16x8_t| {
                    let v = vreinterpretq_u32_u16(v);
                    let at = |i: usize| row(i).add(2).cast::<u32>();
                    at(i).write_unaligned(vgetq_lane_u32::<0>(v));
                    at(i + 4).write_unaligned(vgetq_lane_u32::<1>(v));
                    at(i + 8).write_unaligned(vgetq_lane_u32::<2>(v));
                    at(i + 12).write_unaligned(vgetq_lane_u32::<3>(v));
                };
                put(0, even.0);
                put(1, odd.0);
                put(2, even.1);
                put(3, odd.1);
            } else {
                vst1q_u8(row(2), np1);
                vst1q_u8(row(3), np0);
                vst1q_u8(row(4), nq0);
                vst1q_u8(row(5), nq1);
            }
            return;
        }

        // --- Strong filter (bS 4), sums in u16 ---
        let small = vdupq_n_u8(((alpha >> 2) + 2).clamp(0, 255) as u8);
        let flat = vandq_u8(strong, vcltq_u8(gap, small));
        let sp = vandq_u8(flat, ap);
        let sq = vandq_u8(flat, aq);
        let strong_side = |a3: uint8x16_t,
                           a2: uint8x16_t,
                           a1: uint8x16_t,
                           a0: uint8x16_t,
                           b0: uint8x16_t,
                           b1: uint8x16_t|
         -> [uint8x16_t; 4] {
            let half = |lo: bool| {
                let w = |v: uint8x16_t| -> uint16x8_t {
                    if lo {
                        vmovl_u8(vget_low_u8(v))
                    } else {
                        vmovl_high_u8(v)
                    }
                };
                let (a3, a2, a1, a0, b0, b1) = (w(a3), w(a2), w(a1), w(a0), w(b0), w(b1));
                let a1a0b0 = vaddq_u16(vaddq_u16(a1, a0), b0);
                // (a2 + 2a1 + 2a0 + 2b0 + b1 + 4) >> 3
                let x0 = vaddq_u16(vaddq_u16(a2, vshlq_n_u16(a1a0b0, 1)), b1);
                // (a2 + a1 + a0 + b0 + 2) >> 2
                let x1 = vaddq_u16(a2, a1a0b0);
                // (2a3 + 3a2 + a1 + a0 + b0 + 4) >> 3
                let x2 = vaddq_u16(vaddq_u16(vshlq_n_u16(a3, 1), vmulq_n_u16(a2, 3)), a1a0b0);
                // (2a1 + a0 + b1 + 2) >> 2
                let w0 = vaddq_u16(vaddq_u16(vshlq_n_u16(a1, 1), a0), b1);
                [
                    vrshrn_n_u16(x0, 3),
                    vrshrn_n_u16(x1, 2),
                    vrshrn_n_u16(x2, 3),
                    vrshrn_n_u16(w0, 2),
                ]
            };
            let (l, h) = (half(true), half(false));
            core::array::from_fn(|k| vcombine_u8(l[k], h[k]))
        };
        let [sp0, sp1, sp2, wp0] = strong_side(p3, p2, p1, p0, q0, q1);
        let [sq0, sq1, sq2, wq0] = strong_side(q3, q2, q1, q0, p0, p1);

        // --- Select ---
        let sel = |m: uint8x16_t, a: uint8x16_t, b: uint8x16_t| vbslq_u8(m, a, b);
        let lines = [
            p3,
            sel(sp, sp2, p2),
            sel(sp, sp1, np1),
            sel(sp, sp0, sel(strong, wp0, np0)),
            sel(sq, sq0, sel(strong, wq0, nq0)),
            sel(sq, sq1, nq1),
            sel(sq, sq2, q2),
            q3,
        ];
        if VERTICAL {
            for (i, v) in transpose_8x8_pair(lines).into_iter().enumerate() {
                vst1_u8(row(i), vget_low_u8(v));
                vst1_u8(row(8 + i), vget_high_u8(v));
            }
        } else {
            // p3 and q3 never change
            for (k, v) in lines.into_iter().enumerate().take(7).skip(1) {
                vst1q_u8(row(k), v);
            }
        }
    }
}

/// See `scalar::deblock_luma_lines`: lines given as lanes are the columns
/// of a horizontal edge in a plane 16 samples wide.
#[inline]
pub fn deblock_luma_lines(
    s: &mut [[u8; 16]; 8],
    bs: &[i8; 16],
    tc0: &[i8; 16],
    alpha: i32,
    beta: i32,
) {
    let [bs, tc0] = [bs, tc0].map(|v| u128::from_le_bytes(v.map(|b| b as u8)));
    deblock_luma_edge::<false>(s.as_flattened_mut(), 16, bs, tc0, alpha, beta);
}

/// Chroma deblocking of 8 lines of one edge in each of two planes, in
/// place; see `scalar::deblock_chroma_pair`. As for luma, only the filter
/// that is needed runs, on bytes.
#[inline(never)]
pub fn deblock_chroma_pair<const VERTICAL: bool>(
    u: &mut [u8],
    v: &mut [u8],
    stride: usize,
    bs: u128,
    tc0: u128,
    alpha: i32,
    beta: i32,
) {
    // Check the entire footprint before forming pointers, including
    // strides that would wrap (rows - 1) * stride in release builds.
    let (rows, width) = if VERTICAL { (8, 4) } else { (4, 8) };
    let len = u.len().min(v.len());
    assert!(len >= width && stride <= (len - width) / (rows - 1));
    let (any_normal, any_strong) = deblock_filters(bs);
    // SAFETY: the assert covers every load and store in both planes: 4 bytes
    // in each of 8 rows for a vertical edge, 8 bytes in each of 4 for a
    // horizontal one.
    unsafe {
        let (u, v) = (u.as_mut_ptr(), v.as_mut_ptr());
        let [p1, p0, q0, q1] = if VERTICAL {
            // Rows i and i + 4 of `u`, then of `v`, 4 bytes each
            let rows = |i: usize| {
                let load = |p: *mut u8, i: usize| p.add(i * stride).cast::<u32>().read_unaligned();
                let r = vdupq_n_u32(load(u, i));
                let r = vsetq_lane_u32::<1>(load(u, i + 4), r);
                let r = vsetq_lane_u32::<2>(load(v, i), r);
                let r = vsetq_lane_u32::<3>(load(v, i + 4), r);
                vreinterpretq_u8_u32(r)
            };
            let a = vtrnq_u8(rows(0), rows(1));
            let b = vtrnq_u8(rows(2), rows(3));
            let u16x = vreinterpretq_u16_u8;
            let even = vtrnq_u16(u16x(a.0), u16x(b.0));
            let odd = vtrnq_u16(u16x(a.1), u16x(b.1));
            let u8x = vreinterpretq_u8_u16;
            [u8x(even.0), u8x(odd.0), u8x(even.1), u8x(odd.1)]
        } else {
            core::array::from_fn(|k| {
                let at = k * stride;
                vcombine_u8(vld1_u8(u.add(at)), vld1_u8(v.add(at)))
            })
        };
        let lanes = |v: u128| vcombine_u8(vcreate_u8(v as u64), vcreate_u8((v >> 64) as u64));
        let (bsv, tc0v) = (lanes(bs), lanes(tc0));
        let alpha_v = vdupq_n_u8(alpha.clamp(0, 255) as u8);
        let beta_v = vdupq_n_u8(beta.clamp(0, 255) as u8);
        let mut filt = vcgtq_u8(bsv, vdupq_n_u8(0));
        filt = vandq_u8(filt, vcltq_u8(vabdq_u8(p0, q0), alpha_v));
        filt = vandq_u8(filt, vcltq_u8(vabdq_u8(p1, p0), beta_v));
        filt = vandq_u8(filt, vcltq_u8(vabdq_u8(q1, q0), beta_v));
        if vmaxvq_u8(filt) == 0 {
            return;
        }
        let strong = vandq_u8(filt, vceqq_u8(bsv, vdupq_n_u8(4)));

        let (mut np0, mut nq0) = (p0, q0);
        if any_normal {
            // Normal: tc = tc0 + 1, or 0 to leave a line as it is. The delta
            // is computed as in `deblock_luma_edge`.
            let one = vdupq_n_u8(1);
            let tc = vandq_u8(vaddq_u8(tc0v, one), vbicq_u8(filt, strong));
            let half_a = vrhaddq_u8(q0, vmvnq_u8(p0));
            let half_b = vrhaddq_u8(p1, vmvnq_u8(q1));
            let quarter_b = vrhaddq_u8(half_b, vdupq_n_u8(3));
            let odd_a = vandq_u8(veorq_u8(p0, q0), one);
            let d = vqaddq_u8(half_a, vrhaddq_u8(quarter_b, odd_a));
            let zero = vdupq_n_u8(161);
            let up = vminq_u8(vqsubq_u8(d, zero), tc);
            let down = vminq_u8(vqsubq_u8(zero, d), tc);
            np0 = vqsubq_u8(vqaddq_u8(p0, up), down);
            nq0 = vqsubq_u8(vqaddq_u8(q0, down), up);
        }
        if any_strong {
            // Strong: (2p1 + p0 + q1 + 2) >> 2 and (2q1 + q0 + p1 + 2) >> 2.
            // 2p1 + 2 is even, so the bit lost in (p0 + q1) >> 1 never counts.
            np0 = vbslq_u8(strong, vrhaddq_u8(p1, vhaddq_u8(p0, q1)), np0);
            nq0 = vbslq_u8(strong, vrhaddq_u8(q1, vhaddq_u8(q0, p1)), nq0);
        }

        if VERTICAL {
            // p0 and q0 of each row
            let pairs = vzipq_u8(np0, nq0);
            let put = |p: *mut u8, pairs: uint8x16_t| {
                let pairs = vreinterpretq_u16_u8(pairs);
                let at = |i: usize| p.add(i * stride + 1).cast::<u16>();
                at(0).write_unaligned(vgetq_lane_u16::<0>(pairs));
                at(1).write_unaligned(vgetq_lane_u16::<1>(pairs));
                at(2).write_unaligned(vgetq_lane_u16::<2>(pairs));
                at(3).write_unaligned(vgetq_lane_u16::<3>(pairs));
                at(4).write_unaligned(vgetq_lane_u16::<4>(pairs));
                at(5).write_unaligned(vgetq_lane_u16::<5>(pairs));
                at(6).write_unaligned(vgetq_lane_u16::<6>(pairs));
                at(7).write_unaligned(vgetq_lane_u16::<7>(pairs));
            };
            put(u, pairs.0);
            put(v, pairs.1);
        } else {
            vst1_u8(u.add(stride), vget_low_u8(np0));
            vst1_u8(v.add(stride), vget_high_u8(np0));
            vst1_u8(u.add(2 * stride), vget_low_u8(nq0));
            vst1_u8(v.add(2 * stride), vget_high_u8(nq0));
        }
    }
}

/// See `scalar::deblock_chroma_lines`: each half of the lanes is taken as
/// the 8 columns of a horizontal edge in a plane of its own.
#[inline]
pub fn deblock_chroma_lines(
    s: &mut [[u8; 16]; 8],
    bs: &[i8; 16],
    tc0: &[i8; 16],
    alpha: i32,
    beta: i32,
) {
    // p1, p0, q0 and q1 of lines 0..8, then of lines 8..16
    let mut halves = [[[0u8; 8]; 4]; 2];
    for (k, row) in s[2..6].iter().enumerate() {
        halves[0][k].copy_from_slice(&row[..8]);
        halves[1][k].copy_from_slice(&row[8..]);
    }
    let [u, v] = &mut halves;
    let (u, v) = (u.as_flattened_mut(), v.as_flattened_mut());
    let [bs, tc0] = [bs, tc0].map(|v| u128::from_le_bytes(v.map(|b| b as u8)));
    deblock_chroma_pair::<false>(u, v, 8, bs, tc0, alpha, beta);
    for (k, row) in s[3..5].iter_mut().enumerate() {
        row[..8].copy_from_slice(&halves[0][k + 1]);
        row[8..].copy_from_slice(&halves[1][k + 1]);
    }
}

/// Transpose two 8x8 blocks of bytes at once: 8 rows each, one block in the
/// low halves of the registers and the other in the high halves.
#[inline(always)]
unsafe fn transpose_8x8_pair(r: [uint8x16_t; 8]) -> [uint8x16_t; 8] {
    let t0 = vtrnq_u8(r[0], r[1]);
    let t1 = vtrnq_u8(r[2], r[3]);
    let t2 = vtrnq_u8(r[4], r[5]);
    let t3 = vtrnq_u8(r[6], r[7]);
    let u16x = vreinterpretq_u16_u8;
    let u0 = vtrnq_u16(u16x(t0.0), u16x(t1.0));
    let u1 = vtrnq_u16(u16x(t0.1), u16x(t1.1));
    let u2 = vtrnq_u16(u16x(t2.0), u16x(t3.0));
    let u3 = vtrnq_u16(u16x(t2.1), u16x(t3.1));
    let u32x = vreinterpretq_u32_u16;
    let v0 = vtrnq_u32(u32x(u0.0), u32x(u2.0));
    let v1 = vtrnq_u32(u32x(u1.0), u32x(u3.0));
    let v2 = vtrnq_u32(u32x(u0.1), u32x(u2.1));
    let v3 = vtrnq_u32(u32x(u1.1), u32x(u3.1));
    let b = vreinterpretq_u8_u32;
    [
        b(v0.0),
        b(v1.0),
        b(v2.0),
        b(v3.0),
        b(v0.1),
        b(v1.1),
        b(v2.1),
        b(v3.1),
    ]
}

/// See `scalar::load_edge_lines_v`: 16 rows of 8 bytes, transposed.
#[inline(never)]
pub fn load_edge_lines_v(plane: &[u8], base: usize, stride: usize) -> [[u8; 16]; 8] {
    assert!(base + 15 * stride + 8 <= plane.len());
    let mut s = [[0u8; 16]; 8];
    // SAFETY: the assert covers the 8 bytes read from each of the 16 rows;
    // stores are 16 bytes into the rows of `s`.
    unsafe {
        let row = |i: usize| vld1_u8(plane.as_ptr().add(base + i * stride));
        let rows = core::array::from_fn(|i| vcombine_u8(row(i), row(8 + i)));
        for (line, v) in s.iter_mut().zip(transpose_8x8_pair(rows)) {
            vst1q_u8(line.as_mut_ptr(), v);
        }
    }
    s
}

/// See `scalar::store_edge_lines_v`.
#[inline(never)]
pub fn store_edge_lines_v(plane: &mut [u8], base: usize, stride: usize, s: &[[u8; 16]; 8]) {
    assert!(base + 15 * stride + 8 <= plane.len());
    // SAFETY: loads are 16 bytes from the rows of `s`; the assert covers
    // the 8 bytes written to each of the 16 rows.
    unsafe {
        let rows = transpose_8x8_pair(core::array::from_fn(|k| vld1q_u8(s[k].as_ptr())));
        let start = plane.as_mut_ptr().add(base);
        for (i, v) in rows.into_iter().enumerate() {
            vst1_u8(start.add(i * stride), vget_low_u8(v));
            vst1_u8(start.add((8 + i) * stride), vget_high_u8(v));
        }
    }
}

#[cfg(test)]
mod checked_edges {
    use super::*;
    use crate::simd::scalar;
    use alloc::vec::Vec;

    // Include the last legal byte, odd pitches, padding and unaligned starts.
    // The rest of each plane must be unchanged, even on a mixed-strength edge.
    fn compare<const V: bool>() {
        for stride in [16, 17, 47, 128] {
            for (alpha, beta) in [(0, 0), (12, 4), (255, 18)] {
                for seed in 0..96u32 {
                    let mut state = seed;
                    let mut byte = || {
                        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                        (state >> 24) as u8
                    };
                    let bs: [i8; 16] = core::array::from_fn(|i| match seed % 4 {
                        0 => 4,
                        1 => (i % 4) as i8,
                        2 => 0,
                        _ => (byte() % 5) as i8,
                    });
                    let tc: [i8; 16] = core::array::from_fn(|_| (byte() % 26) as i8);
                    let packed = |v: [i8; 16]| u128::from_le_bytes(v.map(|n| n as u8));
                    let index =
                        |i: usize, k: usize| 1 + if V { i * stride + k } else { k * stride + i };
                    let mut fill =
                        |n: usize| {
                            (0..n)
                                .map(|_| {
                                    let x = byte();
                                    if seed & 4 == 0 {
                                        x
                                    } else {
                                        ((seed as u8 * 2) + (x & 15))
                                            .saturating_add(if seed & 8 == 0 { 0 } else { 64 })
                                    }
                                })
                                .collect::<Vec<_>>()
                        };
                    let mut y = fill(index(15, 7) + 1);
                    let mut expected = y.clone();
                    let mut lanes =
                        core::array::from_fn(|k| core::array::from_fn(|i| y[index(i, k)]));
                    scalar::deblock_luma_lines(&mut lanes, &bs, &tc, alpha, beta);
                    for (k, row) in lanes.iter().enumerate() {
                        for (i, &v) in row.iter().enumerate() {
                            expected[index(i, k)] = v;
                        }
                    }
                    deblock_luma_edge::<V>(
                        &mut y[1..],
                        stride,
                        packed(bs),
                        packed(tc),
                        alpha,
                        beta,
                    );
                    assert_eq!(y, expected);
                    let n = index(7, 3) + 1;
                    let mut uv = [fill(n), fill(n)];
                    let mut expected = uv.clone();
                    let mut lanes = [[0u8; 16]; 8];
                    for (k, row) in lanes[2..6].iter_mut().enumerate() {
                        for (i, v) in row.iter_mut().enumerate() {
                            *v = uv[i / 8][index(i % 8, k)];
                        }
                    }
                    scalar::deblock_chroma_lines(&mut lanes, &bs, &tc, alpha, beta);
                    for (k, row) in lanes[2..6].iter().enumerate() {
                        for (i, &v) in row.iter().enumerate() {
                            expected[i / 8][index(i % 8, k)] = v;
                        }
                    }
                    let [u, v] = &mut uv;
                    deblock_chroma_pair::<V>(
                        &mut u[1..],
                        &mut v[1..],
                        stride,
                        packed(bs),
                        packed(tc),
                        alpha,
                        beta,
                    );
                    assert_eq!(uv, expected);
                }
            }
        }
    }

    #[test]
    fn exact_edges_and_padding_match_scalar() {
        compare::<false>();
        compare::<true>();
    }

    #[test]
    #[should_panic]
    fn reject_wrapping_luma_stride() {
        deblock_luma_edge::<true>(&mut [0; 128], usize::MAX / 15 + 1, 0, 0, 0, 0);
    }

    #[test]
    #[should_panic]
    fn reject_wrapping_chroma_stride() {
        deblock_chroma_pair::<false>(&mut [0; 32], &mut [0; 32], usize::MAX / 3 + 1, 0, 0, 0, 0);
    }
}
