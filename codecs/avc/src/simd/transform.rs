//! Inverse transforms of the residual of 8-bit pictures (spec 8.5.12.2 and
//! 8.5.13), added to the prediction already in the picture.
//!
//! The transforms are written once, on vectors of eight 16-bit lanes: SSE2 on
//! x86-64, NEON on AArch64, an array elsewhere. Sixteen bits are enough for
//! the blocks that [`crate::reconstruct`] sends here, which are all those of
//! a valid stream.
//!
//! The first pass transforms the rows of a block, so the coefficients come
//! column by column: a vector then holds one column of all the rows.

// Whether an SSE2 or NEON intrinsic call needs an `unsafe` block depends on
// the toolchain's target_feature rules; keep the blocks and silence the lint
// where they turn out to be redundant.
#![allow(unused_unsafe)]

/// Eight signed 16-bit lanes, whose sums wrap.
trait Lanes: Copy {
    fn load(lanes: &[i16; 8]) -> Self;
    fn add(self, other: Self) -> Self;
    fn sub(self, other: Self) -> Self;
    /// Arithmetic shift to the right.
    fn shift<const N: i32>(self) -> Self;
    /// The lanes of `self` and `other` in turn: the first half, the second.
    fn zip(self, other: Self) -> [Self; 2];
    /// Add each vector to a row of samples, `W` of them, 4 or 8 (the first
    /// lanes then), and saturate. `H` is even.
    ///
    /// # Safety
    ///
    /// Each of the `H` rows, `stride` bytes apart from `dst` on, holds `W`
    /// samples to read and write.
    unsafe fn add_to<const W: usize, const H: usize>(rows: [Self; H], dst: *mut u8, stride: usize);
}

#[cfg(target_arch = "x86_64")]
type Vector = core::arch::x86_64::__m128i;
#[cfg(target_arch = "aarch64")]
type Vector = core::arch::aarch64::int16x8_t;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
type Vector = [i16; 8];

#[cfg(target_arch = "x86_64")]
mod sse2 {
    use core::arch::x86_64::*;

    // SAFETY, for every intrinsic of this implementation: SSE2 is part of
    // x86-64.
    impl super::Lanes for __m128i {
        #[inline(always)]
        fn load(lanes: &[i16; 8]) -> Self {
            // SAFETY: the array is 16 bytes long.
            unsafe { _mm_loadu_si128(lanes.as_ptr().cast()) }
        }

        #[inline(always)]
        fn add(self, other: Self) -> Self {
            unsafe { _mm_add_epi16(self, other) }
        }

        #[inline(always)]
        fn sub(self, other: Self) -> Self {
            unsafe { _mm_sub_epi16(self, other) }
        }

        #[inline(always)]
        fn shift<const N: i32>(self) -> Self {
            unsafe { _mm_srai_epi16::<N>(self) }
        }

        #[inline(always)]
        fn zip(self, other: Self) -> [Self; 2] {
            unsafe {
                [
                    _mm_unpacklo_epi16(self, other),
                    _mm_unpackhi_epi16(self, other),
                ]
            }
        }

        #[inline(always)]
        unsafe fn add_to<const W: usize, const H: usize>(
            rows: [Self; H],
            dst: *mut u8,
            stride: usize,
        ) {
            // SAFETY: rows 0 to H - 1 hold W samples, says the caller.
            unsafe {
                let sum = |r: usize| {
                    let at = dst.add(r * stride);
                    let samples = if W == 8 {
                        _mm_loadl_epi64(at.cast())
                    } else {
                        _mm_cvtsi32_si128(at.cast::<i32>().read_unaligned())
                    };
                    _mm_add_epi16(_mm_unpacklo_epi8(samples, _mm_setzero_si128()), rows[r])
                };
                let store = |r: usize, samples: __m128i| {
                    let at = dst.add(r * stride);
                    if W == 8 {
                        _mm_storel_epi64(at.cast(), samples);
                    } else {
                        let samples = _mm_cvtsi128_si32(samples);
                        at.cast::<i32>().write_unaligned(samples);
                    }
                };
                for r in (0..H).step_by(2) {
                    let both = _mm_packus_epi16(sum(r), sum(r + 1));
                    store(r, both);
                    store(r + 1, _mm_unpackhi_epi64(both, both));
                }
            }
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use core::arch::aarch64::*;

    // SAFETY, for every intrinsic of this implementation: NEON is part of
    // this target.
    impl super::Lanes for int16x8_t {
        #[inline(always)]
        fn load(lanes: &[i16; 8]) -> Self {
            // SAFETY: the array has the 8 lanes read.
            unsafe { vld1q_s16(lanes.as_ptr()) }
        }

        #[inline(always)]
        fn add(self, other: Self) -> Self {
            unsafe { vaddq_s16(self, other) }
        }

        #[inline(always)]
        fn sub(self, other: Self) -> Self {
            unsafe { vsubq_s16(self, other) }
        }

        #[inline(always)]
        fn shift<const N: i32>(self) -> Self {
            unsafe { vshrq_n_s16::<N>(self) }
        }

        #[inline(always)]
        fn zip(self, other: Self) -> [Self; 2] {
            unsafe { [vzip1q_s16(self, other), vzip2q_s16(self, other)] }
        }

        #[inline(always)]
        unsafe fn add_to<const W: usize, const H: usize>(
            rows: [Self; H],
            dst: *mut u8,
            stride: usize,
        ) {
            // SAFETY: rows 0 to H - 1 hold W samples, says the caller.
            unsafe {
                for (r, row) in rows.into_iter().enumerate() {
                    let at = dst.add(r * stride);
                    let samples = if W == 8 {
                        vld1_u8(at)
                    } else {
                        vreinterpret_u8_u32(vld1_lane_u32::<0>(at.cast(), vdup_n_u32(0)))
                    };
                    let sum = vaddw_u8(vreinterpretq_u16_s16(row), samples);
                    let samples = vqmovun_s16(vreinterpretq_s16_u16(sum));
                    if W == 8 {
                        vst1_u8(at, samples);
                    } else {
                        vst1_lane_u32::<0>(at.cast(), vreinterpret_u32_u8(samples));
                    }
                }
            }
        }
    }
}

impl Lanes for [i16; 8] {
    #[inline(always)]
    fn load(lanes: &[i16; 8]) -> Self {
        *lanes
    }

    #[inline(always)]
    fn add(self, other: Self) -> Self {
        core::array::from_fn(|i| self[i].wrapping_add(other[i]))
    }

    #[inline(always)]
    fn sub(self, other: Self) -> Self {
        core::array::from_fn(|i| self[i].wrapping_sub(other[i]))
    }

    #[inline(always)]
    fn shift<const N: i32>(self) -> Self {
        self.map(|v| v >> N)
    }

    #[inline(always)]
    fn zip(self, other: Self) -> [Self; 2] {
        [0, 4].map(|half| core::array::from_fn(|i| [self, other][i % 2][half + i / 2]))
    }

    #[inline(always)]
    unsafe fn add_to<const W: usize, const H: usize>(rows: [Self; H], dst: *mut u8, stride: usize) {
        for (r, row) in rows.iter().enumerate() {
            // SAFETY: row r holds W samples, says the caller.
            let samples = unsafe { &mut *dst.add(r * stride).cast::<[u8; W]>() };
            for (sample, &v) in samples.iter_mut().zip(row) {
                *sample = i16::from(*sample).wrapping_add(v).clamp(0, 255) as u8;
            }
        }
    }
}

/// One pass of the 8x8 transform, on the eight inputs of each lane.
#[inline(always)]
fn pass8<V: Lanes>([x0, x1, x2, x3, x4, x5, x6, x7]: [V; 8]) -> [V; 8] {
    let (a0, a2) = (x0.add(x4), x0.sub(x4));
    let a4 = x2.shift::<1>().sub(x6);
    let a6 = x2.add(x6.shift::<1>());
    let (b0, b6) = (a0.add(a6), a0.sub(a6));
    let (b2, b4) = (a2.add(a4), a2.sub(a4));

    let a1 = x5.sub(x3).sub(x7.add(x7.shift::<1>()));
    let a3 = x1.add(x7).sub(x3.add(x3.shift::<1>()));
    let a5 = x7.sub(x1).add(x5.add(x5.shift::<1>()));
    let a7 = x3.add(x5).add(x1.add(x1.shift::<1>()));
    let b1 = a1.add(a7.shift::<2>());
    let b3 = a3.add(a5.shift::<2>());
    let b5 = a3.shift::<2>().sub(a5);
    let b7 = a7.sub(a1.shift::<2>());

    [
        b0.add(b7),
        b2.add(b5),
        b4.add(b3),
        b6.add(b1),
        b6.sub(b1),
        b4.sub(b3),
        b2.sub(b5),
        b0.sub(b7),
    ]
}

/// One pass of the 4x4 transform, on the four inputs of each lane.
#[inline(always)]
fn pass4<V: Lanes>([x0, x1, x2, x3]: [V; 4]) -> [V; 4] {
    let (z0, z1) = (x0.add(x2), x0.sub(x2));
    let z2 = x1.shift::<1>().sub(x3);
    let z3 = x1.add(x3.shift::<1>());
    [z0.add(z3), z1.add(z2), z1.sub(z2), z0.sub(z3)]
}

/// Add `rows` to `W` samples of each of the first rows of `dst`.
#[inline(always)]
fn add_rows<V: Lanes, const W: usize, const H: usize>(rows: [V; H], dst: &mut [u8], stride: usize) {
    let last = stride.checked_mul(H - 1);
    let end = last.and_then(|last| last.checked_add(W));
    assert!(end.is_some_and(|end| end <= dst.len()));
    // SAFETY: the last row ends in `dst`, so all of them do.
    unsafe { V::add_to::<W, H>(rows, dst.as_mut_ptr(), stride) }
}

#[inline(always)]
fn dct8<V: Lanes>(dst: &mut [u8], stride: usize, coeffs: &[i16; 64]) {
    let columns = coeffs.as_chunks::<8>().0;
    let mut v = pass8(core::array::from_fn(|x| V::load(&columns[x])));
    // Interleaving the two halves of the vectors three times transposes them
    for _ in 0..3 {
        let [a, b, c, d] = core::array::from_fn(|i| v[i].zip(v[i + 4]));
        v = [a[0], a[1], b[0], b[1], c[0], c[1], d[0], d[1]];
    }
    v[0] = v[0].add(V::load(&[32; 8]));
    let rows = pass8(v).map(|row| row.shift::<6>());
    add_rows::<V, 8, 8>(rows, dst, stride);
}

#[inline(always)]
fn dct4<V: Lanes, const W: usize>(dst: &mut [u8], stride: usize, coeffs: &[i16; 32]) {
    let columns = coeffs.as_chunks::<8>().0;
    let v = pass4(core::array::from_fn(|x| V::load(&columns[x])));
    let ([a, b], [c, d]) = (v[0].zip(v[2]), v[1].zip(v[3]));
    let ([mut r0, r1], [r2, r3]) = (a.zip(c), b.zip(d));
    r0 = r0.add(V::load(&[32; 8]));
    let rows = pass4([r0, r1, r2, r3]).map(|row| row.shift::<6>());
    add_rows::<V, W, 4>(rows, dst, stride);
}

/// Add the inverse transform of an 8x8 block to the samples from the first
/// one of `dst` on. The coefficient of row `y` and column `x` is at `8 * x +
/// y`.
#[inline(never)]
pub(crate) fn add_dct8(dst: &mut [u8], stride: usize, coeffs: &[i16; 64]) {
    dct8::<Vector>(dst, stride, coeffs);
}

/// Add the inverse transforms of two 4x4 blocks side by side to the samples
/// from the first one of `dst` on, or that of the first block alone for a
/// width `W` of 4. The coefficient of row `y` and column `x` is at `8 * x + 2
/// * y` for the first block, one further for the second.
#[inline(never)]
pub(crate) fn add_dct4<const W: usize>(dst: &mut [u8], stride: usize, coeffs: &[i16; 32]) {
    dct4::<Vector, W>(dst, stride, coeffs);
}

/// What [`add_dct8`] and [`add_dct4`] do for blocks that only have a DC, for
/// `H` rows of samples: the first four of each take one residual, the next
/// ones the other.
#[inline(never)]
pub(crate) fn add_dc<const W: usize, const H: usize>(
    dst: &mut [u8],
    stride: usize,
    [a, b]: [i16; 2],
) {
    let row = Vector::load(&[a, a, a, a, b, b, b, b]);
    add_rows::<Vector, W, H>([row; H], dst, stride);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::residual::{inverse_dct_4x4, inverse_dct_8x8};
    use alloc::vec::Vec;

    extern crate std;

    /// xorshift64
    fn random(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    fn samples(seed: &mut u64, len: usize) -> Vec<u8> {
        (0..len).map(|_| random(seed) as u8).collect()
    }

    /// `plane` with `residual` added, rows of `w` samples `stride` apart.
    fn added(plane: &[u8], stride: usize, residual: &[i32], w: usize) -> Vec<u8> {
        let mut plane = plane.to_vec();
        for (r, row) in residual.chunks(w).enumerate() {
            for (sample, v) in plane[r * stride..].iter_mut().zip(row) {
                *sample = (i32::from(*sample) + v).clamp(0, 255) as u8;
            }
        }
        plane
    }

    /// Coefficients of a block of `N` and the sum of their magnitudes, few or
    /// many, small or large.
    fn coeffs<const N: usize>(seed: &mut u64, limit: i32) -> [i32; N] {
        let mut coeffs = [0i32; N];
        let mut left = limit;
        let shift = random(seed) % 15;
        for _ in 0..1 + random(seed) as usize % N {
            let v = (random(seed) as i32 & 0x7FFF) >> shift;
            let place = &mut coeffs[random(seed) as usize % N];
            if *place == 0 && v <= left {
                left -= v;
                *place = if random(seed) & 1 == 0 { v } else { -v };
            }
        }
        coeffs
    }

    #[test]
    fn transforms_match_the_wide_ones() {
        let mut seed = 0x9E37_79B9_7F4A_7C15;
        for i in 0..6000 {
            let stride = 8 + i % 5;
            let plane = samples(&mut seed, 7 * stride + 8);

            let mut wide: [i32; 64] = coeffs(&mut seed, 14519);
            let columns = core::array::from_fn(|i| wide[i % 8 * 8 + i / 8] as i16);
            inverse_dct_8x8(&mut wide);
            let mut got = plane.clone();
            add_dct8(&mut got, stride, &columns);
            assert_eq!(got, added(&plane, stride, &wide, 8), "8x8, {columns:?}");
            let mut got = plane.clone();
            dct8::<[i16; 8]>(&mut got, stride, &columns);
            assert_eq!(got, added(&plane, stride, &wide, 8), "array, 8x8");

            let plane = &plane[..3 * stride + 8];
            let mut pair: [[i32; 16]; 2] = [(); 2].map(|_| coeffs(&mut seed, 32730));
            let columns: [i16; 32] =
                core::array::from_fn(|i| pair[i % 2][i / 2 % 4 * 4 + i / 8] as i16);
            pair.iter_mut().for_each(inverse_dct_4x4);
            let both: [i32; 32] = core::array::from_fn(|i| pair[i / 4 % 2][i / 8 * 4 + i % 4]);
            let mut got = plane.to_vec();
            add_dct4::<8>(&mut got, stride, &columns);
            assert_eq!(got, added(plane, stride, &both, 8), "4x4, {columns:?}");
            let mut got = plane.to_vec();
            dct4::<[i16; 8], 8>(&mut got, stride, &columns);
            assert_eq!(got, added(plane, stride, &both, 8), "array, 4x4");
            // The first block alone, in a plane that ends with it
            let plane = &plane[..3 * stride + 4];
            let mut got = plane.to_vec();
            add_dct4::<4>(&mut got, stride, &columns);
            assert_eq!(got, added(plane, stride, &pair[0], 4), "one 4x4");
            let mut got = plane.to_vec();
            dct4::<[i16; 8], 4>(&mut got, stride, &columns);
            assert_eq!(got, added(plane, stride, &pair[0], 4), "array, one 4x4");
        }
    }

    /// The largest sums allowed, all of them on the coefficients that a
    /// sample weights most, with the signs that add up.
    #[test]
    fn transforms_hold_at_the_limits() {
        let plane = [128; 64];
        for target in 0..64 {
            for used in [1, 2, 3, 5, 9, 64] {
                let mut order: Vec<(i32, usize)> = (0..64)
                    .map(|place| {
                        let mut unit = [0; 64];
                        unit[place] = 1 << 20;
                        inverse_dct_8x8(&mut unit);
                        (unit[target], place)
                    })
                    .collect();
                order.sort_by_key(|(weight, _)| -weight.abs());
                for sign in [1, -1] {
                    let mut wide = [0; 64];
                    for (i, (weight, place)) in order[..used].iter().enumerate() {
                        let share = 14519 / used as i32 + i32::from(i < 14519 % used);
                        wide[*place] = sign * weight.signum() * share;
                    }
                    let columns = core::array::from_fn(|i| wide[i % 8 * 8 + i / 8] as i16);
                    inverse_dct_8x8(&mut wide);
                    let mut got = plane;
                    add_dct8(&mut got, 8, &columns);
                    assert_eq!(got[..], added(&plane, 8, &wide, 8), "{columns:?}");
                }
            }
        }
        for target in 0..16 {
            for used in [1, 2, 3, 5, 16] {
                let mut order: Vec<(i32, usize)> = (0..16)
                    .map(|place| {
                        let mut unit = [0; 16];
                        unit[place] = 1 << 20;
                        inverse_dct_4x4(&mut unit);
                        (unit[target], place)
                    })
                    .collect();
                order.sort_by_key(|(weight, _)| -weight.abs());
                for sign in [1, -1] {
                    let mut wide = [0; 16];
                    for (i, (weight, place)) in order[..used].iter().enumerate() {
                        let share = 32730 / used as i32 + i32::from(i < 32730 % used);
                        wide[*place] = sign * weight.signum() * share;
                    }
                    let columns = core::array::from_fn(|i| {
                        if i % 2 == 0 {
                            wide[i / 2 % 4 * 4 + i / 8] as i16
                        } else {
                            0
                        }
                    });
                    inverse_dct_4x4(&mut wide);
                    let mut got = plane;
                    add_dct4::<4>(&mut got, 4, &columns);
                    assert_eq!(got[..], added(&plane, 4, &wide, 4), "{columns:?}");
                }
            }
        }
    }

    #[test]
    fn dcs_are_added_to_their_samples_only() {
        let mut seed = 7;
        for i in 0..2000 {
            let stride = 8 + i % 3;
            let plane = samples(&mut seed, 7 * stride + 8);
            let [a, b] = [(); 2].map(|_| (random(&mut seed) % 511) as i16 - 255);
            let row = |w: usize| {
                (0..8)
                    .map(move |x| i32::from(if x < 4 { a } else { b }))
                    .take(w)
            };
            let expected = |w: usize, h: usize| {
                let residual: Vec<i32> = (0..h).flat_map(|_| row(w)).collect();
                added(&plane, stride, &residual, w)
            };
            let mut got = plane.clone();
            add_dc::<8, 8>(&mut got, stride, [a, b]);
            assert_eq!(got, expected(8, 8));
            let mut got = plane.clone();
            add_dc::<8, 4>(&mut got, stride, [a, b]);
            assert_eq!(got, expected(8, 4));
            let mut got = plane.clone();
            add_dc::<4, 4>(&mut got, stride, [a, b]);
            assert_eq!(got, expected(4, 4));
        }
    }

    #[test]
    fn transforms_refuse_planes_without_room() {
        type Kernel = fn(&mut [u8], usize);
        // The kernels, the samples of their rows, and how many rows
        let kernels: [(Kernel, usize, usize); 6] = [
            (|dst, stride| add_dct8(dst, stride, &[1; 64]), 8, 8),
            (|dst, stride| add_dct4::<8>(dst, stride, &[1; 32]), 8, 4),
            (|dst, stride| add_dct4::<4>(dst, stride, &[1; 32]), 4, 4),
            (|dst, stride| add_dc::<8, 8>(dst, stride, [1; 2]), 8, 8),
            (|dst, stride| add_dc::<8, 4>(dst, stride, [1; 2]), 8, 4),
            (|dst, stride| add_dc::<4, 4>(dst, stride, [1; 2]), 4, 4),
        ];
        for (kernel, w, h) in kernels {
            let enough = (h - 1) * 10 + w;
            kernel(&mut std::vec![0; enough], 10);
            let overflow = usize::MAX / (h - 1);
            for (len, stride) in [
                (enough - 1, 10),
                (0, 10),
                (0, 0),
                (enough, 11),
                (enough, usize::MAX),
                (enough, overflow),
                (enough, overflow + 1),
            ] {
                let run = move || kernel(&mut std::vec![0; len], stride);
                assert!(std::panic::catch_unwind(run).is_err(), "{len} {stride}");
            }
        }
    }
}
