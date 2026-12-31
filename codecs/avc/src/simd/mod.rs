//! SIMD backend dispatch for motion-compensation kernels.
//!
//! Four backends share one function set, selected at compile time:
//! - `portable` (`portable-simd` feature, nightly): `core::simd` kernels that
//!   lower to the target's native SIMD.
//! - `neon` (aarch64, default): hand-written NEON for the luma half-pel
//!   filters; everything else falls through to scalar.
//! - `x86` (x86_64, default): SSE2 baseline with runtime-detected SSSE3 /
//!   AVX2 / AVX-512 tiers (detection needs the `std` feature; without it
//!   the SSE2 baseline is used).
//! - `scalar`: the reference implementation and fallback for all other
//!   targets.
//!
//! All backends must be bit-exact with `scalar`; the golden corpus digest
//! test below is the gate.

#[cfg(all(target_arch = "x86_64", not(feature = "portable-simd")))]
mod avx2;
#[cfg(all(target_arch = "aarch64", not(feature = "portable-simd")))]
mod neon;
#[cfg(feature = "portable-simd")]
mod portable;
#[allow(dead_code)]
pub(crate) mod scalar;
mod transform;
#[cfg(all(target_arch = "x86_64", not(feature = "portable-simd")))]
mod x86;

#[cfg(all(target_arch = "aarch64", not(feature = "portable-simd")))]
pub use neon::*;
#[cfg(feature = "portable-simd")]
pub use portable::*;
#[cfg(not(any(
    target_arch = "aarch64",
    target_arch = "x86_64",
    feature = "portable-simd"
)))]
pub use scalar::*;
#[cfg(all(target_arch = "x86_64", not(feature = "portable-simd")))]
pub use x86::*;

pub(crate) use transform::{add_dc, add_dct4, add_dct8};

/// What tells a block edge from one of the picture itself (spec 8.7.2.2), in
/// 8-bit units: a line is filtered up to these differences.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EdgeLimits {
    /// Largest `|p0 - q0|`: alpha - 1.
    pub gap: u8,
    /// Largest `|p1 - p0|` and `|q1 - q0|`: beta - 1.
    pub step: u8,
}

impl EdgeLimits {
    /// alpha and beta for samples `P`.
    fn scaled<P: crate::pixel::Pixel>(self) -> (i32, i32) {
        let scale = |most: u8| (i32::from(most) + 1) << (P::BIT_DEPTH - 8);
        (scale(self.gap), scale(self.step))
    }
}

/// Tell the processor that `lines` cache lines of `src`, `stride` bytes
/// apart from `at` on, will be read soon. Lines outside `src` are left out.
#[inline(always)]
pub(crate) fn prefetch(src: &[u8], at: usize, stride: usize, lines: usize) {
    for line in 0..lines {
        let Some(byte) = src.get(at + line * stride) else {
            return;
        };
        #[cfg(all(target_arch = "aarch64", not(miri)))]
        // SAFETY: a hint, without any effect on memory or registers.
        unsafe {
            core::arch::asm!(
                "prfm pldl1keep, [{}]",
                in(reg) byte,
                options(nostack, preserves_flags, readonly)
            );
        }
        #[cfg(target_arch = "x86_64")]
        // SAFETY: SSE is part of x86-64, and this is only a hint.
        unsafe {
            use core::arch::x86_64::{_mm_prefetch, _MM_HINT_T0};
            _mm_prefetch::<_MM_HINT_T0>((byte as *const u8).cast());
        }
        #[cfg(not(any(all(target_arch = "aarch64", not(miri)), target_arch = "x86_64")))]
        let _ = byte;
    }
}

#[cfg(test)]
mod tests {
    use super::EdgeLimits;
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;

    /// xorshift64 bytes, biased to the extremes so clipping is exercised.
    fn random_bytes(seed: &mut u64, n: usize) -> Vec<u8> {
        (0..n)
            .map(|_| {
                *seed ^= *seed << 13;
                *seed ^= *seed >> 7;
                *seed ^= *seed << 17;
                match *seed % 8 {
                    0 => 0,
                    1 => 255,
                    _ => (*seed >> 24) as u8,
                }
            })
            .collect()
    }

    #[test]
    fn diagonal_filter_extreme_intermediates_match_scalar() {
        // Horizontal six-tap sums of -2550 and 10710. Opposite extrema
        // in the two negative rows exercise both signed saturation limits.
        let min = [0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0];
        let max = min.map(|v| 255 - v);
        for mask in 0..64 {
            let rows = core::array::from_fn(|i| {
                if mask & (1 << i) == 0 {
                    min.as_slice()
                } else {
                    max.as_slice()
                }
            });
            let (mut reference, mut got) = ([0; 8], [0; 8]);
            super::scalar::row_half_pel_hv(rows, &mut reference, 8);
            super::row_half_pel_hv(rows, &mut got, 8);
            assert_eq!(got, reference, "mask={mask}");
        }
    }

    /// Every kernel of the active backend matches the scalar reference for
    /// all widths up to 16 (SIMD bodies and scalar tails) on random rows.
    #[test]
    fn kernels_match_scalar() {
        use super::scalar as s;
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        for round in 0..200 {
            for w in 1..=16usize {
                let rows_buf: Vec<Vec<u8>> =
                    (0..6).map(|_| random_bytes(&mut seed, w + 5)).collect();
                let rows: [&[u8]; 6] = core::array::from_fn(|k| &rows_buf[k][..]);
                let rows2_buf: Vec<Vec<u8>> =
                    (0..6).map(|_| random_bytes(&mut seed, w + 5)).collect();
                let rows2: [&[u8]; 6] = core::array::from_fn(|k| &rows2_buf[k][..]);
                let src = random_bytes(&mut seed, w + 5);
                let int_row = random_bytes(&mut seed, w);
                let check = |name: &str, f: &dyn Fn(&mut [u8]), g: &dyn Fn(&mut [u8])| {
                    let (mut a, mut b) = (alloc::vec![0u8; w], alloc::vec![0u8; w]);
                    f(&mut a);
                    g(&mut b);
                    assert_eq!(a, b, "{name} w={w} round={round}");
                };
                check(
                    "row_half_pel_h",
                    &|o| super::row_half_pel_h(&src, o, w),
                    &|o| s::row_half_pel_h(&src, o, w),
                );
                check(
                    "row_half_pel_v",
                    &|o| super::row_half_pel_v(rows, o, w),
                    &|o| s::row_half_pel_v(rows, o, w),
                );
                check(
                    "row_half_pel_hv",
                    &|o| super::row_half_pel_hv(rows, o, w),
                    &|o| s::row_half_pel_hv(rows, o, w),
                );
                check(
                    "row_avg_int_v",
                    &|o| super::row_avg_int_v(&int_row, rows, o, w),
                    &|o| s::row_avg_int_v(&int_row, rows, o, w),
                );
                check(
                    "row_avg_h_v",
                    &|o| super::row_avg_h_v(&src, rows, o, w),
                    &|o| s::row_avg_h_v(&src, rows, o, w),
                );
                check(
                    "row_avg_int_h",
                    &|o| super::row_avg_int_h(&int_row, &src, o, w),
                    &|o| s::row_avg_int_h(&int_row, &src, o, w),
                );
                check(
                    "row_avg_h_int",
                    &|o| super::row_avg_h_int(&src, &int_row, o, w),
                    &|o| s::row_avg_h_int(&src, &int_row, o, w),
                );
                check(
                    "row_avg_h_hv",
                    &|o| super::row_avg_h_hv(&src, rows2, o, w),
                    &|o| s::row_avg_h_hv(&src, rows2, o, w),
                );
                check(
                    "row_avg_v_hv",
                    &|o| super::row_avg_v_hv(rows, rows2, o, w),
                    &|o| s::row_avg_v_hv(rows, rows2, o, w),
                );
                let (a, b) = (random_bytes(&mut seed, w), random_bytes(&mut seed, w));
                check("bi_pred_avg", &|o| super::bi_pred_avg(&a, &b, o), &|o| {
                    s::bi_pred_avg(&a, &b, o)
                });
            }
            // Chroma bilinear: every block size, fractions, a plane whose
            // last row ends exactly where the block's reads do
            for &(bw, bh) in &[
                (2usize, 2usize),
                (2, 4),
                (4, 2),
                (4, 4),
                (4, 8),
                (8, 4),
                (8, 8),
                (8, 16),
                (4, 16),
            ] {
                let stride = bw + 1 + (seed % 5) as usize;
                let plane = random_bytes(&mut seed, bh * stride + bw + 1);
                let fx = (seed % 8) as u8;
                let fy = ((seed >> 8) % 8) as u8;
                let c = [(8 - fx) * (8 - fy), fx * (8 - fy), (8 - fx) * fy, fx * fy];
                let (mut a, mut b) = (alloc::vec![0u8; bw * bh], alloc::vec![0u8; bw * bh]);
                super::chroma_bilinear_block(&plane, 0, stride, bw, bh, &mut a, 0, bw, c);
                s::chroma_bilinear_block(&plane, 0, stride, bw, bh, &mut b, 0, bw, c);
                assert_eq!(a, b, "chroma_bilinear_block {bw}x{bh} round={round}");
                // Both planes at once, plain and averaged with the frame
                let other = random_bytes(&mut seed, plane.len());
                let planes = [&plane[..], &other[..]];
                let pitch = bw + (seed % 3) as usize;
                for mean in [false, true] {
                    let mut a = [(); 2].map(|_| random_bytes(&mut seed, bh * pitch + 1));
                    let mut b = a.clone();
                    let [ours, theirs] =
                        [&mut a, &mut b].map(|p| p.each_mut().map(|plane| &mut plane[..]));
                    let size = (bw, bh);
                    if mean {
                        super::chroma_planes::<true>(planes, 0, stride, size, c, ours, 1, pitch);
                        s::chroma_planes::<true>(planes, 0, stride, size, c, theirs, 1, pitch);
                    } else {
                        super::chroma_planes::<false>(planes, 0, stride, size, c, ours, 1, pitch);
                        s::chroma_planes::<false>(planes, 0, stride, size, c, theirs, 1, pitch);
                    }
                    assert_eq!(a, b, "chroma_planes {bw}x{bh} {c:?} mean={mean}");
                }
            }
        }
    }

    #[test]
    fn diagonal_minimal_input_and_strided_output() {
        let mut seed = 0x330d_7124_9efb_0da3;
        for (w, h) in [(8, 4), (8, 16), (16, 8), (16, 16)] {
            // Exactly five extra samples per dimension. The last vector
            // touches the last byte of each buffer, with no trailing padding.
            let stride = w + 5;
            let src = random_bytes(&mut seed, stride * (h + 5));
            let pitch = w + 3;
            for (dx, dy) in [
                (0, 1),
                (0, 2),
                (0, 3),
                (1, 0),
                (2, 0),
                (3, 0),
                (2, 1),
                (2, 2),
                (2, 3),
                (1, 2),
                (3, 2),
            ] {
                let mut expected = alloc::vec![0xa5; pitch * h];
                let mut actual = expected.clone();
                super::scalar::luma_mc_block::<false>(
                    &src,
                    2 * stride + 2,
                    stride,
                    (w, h),
                    (dx, dy),
                    &mut expected,
                    3,
                    pitch,
                );
                super::luma_mc_block::<false>(
                    &src,
                    2 * stride + 2,
                    stride,
                    (w, h),
                    (dx, dy),
                    &mut actual,
                    3,
                    pitch,
                );
                assert_eq!(actual, expected, "{w}x{h} at {dx},{dy}");
            }
        }
    }

    /// Differential test for block-level luma MC (all 16 fractional positions,
    /// standard & non-standard sizes, strided destination with sentinel bytes)
    /// and weighted uni/bi-prediction kernels against `scalar`.
    #[test]
    fn sillage_v15_block_and_weights_match_scalar() {
        use super::scalar as s;
        let mut seed = 0x51A6_E015_C0DE_CAFEu64;

        // 1. Block-level luma MC across all 16 fractional positions and sizes
        for &(w, h) in &[
            (1usize, 1usize),
            (4, 4),
            (4, 8),
            (8, 4),
            (8, 8),
            (8, 16),
            (16, 8),
            (16, 16),
        ] {
            let src_stride = w + 11;
            let ref_y = random_bytes(&mut seed, (h + 10) * src_stride);
            let dst_stride = w + 7;
            let dst_off = 5;
            let dst_len = dst_off + h * dst_stride + 9;
            for frac_y in 0..4 {
                for frac_x in 0..4 {
                    let mut got = alloc::vec![0xA5u8; dst_len];
                    let mut expected = alloc::vec![0xA5u8; dst_len];
                    super::luma_mc_block::<false>(
                        &ref_y,
                        3 * src_stride + 3,
                        src_stride,
                        (w, h),
                        (frac_x, frac_y),
                        &mut got,
                        dst_off,
                        dst_stride,
                    );
                    s::luma_mc_block::<false>(
                        &ref_y,
                        3 * src_stride + 3,
                        src_stride,
                        (w, h),
                        (frac_x, frac_y),
                        &mut expected,
                        dst_off,
                        dst_stride,
                    );
                    assert_eq!(
                        got, expected,
                        "luma_mc_block {w}x{h} frac=({frac_x},{frac_y})"
                    );
                    // The rounded mean with what the frame holds
                    let mut mean = random_bytes(&mut seed, dst_len);
                    let mut mean_expected = mean.clone();
                    for r in 0..h {
                        let row = dst_off + r * dst_stride..dst_off + r * dst_stride + w;
                        for (out, &p) in mean_expected[row.clone()].iter_mut().zip(&expected[row]) {
                            *out = ((u16::from(*out) + u16::from(p) + 1) >> 1) as u8;
                        }
                    }
                    super::luma_mc_block::<true>(
                        &ref_y,
                        3 * src_stride + 3,
                        src_stride,
                        (w, h),
                        (frac_x, frac_y),
                        &mut mean,
                        dst_off,
                        dst_stride,
                    );
                    assert_eq!(
                        mean, mean_expected,
                        "luma mean {w}x{h} frac=({frac_x},{frac_y})"
                    );
                }
            }
        }

        // 2. Weighted uni / bi / implicit and strided bi-prediction
        for &(w, h) in &[(4usize, 4usize), (8, 8), (8, 16), (16, 8), (16, 16), (5, 3)] {
            let n = w * h;
            let a = random_bytes(&mut seed, n);
            let b = random_bytes(&mut seed, n);
            let dst_stride = w + 5;
            let dst_off = 3;
            let dst_len = dst_off + h * dst_stride + 4;

            // bi_pred_avg_strided
            let (mut got, mut expected) =
                (alloc::vec![0x5Au8; dst_len], alloc::vec![0x5Au8; dst_len]);
            super::bi_pred_avg_strided(&a, &b, &mut got, dst_off, dst_stride, w, h);
            s::bi_pred_avg_strided(&a, &b, &mut expected, dst_off, dst_stride, w, h);
            assert_eq!(got, expected, "bi_pred_avg_strided {w}x{h}");

            // weighted_bi_implicit & weighted_bi_implicit_strided (convex + negative/extrapolating)
            for w0 in [-64, -16, 0, 11, 21, 32, 43, 64, 96, 128] {
                let w1 = 64 - w0;
                let (mut ga, mut ea) = (alloc::vec![0u8; n], alloc::vec![0u8; n]);
                super::weighted_bi_implicit(&a, &b, &mut ga, w0, w1);
                s::weighted_bi_implicit(&a, &b, &mut ea, w0, w1);
                assert_eq!(ga, ea, "weighted_bi_implicit {w}x{h} w0={w0}");

                let (mut gs, mut es) = (alloc::vec![0x3Cu8; dst_len], alloc::vec![0x3Cu8; dst_len]);
                super::weighted_bi_implicit_strided(
                    &a, &b, &mut gs, dst_off, dst_stride, w, h, w0, w1,
                );
                s::weighted_bi_implicit_strided(&a, &b, &mut es, dst_off, dst_stride, w, h, w0, w1);
                assert_eq!(gs, es, "weighted_bi_implicit_strided {w}x{h} w0={w0}");
            }

            // weighted_uni & weighted_bi & weighted_bi_strided
            for denom in [0u32, 1, 5, 7] {
                for &(w0, o0, w1, o1) in &[
                    (1 << denom, 0, 1 << denom, 0),
                    (-128, -128, 127, 127),
                    (127, 127, -128, -128),
                    (45, -13, 19, 27),
                    (0, 64, 0, -64),
                ] {
                    let (mut gu, mut eu) = (a.clone(), a.clone());
                    super::weighted_uni(&mut gu, denom, w0, o0);
                    s::weighted_uni(&mut eu, denom, w0, o0);
                    assert_eq!(gu, eu, "weighted_uni {w}x{h} d={denom} w={w0} o={o0}");

                    let (mut gb, mut eb) = (alloc::vec![0u8; n], alloc::vec![0u8; n]);
                    super::weighted_bi(&a, &b, &mut gb, denom, w0, o0, w1, o1);
                    s::weighted_bi(&a, &b, &mut eb, denom, w0, o0, w1, o1);
                    assert_eq!(gb, eb, "weighted_bi {w}x{h} d={denom} w0={w0} w1={w1}");

                    let (mut gs, mut es) =
                        (alloc::vec![0xC3u8; dst_len], alloc::vec![0xC3u8; dst_len]);
                    super::weighted_bi_strided(
                        &a, &b, &mut gs, dst_off, dst_stride, w, h, denom, w0, o0, w1, o1,
                    );
                    s::weighted_bi_strided(
                        &a, &b, &mut es, dst_off, dst_stride, w, h, denom, w0, o0, w1, o1,
                    );
                    assert_eq!(gs, es, "weighted_bi_strided {w}x{h} d={denom}");
                }
            }
        }
    }

    /// Filter an edge of `planes` with the active backend and with `scalar`,
    /// and compare whole planes so that stray writes show up too. A luma edge
    /// is in the first plane and has the first limits and `tc`. Returns
    /// whether the filter changed anything.
    fn check_edge<const VERTICAL: bool, const STRONG: bool>(
        luma: bool,
        planes: &[Vec<u8>; 2],
        (off, stride): (usize, usize),
        limits: [EdgeLimits; 2],
        tc: [[u8; 4]; 2],
    ) -> bool {
        use super::scalar as s;
        let (mut got, mut want) = (planes.clone(), planes.clone());
        let ([gu, gv], [wu, wv]) = (&mut got, &mut want);
        if luma {
            let (limits, tc) = (limits[0], tc[0]);
            super::deblock_luma_edge::<VERTICAL, STRONG>(gu, off, stride, limits, tc);
            s::deblock_luma_edge::<VERTICAL, STRONG>(wu, off, stride, limits, tc);
        } else {
            super::deblock_chroma_edges::<VERTICAL, STRONG>(gu, gv, off, stride, limits, tc);
            s::deblock_chroma_edges::<VERTICAL, STRONG>(wu, wv, off, stride, limits, tc);
        }
        assert_eq!(
            got, want,
            "vertical={VERTICAL} strong={STRONG} luma={luma} off={off} stride={stride} \
             limits={limits:?} tc={tc:?}"
        );
        want != *planes
    }

    /// [`check_edge`] for kind 0 to 7: bit 0 is `VERTICAL`, bit 1 `STRONG`,
    /// bit 2 `luma`.
    fn check_edge_kind(
        kind: usize,
        planes: &[Vec<u8>; 2],
        place: (usize, usize),
        limits: [EdgeLimits; 2],
        tc: [[u8; 4]; 2],
    ) -> bool {
        let luma = kind & 4 != 0;
        match kind & 3 {
            0 => check_edge::<false, false>(luma, planes, place, limits, tc),
            1 => check_edge::<true, false>(luma, planes, place, limits, tc),
            2 => check_edge::<false, true>(luma, planes, place, limits, tc),
            _ => check_edge::<true, true>(luma, planes, place, limits, tc),
        }
    }

    /// Samples p1 to p`reach` and q0 to q`reach`, and lines of an edge.
    fn edge_extent(kind: usize) -> (usize, usize) {
        if kind & 4 != 0 {
            (4, 16)
        } else {
            (2, 8)
        }
    }

    /// The kernels that deblock in place match `scalar` for all their limits,
    /// at any place, alignment and stride. The samples of half of the edges
    /// are noise, those of the others are within 1 of the limits.
    #[test]
    fn edges_in_place_match_scalar() {
        let mut seed = 0x0026_DEB1_0C4B_51A6u64;
        let mut next = |m: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 32) as usize % m
        };
        let mut changed = [0; 8];
        for round in 0..40_000 {
            let kind = round % 8;
            let (reach, lines) = edge_extent(kind);
            let vertical = kind & 1 != 0;
            let (cols, rows) = if vertical {
                (2 * reach, lines)
            } else {
                (lines, 2 * reach)
            };
            // The last sample of the edge is often the last of the plane
            let (stride, start) = (cols + next(20), next(40));
            let len = start + (rows - 1) * stride + cols + next(3);
            // Those of the standard, or any
            let most = [[255, 18], [255, 255]][next(2)];
            let limits: [EdgeLimits; 2] = core::array::from_fn(|_| {
                let [gap, step] = most.map(|m| next(m) as u8);
                EdgeLimits { gap, step }
            });
            let tc =
                core::array::from_fn(|_| core::array::from_fn(|_| next(27) as u8 * next(2) as u8));
            let mut planes: [Vec<u8>; 2] = core::array::from_fn(|_| {
                let (level, noise, step) = (next(256), 1 + next(24), next(80));
                let samples = (0..len).map(|i| {
                    let at = i.wrapping_sub(start);
                    let across = if vertical { at % stride } else { at / stride };
                    let v = level + next(noise) + if across < reach { step } else { 40 };
                    v.saturating_sub(50).min(255) as u8
                });
                samples.collect()
            });
            if round % 16 < 8 {
                for (plane, limits) in planes.iter_mut().zip(limits) {
                    let [gap, step] = [limits.gap, limits.step].map(usize::from);
                    for line in 0..lines {
                        // A difference of about `limit` either way, or a small one
                        let mut about = |limit: usize| {
                            let size = [limit + next(3), 1 + next(4)][usize::from(next(4) == 0)];
                            let size = size as i32 - 1;
                            [size, -size][next(2)]
                        };
                        let gap = [gap, (gap + 1) / 4 + 1][usize::from(about(0) > 0)];
                        let across = about(gap);
                        let sides: [i32; 6] = core::array::from_fn(|_| about(step));
                        let p0 = next(256) as i32;
                        let q0 = p0 + across;
                        // p3 to q3, or p1 to q1
                        let line_samples = [
                            p0 + sides[4],
                            p0 + sides[2],
                            p0 + sides[0],
                            p0,
                            q0,
                            q0 + sides[1],
                            q0 + sides[3],
                            q0 + sides[5],
                        ];
                        for k in 0..2 * reach {
                            let at = if vertical {
                                line * stride + k
                            } else {
                                k * stride + line
                            };
                            plane[start + at] = line_samples[4 - reach + k].clamp(0, 255) as u8;
                        }
                    }
                }
            }
            let off = start + reach * if vertical { 1 } else { stride };
            changed[kind] += usize::from(check_edge_kind(kind, &planes, (off, stride), limits, tc));
        }
        assert!(changed.iter().all(|&n| n > 1500), "{changed:?}");
    }

    /// An edge that is not entirely in the plane is left alone, as with any
    /// step between its samples or its lines that is out of proportion.
    #[test]
    fn edges_past_the_plane_are_left_alone() {
        let limits = [EdgeLimits {
            gap: 255,
            step: 255,
        }; 2];
        let tc = [[26; 4]; 2];
        for kind in 0..8 {
            let (reach, lines) = edge_extent(kind);
            for stride in [16, 23] {
                let (across, along) = if kind & 1 != 0 {
                    (1, stride)
                } else {
                    (stride, 1)
                };
                let off = reach * across + 3;
                let last = off + (reach - 1) * across + (lines - 1) * along;
                let plane = |len: usize| -> Vec<u8> { (0..len).map(|i| (i * 7) as u8).collect() };
                let place = (off, stride);
                let whole = [plane(last + 1), plane(last + 1)];
                assert!(check_edge_kind(kind, &whole, place, limits, tc));
                // One sample short in either plane, or much more
                for len in [last, last - 1, off, 1, 0] {
                    let mut short = [plane(len), plane(last + 1)];
                    assert!(!check_edge_kind(kind, &short, place, limits, tc));
                    if kind & 4 == 0 {
                        short.reverse();
                        assert!(!check_edge_kind(kind, &short, place, limits, tc));
                    }
                }
                // No room before q0
                let place = (reach * across - 1, stride);
                assert!(!check_edge_kind(kind, &whole, place, limits, tc));
                let place = (usize::MAX, stride);
                assert!(!check_edge_kind(kind, &whole, place, limits, tc));
            }
            // Products of these wrap around to small ones
            let whole = [vec![9; 4096], vec![9; 4096]];
            for stride in [
                usize::MAX,
                usize::MAX / 2 + 1,
                usize::MAX / 4 + 1,
                usize::MAX / 7 + 1,
                usize::MAX / 15 + 1,
                usize::MAX >> 6,
            ] {
                assert!(!check_edge_kind(kind, &whole, (512, stride), limits, tc));
            }
        }
    }

    #[test]
    fn motion_vector_edges_match_scalar() {
        let mut seed = 0x51_11A6_E31Du64;
        let mut any = 0;
        for round in 0..4000 {
            // Vectors around both limits, or any value to overflow i16
            let mbs: [[[i16; 2]; 16]; 4] = core::array::from_fn(|_| {
                let bytes = random_bytes(&mut seed, 64);
                core::array::from_fn(|i| {
                    [0, 1].map(|c| {
                        let v =
                            i16::from_le_bytes([bytes[4 * i + 2 * c], bytes[4 * i + 2 * c + 1]]);
                        match round % 4 {
                            0 => v,
                            1 => v % 2,
                            _ => (v >> 4) % 5 * i16::from(i % 3 != 1),
                        }
                    })
                })
            });
            let [cur, across, left, top] = &mbs;
            for limit_y in [2, 4] {
                for across in [cur, across] {
                    let edges = super::mv_edges(cur, across, left, top, limit_y);
                    let want = super::scalar::mv_edges(cur, across, left, top, limit_y);
                    assert_eq!(edges, want, "round {round} limit {limit_y} {mbs:?}");
                    any |= edges[0] | !edges[1];
                }
            }
        }
        assert_eq!(any, u16::MAX);
    }

    /// The normal filter works on bytes: it matches `scalar` for every pair of
    /// differences q0 - p0 and p1 - q1, with the largest tC there is.
    #[test]
    fn byte_filter_matches_scalar_for_all_differences() {
        let limits = [EdgeLimits {
            gap: 255,
            step: 255,
        }; 2];
        let tc = [[26; 4]; 2];
        for a in -255..=255i32 {
            for first in (-255..=255i32).step_by(16) {
                // Rows p3 to q3 of a horizontal edge, a pair per column
                let mut rows = [[0u8; 16]; 8];
                for i in 0..16 {
                    let b = (first + i as i32).min(255);
                    let (p0, q1) = (127 - (a >> 1), 127 - (b >> 1));
                    let (q0, p1) = (p0 + a, q1 + b);
                    let line = [p0, p0, p1, p0, q0, q1, q0, q0];
                    for (row, v) in rows.iter_mut().zip(line) {
                        row[i] = v as u8;
                    }
                }
                let y = [rows.as_flattened().to_vec(), Vec::new()];
                check_edge::<false, false>(true, &y, (64, 16), limits, tc);
                // The same columns as 8 of Cb and 8 of Cr
                let half = |from: usize| -> Vec<u8> {
                    let rows = rows[2..6].iter();
                    rows.flat_map(|row| row[from..from + 8].to_vec()).collect()
                };
                check_edge::<false, false>(false, &[half(0), half(8)], (16, 8), limits, tc);
            }
        }
    }

    use crate::decoder::OrderedDecoder;
    use crate::nal::parse_annex_b;
    use crate::sha256::sha256_hex;

    const GOLDEN_STREAMS: &[(&str, &str)] = &[
        (
            "bench_720p_300f_ponly",
            "2344dcb88dc01d07fd2afa1ed0f7e3413afe04dab40094cd6a70e047e5d8cb8b",
        ),
        (
            "bench_720p_300f_ponly_complex",
            "2e7f958b99c09d9c972ad87e505cdb8fb06fa470c4b07a4e7cb0fe59784c49e0",
        ),
        (
            "bench_720p_300f_bframes",
            "5ff37fa29831240d996febaf69549b59bdf045d691a1b5bd9226f8c25bbb16c7",
        ),
        (
            "bench_720p_300f_bframes_complex",
            "3c5dbbee6379c7b53bc49eb6b67b816cc325b44935ad6c1a4f3b9e905632630f",
        ),
        (
            "bench_1080p_100f",
            "38a94a608ca0af062d2d5654cd7882b74988ab3b59516bb3a91fd97fa156ce32",
        ),
        (
            "bench_1080p_100f_complex",
            "9181000ebd22fc2aebbed242937649251bc85cf1aa55a0c404e8feb3d083d9ba",
        ),
        (
            "bench_1080p_100f_ponly",
            "e17bb157f49784e4e596451b2b84d96714c4c4cbd3e9ac44ed7cb19a385ce7d2",
        ),
        (
            "bench_1080p_100f_deblock",
            "dd7b914d1809e0129e943cd725f3b3f82b8b9a792456997bfa6fee0112bf2580",
        ),
    ];

    fn decode_stream_digest(name: &str) -> String {
        let h264_path = format!("{}/testdata/{}.h264", env!("CARGO_MANIFEST_DIR"), name);
        let h264_data = std::fs::read(&h264_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {}", h264_path, e));
        let nals = parse_annex_b(&h264_data);
        // Display order, as ffmpeg outputs it (POC order within each IDR
        // period; a POC sort across IDRs is ambiguous)
        let mut decoder = OrderedDecoder::new();
        let mut frames = Vec::new();
        for nal in &nals {
            frames.extend(decoder.decode_nal(nal).unwrap());
        }
        frames.extend(decoder.flush());

        let mut output = Vec::new();
        for frame in &frames {
            output.extend_from_slice(&frame.y);
            output.extend_from_slice(&frame.u);
            output.extend_from_slice(&frame.v);
        }
        sha256_hex(&output)
    }

    /// Decodes the full 720p/1080p bench corpus (~67MB of streams) and
    /// checks the active backend against digests recorded from the scalar
    /// reference. Too slow for the default run; execute with
    /// `cargo test --release -- --ignored golden_corpus_digests`.
    #[test]
    #[ignore = "slow: decodes the whole bench corpus; run with --release -- --ignored"]
    fn golden_corpus_digests() {
        for &(name, expected) in GOLDEN_STREAMS {
            assert_eq!(
                decode_stream_digest(name),
                expected,
                "digest mismatch for {name}"
            );
        }
    }
}
