//! Inverse DCT of 8x8 to 32x32 blocks (spec 8.6.4.2).
//!
//! Each pass adds up the products of the inputs with the matrix. Inputs that
//! are zero for the whole block are left out, by classes of 4, 8, 16 and 32.
//! An output and its mirror are the sum and the difference of what the even
//! inputs give and of what the odd ones do.

use core::arch::aarch64::*;
use std::array::from_fn;

use crate::inverse_transform::TRANSFORM;

/// The first `H` outputs of the `N`-point transform, half of them.
struct Weights<const N: usize, const H: usize>;

impl<const N: usize, const H: usize> Weights<N, H> {
    /// `OF_OUTPUT[i][k]`: weight of input `k` in output `i`.
    const OF_OUTPUT: [[i16; N]; H] = {
        let mut w = [[0; N]; H];
        let mut k = 0;
        while k < N * H {
            w[k % H][k / H] = TRANSFORM[k / H * (32 / N)][k % H] as i16;
            k += 1;
        }
        w
    };
    /// `OF_INPUT[k][i]`: the same weight.
    const OF_INPUT: [[i16; H]; N] = {
        let mut w = [[0; H]; N];
        let mut k = 0;
        while k < N * H {
            w[k / H][k % H] = TRANSFORM[k / H * (32 / N)][k % H] as i16;
            k += 1;
        }
        w
    };
}

/// `$body` for each lane `$k` of a register, a constant, up to `$n` of them.
macro_rules! lanes {
    ($n:expr, $k:ident => $body:block) => {
        lanes!($n, $k, $body, 0 1 2 3 4 5 6 7)
    };
    ($n:expr, $k:ident, $body:block, $($lane:literal)*) => {$(
        if $lane < $n {
            const $k: i32 = $lane;
            $body
        }
    )*};
}

/// 8 sums rounded and shifted by `SHIFT`.
#[inline(always)]
unsafe fn rounded<const SHIFT: i32>(low: int32x4_t, high: int32x4_t) -> int16x8_t {
    vqrshrn_high_n_s32::<SHIFT>(vqrshrn_n_s32::<SHIFT>(low), high)
}

/// The first pass over 8 columns, from `at` on, of a block whose rows from
/// `NZ` on are zero.
///
/// # Safety
///
/// These columns can be read and written, on `N` rows of `N` words.
#[inline(never)]
unsafe fn columns<const N: usize, const H: usize, const NZ: usize>(at: *mut i16) {
    let rows: [int16x8_t; NZ] = from_fn(|k| vld1q_s16(at.add(k * N)));
    for (i, weights) in Weights::<N, H>::OF_OUTPUT.iter().enumerate() {
        // What even inputs give, then odd ones
        let mut sums = [[vdupq_n_s32(0); 2]; 2];
        for g in (0..NZ).step_by(8) {
            let w = vld1q_s16(weights[g..g + 8].as_ptr());
            lanes!(NZ, K => {
                let v = rows[g + K as usize];
                let sum = &mut sums[K as usize % 2];
                sum[0] = vmlal_laneq_s16::<K>(sum[0], vget_low_s16(v), w);
                sum[1] = vmlal_high_laneq_s16::<K>(sum[1], v, w);
            });
        }
        let [e, o] = sums;
        let output = rounded::<7>(vaddq_s32(e[0], o[0]), vaddq_s32(e[1], o[1]));
        let mirror = rounded::<7>(vsubq_s32(e[0], o[0]), vsubq_s32(e[1], o[1]));
        vst1q_s16(at.add(i * N), output);
        vst1q_s16(at.add((N - 1 - i) * N), mirror);
    }
}

/// The second pass over all the rows of a block whose columns from `NZ` on
/// are zero. A row has `4 * Q` outputs, and as many mirrored ones.
///
/// # Safety
///
/// `N` rows of `N` words can be read and written from `at` on.
#[inline(never)]
unsafe fn rows<
    const N: usize,
    const H: usize,
    const Q: usize,
    const NZ: usize,
    const SHIFT: i32,
>(
    at: *mut i16,
) {
    for r in 0..N {
        let row = at.add(r * N);
        let mut sums = [[vdupq_n_s32(0); Q]; 2];
        for g in (0..NZ).step_by(8) {
            let inputs = vld1q_s16(row.add(g));
            lanes!(NZ, K => {
                let weights = Weights::<N, H>::OF_INPUT[g + K as usize].as_ptr();
                let sum = &mut sums[K as usize % 2];
                if Q == 1 {
                    sum[0] = vmlal_laneq_s16::<K>(sum[0], vld1_s16(weights), inputs);
                }
                for q in (0..Q / 2 * 2).step_by(2) {
                    let w = vld1q_s16(weights.add(4 * q));
                    sum[q] = vmlal_laneq_s16::<K>(sum[q], vget_low_s16(w), inputs);
                    sum[q + 1] = vmlal_high_laneq_s16::<K>(sum[q + 1], w, inputs);
                }
            });
        }
        let [e, o] = sums;
        let output: [int32x4_t; Q] = from_fn(|q| vaddq_s32(e[q], o[q]));
        let mirror: [int32x4_t; Q] = from_fn(|q| vsubq_s32(e[q], o[q]));
        if Q == 1 {
            let output = vqrshrn_n_s32::<SHIFT>(output[0]);
            let mirror = vrev64_s16(vqrshrn_n_s32::<SHIFT>(mirror[0]));
            vst1q_s16(row, vcombine_s16(output, mirror));
        }
        for q in (0..Q / 2 * 2).step_by(2) {
            let output = rounded::<SHIFT>(output[q], output[q + 1]);
            let mirror = vrev64q_s16(rounded::<SHIFT>(mirror[q], mirror[q + 1]));
            vst1q_s16(row.add(4 * q), output);
            vst1q_s16(row.add(N - 8 - 4 * q), vextq_s16::<4>(mirror, mirror));
        }
    }
}

type Pass = unsafe fn(*mut i16);

/// Both passes for each class of inputs that a block of `n` columns has.
fn passes<const SHIFT: i32>(n: usize) -> &'static [(Pass, Pass)] {
    macro_rules! classes {
        ($n:literal, $h:literal, $q:literal: $($nz:literal)*) => {
            &[$((columns::<$n, $h, $nz>, rows::<$n, $h, $q, $nz, SHIFT>)),*]
        };
    }
    match n {
        8 => classes!(8, 4, 1: 4 8),
        16 => classes!(16, 8, 2: 4 8 16),
        _ => classes!(32, 16, 4: 4 8 16 32),
    }
}

/// Inverse DCT of an `N`x`N` block, `N` 8, 16 or 32, whose coefficients are
/// in its first `cols` columns and `rows` rows, zero elsewhere. Returns
/// false, with nothing done, for bit depths other than 8 and 10.
pub(crate) unsafe fn idct<const N: usize>(
    coeffs: &mut [i16],
    bit_depth: u32,
    cols: usize,
    rows: usize,
) -> bool {
    let passes = match bit_depth {
        8 => passes::<12>(N),
        10 => passes::<10>(N),
        _ => return false,
    };
    let at = coeffs[..N * N].as_mut_ptr();
    // The least of 4, 8, 16 and 32 that isn't below `n`
    let class = |n: usize| n.clamp(4, N).next_power_of_two().ilog2() as usize - 2;
    for c in (0..cols.clamp(1, N)).step_by(8) {
        passes[class(rows)].0(at.add(c));
    }
    passes[class(cols)].1(at);
    true
}
