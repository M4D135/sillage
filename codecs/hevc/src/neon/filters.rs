//! Deblocking of 8-bit luma samples (spec 8.7.2.5).
//!
//! A register holds the samples at one distance from the edge: 4 lines of
//! the first segment before the edge, the same lines after it, then those of
//! the second segment. Most of what the filters do is the same on both sides
//! of an edge, and takes one operation.

use core::arch::aarch64::*;
use std::array::from_fn;

use crate::blocks::end;

/// A side given the value of its first line.
static FIRST_LINE: [u8; 16] = [0, 0, 0, 0, 4, 4, 4, 4, 8, 8, 8, 8, 12, 12, 12, 12];
/// Two lines of 8 samples across the edge, those after it from far to near.
static MIRRORED: [u8; 16] = [0, 1, 2, 3, 7, 6, 5, 4, 8, 9, 10, 11, 15, 14, 13, 12];

/// Each side replaced by the one across the edge.
#[inline(always)]
unsafe fn across(v: uint8x16_t) -> uint8x16_t {
    vreinterpretq_u8_u32(vrev64q_u32(vreinterpretq_u32_u8(v)))
}

/// Lines as columns, or back, in each quarter of 4 registers.
#[inline(always)]
unsafe fn turned([a, b, c, d]: [uint8x16_t; 4]) -> [uint8x16_t; 4] {
    let pairs = |v| vreinterpretq_u16_u8(v);
    let [a, b, c, d] = [
        pairs(vtrn1q_u8(a, b)),
        pairs(vtrn2q_u8(a, b)),
        pairs(vtrn1q_u8(c, d)),
        pairs(vtrn2q_u8(c, d)),
    ];
    [
        vtrn1q_u16(a, c),
        vtrn1q_u16(b, d),
        vtrn2q_u16(a, c),
        vtrn2q_u16(b, d),
    ]
    .map(|v| vreinterpretq_u8_u16(v))
}

/// The lines before the edge in the sides of `a` then of `b`, and the lines
/// after it.
#[inline(always)]
unsafe fn apart(a: uint8x16_t, b: uint8x16_t) -> [uint8x16_t; 2] {
    let (a, b) = (vreinterpretq_u32_u8(a), vreinterpretq_u32_u8(b));
    [vuzp1q_u32(a, b), vuzp2q_u32(a, b)].map(|v| vreinterpretq_u8_u32(v))
}

/// 4 bits of each byte of a mask.
#[inline(always)]
unsafe fn bits(mask: uint8x16_t) -> u64 {
    let bits = vshrn_n_u16::<4>(vreinterpretq_u16_u8(mask));
    vget_lane_u64::<0>(vreinterpret_u64_u8(bits))
}

/// `v` between `-limit` and `limit`.
#[inline(always)]
unsafe fn within(v: int8x16_t, limit: uint8x16_t) -> int8x16_t {
    let limit = vreinterpretq_s8_u8(limit);
    vminq_s8(vmaxq_s8(v, vnegq_s8(limit)), limit)
}

/// Deblocks the 8 luma lines, in two segments of 4, across the middle of the
/// 8x8 samples that start at `plane[first]` (spec 8.7.2.5.3, .6 and .7).
/// `beta` is at most 64 and `tc` 24, or 0 for a segment that isn't filtered:
/// it lets no sample change. Returns false, with nothing done, when the plane
/// doesn't hold all of them.
pub(crate) unsafe fn luma_edge<const VERTICAL: bool>(
    plane: &mut [u8],
    first: usize,
    stride: usize,
    beta: i32,
    tc: [i32; 2],
) -> bool {
    if end(first, stride, (8, 8)).is_none_or(|n| n > plane.len()) {
        return false;
    }
    let at = plane.as_mut_ptr().add(first);
    let line = |i: usize| vld1_u8(at.add(i * stride));
    let mirrored = |v| vqtbl1q_u8(v, vld1q_u8(MIRRORED.as_ptr()));
    let [x3, x2, x1, x0] = if VERTICAL {
        turned(from_fn(|i| mirrored(vcombine_u8(line(i), line(i + 4)))))
    } else {
        let row = |i: usize| vreinterpretq_u32_u8(vcombine_u8(line(i), vdup_n_u8(0)));
        from_fn(|k| vreinterpretq_u8_u32(vzip1q_u32(row(k), row(7 - k))))
    };
    let limit = |v: i32| vdupq_n_u8(v as u8);
    let tc = vcombine_u8(vdup_n_u8(tc[0] as u8), vdup_n_u8(tc[1] as u8));
    let five_tc = vaddq_u8(tc, vshlq_n_u8::<2>(tc));

    // Decisions, on the first and last lines of a segment. Sums that don't
    // fit a byte are far above the limits
    let bent = {
        // |x2 - 2 * x1 + x0|
        let ends = vaddl_u8(vget_low_u8(x2), vget_low_u8(x0));
        let low = vabdq_u16(ends, vshll_n_u8::<1>(vget_low_u8(x1)));
        let high = vabdq_u16(vaddl_high_u8(x2, x0), vshll_high_n_u8::<1>(x1));
        vqmovn_high_u16(vqmovn_u16(low), high)
    };
    let whole_side = |v| vqtbl1q_u8(v, vld1q_u8(FIRST_LINE.as_ptr()));
    let both_sides = |v| vqaddq_u8(v, across(v));
    let side = whole_side(vqaddq_u8(bent, vrev32q_u8(bent)));
    let on = vcltq_u8(both_sides(side), limit(beta));
    let on_bits = bits(on);
    if on_bits == 0 {
        return true;
    }
    let flat = vandq_u8(
        vcltq_u8(both_sides(vabdq_u8(x3, x0)), limit(beta >> 3)),
        // 2 * sum < beta >> 2
        vcltq_u8(both_sides(bent), limit(((beta >> 2) + 1) >> 1)),
    );
    // (5 * tc + 1) >> 1
    let close = vcltq_u8(vabdq_u8(x0, across(x0)), vrshrq_n_u8::<1>(five_tc));
    let line = vandq_u8(flat, close);
    let strong = vandq_u8(whole_side(vandq_u8(line, vrev32q_u8(line))), on);
    let strong_bits = bits(strong);

    let mut new = [x0, x1, x2];
    if strong_bits != on_bits {
        let [p, q] = apart(x0, x1);
        let nine = vmulq_n_s16(
            vreinterpretq_s16_u16(vsubl_u8(vget_low_u8(q), vget_low_u8(p))),
            9,
        );
        let delta = vmlsq_n_s16(nine, vreinterpretq_s16_u16(vsubl_high_u8(q, p)), 3);
        let delta = vrshrq_n_s16::<4>(delta);
        // One value for both sides of a line
        let twice = |v: uint8x8_t, w: uint8x8_t| {
            let v = vcombine_u32(vreinterpret_u32_u8(v), vdup_n_u32(0));
            let w = vcombine_u32(vreinterpret_u32_u8(w), vdup_n_u32(0));
            vreinterpretq_u8_u32(vzip1q_u32(v, w))
        };
        // Lines with a larger step are left as they are. What this gives for
        // a strong segment is replaced below
        let size = vmovn_u16(vreinterpretq_u16_s16(vabsq_s16(delta)));
        let small = vcltq_u8(twice(size, size), vshlq_n_u8::<1>(five_tc));
        let changed = vandq_u8(on, small);
        let delta = vqmovn_s16(delta);
        let delta = twice(
            vreinterpret_u8_s8(delta),
            vreinterpret_u8_s8(vqneg_s8(delta)),
        );
        let delta = within(vreinterpretq_s8_u8(delta), tc);
        let delta = vandq_s8(delta, vreinterpretq_s8_u8(changed));
        new[0] = vsqaddq_u8(x0, delta);
        // The second sample changes too on a smooth side
        let smooth = vcltq_u8(side, limit((beta + (beta >> 1)) >> 3));
        let mean = vrhaddq_u8(x2, x0);
        let low = vreinterpretq_s16_u16(vsubl_u8(vget_low_u8(mean), vget_low_u8(x1)));
        let high = vreinterpretq_s16_u16(vsubl_high_u8(mean, x1));
        let low = vaddw_s8(low, vget_low_s8(delta));
        let high = vaddw_high_s8(high, delta);
        let by = vqshrn_high_n_s16::<1>(vqshrn_n_s16::<1>(low), high);
        let by = within(by, vshrq_n_u8::<1>(tc));
        let changed = vreinterpretq_s8_u8(vandq_u8(changed, smooth));
        new[1] = vsqaddq_u8(x1, vandq_s8(by, changed));
    }
    if strong_bits != 0 {
        // For 8 lines, the sums that give the new x0, x1 and x2
        let sums = |half: unsafe fn(uint8x16_t) -> uint8x8_t| {
            let [y0, y1] = [half(across(x0)), half(across(x1))];
            let [x0, x1, x2, x3] = [half(x0), half(x1), half(x2), half(x3)];
            let inner = vaddw_u8(vaddl_u8(x0, y0), x1);
            let four = vaddw_u8(inner, x2);
            let outer = vaddl_u8(x3, x2);
            [
                vaddw_u8(vaddq_u16(inner, four), y1),
                four,
                vaddq_u16(vaddq_u16(outer, outer), four),
            ]
        };
        let [a, b, c] = sums(vget_low_u8);
        let [d, e, f] = sums(vget_high_u8);
        let filtered = [
            vrshrn_high_n_u16::<3>(vrshrn_n_u16::<3>(a), d),
            vrshrn_high_n_u16::<2>(vrshrn_n_u16::<2>(b), e),
            vrshrn_high_n_u16::<3>(vrshrn_n_u16::<3>(c), f),
        ];
        let limit = vshlq_n_u8::<1>(tc);
        for ((new, v), old) in new.iter_mut().zip(filtered).zip([x0, x1, x2]) {
            let v = vmaxq_u8(v, vqsubq_u8(old, limit));
            let v = vminq_u8(v, vqaddq_u8(old, limit));
            *new = vbslq_u8(strong, v, *new);
        }
    }

    let [x0, x1, x2] = new;
    let put = |a: usize, b: usize, v: uint8x16_t| {
        vst1_u8(at.add(a * stride), vget_low_u8(v));
        vst1_u8(at.add(b * stride), vget_high_u8(v));
    };
    if VERTICAL {
        for (i, v) in turned([x3, x2, x1, x0]).into_iter().enumerate() {
            put(i, i + 4, mirrored(v));
        }
        return true;
    }
    let [p, q] = apart(x0, x1);
    put(3, 2, p);
    put(4, 5, q);
    if strong_bits != 0 {
        let [p, q] = apart(x2, x2);
        vst1_u8(at.add(stride), vget_low_u8(p));
        vst1_u8(at.add(6 * stride), vget_low_u8(q));
    }
    true
}
