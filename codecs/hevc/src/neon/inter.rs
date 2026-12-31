//! Motion compensation of 8-bit blocks (spec 8.5.3.3.3 and 8.5.3.3.4.2).
//!
//! A block is filtered in strips, each from top to bottom: a vertical filter
//! then keeps in registers the rows that several outputs share. A strip has
//! 16 columns, or 8 when the filters of both axes need twice the registers,
//! and what is left of the width goes in strips of 8, 4 and 2. What becomes
//! of a row, stored, rounded, or averaged with the other prediction, is up
//! to the [`Out`] that receives it.

use core::arch::aarch64::*;
use std::array::from_fn;

use crate::blocks::{Kept, Mean, Rounded, Window};

/// Columns read past those of the block at most: in a strip of 4 columns,
/// the last 8 samples start under the last of 8 taps.
pub(crate) const SLACK: usize = 11;

/// Where the rows of a prediction go.
///
/// # Safety
///
/// Implementations write the samples from column `x` of row `r` on, and
/// nothing else: a value exists only for a block that has room for them.
pub(crate) trait Out: Copy {
    /// The first `W` samples: 8, 4 or 2.
    unsafe fn put<const W: usize>(self, r: usize, x: usize, v: int16x8_t);
    unsafe fn put_16(self, r: usize, x: usize, v: [int16x8_t; 2]);
}

impl Out for Kept {
    #[inline(always)]
    unsafe fn put<const W: usize>(self, r: usize, x: usize, v: int16x8_t) {
        let p = self.to.add(r * self.stride + x);
        match W {
            8 => vst1q_s16(p, v),
            4 => vst1_s16(p, vget_low_s16(v)),
            _ => {
                let pair = vgetq_lane_s32::<0>(vreinterpretq_s32_s16(v));
                p.cast::<i32>().write_unaligned(pair);
            }
        }
    }
    #[inline(always)]
    unsafe fn put_16(self, r: usize, x: usize, v: [int16x8_t; 2]) {
        let p = self.to.add(r * self.stride + x);
        vst1q_s16(p, v[0]);
        vst1q_s16(p.add(8), v[1]);
    }
}

impl Out for Rounded {
    #[inline(always)]
    unsafe fn put<const W: usize>(self, r: usize, x: usize, v: int16x8_t) {
        store::<W>(self.to.add(r * self.stride + x), vqrshrun_n_s16::<6>(v));
    }
    #[inline(always)]
    unsafe fn put_16(self, r: usize, x: usize, v: [int16x8_t; 2]) {
        let low = vqrshrun_n_s16::<6>(v[0]);
        vst1q_u8(
            self.to.add(r * self.stride + x),
            vqrshrun_high_n_s16::<6>(low, v[1]),
        );
    }
}

impl Out for Mean {
    // A sum that saturates is far past the largest or smallest sample
    #[inline(always)]
    unsafe fn put<const W: usize>(self, r: usize, x: usize, v: int16x8_t) {
        let p = self.kept.add(r * self.pitch + x);
        let kept = match W {
            8 => vld1q_s16(p),
            4 => vcombine_s16(vld1_s16(p), vdup_n_s16(0)),
            _ => vreinterpretq_s16_s32(vdupq_n_s32(p.cast::<i32>().read_unaligned())),
        };
        store::<W>(
            self.to.add(r * self.stride + x),
            vqrshrun_n_s16::<7>(vqaddq_s16(v, kept)),
        );
    }
    #[inline(always)]
    unsafe fn put_16(self, r: usize, x: usize, v: [int16x8_t; 2]) {
        let p = self.kept.add(r * self.pitch + x);
        let low = vqrshrun_n_s16::<7>(vqaddq_s16(v[0], vld1q_s16(p)));
        vst1q_u8(
            self.to.add(r * self.stride + x),
            vqrshrun_high_n_s16::<7>(low, vqaddq_s16(v[1], vld1q_s16(p.add(8)))),
        );
    }
}

/// Store the first `W` bytes of `v`.
#[inline(always)]
unsafe fn store<const W: usize>(p: *mut u8, v: uint8x8_t) {
    match W {
        8 => vst1_u8(p, v),
        4 => p
            .cast::<u32>()
            .write_unaligned(vget_lane_u32::<0>(vreinterpret_u32_u8(v))),
        _ => p
            .cast::<u16>()
            .write_unaligned(vget_lane_u16::<0>(vreinterpret_u16_u8(v))),
    }
}

/// Magnitudes of the taps of a filter of samples. The signs are the same for
/// each fractional position: `- + + -` for chroma, `- + - + + - + -` for luma.
#[inline(always)]
unsafe fn magnitudes<const N: usize>(f: &[i16; N]) -> [uint8x16_t; 8] {
    from_fn(|k| vdupq_n_u8(f.get(k).map_or(0, |t| t.unsigned_abs() as u8)))
}

/// Samples times the taps of a filter, whose sums stay below 1 << 15: see
/// `MAX_FILTER_ABS_SUM`.
#[inline(always)]
unsafe fn weigh_8<const N: usize>(
    samples: impl Fn(usize) -> uint8x8_t,
    taps: &[uint8x16_t; 8],
) -> int16x8_t {
    let tap = |k: usize| vget_low_u8(taps[k]);
    let mid = N / 2;
    let mut sum = vmull_u8(samples(mid - 1), tap(mid - 1));
    sum = vmlal_u8(sum, samples(mid), tap(mid));
    sum = vmlsl_u8(sum, samples(mid - 2), tap(mid - 2));
    sum = vmlsl_u8(sum, samples(mid + 1), tap(mid + 1));
    if N == 8 {
        sum = vmlal_u8(sum, samples(1), tap(1));
        sum = vmlal_u8(sum, samples(6), tap(6));
        sum = vmlsl_u8(sum, samples(0), tap(0));
        sum = vmlsl_u8(sum, samples(7), tap(7));
    }
    vreinterpretq_s16_u16(sum)
}

/// [`weigh_8`] for 16 columns.
#[inline(always)]
unsafe fn weigh_16<const N: usize>(
    samples: impl Fn(usize) -> uint8x16_t,
    taps: &[uint8x16_t; 8],
) -> [int16x8_t; 2] {
    let mid = N / 2;
    let mut sum = vmull_high_u8(samples(mid - 1), taps[mid - 1]);
    sum = vmlal_high_u8(sum, samples(mid), taps[mid]);
    sum = vmlsl_high_u8(sum, samples(mid - 2), taps[mid - 2]);
    sum = vmlsl_high_u8(sum, samples(mid + 1), taps[mid + 1]);
    if N == 8 {
        sum = vmlal_high_u8(sum, samples(1), taps[1]);
        sum = vmlal_high_u8(sum, samples(6), taps[6]);
        sum = vmlsl_high_u8(sum, samples(0), taps[0]);
        sum = vmlsl_high_u8(sum, samples(7), taps[7]);
    }
    [
        weigh_8::<N>(|k| vget_low_u8(samples(k)), taps),
        vreinterpretq_s16_u16(sum),
    ]
}

/// The second pass of a filter on both axes, shifted by 6: `T` rows of sums
/// of the first pass times as many taps.
#[inline(always)]
unsafe fn weigh_sums<const T: usize>(rows: [int16x8_t; 8], taps: int16x8_t) -> int16x8_t {
    let mut low = vmull_laneq_s16::<0>(vget_low_s16(rows[0]), taps);
    let mut high = vmull_high_laneq_s16::<0>(rows[0], taps);
    macro_rules! add {
        ($($k:literal)*) => {$(
            if $k < T {
                low = vmlal_laneq_s16::<$k>(low, vget_low_s16(rows[$k]), taps);
                high = vmlal_high_laneq_s16::<$k>(high, rows[$k], taps);
            }
        )*};
    }
    add!(1 2 3 4 5 6 7);
    vqshrn_high_n_s32::<6>(vqshrn_n_s32::<6>(low), high)
}

/// Gives `put` each of `h` output rows, a multiple of `S`, with the `T` rows
/// under the taps of a vertical filter, then copies of the last one.
#[inline(always)]
unsafe fn down<const T: usize, const S: usize, R: Copy>(
    h: usize,
    row: impl Fn(usize) -> R,
    put: impl Fn(usize, [R; 8]),
) {
    // Rows that the next outputs share with those above them
    let mut shared: [R; 8] = from_fn(|k| row(k.min(T - 2)));
    for r in (0..h).step_by(S) {
        let fresh: [R; S] = from_fn(|k| row(r + T - 1 + k));
        let at = |k: usize| {
            if k < T - 1 {
                shared[k]
            } else {
                fresh[k - (T - 1)]
            }
        };
        for k in 0..S {
            put(r + k, from_fn(|i| at(k + i.min(T - 1))));
        }
        shared = from_fn(|k| at(S + k.min(T - 2)));
    }
}

/// Columns `x` to `x + 16` of a block, filtered on one axis at most.
///
/// # Safety
///
/// The window of the block can be read, and `out` has room for the block.
#[inline(never)]
unsafe fn strip_16<const N: usize, O: Out>(window: &Window<'_, N>, x: usize, out: O) {
    let (stride, h) = (window.stride, window.size.1);
    let top = window.src.as_ptr().add(window.first + x);
    match (window.across, window.down) {
        (Some(f), _) => {
            let taps = magnitudes(f);
            for r in 0..h {
                let p = top.add(r * stride);
                out.put_16(r, x, weigh_16::<N>(|k| vld1q_u8(p.add(k)), &taps));
            }
        }
        (None, Some(f)) => {
            let taps = magnitudes(f);
            let row = |r: usize| vld1q_u8(top.add(r * stride));
            let put = |r, rows: [_; 8]| out.put_16(r, x, weigh_16::<N>(|k| rows[k], &taps));
            if N == 8 {
                down::<8, 4, _>(h, row, put);
            } else {
                down::<4, 2, _>(h, row, put);
            }
        }
        (None, None) => {
            for r in 0..h {
                let v = vld1q_u8(top.add(r * stride));
                let [low, high] = [vshll_n_u8::<6>(vget_low_u8(v)), vshll_high_n_u8::<6>(v)];
                out.put_16(r, x, [low, high].map(|v| vreinterpretq_s16_u16(v)));
            }
        }
    }
}

/// Columns `x` to `x + W` of a block: 8, 4 or 2.
///
/// # Safety
///
/// The window of the block can be read with its slack, and `out` has room
/// for the block.
#[inline(never)]
unsafe fn strip<const W: usize, const N: usize, O: Out>(window: &Window<'_, N>, x: usize, out: O) {
    let (stride, h) = (window.stride, window.size.1);
    let top = window.src.as_ptr().add(window.first + x);
    let taps = magnitudes(window.across.or(window.down).unwrap_or(&[0; N]));
    let across = |r: usize| {
        let p = top.add(r * stride);
        weigh_8::<N>(|k| vld1_u8(p.add(k)), &taps)
    };
    match (window.across, window.down) {
        (Some(_), Some(f)) => {
            // A quarter-sample filter of luma has a tap of 0 at one end
            let skipped = usize::from(f[0] == 0);
            let across = |r: usize| across(r + skipped);
            let mut used = [0; 8];
            used[..N - skipped].copy_from_slice(&f[skipped..]);
            let second = vld1q_s16(used.as_ptr());
            if N == 4 {
                down::<4, 2, _>(h, across, |r, rows| {
                    out.put::<W>(r, x, weigh_sums::<4>(rows, second));
                });
            } else if used[7] == 0 {
                down::<7, 4, _>(h, across, |r, rows| {
                    out.put::<W>(r, x, weigh_sums::<7>(rows, second));
                });
            } else {
                down::<8, 4, _>(h, across, |r, rows| {
                    out.put::<W>(r, x, weigh_sums::<8>(rows, second));
                });
            }
        }
        (Some(_), None) => {
            for r in 0..h {
                out.put::<W>(r, x, across(r));
            }
        }
        (None, Some(_)) => {
            let row = |r: usize| vld1_u8(top.add(r * stride));
            let put = |r, rows: [_; 8]| out.put::<W>(r, x, weigh_8::<N>(|k| rows[k], &taps));
            if N == 8 {
                down::<8, 4, _>(h, row, put);
            } else {
                down::<4, 2, _>(h, row, put);
            }
        }
        (None, None) => {
            for r in 0..h {
                let v = vshll_n_u8::<6>(vld1_u8(top.add(r * stride)));
                out.put::<W>(r, x, vreinterpretq_s16_u16(v));
            }
        }
    }
}

/// Interpolates a block. Returns false, with nothing written, for sizes that
/// no picture block has and for a window too close to the end of its samples.
///
/// # Safety
///
/// `out` has room for the block.
pub(crate) unsafe fn interpolate<const N: usize, O: Out>(window: &Window<'_, N>, out: O) -> bool {
    if !window.fits(SLACK) {
        return false;
    }
    let w = window.size.0;
    let mut x = 0;
    if window.across.is_none() || window.down.is_none() {
        while x + 16 <= w {
            strip_16(window, x, out);
            x += 16;
        }
    }
    while x + 8 <= w {
        strip::<8, N, O>(window, x, out);
        x += 8;
    }
    if w & 4 != 0 {
        strip::<4, N, O>(window, x, out);
        x += 4;
    }
    if N == 4 && w & 2 != 0 {
        strip::<2, N, O>(window, x, out);
    }
    true
}
