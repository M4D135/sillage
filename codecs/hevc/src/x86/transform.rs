//! Inverse DCT of 8x8 to 32x32 blocks (spec 8.6.4.2), 16 columns at a time.
//!
//! The even inputs of a transform make a transform of half the size, down to
//! two outputs; the odd inputs are products with the matrix. Each output and
//! its mirror are then the sum and the difference of the two parts. Inputs
//! that are zero for the whole block are left out, by classes of 4, 8, 16
//! and 32.

use core::arch::x86_64::*;
use std::mem::MaybeUninit;

use crate::inverse_transform::TRANSFORM;

/// `WEIGHTS[l][i][p]`: weights of the `p`th pair of odd inputs in output `i`
/// of the transform with `4 << l` outputs, for `pmaddwd`. These inputs are
/// the rows `4p + 1` and `4p + 3` of its own matrix.
static WEIGHTS: [[[i32; 8]; 16]; 4] = {
    let mut w = [[[0; 8]; 16]; 4];
    let mut l = 0;
    while l < 4 {
        let (half, step) = (2 << l, 8 >> l);
        let mut i = 0;
        while i < half {
            let mut p = 0;
            while p < half / 2 {
                let a = TRANSFORM[step * (4 * p + 1)][i] as u16 as u32;
                let b = TRANSFORM[step * (4 * p + 3)][i] as u16 as u32;
                w[l][i][p] = (a | b << 16) as i32;
                p += 1;
            }
            i += 1;
        }
        l += 1;
    }
    w
};

/// `L` registers of sums, for `8 * L` columns.
type Sums<const L: usize> = [__m256i; L];

/// The `N`-point transform of `8 * L` columns whose inputs from `NZ` on are
/// zero, rounded and shifted by `SHIFT`. `zip` gives two inputs with their
/// words interleaved, for all columns; `put` receives each output.
#[target_feature(enable = "avx2")]
#[inline]
fn transform<const N: usize, const NZ: usize, const L: usize, const SHIFT: i32>(
    zip: impl Fn(usize, usize) -> Sums<L>,
    put: impl Fn(usize, Sums<L>),
) {
    let zero = [_mm256_setzero_si256(); L];
    // The odd inputs of level `l`, those of the transform with `4 << l`
    // outputs, are `N >> (l + 2)` apart. Pairs of zeros are left out.
    let used = |l: usize, p: usize| (N >> (l + 2)) * (4 * p + 1) < NZ;
    let pairs = |l: usize| {
        let mut pairs = [zero; 8];
        for (p, z) in pairs.iter_mut().enumerate().take(1 << l) {
            if used(l, p) {
                let step = N >> (l + 2);
                *z = zip(step * (4 * p + 1), step * (4 * p + 3));
            }
        }
        pairs
    };
    let odd = |l: usize, pairs: &[Sums<L>; 8], i: usize| {
        let mut sum = zero;
        for (p, z) in pairs.iter().enumerate().take(1 << l) {
            if used(l, p) {
                let w = _mm256_set1_epi32(WEIGHTS[l][i][p]);
                for k in 0..L {
                    sum[k] = _mm256_add_epi32(sum[k], _mm256_madd_epi16(z[k], w));
                }
            }
        }
        sum
    };

    // Two outputs from inputs 0 and N / 2, with the rounding term
    let round = _mm256_set1_epi32(1 << (SHIFT - 1));
    let mut even = [zero; 16];
    let z = zip(0, N / 2);
    for k in 0..L {
        let sum = |w| _mm256_add_epi32(_mm256_madd_epi16(z[k], _mm256_set1_epi32(w)), round);
        even[0][k] = sum(64 | 64 << 16);
        even[1][k] = sum(64 | -64 << 16);
    }
    // Twice as many at each level, up to the even part of the last one
    let last = N.ilog2() as usize - 2;
    for l in 0..last {
        let (half, z) = (2 << l, pairs(l));
        for i in 0..half {
            let o = odd(l, &z, i);
            for k in 0..L {
                let e = even[i][k];
                even[i][k] = _mm256_add_epi32(e, o[k]);
                even[2 * half - 1 - i][k] = _mm256_sub_epi32(e, o[k]);
            }
        }
    }
    let z = pairs(last);
    for (i, e) in even.iter().enumerate().take(N / 2) {
        let o = odd(last, &z, i);
        let (mut a, mut b) = (zero, zero);
        for k in 0..L {
            a[k] = _mm256_srai_epi32::<SHIFT>(_mm256_add_epi32(e[k], o[k]));
            b[k] = _mm256_srai_epi32::<SHIFT>(_mm256_sub_epi32(e[k], o[k]));
        }
        put(i, a);
        put(N - 1 - i, b);
    }
}

/// [`transform`] of 16 columns of a block with rows of `N` words, from `src`
/// to `dst`. Rows of `src` from `NZ` on are taken as zero, and not read.
///
/// # Safety
///
/// AVX2 is available. 16 words can be read from each of the `NZ` rows of
/// `src`, and written to each of the `N` rows of `dst`.
#[target_feature(enable = "avx2")]
#[inline(never)]
unsafe fn columns_16<const N: usize, const NZ: usize, const SHIFT: i32>(
    src: *const i16,
    dst: *mut i16,
) {
    let row = |r: usize| match r < NZ {
        true => unsafe { _mm256_loadu_si256(src.add(r * N).cast()) },
        false => _mm256_setzero_si256(),
    };
    transform::<N, NZ, 2, SHIFT>(
        |a, b| {
            let (a, b) = (row(a), row(b));
            [_mm256_unpacklo_epi16(a, b), _mm256_unpackhi_epi16(a, b)]
        },
        |r, [low, high]| unsafe {
            _mm256_storeu_si256(dst.add(r * N).cast(), _mm256_packs_epi32(low, high));
        },
    );
}

/// [`columns_16`] for the 8 columns of an 8x8 block.
#[target_feature(enable = "avx2")]
#[inline(never)]
unsafe fn columns_8<const NZ: usize, const SHIFT: i32>(src: *const i16, dst: *mut i16) {
    let row = |r: usize| match r < NZ {
        true => unsafe { _mm_loadu_si128(src.add(r * 8).cast()) },
        false => _mm_setzero_si128(),
    };
    transform::<8, NZ, 1, SHIFT>(
        |a, b| {
            let (a, b) = (row(a), row(b));
            let low = _mm256_castsi128_si256(_mm_unpacklo_epi16(a, b));
            [_mm256_inserti128_si256::<1>(low, _mm_unpackhi_epi16(a, b))]
        },
        |r, [v]| unsafe {
            let (low, high) = (_mm256_castsi256_si128(v), _mm256_extracti128_si256::<1>(v));
            _mm_storeu_si128(dst.add(r * 8).cast(), _mm_packs_epi32(low, high));
        },
    );
}

/// Transposes 8 registers, as an 8x8 block of words in each 128-bit lane.
#[target_feature(enable = "avx2")]
#[inline]
fn turned(v: [__m256i; 8]) -> [__m256i; 8] {
    let words = |a, b| (_mm256_unpacklo_epi16(a, b), _mm256_unpackhi_epi16(a, b));
    let longs = |a, b| (_mm256_unpacklo_epi32(a, b), _mm256_unpackhi_epi32(a, b));
    let quads = |a, b| [_mm256_unpacklo_epi64(a, b), _mm256_unpackhi_epi64(a, b)];
    let (a0, a1) = words(v[0], v[1]);
    let (b0, b1) = words(v[2], v[3]);
    let (c0, c1) = words(v[4], v[5]);
    let (d0, d1) = words(v[6], v[7]);
    let (ab0, ab1) = longs(a0, b0);
    let (ab2, ab3) = longs(a1, b1);
    let (cd0, cd1) = longs(c0, d0);
    let (cd2, cd3) = longs(c1, d1);
    let [r0, r1] = quads(ab0, cd0);
    let [r2, r3] = quads(ab1, cd1);
    let [r4, r5] = quads(ab2, cd2);
    let [r6, r7] = quads(ab3, cd3);
    [r0, r1, r2, r3, r4, r5, r6, r7]
}

/// Transposes 8 columns of 16 rows of `src` to 8 rows of 16 columns of
/// `dst`, both with `stride` words per row.
///
/// # Safety
///
/// AVX2 is available, and these words can be read and written.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn turn_16(src: *const i16, dst: *mut i16, stride: usize) {
    let half = |r: usize| _mm_loadu_si128(src.add(r * stride).cast());
    let rows = std::array::from_fn(|r| {
        _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(half(r)), half(r + 8))
    });
    for (r, row) in turned(rows).into_iter().enumerate() {
        _mm256_storeu_si256(dst.add(r * stride).cast(), row);
    }
}

/// Transposes an 8x8 block of words.
///
/// # Safety
///
/// AVX2 is available, and these words can be read and written.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn turn_8(src: *const i16, dst: *mut i16) {
    let rows =
        std::array::from_fn(|r| _mm256_castsi128_si256(_mm_loadu_si128(src.add(r * 8).cast())));
    for (r, row) in turned(rows).into_iter().enumerate() {
        _mm_storeu_si128(dst.add(r * 8).cast(), _mm256_castsi256_si128(row));
    }
}

/// A block on the stack, written before it is read.
#[repr(align(32))]
struct Block(MaybeUninit<[i16; 32 * 32]>);

impl Block {
    fn new() -> Self {
        Self(MaybeUninit::uninit())
    }
    fn at(&mut self) -> *mut i16 {
        self.0.as_mut_ptr().cast()
    }
}

/// The least of 4, 8, 16 and 32 that isn't below `n`, and its rank.
fn class(n: usize) -> (usize, usize) {
    let c = n.clamp(4, 32).next_power_of_two();
    (c, c.ilog2() as usize - 2)
}

type Columns = unsafe fn(*const i16, *mut i16);

/// Both passes over a 16x16 or 32x32 block whose coefficients are in its
/// first `cols` columns and `rows` rows.
///
/// # Safety
///
/// AVX2 is available, and `SHIFT` is in 1..=31.
#[target_feature(enable = "avx2")]
unsafe fn large<const N: usize, const SHIFT: i32>(coeffs: &mut [i16], cols: usize, rows: usize) {
    const { assert!(N == 16 || N == 32) };
    let coeffs = coeffs[..N * N].as_mut_ptr();
    let (mut a, mut b) = (Block::new(), Block::new());
    let (a, b) = (a.at(), b.at());
    let first: [Columns; 4] = [
        columns_16::<N, 4, 7>,
        columns_16::<N, 8, 7>,
        columns_16::<N, 16, 7>,
        columns_16::<N, N, 7>,
    ];
    let second: [Columns; 4] = [
        columns_16::<N, 4, SHIFT>,
        columns_16::<N, 8, SHIFT>,
        columns_16::<N, 16, SHIFT>,
        columns_16::<N, N, SHIFT>,
    ];
    // Whole classes, so that the second pass finds all the rows it reads
    let (cols, rows) = (class(cols.min(N)), class(rows.min(N)));
    for c in (0..cols.0).step_by(16) {
        first[rows.1](coeffs.add(c), a.add(c));
    }
    // All of `a` moves to `b` before the second pass writes over it
    for r in (0..N).step_by(16) {
        for c in (0..cols.0).step_by(8) {
            turn_16(a.add(r * N + c), b.add(c * N + r), N);
        }
    }
    for r in (0..N).step_by(16) {
        second[cols.1](b.add(r), a.add(r));
    }
    for r in (0..N).step_by(16) {
        for c in (0..N).step_by(8) {
            turn_16(a.add(r * N + c), coeffs.add(c * N + r), N);
        }
    }
}

/// Both passes over an 8x8 block, as [`large`].
///
/// # Safety
///
/// AVX2 is available, and `SHIFT` is in 1..=31.
#[target_feature(enable = "avx2")]
unsafe fn small<const SHIFT: i32>(coeffs: &mut [i16], cols: usize, rows: usize) {
    let coeffs = coeffs[..64].as_mut_ptr();
    let (mut a, mut b) = (Block::new(), Block::new());
    let (a, b) = (a.at(), b.at());
    match rows {
        0..=4 => columns_8::<4, 7>(coeffs, a),
        _ => columns_8::<8, 7>(coeffs, a),
    }
    turn_8(a, b);
    match cols {
        0..=4 => columns_8::<4, SHIFT>(b, a),
        _ => columns_8::<8, SHIFT>(b, a),
    }
    turn_8(a, coeffs);
}

/// Inverse DCT of an `N`x`N` block, `N` 8, 16 or 32, whose coefficients are
/// in its first `cols` columns and `rows` rows, zero elsewhere. Returns
/// false, with nothing done, for bit depths other than 8 and 10.
///
/// # Safety
///
/// AVX2 is available.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn idct<const N: usize>(
    coeffs: &mut [i16],
    bit_depth: u32,
    cols: usize,
    rows: usize,
) -> bool {
    match (N, bit_depth) {
        (8, 8) => small::<12>(coeffs, cols, rows),
        (8, 10) => small::<10>(coeffs, cols, rows),
        (16, 8) => large::<16, 12>(coeffs, cols, rows),
        (16, 10) => large::<16, 10>(coeffs, cols, rows),
        (32, 8) => large::<32, 12>(coeffs, cols, rows),
        (32, 10) => large::<32, 10>(coeffs, cols, rows),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The transform as the specification writes it: every input times its
    /// row of the matrix, columns first.
    fn reference(coeffs: &[i16], n: usize, bit_depth: u32) -> Vec<i16> {
        let pass = |input: &[i16], shift: u32| -> Vec<i16> {
            // Transposed on the way, so that two passes restore the block
            let output = |i: usize| {
                let (column, x) = (i / n, i % n);
                let sum: i32 = (0..n)
                    .map(|k| {
                        let weight = i32::from(TRANSFORM[k * 32 / n][x]);
                        weight * i32::from(input[k * n + column])
                    })
                    .sum();
                ((sum + (1 << (shift - 1))) >> shift).clamp(-32768, 32767) as i16
            };
            (0..n * n).map(output).collect()
        };
        pass(&pass(coeffs, 7), 20 - bit_depth)
    }

    fn check<const N: usize>(coeffs: &[i16], bit_depth: u32, cols: usize, rows: usize) {
        // Nothing past the block is written, nor read as part of it
        let mut got = coeffs.to_vec();
        got.push(0x55aa);
        // SAFETY: the tests return early without AVX2.
        assert!(unsafe { idct::<N>(&mut got, bit_depth, cols, rows) });
        assert_eq!(got.pop(), Some(0x55aa));
        let want = reference(coeffs, N, bit_depth);
        assert!(
            got == want,
            "{N}x{N}, {cols}x{rows} coded, {bit_depth} bits"
        );
    }

    fn every_extent<const N: usize>(seed: &mut u64) {
        let mut random = || {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            *seed
        };
        for cols in (4..=N).step_by(4) {
            for rows in (4..=N).step_by(4) {
                for round in 0..12 {
                    let mut coeffs = vec![0i16; N * N];
                    for i in 0..N * N {
                        if i % N < cols && i / N < rows {
                            coeffs[i] = match round % 4 {
                                // Small, sparse, full range, only extremes
                                0 => (random() % 512) as i16 - 256,
                                1 if random() % 8 != 0 => 0,
                                1 | 2 => random() as i16,
                                _ => [i16::MIN, i16::MAX][random() as usize % 2],
                            };
                        }
                    }
                    let bit_depth = [8, 10][round % 2 ^ round / 4 % 2];
                    check::<N>(&coeffs, bit_depth, cols, rows);
                }
            }
        }
    }

    #[test]
    fn avx2_transforms_match_the_matrix_for_every_coded_extent() {
        if !super::super::available() {
            return;
        }
        let mut seed = 0x3114_1965_u64;
        every_extent::<8>(&mut seed);
        every_extent::<16>(&mut seed);
        every_extent::<32>(&mut seed);
    }

    #[test]
    fn avx2_transforms_match_the_matrix_for_each_coefficient() {
        fn each<const N: usize>() {
            for i in 0..N * N {
                for level in [1, -1, 300, i16::MIN, i16::MAX] {
                    let mut coeffs = vec![0; N * N];
                    coeffs[i] = level;
                    let extent = |at: usize| (at / 4 + 1) * 4;
                    if N < 32 || i % 7 == 0 {
                        check::<N>(&coeffs, 8, extent(i % N), extent(i / N));
                    }
                }
            }
        }
        if super::super::available() {
            each::<8>();
            each::<16>();
            each::<32>();
        }
    }

    #[test]
    fn avx2_transforms_leave_other_depths() {
        if super::super::available() {
            for bit_depth in [9, 11, 12, 16] {
                let mut coeffs = [7; 64];
                // SAFETY: AVX2 is available.
                assert!(!unsafe { idct::<8>(&mut coeffs, bit_depth, 8, 8) });
                assert_eq!(coeffs, [7; 64]);
            }
        }
    }
}
