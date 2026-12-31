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
            // Edge transposes: 16 rows of 8 bytes at a random stride, and
            // back (as a filter would write them)
            let stride = 8 + (seed % 24) as usize;
            let plane = random_bytes(&mut seed, 15 * stride + 8 + 3);
            let base = (seed % 4) as usize;
            let lanes: [[u8; 16]; 8] = super::load_edge_lines_v(&plane, base, stride);
            assert_eq!(
                lanes,
                s::load_edge_lines_v(&plane, base, stride),
                "load round={round}"
            );
            let mut changed = lanes;
            for row in changed.iter_mut() {
                for v in row.iter_mut() {
                    *v = v.wrapping_mul(7).wrapping_add(3);
                }
            }
            let (mut a, mut b) = (plane.clone(), plane.clone());
            super::store_edge_lines_v(&mut a, base, stride, &changed);
            s::store_edge_lines_v(&mut b, base, stride, &changed);
            assert_eq!(a, b, "store round={round}");
            // Deblocking kernels on random lines and parameters
            let lines: [[u8; 16]; 8] =
                core::array::from_fn(|_| random_bytes(&mut seed, 16).try_into().unwrap());
            let bs: [i8; 16] = core::array::from_fn(|_| (random_bytes(&mut seed, 1)[0] % 5) as i8);
            let tc0: [i8; 16] = core::array::from_fn(|i| {
                if bs[i] < 4 {
                    (random_bytes(&mut seed, 1)[0] % 26) as i8
                } else {
                    0
                }
            });
            let alpha = random_bytes(&mut seed, 1)[0] as i32;
            let beta = (random_bytes(&mut seed, 1)[0] % 19) as i32;
            for luma in [true, false] {
                let (mut a, mut b) = (lines, lines);
                if luma {
                    super::deblock_luma_lines(&mut a, &bs, &tc0, alpha, beta);
                    s::deblock_luma_lines(&mut b, &bs, &tc0, alpha, beta);
                } else {
                    super::deblock_chroma_lines(&mut a, &bs, &tc0, alpha, beta);
                    s::deblock_chroma_lines(&mut b, &bs, &tc0, alpha, beta);
                }
                assert_eq!(a, b, "deblock luma={luma} round={round}");
            }
            // In addition to random mixtures, exercise every normal
            // strength with active lanes and one optional strong lane.
            for strong in [None, Some(round as usize % 16)] {
                let mut strengths = core::array::from_fn(|i| (i % 4) as i8);
                if let Some(i) = strong {
                    strengths[i] = 4;
                }
                let mut v = lanes.map(|row| row.map(|x| 100 + (x & 15)));
                let mut reference = v;
                super::deblock_luma_lines(&mut v, &strengths, &tc0, 32, 16);
                s::deblock_luma_lines(&mut reference, &strengths, &tc0, 32, 16);
                assert_eq!(v, reference, "luma bS={strengths:?}");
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

    /// Filter an edge at the start of `planes` (the first one alone for luma)
    /// with the active backend and with `scalar`, and compare whole planes so
    /// that stray writes show up too.
    fn check_edge<const VERTICAL: bool>(
        luma: bool,
        planes: [Vec<u8>; 2],
        stride: usize,
        (bs, tc0): (u128, u128),
        (alpha, beta): (i32, i32),
    ) {
        use super::scalar as s;
        let (mut got, mut want) = (planes.clone(), planes);
        let ([gu, gv], [wu, wv]) = (&mut got, &mut want);
        if luma {
            super::deblock_luma_edge::<VERTICAL>(gu, stride, bs, tc0, alpha, beta);
            s::deblock_luma_edge::<VERTICAL>(wu, stride, bs, tc0, alpha, beta);
        } else {
            super::deblock_chroma_pair::<VERTICAL>(gu, gv, stride, bs, tc0, alpha, beta);
            s::deblock_chroma_pair::<VERTICAL>(wu, wv, stride, bs, tc0, alpha, beta);
        }
        assert_eq!(
            got, want,
            "vertical={VERTICAL} luma={luma} bs={bs:032x} tc0={tc0:032x} a={alpha} b={beta}"
        );
    }

    /// The kernels that deblock in place match `scalar` at random strides, on
    /// samples on both sides of every threshold, with one strength for the
    /// edge, one per 4 lines or one per line.
    #[test]
    fn edges_in_place_match_scalar() {
        let mut seed = 0x0026_DEB1_0C4B_51A6u64;
        let mut next = |m: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 32) as usize % m
        };
        for round in 0..20_000 {
            let (luma, vertical) = (round % 2 == 0, round % 4 < 2);
            let (reach, lines) = if luma { (4, 16) } else { (2, 8) };
            let (cols, rows) = if vertical {
                (2 * reach, lines)
            } else {
                (lines, 2 * reach)
            };
            // The last sample of the edge is often the last of the plane
            let stride = cols + next(20);
            let len = (rows - 1) * stride + cols + next(3);
            let (level, noise, step) = (next(256), 1 + next(24), next(80));
            let planes = core::array::from_fn(|_| {
                let samples = (0..len).map(|i| {
                    let across = if vertical { i % stride } else { i / stride };
                    let v = level + next(noise) + if across < reach { step } else { 40 };
                    v.saturating_sub(50).min(255) as u8
                });
                samples.collect()
            });
            let (mut bs, mut tc0) = ([0u8; 16], [0u8; 16]);
            for run in bs.chunks_mut([16, 4, 1][next(3)]) {
                run.fill(next(5) as u8);
            }
            tc0.fill_with(|| next(26) as u8);
            let params = (u128::from_le_bytes(bs), u128::from_le_bytes(tc0));
            // Mostly the betas of the standard, 18 at most
            let betas = [19, 19, 256][next(3)];
            let limits = (next(256) as i32, next(betas) as i32);
            if vertical {
                check_edge::<true>(luma, planes, stride, params, limits);
            } else {
                check_edge::<false>(luma, planes, stride, params, limits);
            }
        }
    }

    /// The normal filter works on bytes: it matches `scalar` for every pair of
    /// differences q0 - p0 and p1 - q1, with the largest tC there is.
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

    #[test]
    fn byte_filter_matches_scalar_for_all_differences() {
        let every_line = |v: u8| u128::from_ne_bytes([v; 16]);
        let params = (every_line(3), every_line(25));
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
                let y = rows.as_flattened().to_vec();
                check_edge::<false>(true, [y, Vec::new()], 16, params, (255, 255));
                // The same columns as 8 of Cb and 8 of Cr
                let half = |from: usize| -> Vec<u8> {
                    let rows = rows[2..6].iter();
                    rows.flat_map(|row| row[from..from + 8].to_vec()).collect()
                };
                check_edge::<false>(false, [half(0), half(8)], 8, params, (255, 255));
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
