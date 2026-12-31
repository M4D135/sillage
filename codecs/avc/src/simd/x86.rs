//! x86-64 SIMD motion-compensation kernels.
//!
//! Adapted from PR #1 by codepaws. All kernels are bit-exact with the scalar
//! reference in `scalar.rs`:
//! - the 6-tap half-pel FIR accumulates in i16 (max |acc| is 42·255 =
//!   10,710; +16 rounding still fits),
//! - the diagonal filter stages its horizontal pass in i16 and finishes the
//!   vertical pass in i32 lanes (±449,820),
//! - quarter-pel averaging saturates each half-pel result to u8 *before*
//!   `pavgb` ((a+b+1)>>1), matching the scalar clip-then-average order,
//! - chroma bilinear weights sum to 64, so `(sum + 32) >> 6` is always in
//!   0..=255 and needs no saturation clamp.
//!
//! Loads are sized so SIMD chunks never read past the slice lengths callers
//! guarantee (`w + 5` bytes for horizontal-filter sources, `w` for vertical
//! row sets, `w + 1` per chroma row); tails below the chunk width run the
//! scalar reference. Luma blocks are at most 16 wide, so kernels process
//! 16-wide chunks, then one 8-wide chunk, then the scalar tail.
//!
//! SSE2 is part of the x86-64 baseline and needs no runtime check. Kernels
//! using newer instructions (`pmaddubsw` in chroma, 256/512-bit `pavgb` in
//! bi-pred) gate on a level detected once at runtime, which requires the
//! `std` feature; without it those kernels stay on the SSE2/scalar path.
//!
//! The 8-bit deblocking filters are the SSE2 counterparts of those in
//! `neon.rs`.

// Whether an SSE2 intrinsic call needs an `unsafe` block depends on the
// toolchain's target_feature rules; keep the blocks and silence the lint
// where they turn out to be redundant.
#![allow(unused_unsafe)]

use core::arch::x86_64::*;

use crate::inter_pred::{avg, clip_u8, fir6};
use crate::once::OnceLock;

use super::avx2;
use super::scalar::{self, edge_start, hv_sample, v_sample};
use super::EdgeLimits;

/// Detected CPU capability level, in ascending order. `Scalar` is only
/// produced by the test-only force-scalar switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum SimdLevel {
    Scalar,
    Sse2,
    Ssse3,
    Sse41,
    Avx2,
    Avx512,
}

static LEVEL: OnceLock<SimdLevel> = OnceLock::new();

#[cfg(test)]
static FORCE_SCALAR: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// Force (or re-enable) scalar code paths process-wide. Test-only: the
/// differential tests run every kernel both ways and compare.
#[cfg(test)]
pub(crate) fn set_force_scalar(force: bool) {
    FORCE_SCALAR.store(force, core::sync::atomic::Ordering::Release);
}

#[cfg(feature = "std")]
fn detect_level() -> SimdLevel {
    // AVX-512 needs BW (byte/word ops) + VL (128/256-bit forms) + F to be
    // useful for integer pixel work.
    if std::arch::is_x86_feature_detected!("avx512bw")
        && std::arch::is_x86_feature_detected!("avx512vl")
        && std::arch::is_x86_feature_detected!("avx512f")
    {
        SimdLevel::Avx512
    } else if std::arch::is_x86_feature_detected!("avx2") {
        SimdLevel::Avx2
    } else if std::arch::is_x86_feature_detected!("sse4.1") {
        SimdLevel::Sse41
    } else if std::arch::is_x86_feature_detected!("ssse3") {
        SimdLevel::Ssse3
    } else {
        SimdLevel::Sse2
    }
}

#[cfg(not(feature = "std"))]
fn detect_level() -> SimdLevel {
    // No runtime feature detection without std; SSE2 is guaranteed on x86-64.
    SimdLevel::Sse2
}

/// Effective SIMD level: detected level, or Scalar when forced (tests).
#[inline]
pub(crate) fn level() -> SimdLevel {
    #[cfg(test)]
    if FORCE_SCALAR.load(core::sync::atomic::Ordering::Acquire) {
        return SimdLevel::Scalar;
    }
    *LEVEL.get_or_init(detect_level)
}

/// Whether the AVX2 kernels can run. A build for x86-64-v3 doesn't look up
/// the detected level, except in tests, which also run the other paths.
#[inline(always)]
fn has_avx2() -> bool {
    cfg!(all(target_feature = "avx2", not(test))) || level() >= SimdLevel::Avx2
}

// ---------------------------------------------------------------------------
// Shared building blocks
// ---------------------------------------------------------------------------

/// Widen the low 8 bytes of `x` to i16 lanes.
#[inline(always)]
fn widen8(x: __m128i) -> __m128i {
    unsafe { _mm_unpacklo_epi8(x, _mm_setzero_si128()) }
}

/// Widen the high 8 bytes of `x` to i16 lanes.
#[inline(always)]
fn widen8_hi(x: __m128i) -> __m128i {
    unsafe { _mm_unpackhi_epi8(x, _mm_setzero_si128()) }
}

/// 6-tap FIR accumulate over six already-widened i16x8 vectors:
/// `s0 - 5·s1 + 20·s2 + 20·s3 - 5·s4 + s5`, in i16 without rounding.
#[inline(always)]
unsafe fn fir6_acc_w(w: [__m128i; 6]) -> __m128i {
    let t05 = _mm_add_epi16(w[0], w[5]);
    let t14 = _mm_add_epi16(w[1], w[4]);
    let t23 = _mm_add_epi16(w[2], w[3]);
    let c20 = _mm_set1_epi16(20);
    let c5 = _mm_set1_epi16(5);
    _mm_add_epi16(
        t05,
        _mm_sub_epi16(_mm_mullo_epi16(t23, c20), _mm_mullo_epi16(t14, c5)),
    )
}

/// Round `(acc + 16) >> 5` and saturate an i16x8 accumulator to u8x8
/// (result in the low 8 bytes).
#[inline(always)]
unsafe fn round_pack5(acc: __m128i) -> __m128i {
    let r = _mm_srai_epi16(_mm_add_epi16(acc, _mm_set1_epi16(16)), 5);
    _mm_packus_epi16(r, r)
}

/// Round and saturate two i16x8 accumulators (low and high halves of a
/// 16-wide chunk) into one u8x16 vector.
#[inline(always)]
unsafe fn round_pack5_x2(lo: __m128i, hi: __m128i) -> __m128i {
    _mm_packus_epi16(
        _mm_srai_epi16(_mm_add_epi16(lo, _mm_set1_epi16(16)), 5),
        _mm_srai_epi16(_mm_add_epi16(hi, _mm_set1_epi16(16)), 5),
    )
}

/// Six overlapping 16-byte loads from `src[i..]` for the horizontal FIR.
/// Caller guarantees `i + 16 + 5 <= src.len()`.
#[inline(always)]
unsafe fn load_h16(src: &[u8], i: usize) -> [__m128i; 6] {
    let p = src.as_ptr().add(i);
    [
        _mm_loadu_si128(p as *const __m128i),
        _mm_loadu_si128(p.add(1) as *const __m128i),
        _mm_loadu_si128(p.add(2) as *const __m128i),
        _mm_loadu_si128(p.add(3) as *const __m128i),
        _mm_loadu_si128(p.add(4) as *const __m128i),
        _mm_loadu_si128(p.add(5) as *const __m128i),
    ]
}

/// Six 16-byte loads at column `i` of six rows for the vertical FIR.
/// Caller guarantees `i + 16 <= rows[k].len()`.
#[inline(always)]
unsafe fn load_v16(rows: [&[u8]; 6], i: usize) -> [__m128i; 6] {
    rows.map(|r| _mm_loadu_si128(r.as_ptr().add(i) as *const __m128i))
}

/// 6-tap horizontal FIR of one 8-wide chunk from `src[i..]`.
/// Caller guarantees `i + 8 + 5 <= src.len()`.
#[inline(always)]
unsafe fn fir6_h8(src: &[u8], i: usize) -> __m128i {
    let p = src.as_ptr().add(i);
    fir6_acc_w([
        widen8(_mm_loadl_epi64(p as *const __m128i)),
        widen8(_mm_loadl_epi64(p.add(1) as *const __m128i)),
        widen8(_mm_loadl_epi64(p.add(2) as *const __m128i)),
        widen8(_mm_loadl_epi64(p.add(3) as *const __m128i)),
        widen8(_mm_loadl_epi64(p.add(4) as *const __m128i)),
        widen8(_mm_loadl_epi64(p.add(5) as *const __m128i)),
    ])
}

/// 6-tap vertical FIR of one 8-wide chunk from six row slices at offset `i`.
/// Caller guarantees `i + 8 <= rows[k].len()`.
#[inline(always)]
unsafe fn fir6_v8(rows: [&[u8]; 6], i: usize) -> __m128i {
    fir6_acc_w(rows.map(|r| widen8(_mm_loadl_epi64(r.as_ptr().add(i) as *const __m128i))))
}

/// Load 8 bytes from `src[i..]` into the low half of a vector.
#[inline(always)]
unsafe fn load8(src: &[u8], i: usize) -> __m128i {
    _mm_loadl_epi64(src.as_ptr().add(i) as *const __m128i)
}

/// Store the low 8 bytes of `x` to `out[i..i+8]`.
#[inline(always)]
unsafe fn store8(out: &mut [u8], i: usize, x: __m128i) {
    _mm_storel_epi64(out.as_mut_ptr().add(i) as *mut __m128i, x);
}

/// Store 16 bytes of `x` to `out[i..i+16]`.
#[inline(always)]
unsafe fn store16(out: &mut [u8], i: usize, x: __m128i) {
    _mm_storeu_si128(out.as_mut_ptr().add(i) as *mut __m128i, x);
}

/// Stage-1 horizontal FIR (unrounded i16) of six rows at chunk offset `i`.
/// Each row must have `i + 8 + 5` accessible bytes.
#[inline(always)]
unsafe fn hv_stage1(rows_hv: &[&[u8]; 6], i: usize) -> [__m128i; 6] {
    [
        fir6_h8(rows_hv[0], i),
        fir6_h8(rows_hv[1], i),
        fir6_h8(rows_hv[2], i),
        fir6_h8(rows_hv[3], i),
        fir6_h8(rows_hv[4], i),
        fir6_h8(rows_hv[5], i),
    ]
}

/// Vertical FIR over six staged i16x8 rows, rounds `(v + 512) >> 10` and
/// clips to u8. Result in the low 8 bytes.
///
/// `madd` turns 8 i16 lanes into 4 i32 lanes, so the low and high halves of
/// each row pair are accumulated separately (outputs 0..3 and 4..7) and
/// concatenated by the final `packs_epi32`.
#[inline(always)]
unsafe fn hv_vertical(h: &[__m128i; 6]) -> __m128i {
    // madd weights as i16 pairs packed into i32 lanes: [1, -5], [20, 20], [-5, 1].
    let w01 = _mm_set1_epi32(1i32 | ((-5i32) << 16));
    let w23 = _mm_set1_epi32(20 | (20i32 << 16));
    let w45 = _mm_set1_epi32((-5i32 & 0xFFFF) | (1i32 << 16));
    let mut sum_lo = _mm_madd_epi16(_mm_unpacklo_epi16(h[0], h[1]), w01);
    let mut sum_hi = _mm_madd_epi16(_mm_unpackhi_epi16(h[0], h[1]), w01);
    sum_lo = _mm_add_epi32(sum_lo, _mm_madd_epi16(_mm_unpacklo_epi16(h[2], h[3]), w23));
    sum_hi = _mm_add_epi32(sum_hi, _mm_madd_epi16(_mm_unpackhi_epi16(h[2], h[3]), w23));
    sum_lo = _mm_add_epi32(sum_lo, _mm_madd_epi16(_mm_unpacklo_epi16(h[4], h[5]), w45));
    sum_hi = _mm_add_epi32(sum_hi, _mm_madd_epi16(_mm_unpackhi_epi16(h[4], h[5]), w45));
    let round = |s: __m128i| _mm_srai_epi32(_mm_add_epi32(s, _mm_set1_epi32(512)), 10);
    _mm_packus_epi16(
        _mm_packs_epi32(round(sum_lo), round(sum_hi)),
        _mm_setzero_si128(),
    )
}

// ---------------------------------------------------------------------------
// Kernels. Each dispatches on `level()`; SSE2 paths need no feature check.
// ---------------------------------------------------------------------------

/// Horizontal half-pel FIR for a row of `w` pixels; `src` has `w + 5` bytes.
#[inline(never)]
pub fn row_half_pel_h(src: &[u8], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_half_pel_h(src, out, w);
    }
    debug_assert!(src.len() >= w + 5 && out.len() >= w);
    let mut i = 0;
    // SAFETY: src has w + 5 bytes and out has w bytes; every chunk below
    // stays within i + chunk + 5 <= w + 5.
    unsafe {
        while i + 16 <= w {
            let l = load_h16(src, i);
            store16(
                out,
                i,
                round_pack5_x2(fir6_acc_w(l.map(widen8)), fir6_acc_w(l.map(widen8_hi))),
            );
            i += 16;
        }
        if i + 8 <= w {
            store8(out, i, round_pack5(fir6_h8(src, i)));
            i += 8;
        }
    }
    while i < w {
        out[i] = clip_u8((fir6(src, i) + 16) >> 5);
        i += 1;
    }
}

/// Vertical half-pel FIR for a row of `w` pixels; each of `rows` has `w` bytes.
#[inline(never)]
pub fn row_half_pel_v(rows: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_half_pel_v(rows, out, w);
    }
    debug_assert!(rows.iter().all(|r| r.len() >= w) && out.len() >= w);
    let mut i = 0;
    // SAFETY: every row has w bytes and out has w bytes.
    unsafe {
        while i + 16 <= w {
            let l = load_v16(rows, i);
            store16(
                out,
                i,
                round_pack5_x2(fir6_acc_w(l.map(widen8)), fir6_acc_w(l.map(widen8_hi))),
            );
            i += 16;
        }
        if i + 8 <= w {
            store8(out, i, round_pack5(fir6_v8(rows, i)));
            i += 8;
        }
    }
    while i < w {
        out[i] = v_sample(&rows, i);
        i += 1;
    }
}

/// Diagonal half-pel FIR for a row of `w` pixels; each of `rows` has
/// `w + 5` bytes. Two-stage: horizontal into i16, vertical in i32.
#[inline(never)]
pub fn row_half_pel_hv(rows: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_half_pel_hv(rows, out, w);
    }
    debug_assert!(rows.iter().all(|r| r.len() >= w + 5) && out.len() >= w);
    let mut i = 0;
    // SAFETY: every row has w + 5 bytes and out has w bytes.
    unsafe {
        while i + 8 <= w {
            store8(out, i, hv_vertical(&hv_stage1(&rows, i)));
            i += 8;
        }
    }
    while i < w {
        out[i] = hv_sample(&rows, i);
        i += 1;
    }
}

/// Quarter-pel `avg(integer_row, h_half_pel)` (arm (1,0)).
#[inline(never)]
pub fn row_avg_int_h(int_row: &[u8], src_h: &[u8], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_avg_int_h(int_row, src_h, out, w);
    }
    debug_assert!(int_row.len() >= w && src_h.len() >= w + 5 && out.len() >= w);
    let mut i = 0;
    // SAFETY: int_row has w bytes, src_h has w + 5 bytes, out has w bytes.
    unsafe {
        while i + 8 <= w {
            let hp = round_pack5(fir6_h8(src_h, i));
            store8(out, i, _mm_avg_epu8(load8(int_row, i), hp));
            i += 8;
        }
    }
    while i < w {
        let hp = clip_u8((fir6(src_h, i) + 16) >> 5);
        out[i] = avg(int_row[i], hp);
        i += 1;
    }
}

/// Quarter-pel `avg(h_half_pel, integer_row)` (arm (3,0), integer row at +1).
#[inline(never)]
pub fn row_avg_h_int(src_h: &[u8], int_row: &[u8], out: &mut [u8], w: usize) {
    // avg is symmetric, so this is the same computation with operands swapped.
    row_avg_int_h(int_row, src_h, out, w);
}

/// Quarter-pel `avg(integer_row, v_half_pel)` (arms (0,1) and (0,3)).
#[inline(never)]
pub fn row_avg_int_v(int_row: &[u8], rows: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_avg_int_v(int_row, rows, out, w);
    }
    debug_assert!(int_row.len() >= w && rows.iter().all(|r| r.len() >= w) && out.len() >= w);
    let mut i = 0;
    // SAFETY: int_row and every row have w bytes, out has w bytes.
    unsafe {
        while i + 8 <= w {
            let vp = round_pack5(fir6_v8(rows, i));
            store8(out, i, _mm_avg_epu8(load8(int_row, i), vp));
            i += 8;
        }
    }
    while i < w {
        out[i] = avg(int_row[i], v_sample(&rows, i));
        i += 1;
    }
}

/// Quarter-pel `avg(h_half_pel, v_half_pel)` (arms (1,1), (3,1), (1,3), (3,3)).
#[inline(never)]
pub fn row_avg_h_v(src_h: &[u8], rows_v: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_avg_h_v(src_h, rows_v, out, w);
    }
    debug_assert!(src_h.len() >= w + 5 && rows_v.iter().all(|r| r.len() >= w) && out.len() >= w);
    let mut i = 0;
    // SAFETY: src_h has w + 5 bytes, every row has w bytes, out has w bytes.
    unsafe {
        while i + 8 <= w {
            let hp = round_pack5(fir6_h8(src_h, i));
            let vp = round_pack5(fir6_v8(rows_v, i));
            store8(out, i, _mm_avg_epu8(hp, vp));
            i += 8;
        }
    }
    while i < w {
        let hp = clip_u8((fir6(src_h, i) + 16) >> 5);
        out[i] = avg(hp, v_sample(&rows_v, i));
        i += 1;
    }
}

/// Quarter-pel `avg(h_half_pel, hv_half_pel)` (arms (2,1) and (2,3)).
#[inline(never)]
pub fn row_avg_h_hv(src_h: &[u8], rows_hv: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_avg_h_hv(src_h, rows_hv, out, w);
    }
    debug_assert!(
        src_h.len() >= w + 5 && rows_hv.iter().all(|r| r.len() >= w + 5) && out.len() >= w
    );
    let mut i = 0;
    // SAFETY: src_h and every row have w + 5 bytes, out has w bytes.
    unsafe {
        while i + 8 <= w {
            let hp = round_pack5(fir6_h8(src_h, i));
            let hvp = hv_vertical(&hv_stage1(&rows_hv, i));
            store8(out, i, _mm_avg_epu8(hp, hvp));
            i += 8;
        }
    }
    while i < w {
        let hp = clip_u8((fir6(src_h, i) + 16) >> 5);
        out[i] = avg(hp, hv_sample(&rows_hv, i));
        i += 1;
    }
}

/// Quarter-pel `avg(v_half_pel, hv_half_pel)` (arms (1,2) and (3,2)).
#[inline(never)]
pub fn row_avg_v_hv(rows_v: [&[u8]; 6], rows_hv: [&[u8]; 6], out: &mut [u8], w: usize) {
    if level() == SimdLevel::Scalar {
        return scalar::row_avg_v_hv(rows_v, rows_hv, out, w);
    }
    debug_assert!(
        rows_v.iter().all(|r| r.len() >= w)
            && rows_hv.iter().all(|r| r.len() >= w + 5)
            && out.len() >= w
    );
    let mut i = 0;
    // SAFETY: rows_v have w bytes, rows_hv have w + 5 bytes, out has w bytes.
    unsafe {
        while i + 8 <= w {
            let vp = round_pack5(fir6_v8(rows_v, i));
            let hvp = hv_vertical(&hv_stage1(&rows_hv, i));
            store8(out, i, _mm_avg_epu8(vp, hvp));
            i += 8;
        }
    }
    while i < w {
        out[i] = avg(v_sample(&rows_v, i), hv_sample(&rows_hv, i));
        i += 1;
    }
}

/// Chroma bilinear interpolation block (in-bounds path). Reads
/// `block_w + 1` bytes from each of `block_h + 1` rows starting at
/// `top_off` in `ref_plane` (row stride `ref_width`). Weights sum to 64.
///
/// The SIMD paths use `pmaddubsw` (SSSE3) and run only when SSSE3 was
/// detected at runtime; otherwise the scalar reference is used.
#[allow(clippy::too_many_arguments)]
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
    if block_w == 0 || block_h == 0 {
        return;
    }
    if level() >= SimdLevel::Ssse3 && matches!(block_w, 4 | 8) {
        let end = |rows: usize, stride: usize, first: usize| {
            rows.checked_mul(stride)?
                .checked_add(first)?
                .checked_add(block_w)
        };
        assert!(end(block_h, ref_width, top_off).is_some_and(|n| n < ref_plane.len()));
        assert!(end(block_h - 1, out_stride, out_off).is_some_and(|n| n <= output.len()));
        // SAFETY: SSSE3 is available, all rows include the final neighbour,
        // and the destination has block_h complete rows.
        unsafe {
            let src = ref_plane.as_ptr().add(top_off);
            let out = output.as_mut_ptr().add(out_off);
            ssse3_chroma_block(src, ref_width, block_w, block_h, out, out_stride, weights)
        }
    } else {
        scalar::chroma_bilinear_block(
            ref_plane, top_off, ref_width, block_w, block_h, output, out_off, out_stride, weights,
        );
    }
}

/// Chroma interpolation of a `w` x `h` block in both planes; see
/// `scalar::chroma_planes`. Without AVX2, a plane at a time.
#[allow(clippy::too_many_arguments)]
pub fn chroma_planes<const MEAN: bool>(
    src: [&[u8]; 2],
    first: usize,
    stride: usize,
    (w, h): (usize, usize),
    weights: [u8; 4],
    mut dst: [&mut [u8]; 2],
    dst_off: usize,
    dst_stride: usize,
) {
    // SAFETY: AVX2 was detected, or is a target feature of this build.
    if has_avx2()
        && unsafe {
            avx2::chroma_planes::<MEAN>(
                src,
                first,
                stride,
                (w, h),
                weights,
                &mut dst,
                dst_off,
                dst_stride,
            )
        }
    {
        return;
    }
    if !matches!(w, 4 | 8) || h > 16 {
        return scalar::chroma_planes::<MEAN>(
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
    for (src, dst) in src.into_iter().zip(dst) {
        if MEAN {
            let mut block = [0; 128];
            let block = &mut block[..w * h];
            chroma_bilinear_block(src, first, stride, w, h, block, 0, w, weights);
            crate::inter_pred::average_block(dst, dst_off, dst_stride, block, w);
        } else {
            chroma_bilinear_block(src, first, stride, w, h, dst, dst_off, dst_stride, weights);
        }
    }
}

#[target_feature(enable = "ssse3")]
#[inline(never)]
unsafe fn ssse3_chroma_block(
    base: *const u8,
    stride: usize,
    block_w: usize,
    block_h: usize,
    out: *mut u8,
    out_stride: usize,
    [c00, c01, c10, c11]: [u8; 4],
) {
    // Weight vectors as u8 pairs for maddubs: [c00, c01] and [c10, c11].
    let wa = _mm_set1_epi16(i16::from_le_bytes([c00, c01]));
    let wb = _mm_set1_epi16(i16::from_le_bytes([c10, c11]));
    // Retain the overlapping row of source pairs. Only one new row is
    // needed for each output row, even when both axes are fractional.
    let pairs = |p: *const u8| {
        let load = |p: *const u8| {
            if block_w == 8 {
                _mm_loadl_epi64(p.cast())
            } else {
                _mm_cvtsi32_si128(p.cast::<i32>().read_unaligned())
            }
        };
        _mm_unpacklo_epi8(load(p), load(p.add(1)))
    };
    let mut above = pairs(base);
    let bias = _mm_set1_epi16(32);
    for row in 0..block_h {
        let below = pairs(base.add((row + 1) * stride));
        let a = _mm_maddubs_epi16(above, wa);
        let b = _mm_maddubs_epi16(below, wb);
        let sum = _mm_add_epi16(_mm_add_epi16(a, b), bias);
        let word = _mm_srli_epi16::<6>(sum);
        let bytes = _mm_packus_epi16(word, word);
        let dst = out.add(row * out_stride);
        if block_w == 8 {
            _mm_storel_epi64(dst.cast(), bytes);
        } else {
            dst.cast::<i32>().write_unaligned(_mm_cvtsi128_si32(bytes));
        }
        above = below;
    }
}

/// Bi-prediction averaging (spec 8.4.2.3.2): `out[k] = (a[k] + b[k] + 1) >> 1`,
/// exactly `pavgb`. Uses the widest available variant with a scalar tail.
pub fn bi_pred_avg(pred_l0: &[u8], pred_l1: &[u8], output: &mut [u8]) {
    let n = output.len().min(pred_l0.len()).min(pred_l1.len());
    let lvl = level();
    // SAFETY: each variant only runs when its feature level was detected,
    // and all loads/stores stay below n.
    unsafe {
        if lvl >= SimdLevel::Avx512 {
            avx512_avg_bytes(pred_l0, pred_l1, output, n)
        } else if lvl >= SimdLevel::Avx2 {
            avx2_avg_bytes(pred_l0, pred_l1, output, n)
        } else if lvl >= SimdLevel::Sse2 {
            sse2_avg_bytes(pred_l0, pred_l1, output, n)
        } else {
            scalar::bi_pred_avg(pred_l0, pred_l1, output)
        }
    }
}

#[inline(always)]
unsafe fn sse_avg_tail(a: &[u8], b: &[u8], out: &mut [u8], mut i: usize, n: usize) {
    while i + 16 <= n {
        let va = _mm_loadu_si128(a.as_ptr().add(i) as *const __m128i);
        let vb = _mm_loadu_si128(b.as_ptr().add(i) as *const __m128i);
        store16(out, i, _mm_avg_epu8(va, vb));
        i += 16;
    }
    while i < n {
        out[i] = avg(a[i], b[i]);
        i += 1;
    }
}

#[target_feature(enable = "sse2")]
#[inline(never)]
unsafe fn sse2_avg_bytes(a: &[u8], b: &[u8], out: &mut [u8], n: usize) {
    sse_avg_tail(a, b, out, 0, n);
}

#[target_feature(enable = "avx2")]
#[inline(never)]
unsafe fn avx2_avg_bytes(a: &[u8], b: &[u8], out: &mut [u8], n: usize) {
    let mut i = 0;
    while i + 32 <= n {
        let va = _mm256_loadu_si256(a.as_ptr().add(i) as *const __m256i);
        let vb = _mm256_loadu_si256(b.as_ptr().add(i) as *const __m256i);
        _mm256_storeu_si256(
            out.as_mut_ptr().add(i) as *mut __m256i,
            _mm256_avg_epu8(va, vb),
        );
        i += 32;
    }
    sse_avg_tail(a, b, out, i, n);
}

#[target_feature(enable = "avx512bw,avx512vl,avx512f")]
#[inline(never)]
unsafe fn avx512_avg_bytes(a: &[u8], b: &[u8], out: &mut [u8], n: usize) {
    let mut i = 0;
    while i + 64 <= n {
        let va = _mm512_loadu_si512(a.as_ptr().add(i) as *const __m512i);
        let vb = _mm512_loadu_si512(b.as_ptr().add(i) as *const __m512i);
        _mm512_storeu_si512(
            out.as_mut_ptr().add(i) as *mut __m512i,
            _mm512_avg_epu8(va, vb),
        );
        i += 64;
    }
    // Buffers are at most 16x16 (256 bytes); finish with SSE-wide chunks.
    sse_avg_tail(a, b, out, i, n);
}

/// Block-level in-bounds luma motion compensation writing directly to a strided
/// destination buffer, or with `MEAN` averaging the block with what is there
/// (rounding up). `first` is the sample the block starts from, moved by whole
/// samples.
#[allow(clippy::too_many_arguments)]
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
    // SAFETY: AVX2 was detected, or is a target feature of this build.
    if has_avx2()
        && unsafe {
            avx2::luma_mc_block::<MEAN>(
                ref_y,
                first,
                src_stride,
                (w, h),
                (frac_x, frac_y),
                dst,
                dst_off,
                dst_stride,
            )
        }
    {
        return;
    }
    if !MEAN {
        return luma_mc_rows(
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
    let mut block = [0; 256];
    let block = &mut block[..w * h];
    luma_mc_rows(
        ref_y,
        first,
        src_stride,
        (w, h),
        (frac_x, frac_y),
        block,
        0,
        w,
    );
    crate::inter_pred::average_block(dst, dst_off, dst_stride, block, w);
}

/// [`luma_mc_block`] without averaging, a row at a time.
#[allow(clippy::too_many_arguments)]
fn luma_mc_rows(
    ref_y: &[u8],
    first: usize,
    src_stride: usize,
    (w, h): (usize, usize),
    (frac_x, frac_y): (i32, i32),
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
) {
    let row = |dy: isize, dx: isize, len: usize| -> &[u8] {
        let off = first.wrapping_add_signed(dy * src_stride as isize + dx);
        &ref_y[off..][..len]
    };
    let vrows = |dx: isize, dy_base: isize, len: usize| -> [&[u8]; 6] {
        [
            row(dy_base - 2, dx, len),
            row(dy_base - 1, dx, len),
            row(dy_base, dx, len),
            row(dy_base + 1, dx, len),
            row(dy_base + 2, dx, len),
            row(dy_base + 3, dx, len),
        ]
    };

    // Handle every axial row inside the block. The six taps use three
    // adjacent pairs, with signed coefficients and unsigned pixels.
    #[cfg(target_feature = "ssse3")]
    if matches!(w, 8 | 16) && matches!((frac_x, frac_y), (0, 1..=3) | (1..=3, 0)) {
        let vertical = frac_x == 0;
        let frac = frac_x + frac_y;
        let step = if vertical { src_stride } else { 1 };
        let span = step.checked_mul(5).and_then(|n| n.checked_add(w)).unwrap();
        for r in 0..h {
            let input = if vertical {
                row(r as isize - 2, 0, span)
            } else {
                row(r as isize, -2, span)
            };
            let off = dst_off + r * dst_stride;
            let out = &mut dst[off..off + w];
            // SAFETY: the exact span above covers six reads of w bytes.
            // SSSE3 is enabled at compile time. No tap pair can saturate
            // (the largest product sum is 40 * 255), and the combined
            // signed sum, including the rounding term, fits i16.
            unsafe {
                let read = |k: usize| {
                    let p = input.as_ptr().add(k * step).cast();
                    if w == 8 {
                        _mm_loadl_epi64(p)
                    } else {
                        _mm_loadu_si128(p)
                    }
                };
                let taps = [read(0), read(1), read(2), read(3), read(4), read(5)];
                let filter = |upper: bool| {
                    let pair = |i: usize, k: [i8; 2]| {
                        let (a, b) = (taps[i], taps[i + 1]);
                        let x = if upper {
                            _mm_unpackhi_epi8(a, b)
                        } else {
                            _mm_unpacklo_epi8(a, b)
                        };
                        let weights = i16::from_le_bytes(k.map(|v| v as u8));
                        _mm_maddubs_epi16(x, _mm_set1_epi16(weights))
                    };
                    _mm_add_epi16(
                        pair(2, [20, 20]),
                        _mm_add_epi16(pair(0, [1, -5]), pair(4, [-5, 1])),
                    )
                };
                let half = if w == 8 {
                    round_pack5(filter(false))
                } else {
                    round_pack5_x2(filter(false), filter(true))
                };
                let value = match frac {
                    2 => half,
                    1 => _mm_avg_epu8(half, taps[2]),
                    _ => _mm_avg_epu8(half, taps[3]),
                };
                if w == 8 {
                    store8(out, 0, value);
                } else {
                    store16(out, 0, value);
                }
            }
        }
        return;
    }

    // Diagonal half-pel is shared by five fractional positions. Advancing
    // one output row only changes one of the six horizontal filter sums.
    // Keep them unrounded until the vertical pass (H.264 8.4.2.2.1).
    if matches!(w, 8 | 16) && h != 0 && matches!((frac_x, frac_y), (2, 1..=3) | (1 | 3, 2)) {
        for col in (0..w).step_by(8) {
            let horizontal = |r: isize| {
                let src = row(r, col as isize - 2, 13);
                // SAFETY: eight samples plus five taps in the bounded slice.
                unsafe { fir6_h8(src, 0) }
            };
            let mut sums = [
                horizontal(-2),
                horizontal(-1),
                horizontal(0),
                horizontal(1),
                horizontal(2),
                horizontal(3),
            ];
            for r in 0..h {
                if r > 0 {
                    sums.rotate_left(1);
                    sums[5] = horizontal(r as isize + 3);
                }
                let off = dst_off + r * dst_stride + col;
                let dst8 = &mut dst[off..off + 8];
                // SAFETY: SSE2 is always present on x86-64. The six input
                // slices for the vertical quarter-pel are exactly 8 bytes,
                // and dst8 covers the entire 8-byte store even on the last row.
                unsafe {
                    let hv = hv_vertical(&sums);
                    let value = match (frac_x, frac_y) {
                        (2, 2) => hv,
                        (2, fy) => _mm_avg_epu8(hv, round_pack5(sums[2 + usize::from(fy == 3)])),
                        (fx, _) => {
                            let dx = col as isize + isize::from(fx == 3);
                            let v = fir6_v8(vrows(dx, r as isize, 8), 0);
                            _mm_avg_epu8(hv, round_pack5(v))
                        }
                    };
                    store8(dst8, 0, value);
                }
            }
        }
        return;
    }

    match (frac_x, frac_y) {
        (0, 0) => {
            for r in 0..h {
                let src = row(r as isize, 0, w);
                let out = &mut dst[dst_off + r * dst_stride..dst_off + r * dst_stride + w];
                crate::inter_pred::copy_row(out, src);
            }
        }
        (2, 0) => {
            for r in 0..h {
                let src = row(r as isize, -2, w + 5);
                row_half_pel_h(src, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (0, 2) => {
            for r in 0..h {
                let rows = vrows(0, r as isize, w);
                row_half_pel_v(rows, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (2, 2) => {
            for r in 0..h {
                let rows = vrows(-2, r as isize, w + 5);
                row_half_pel_hv(rows, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (1, 0) => {
            for r in 0..h {
                let int_row = row(r as isize, 0, w);
                let src_h = row(r as isize, -2, w + 5);
                row_avg_int_h(int_row, src_h, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (3, 0) => {
            for r in 0..h {
                let int_row = row(r as isize, 1, w);
                let src_h = row(r as isize, -2, w + 5);
                row_avg_h_int(src_h, int_row, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (0, 1) => {
            for r in 0..h {
                let int_row = row(r as isize, 0, w);
                let rows = vrows(0, r as isize, w);
                row_avg_int_v(int_row, rows, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (0, 3) => {
            for r in 0..h {
                let int_row = row(r as isize + 1, 0, w);
                let rows = vrows(0, r as isize, w);
                row_avg_int_v(int_row, rows, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (2, 1) => {
            for r in 0..h {
                let src_h = row(r as isize, -2, w + 5);
                let rows_hv = vrows(-2, r as isize, w + 5);
                row_avg_h_hv(src_h, rows_hv, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (2, 3) => {
            for r in 0..h {
                let src_h = row(r as isize + 1, -2, w + 5);
                let rows_hv = vrows(-2, r as isize, w + 5);
                row_avg_h_hv(src_h, rows_hv, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (1, 2) => {
            for r in 0..h {
                let rows_v = vrows(0, r as isize, w);
                let rows_hv = vrows(-2, r as isize, w + 5);
                row_avg_v_hv(rows_v, rows_hv, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (3, 2) => {
            for r in 0..h {
                let rows_v = vrows(1, r as isize, w);
                let rows_hv = vrows(-2, r as isize, w + 5);
                row_avg_v_hv(rows_v, rows_hv, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (1, 1) => {
            for r in 0..h {
                let src_h = row(r as isize, -2, w + 5);
                let rows_v = vrows(0, r as isize, w);
                row_avg_h_v(src_h, rows_v, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (3, 1) => {
            for r in 0..h {
                let src_h = row(r as isize, -2, w + 5);
                let rows_v = vrows(1, r as isize, w);
                row_avg_h_v(src_h, rows_v, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (1, 3) => {
            for r in 0..h {
                let src_h = row(r as isize + 1, -2, w + 5);
                let rows_v = vrows(0, r as isize, w);
                row_avg_h_v(src_h, rows_v, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        (3, 3) => {
            for r in 0..h {
                let src_h = row(r as isize + 1, -2, w + 5);
                let rows_v = vrows(1, r as isize, w);
                row_avg_h_v(src_h, rows_v, &mut dst[dst_off + r * dst_stride..], w);
            }
        }
        _ => unreachable!(),
    }
}

// ---------------------------------------------------------------------------
// Bi-prediction and weighted prediction of whole blocks (spec 8.4.2.3)
// ---------------------------------------------------------------------------

/// How two predictions combine:
/// `clip(((a * w0 + b * w1 + (1 << log2_denom)) >> (log2_denom + 1)) + offset)`.
#[derive(Clone, Copy)]
struct Weights {
    w0: i16,
    w1: i16,
    log2_denom: u32,
    offset: i16,
}

impl Weights {
    /// `None` when a sum might leave the range of a signed word. All the
    /// implicit weights fit: they are at most 128 and their sum is 64.
    #[inline(always)]
    fn new(w0: i32, w1: i32, log2_denom: u32, offset: i32) -> Option<Self> {
        let weight = -128..=128;
        if log2_denom > 7
            || !weight.contains(&w0)
            || !weight.contains(&w1)
            || !(-128..=127).contains(&offset)
        {
            return None;
        }
        let high = 255 * (w0.max(0) + w1.max(0)) + (1 << log2_denom);
        let low = 255 * (w0.min(0) + w1.min(0));
        (high <= i32::from(i16::MAX) && low >= i32::from(i16::MIN)).then_some(Weights {
            w0: w0 as i16,
            w1: w1 as i16,
            log2_denom,
            offset: offset as i16,
        })
    }

    /// Two equal weights without an offset: the rounded mean.
    #[inline(always)]
    fn is_mean(&self) -> bool {
        let one = 1 << self.log2_denom;
        self.offset == 0 && self.w0 == one && self.w1 == one
    }

    /// Whether both weights are signed bytes, for `pmaddubsw`.
    #[inline(always)]
    fn fits_bytes(&self) -> bool {
        self.w0 < 128 && self.w1 < 128
    }

    /// 16 samples. `BYTES` asks for `pmaddubsw`, which needs SSSE3 at
    /// compile time and `fits_bytes`; sums fit a word on both paths.
    #[inline(always)]
    unsafe fn apply<const BYTES: bool>(&self, a: __m128i, b: __m128i) -> __m128i {
        let zero = _mm_setzero_si128();
        let round = _mm_set1_epi16(1 << self.log2_denom);
        let shift = _mm_cvtsi32_si128(self.log2_denom as i32 + 1);
        let offset = _mm_set1_epi16(self.offset);
        let finish = |sum| _mm_add_epi16(_mm_sra_epi16(_mm_add_epi16(sum, round), shift), offset);
        #[cfg(target_feature = "ssse3")]
        if BYTES {
            let pair = _mm_set1_epi16(i16::from_le_bytes([self.w0 as u8, self.w1 as u8]));
            let low = _mm_maddubs_epi16(_mm_unpacklo_epi8(a, b), pair);
            let high = _mm_maddubs_epi16(_mm_unpackhi_epi8(a, b), pair);
            return _mm_packus_epi16(finish(low), finish(high));
        }
        let (w0, w1) = (_mm_set1_epi16(self.w0), _mm_set1_epi16(self.w1));
        let sum = |a, b| _mm_add_epi16(_mm_mullo_epi16(a, w0), _mm_mullo_epi16(b, w1));
        let low = sum(_mm_unpacklo_epi8(a, zero), _mm_unpacklo_epi8(b, zero));
        let high = sum(_mm_unpackhi_epi8(a, zero), _mm_unpackhi_epi8(b, zero));
        _mm_packus_epi16(finish(low), finish(high))
    }
}

/// Combine two packed predictions of `w * h` samples into a plane, 16
/// samples at a time whatever the width: a row of 16, two of 8 or four of 4.
/// Returns false, without writing, for the other blocks (the chroma of the
/// smallest partitions) and past 16 rows, which no partition has.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn combine_block(
    a: &[u8],
    b: &[u8],
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
    w: usize,
    h: usize,
    f: impl Fn(__m128i, __m128i) -> __m128i,
) -> bool {
    if !matches!(w, 4 | 8 | 16) || h == 0 || !h.is_multiple_of(16 / w) || h > 16 {
        return false;
    }
    let n = w * h;
    assert!(a.len() >= n && b.len() >= n);
    assert!(dst_off <= dst.len() && w <= dst.len() - dst_off);
    assert!(h == 1 || dst_stride <= (dst.len() - dst_off - w) / (h - 1));
    // SAFETY: SSE2 is always present on x86-64. n is a multiple of 16 and
    // both predictions hold n bytes. The last row of w bytes ends inside
    // `dst`, so that every row does. Rows are written in order.
    unsafe {
        let out = dst.as_mut_ptr().add(dst_off);
        for at in (0..n).step_by(16) {
            let load = |p: &[u8]| _mm_loadu_si128(p.as_ptr().add(at).cast());
            let v = f(load(a), load(b));
            let row = |i: usize| out.add((at / w + i) * dst_stride);
            match w {
                16 => _mm_storeu_si128(row(0).cast(), v),
                8 => {
                    _mm_storel_epi64(row(0).cast(), v);
                    _mm_storel_epi64(row(1).cast(), _mm_unpackhi_epi64(v, v));
                }
                _ => {
                    let put = |i, v| row(i).cast::<i32>().write_unaligned(_mm_cvtsi128_si32(v));
                    put(0, v);
                    put(1, _mm_srli_si128(v, 4));
                    put(2, _mm_srli_si128(v, 8));
                    put(3, _mm_srli_si128(v, 12));
                }
            }
        }
    }
    true
}

/// Combine `n` samples of two predictions, 16 at a time. Returns how many
/// were done: the last `n % 16` are left to the caller.
#[inline(always)]
fn combine_run(
    a: &[u8],
    b: &[u8],
    out: &mut [u8],
    f: impl Fn(__m128i, __m128i) -> __m128i,
) -> usize {
    let n = out.len().min(a.len()).min(b.len()) / 16 * 16;
    for at in (0..n).step_by(16) {
        // SAFETY: SSE2 is always present, and at + 16 is at most n, within
        // the three slices.
        unsafe {
            let load = |p: &[u8]| _mm_loadu_si128(p.as_ptr().add(at).cast());
            _mm_storeu_si128(out.as_mut_ptr().add(at).cast(), f(load(a), load(b)));
        }
    }
    n
}

/// Whether the scalar kernels have to run; the level is `Scalar` in tests
/// alone, a release build doesn't look it up.
#[inline(always)]
fn scalar_only() -> bool {
    cfg!(test) && level() == SimdLevel::Scalar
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
    // SAFETY: SSE2 is always present on x86-64.
    let mean = |a, b| unsafe { _mm_avg_epu8(a, b) };
    if scalar_only() || !combine_block(pred_l0, pred_l1, dst, dst_off, dst_stride, w, h, mean) {
        scalar::bi_pred_avg_strided(pred_l0, pred_l1, dst, dst_off, dst_stride, w, h);
    }
}

/// [`Weights`] applied to a block. Returns false, without writing, when the
/// block has no vector form.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn weigh_block(
    a: &[u8],
    b: &[u8],
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
    w: usize,
    h: usize,
    k: Weights,
) -> bool {
    // SAFETY: SSE2 is always present on x86-64, and `apply` compiles the
    // SSSE3 form only where that is a target feature too.
    if k.fits_bytes() {
        let f = |a, b| unsafe { k.apply::<true>(a, b) };
        combine_block(a, b, dst, dst_off, dst_stride, w, h, f)
    } else {
        let f = |a, b| unsafe { k.apply::<false>(a, b) };
        combine_block(a, b, dst, dst_off, dst_stride, w, h, f)
    }
}

/// Implicit weighted bi-prediction writing directly into a strided destination buffer.
#[allow(clippy::too_many_arguments)]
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
    weighted_bi_strided(
        pred_l0, pred_l1, dst, dst_off, dst_stride, w, h, 5, w0, 0, w1, 0,
    );
}

/// Explicit weighted bi-prediction writing directly into a strided destination buffer.
#[allow(clippy::too_many_arguments)]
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
    if !scalar_only() {
        if let Some(k) = Weights::new(w0, w1, log2_denom, (o0 + o1 + 1) >> 1) {
            if k.is_mean() {
                return bi_pred_avg_strided(pred_l0, pred_l1, dst, dst_off, dst_stride, w, h);
            }
            if weigh_block(pred_l0, pred_l1, dst, dst_off, dst_stride, w, h, k) {
                return;
            }
        }
    }
    scalar::weighted_bi_strided(
        pred_l0, pred_l1, dst, dst_off, dst_stride, w, h, log2_denom, w0, o0, w1, o1,
    );
}

/// Explicit weighted bi-prediction (spec 8.4.2.3.2), see `scalar::weighted_bi`.
#[allow(clippy::too_many_arguments)]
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
    let mut done = 0;
    if !scalar_only() {
        if let Some(k) = Weights::new(w0, w1, log2_denom, (o0 + o1 + 1) >> 1) {
            if k.is_mean() {
                return bi_pred_avg(pred_l0, pred_l1, output);
            }
            // SAFETY: as in `weigh_block`.
            done = if k.fits_bytes() {
                combine_run(pred_l0, pred_l1, output, |a, b| unsafe {
                    k.apply::<true>(a, b)
                })
            } else {
                combine_run(pred_l0, pred_l1, output, |a, b| unsafe {
                    k.apply::<false>(a, b)
                })
            };
        }
    }
    let (a, b, out) = (&pred_l0[done..], &pred_l1[done..], &mut output[done..]);
    scalar::weighted_bi(a, b, out, log2_denom, w0, o0, w1, o1);
}

/// Implicit weighted bi-prediction for B-slices, see `scalar::weighted_bi_implicit`.
pub fn weighted_bi_implicit(pred_l0: &[u8], pred_l1: &[u8], output: &mut [u8], w0: i32, w1: i32) {
    weighted_bi(pred_l0, pred_l1, output, 5, w0, 0, w1, 0);
}

/// Explicit weighted prediction from one list, see `scalar::weighted_uni`.
pub fn weighted_uni(pred: &mut [u8], log2_denom: u32, weight: i32, offset: i32) {
    let byte = -128..=127;
    if log2_denom <= 7 && offset == 0 && weight == 1 << log2_denom {
        return;
    }
    let mut done = 0;
    if log2_denom <= 7 && byte.contains(&weight) && byte.contains(&offset) && !scalar_only() {
        let (blocks, _) = pred.as_chunks_mut::<16>();
        done = 16 * blocks.len();
        // SAFETY: SSE2 is always present, and each access is one block of 16
        // bytes. The products fit a signed word, with the rounding term or,
        // when there is neither that nor a shift, with the offset.
        unsafe {
            let zero = _mm_setzero_si128();
            let round = _mm_set1_epi16(((1 << log2_denom) >> 1) as i16);
            let shift = _mm_cvtsi32_si128(log2_denom as i32);
            let (weight, offset) = (_mm_set1_epi16(weight as i16), _mm_set1_epi16(offset as i16));
            let half = |x| {
                let sum = _mm_add_epi16(_mm_mullo_epi16(x, weight), round);
                _mm_add_epi16(_mm_sra_epi16(sum, shift), offset)
            };
            for block in blocks {
                let x = _mm_loadu_si128(block.as_ptr().cast());
                let low = half(_mm_unpacklo_epi8(x, zero));
                let high = half(_mm_unpackhi_epi8(x, zero));
                _mm_storeu_si128(block.as_mut_ptr().cast(), _mm_packus_epi16(low, high));
            }
        }
    }
    scalar::weighted_uni(&mut pred[done..], log2_denom, weight, offset);
}

// ---------------------------------------------------------------------------
// Luma deblocking of 8-bit samples, in place, with SSE2 alone
// ---------------------------------------------------------------------------

/// `(a + b) >> 1` in each byte: `pavgb` without its rounding up.
#[inline(always)]
unsafe fn half_sum(a: __m128i, b: __m128i) -> __m128i {
    let odd = _mm_and_si128(_mm_xor_si128(a, b), _mm_set1_epi8(1));
    _mm_sub_epi8(_mm_avg_epu8(a, b), odd)
}

/// `|a - b|` in each byte.
#[inline(always)]
unsafe fn distance(a: __m128i, b: __m128i) -> __m128i {
    _mm_or_si128(_mm_subs_epu8(a, b), _mm_subs_epu8(b, a))
}

/// `|a - b| <= most` in each byte. SSE2 has no unsigned comparison: that is
/// `|a - b| - most` saturating to 0.
#[inline(always)]
unsafe fn near(a: __m128i, b: __m128i, most: __m128i) -> __m128i {
    _mm_cmpeq_epi8(_mm_subs_epu8(distance(a, b), most), _mm_setzero_si128())
}

/// The lines that the sample test lets through: `|p0 - q0| < alpha`,
/// `|p1 - p0| < beta` and `|q1 - q0| < beta`.
#[inline(always)]
unsafe fn filtered_lines([p1, p0, q0, q1]: [__m128i; 4], gap: __m128i, step: __m128i) -> __m128i {
    let sides = _mm_max_epu8(distance(p1, p0), distance(q1, q0));
    let over = _mm_or_si128(
        _mm_subs_epu8(sides, step),
        _mm_subs_epu8(distance(p0, q0), gap),
    );
    _mm_cmpeq_epi8(over, _mm_setzero_si128())
}

/// p0' and q0' of the normal filter: `p0 + delta` and `q0 - delta`, clipped,
/// delta = (((q0 - p0) << 2) + (p1 - q1) + 4) >> 3 clamped to `-tc..=tc`.
/// A line with a tc of 0 keeps its samples.
///
/// With a = q0 - p0 and b = p1 - q1, delta is
///   (a >> 1) + (((a & 1) + (b >> 2) + 1) >> 1)
/// and averaging a sample with the complement of another halves their
/// difference, offset by 128. So delta is half_a - origin, two bytes that
/// never saturate: a saturating subtraction each way gives its magnitude,
/// exact for any tc.
#[inline(always)]
unsafe fn normal_samples([p1, p0, q0, q1]: [__m128i; 4], tc: __m128i) -> (__m128i, __m128i) {
    let ones = _mm_set1_epi8(-1);
    let half_a = _mm_avg_epu8(q0, _mm_xor_si128(p0, ones)); // 128 + (a >> 1)
    let half_b = _mm_avg_epu8(p1, _mm_xor_si128(q1, ones)); // 128 + (b >> 1)
    let quarter_b = _mm_avg_epu8(half_b, _mm_set1_epi8(3)); // 66 + (b >> 2)
    let odd_a = _mm_and_si128(_mm_xor_si128(p0, q0), _mm_set1_epi8(1)); // a & 1
    let rest = _mm_avg_epu8(quarter_b, odd_a); // 33 + the second term
    let origin = _mm_sub_epi8(_mm_set1_epi8(161u8 as i8), rest); // 96 to 160
    let up = _mm_min_epu8(_mm_subs_epu8(half_a, origin), tc); // a positive delta
    let down = _mm_min_epu8(_mm_subs_epu8(origin, half_a), tc); // a negative one
    (
        _mm_subs_epu8(_mm_adds_epu8(p0, up), down),
        _mm_subs_epu8(_mm_adds_epu8(q0, down), up),
    )
}

/// `(2 * x1 + x0 + y1 + 2) >> 2`, the strong filter of one side next to a
/// textured block and of every chroma edge: 2 * x1 + 2 is even, so the bit
/// that `half_sum` drops never counts.
#[inline(always)]
unsafe fn weak_sample(x1: __m128i, x0: __m128i, y1: __m128i) -> __m128i {
    _mm_avg_epu8(x1, half_sum(x0, y1))
}

/// `a` where the mask is set, else `b`.
#[inline(always)]
unsafe fn select(mask: __m128i, a: __m128i, b: __m128i) -> __m128i {
    _mm_or_si128(_mm_and_si128(mask, a), _mm_andnot_si128(mask, b))
}

/// One round of a byte transpose. Number the 128 bytes with 7 bits, the
/// register first and the lane last: interleaving registers 4 apart rotates
/// every number left by one bit.
#[inline(always)]
unsafe fn interleave(v: [__m128i; 8]) -> [__m128i; 8] {
    [
        _mm_unpacklo_epi8(v[0], v[4]),
        _mm_unpackhi_epi8(v[0], v[4]),
        _mm_unpacklo_epi8(v[1], v[5]),
        _mm_unpackhi_epi8(v[1], v[5]),
        _mm_unpacklo_epi8(v[2], v[6]),
        _mm_unpackhi_epi8(v[2], v[6]),
        _mm_unpacklo_epi8(v[3], v[7]),
        _mm_unpackhi_epi8(v[3], v[7]),
    ]
}

/// The 8 columns of 16 rows of 8 bytes, `stride` apart from `base`: row i is
/// lane i. Caller guarantees that these rows are readable.
#[inline(always)]
unsafe fn load_columns(base: *const u8, stride: usize) -> [__m128i; 8] {
    let row = |i: usize| _mm_loadl_epi64(base.add(i * stride) as *const __m128i);
    // Interleaving rows i and i + 8 numbers the bytes by the 3 low bits of
    // the row, the column, then the high bit of the row. Three rotations
    // put the column first and the whole row last.
    let pairs = core::array::from_fn(|i| _mm_unpacklo_epi8(row(i), row(i + 8)));
    interleave(interleave(interleave(pairs)))
}

/// Write back the columns that `load_columns` reads. Caller guarantees that
/// these rows are writable.
#[inline(always)]
unsafe fn store_columns(base: *mut u8, stride: usize, columns: [__m128i; 8]) {
    // Three rotations turn column then row into row then column: register i
    // holds rows 2i and 2i + 1
    let pairs = interleave(interleave(interleave(columns)));
    let row = |i: usize| base.add(i * stride) as *mut __m128i;
    for (i, &pair) in pairs.iter().enumerate() {
        _mm_storel_epi64(row(2 * i), pair);
        _mm_storel_epi64(row(2 * i + 1), _mm_unpackhi_epi64(pair, pair));
    }
}

/// The strong filter where both sides of the edge are smooth: p2', p1', p0',
/// q0', q1' and q2' from p3 .. q3, for 8 lines in 16-bit lanes.
#[inline(always)]
unsafe fn strong_samples(s: [__m128i; 8]) -> [__m128i; 6] {
    let [p3, p2, p1, p0, q0, q1, q2, q3] = s;
    let two = _mm_set1_epi16(2);
    // Sums of four samples, plus 2: p2 to q0, p1 to q1 and p0 to q2
    let mid = _mm_add_epi16(_mm_add_epi16(p0, q0), two);
    let from_p1 = _mm_add_epi16(mid, p1);
    let p_sum = _mm_add_epi16(from_p1, p2);
    let centre = _mm_add_epi16(from_p1, q1);
    let q_sum = _mm_add_epi16(_mm_add_epi16(mid, q1), q2);
    // (2x3 + 3x2 + x1 + x0 + y0 + 4) >> 3, `sum` being x2 + x1 + x0 + y0 + 2
    let outer = |x3: __m128i, x2: __m128i, sum: __m128i| {
        let twice = _mm_slli_epi16(_mm_add_epi16(x3, x2), 1);
        _mm_srli_epi16(_mm_add_epi16(_mm_add_epi16(twice, sum), two), 3)
    };
    [
        outer(p3, p2, p_sum),
        _mm_srli_epi16(p_sum, 2),
        // (p2 + 2p1 + 2p0 + 2q0 + q1 + 4) >> 3, and its mirror
        _mm_srli_epi16(_mm_add_epi16(p_sum, centre), 3),
        _mm_srli_epi16(_mm_add_epi16(q_sum, centre), 3),
        _mm_srli_epi16(q_sum, 2),
        outer(q3, q2, q_sum),
    ]
}

// Luma edges, then pairs of chroma edges, that the calling thread filtered
// with SSE2, for the test that pictures do take this path
#[cfg(test)]
std::thread_local! {
    static SSE2_EDGES: core::cell::Cell<[usize; 2]> = const { core::cell::Cell::new([0; 2]) };
}

#[cfg(test)]
fn count_edge(kind: usize) {
    let mut edges = SSE2_EDGES.get();
    edges[kind] += 1;
    SSE2_EDGES.set(edges);
}

/// Luma deblocking of the 16 lines of one edge, in place; see
/// `scalar::luma_edge`, which gives the same samples as long as rows don't
/// overlap. All lines are processed at once, the per-line decisions applied
/// as lane masks, as in the NEON kernel. The usual filter works on bytes
/// throughout and writes back the four samples it can change. Nothing is
/// written when no line passes the sample test.
#[inline(never)]
pub fn deblock_luma_edge<const VERTICAL: bool, const STRONG: bool>(
    plane: &mut [u8],
    off: usize,
    stride: usize,
    limits: EdgeLimits,
    tc: [u8; 4],
) {
    // The level is `Scalar` in tests alone: a release build doesn't look it
    // up for every edge
    if cfg!(test) && level() == SimdLevel::Scalar {
        return scalar::deblock_luma_edge::<VERTICAL, STRONG>(plane, off, stride, limits, tc);
    }
    let (across, along) = if VERTICAL { (1, stride) } else { (stride, 1) };
    let Some(first) = edge_start(plane.len(), off, (4, across), (16, along)) else {
        return;
    };
    #[cfg(test)]
    count_edge(0);
    // SAFETY: SSE2 is always present on x86-64. `edge_start` found the 8
    // samples of all 16 lines in the plane, and every load and store is
    // inside: 8 bytes in each of 16 rows for a vertical edge, 16 bytes in
    // each of 8 for a horizontal one. None needs an alignment.
    unsafe {
        let base = plane.as_mut_ptr().add(first);
        let row = |i: usize| base.add(i * stride);
        let put_row = |k: usize, v: __m128i| _mm_storeu_si128(row(k) as *mut __m128i, v);
        let samples = if VERTICAL {
            load_columns(base, stride)
        } else {
            core::array::from_fn(|k| _mm_loadu_si128(row(k) as *const __m128i))
        };
        let [p3, p2, p1, p0, q0, q1, q2, q3] = samples;
        let inner = [p1, p0, q0, q1];
        let step = _mm_set1_epi8(limits.step as i8);
        let pass = filtered_lines(inner, _mm_set1_epi8(limits.gap as i8), step);
        if !STRONG {
            // A byte per 4 lines to one per line: tC0 + 1, 0 leaves a line
            let tc = _mm_cvtsi32_si128(i32::from_le_bytes(tc));
            let tc = _mm_unpacklo_epi8(tc, tc);
            let tc = _mm_and_si128(_mm_unpacklo_epi16(tc, tc), pass);
            let idle = _mm_cmpeq_epi8(tc, _mm_setzero_si128());
            if _mm_movemask_epi8(idle) == 0xffff {
                return;
            }
            let (ap, aq) = (near(p2, p0, step), near(q2, q0, step));
            let tc0 = _mm_subs_epu8(tc, _mm_set1_epi8(1));
            // p1' = clamp((p2 + mid) >> 1, p1 - tc0, p1 + tc0), mid = (p0 + q0 + 1) >> 1
            let mid = _mm_avg_epu8(p0, q0);
            let toward_mid = |x2: __m128i, x1: __m128i, close: __m128i| {
                let limit = _mm_and_si128(tc0, close);
                let x = _mm_max_epu8(half_sum(x2, mid), _mm_subs_epu8(x1, limit));
                _mm_min_epu8(x, _mm_adds_epu8(x1, limit))
            };
            let (np1, nq1) = (toward_mid(p2, p1, ap), toward_mid(q2, q1, aq));
            // tC0 + ap + aq in the lines to filter (a true mask is -1)
            let tc = _mm_andnot_si128(idle, _mm_sub_epi8(_mm_sub_epi8(tc0, ap), aq));
            let (np0, nq0) = normal_samples(inner, tc);
            if VERTICAL {
                // p1, p0, q0 and q1 of each row
                let p = (_mm_unpacklo_epi8(np1, np0), _mm_unpackhi_epi8(np1, np0));
                let q = (_mm_unpacklo_epi8(nq0, nq1), _mm_unpackhi_epi8(nq0, nq1));
                // `v` holds rows i to i + 3
                let put = |i: usize, v: __m128i| {
                    let at = |i: usize| row(i).add(2).cast::<i32>();
                    at(i).write_unaligned(_mm_cvtsi128_si32(v));
                    at(i + 1).write_unaligned(_mm_cvtsi128_si32(_mm_srli_si128(v, 4)));
                    at(i + 2).write_unaligned(_mm_cvtsi128_si32(_mm_srli_si128(v, 8)));
                    at(i + 3).write_unaligned(_mm_cvtsi128_si32(_mm_srli_si128(v, 12)));
                };
                put(0, _mm_unpacklo_epi16(p.0, q.0));
                put(4, _mm_unpackhi_epi16(p.0, q.0));
                put(8, _mm_unpacklo_epi16(p.1, q.1));
                put(12, _mm_unpackhi_epi16(p.1, q.1));
            } else {
                put_row(2, np1);
                put_row(3, np0);
                put_row(4, nq0);
                put_row(5, nq1);
            }
            return;
        }

        if _mm_movemask_epi8(pass) == 0 {
            return;
        }
        // A gap under (alpha >> 2) + 2 and a side that is smooth up to p2 or
        // q2: more samples change
        let small = _mm_set1_epi8(((i32::from(limits.gap) + 1) >> 2) as i8 + 1);
        let flat = _mm_and_si128(pass, near(p0, q0, small));
        let sp = _mm_and_si128(flat, near(p2, p0, step));
        let sq = _mm_and_si128(flat, near(q2, q0, step));
        let low = strong_samples(samples.map(widen8));
        let high = strong_samples(samples.map(widen8_hi));
        let wide = |k: usize| _mm_packus_epi16(low[k], high[k]);

        let np2 = select(sp, wide(0), p2);
        let np1 = select(sp, wide(1), p1);
        let np0 = select(sp, wide(2), select(pass, weak_sample(p1, p0, q1), p0));
        let nq0 = select(sq, wide(3), select(pass, weak_sample(q1, q0, p1), q0));
        let nq1 = select(sq, wide(4), q1);
        let nq2 = select(sq, wide(5), q2);
        if VERTICAL {
            store_columns(base, stride, [p3, np2, np1, np0, nq0, nq1, nq2, q3]);
        } else {
            // p3 and q3 never change
            put_row(1, np2);
            put_row(2, np1);
            put_row(3, np0);
            put_row(4, nq0);
            put_row(5, nq1);
            put_row(6, nq2);
        }
    }
}

// ---------------------------------------------------------------------------
// Chroma deblocking of 8-bit samples, in place, with SSE2 alone
// ---------------------------------------------------------------------------

/// Chroma deblocking of 8 lines of one edge in each of two planes, in place;
/// see `scalar::chroma_edges`, which gives the same samples as long as rows
/// don't overlap. The 8 lines of `u` then the 8 of `v` are the lanes of one
/// register.
#[inline(never)]
pub fn deblock_chroma_edges<const VERTICAL: bool, const STRONG: bool>(
    u: &mut [u8],
    v: &mut [u8],
    off: usize,
    stride: usize,
    limits: [EdgeLimits; 2],
    tc: [[u8; 4]; 2],
) {
    // As for the luma: `Scalar` in tests alone
    if cfg!(test) && level() == SimdLevel::Scalar {
        return scalar::deblock_chroma_edges::<VERTICAL, STRONG>(u, v, off, stride, limits, tc);
    }
    let (across, along) = if VERTICAL { (1, stride) } else { (stride, 1) };
    let len = u.len().min(v.len());
    let Some(first) = edge_start(len, off, (2, across), (8, along)) else {
        return;
    };
    #[cfg(test)]
    count_edge(1);
    // SAFETY: SSE2 is always present on x86-64. `edge_start` found the 4
    // samples of the 8 lines in both planes, and every load and store is
    // inside: 4 bytes in each of 8 rows for a vertical edge, 8 bytes in each
    // of 4 for a horizontal one. None needs an alignment.
    unsafe {
        let (u, v) = (u.as_mut_ptr().add(first), v.as_mut_ptr().add(first));
        let inner = if VERTICAL {
            // Columns p1, p0 then q0, q1 of the 8 rows of a plane
            let columns = |base: *mut u8| {
                let row = |i: usize| {
                    _mm_cvtsi32_si128(base.add(i * stride).cast::<i32>().read_unaligned())
                };
                // Rows i, i + 4 give rows 0 2 4 6 and 1 3 5 7 of each
                // column, then all of them in order
                let pair = |i: usize| _mm_unpacklo_epi8(row(i), row(i + 4));
                let even = _mm_unpacklo_epi8(pair(0), pair(2));
                let odd = _mm_unpacklo_epi8(pair(1), pair(3));
                (_mm_unpacklo_epi8(even, odd), _mm_unpackhi_epi8(even, odd))
            };
            let ((up, uq), (vp, vq)) = (columns(u), columns(v));
            [
                _mm_unpacklo_epi64(up, vp),
                _mm_unpackhi_epi64(up, vp),
                _mm_unpacklo_epi64(uq, vq),
                _mm_unpackhi_epi64(uq, vq),
            ]
        } else {
            core::array::from_fn(|k| {
                let row = |base: *mut u8| _mm_loadl_epi64(base.add(k * stride).cast());
                _mm_unpacklo_epi64(row(u), row(v))
            })
        };
        // The limits of `u` in the low half, those of `v` in the high one
        let [a, b] = limits;
        let both = _mm_cvtsi32_si128(i32::from_le_bytes([a.gap, a.step, b.gap, b.step]));
        let both = _mm_unpacklo_epi8(both, both);
        let gap = _mm_shufflelo_epi16::<0b10_10_00_00>(both);
        let step = _mm_shufflelo_epi16::<0b11_11_01_01>(both);
        let (gap, step) = (_mm_unpacklo_epi32(gap, gap), _mm_unpacklo_epi32(step, step));
        // A byte per 2 lines to one per line: tC0 + 1 is tC here
        let [low, high] = tc.map(u32::from_le_bytes);
        let tc = _mm_cvtsi64_si128((u64::from(low) | u64::from(high) << 32) as i64);
        let pass = filtered_lines(inner, gap, step);
        let tc = _mm_and_si128(_mm_unpacklo_epi8(tc, tc), pass);
        let idle = _mm_cmpeq_epi8(tc, _mm_setzero_si128());
        if _mm_movemask_epi8(idle) == 0xffff {
            return;
        }
        let (p0, q0) = if STRONG {
            let [p1, p0, q0, q1] = inner;
            (
                select(idle, p0, weak_sample(p1, p0, q1)),
                select(idle, q0, weak_sample(q1, q0, p1)),
            )
        } else {
            normal_samples(inner, tc)
        };
        if VERTICAL {
            // p0 and q0 of each row, four rows per half register
            let put = |base: *mut u8, pairs: __m128i| {
                let halves = [pairs, _mm_unpackhi_epi64(pairs, pairs)];
                for (h, half) in halves.into_iter().enumerate() {
                    let bits = _mm_cvtsi128_si64(half) as u64;
                    for i in 0..4 {
                        let at = base.add((4 * h + i) * stride + 1).cast::<u16>();
                        at.write_unaligned((bits >> (16 * i)) as u16);
                    }
                }
            };
            put(u, _mm_unpacklo_epi8(p0, q0));
            put(v, _mm_unpackhi_epi8(p0, q0));
        } else {
            for (k, x) in [(1, p0), (2, q0)] {
                _mm_storel_epi64(u.add(k * stride).cast(), x);
                _mm_storel_epi64(v.add(k * stride).cast(), _mm_unpackhi_epi64(x, x));
            }
        }
    }
}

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
    // SAFETY: SSE2 is part of x86-64. Each load reads 16 bytes (four vectors)
    // or 4 bytes (one) of a 64-byte array.
    unsafe {
        let load = |mb: &[[i16; 2]; 16], i: usize| _mm_loadu_si128(mb.as_ptr().add(4 * i).cast());
        // Two rows of blocks: vectors 0 1 4 5, then 2 3 6 7
        let half = |mb: &[[i16; 2]; 16], i: usize| {
            let (a, b) = (load(mb, 2 * i), load(mb, 2 * i + 1));
            [_mm_unpacklo_epi64(a, b), _mm_unpackhi_epi64(a, b)]
        };
        let rows = |mb| {
            let ([a, b], [c, d]) = (half(mb, 0), half(mb, 1));
            [a, b, c, d]
        };
        // |d| <= r if d + r is in 0..=2r. Saturated differences are far too.
        let reach = _mm_set1_epi32(i32::from(limit_y - 1) << 16 | 3);
        let span = _mm_add_epi16(reach, reach);
        // All ones if both components are close
        let close = |a, b| {
            let far = _mm_subs_epu16(_mm_add_epi16(_mm_subs_epi16(a, b), reach), span);
            _mm_cmpeq_epi32(far, _mm_setzero_si128())
        };
        let far_blocks = |close: [__m128i; 4]| {
            let a = _mm_packs_epi32(close[0], close[1]);
            let b = _mm_packs_epi32(close[2], close[3]);
            !(_mm_movemask_epi8(_mm_packs_epi16(a, b)) as u16)
        };

        let (q, p) = (rows(cur), rows(across));
        let [_, t] = half(top, 1);
        // The last vector of the row on the left, then the first three
        let beside = |r: usize, last: usize| {
            let last = _mm_loadu_si32(left.as_ptr().add(last).cast());
            _mm_or_si128(_mm_slli_si128::<4>(p[r]), last)
        };
        [
            far_blocks([
                close(q[0], beside(0, 5)),
                close(q[1], beside(1, 7)),
                close(q[2], beside(2, 13)),
                close(q[3], beside(3, 15)),
            ]),
            far_blocks([
                close(q[0], t),
                close(q[1], p[0]),
                close(q[2], p[1]),
                close(q[3], p[2]),
            ]),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    /// Deterministic xorshift PRNG for differential tests.
    struct Rng(u64);
    impl Rng {
        fn next_u32(&mut self) -> u32 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x as u32
        }
        fn byte(&mut self) -> u8 {
            (self.next_u32() >> 24) as u8
        }
        /// Biased towards 0 and 255 to exercise saturation paths.
        fn byte_biased(&mut self) -> u8 {
            match self.next_u32() % 4 {
                0 => 0,
                1 => 255,
                _ => self.byte(),
            }
        }
        fn bytes(&mut self, n: usize) -> Vec<u8> {
            (0..n).map(|_| self.byte_biased()).collect()
        }
    }

    /// Serialize tests that toggle the global force-scalar switch.
    static PATH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn with_both_paths<T>(f: impl Fn() -> T) -> (T, T) {
        let _guard = PATH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_force_scalar(true);
        let scalar = f();
        set_force_scalar(false);
        let simd = f();
        (scalar, simd)
    }

    fn cmp(name: &str, w: usize, a: &[u8], b: &[u8]) {
        assert_eq!(a.len(), b.len(), "{name} length mismatch at w={w}");
        for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
            assert_eq!(x, y, "{name} mismatch at w={w} index {i}: {x} != {y}");
        }
    }

    fn rows6(bufs: &[Vec<u8>]) -> [&[u8]; 6] {
        [&bufs[0], &bufs[1], &bufs[2], &bufs[3], &bufs[4], &bufs[5]]
    }

    #[test]
    fn differential_row_half_pel_h() {
        let mut rng = Rng(0x5eed_1234);
        for w in 1..=33usize {
            let src = rng.bytes(w + 5);
            let (a, b) = with_both_paths(|| {
                let mut out = vec![0u8; w];
                row_half_pel_h(&src, &mut out, w);
                out
            });
            cmp("row_half_pel_h", w, &a, &b);
        }
    }

    #[test]
    fn differential_row_half_pel_v() {
        let mut rng = Rng(0x5eed_5678);
        for w in 1..=33usize {
            let bufs: Vec<Vec<u8>> = (0..6).map(|_| rng.bytes(w)).collect();
            let rows = rows6(&bufs);
            let (a, b) = with_both_paths(|| {
                let mut out = vec![0u8; w];
                row_half_pel_v(rows, &mut out, w);
                out
            });
            cmp("row_half_pel_v", w, &a, &b);
        }
    }

    #[test]
    fn differential_row_half_pel_hv() {
        let mut rng = Rng(0x5eed_9abc);
        for w in 1..=33usize {
            let bufs: Vec<Vec<u8>> = (0..6).map(|_| rng.bytes(w + 5)).collect();
            let rows = rows6(&bufs);
            let (a, b) = with_both_paths(|| {
                let mut out = vec![0u8; w];
                row_half_pel_hv(rows, &mut out, w);
                out
            });
            cmp("row_half_pel_hv", w, &a, &b);
        }
    }

    #[test]
    fn differential_qpel_avg_kernels() {
        let mut rng = Rng(0x5eed_def0);
        for w in 1..=33usize {
            let int_row = rng.bytes(w);
            let src_h = rng.bytes(w + 5);
            let rv: Vec<Vec<u8>> = (0..6).map(|_| rng.bytes(w)).collect();
            let rhv: Vec<Vec<u8>> = (0..6).map(|_| rng.bytes(w + 5)).collect();
            let rows_v = rows6(&rv);
            let rows_hv = rows6(&rhv);

            let run = |name: &str, f: &dyn Fn(&mut [u8])| {
                let (a, b) = with_both_paths(|| {
                    let mut out = vec![0u8; w];
                    f(&mut out);
                    out
                });
                cmp(name, w, &a, &b);
            };
            run("row_avg_int_h", &|o| row_avg_int_h(&int_row, &src_h, o, w));
            run("row_avg_h_int", &|o| row_avg_h_int(&src_h, &int_row, o, w));
            run("row_avg_int_v", &|o| row_avg_int_v(&int_row, rows_v, o, w));
            run("row_avg_h_v", &|o| row_avg_h_v(&src_h, rows_v, o, w));
            run("row_avg_h_hv", &|o| row_avg_h_hv(&src_h, rows_hv, o, w));
            run("row_avg_v_hv", &|o| row_avg_v_hv(rows_v, rows_hv, o, w));
        }
    }

    #[test]
    fn differential_chroma_bilinear_block() {
        let mut rng = Rng(0x5eed_1111);
        for frac_x in 0..8i32 {
            for frac_y in 0..8i32 {
                if frac_x == 0 && frac_y == 0 {
                    continue;
                }
                let weights = [
                    (8 - frac_x) * (8 - frac_y),
                    frac_x * (8 - frac_y),
                    (8 - frac_x) * frac_y,
                    frac_x * frac_y,
                ]
                .map(|w| w as u8);
                for (bw, bh) in [(2, 4), (4, 2), (4, 4), (4, 8), (8, 4), (8, 8), (8, 16)] {
                    let w = bw + 3;
                    let top_off = 3;
                    let plane: Vec<u8> =
                        (0..top_off + bh * w + bw + 1).map(|_| rng.byte()).collect();
                    let (a, b) = with_both_paths(|| {
                        let mut out = vec![0u8; bw * bh];
                        chroma_bilinear_block(&plane, top_off, w, bw, bh, &mut out, 0, bw, weights);
                        out
                    });
                    cmp(
                        "chroma_bilinear_block",
                        frac_x as usize * 8 + frac_y as usize,
                        &a,
                        &b,
                    );
                }
            }
        }
    }

    #[test]
    fn differential_bi_pred_avg() {
        let mut rng = Rng(0x5eed_2222);
        for n in [1usize, 2, 7, 15, 16, 17, 31, 32, 33, 255, 256] {
            let a = rng.bytes(n);
            let b = rng.bytes(n);
            let (x, y) = with_both_paths(|| {
                let mut out = vec![0u8; n];
                bi_pred_avg(&a, &b, &mut out);
                out
            });
            cmp("bi_pred_avg", n, &x, &y);
        }
    }

    #[test]
    fn saturation_extremes() {
        fn mk6(row: &[u8]) -> [&[u8]; 6] {
            [row, row, row, row, row, row]
        }
        for w in [4usize, 8, 16] {
            let zeros_h = vec![0u8; w + 5];
            let maxs_h = vec![255u8; w + 5];
            let zeros_r = vec![0u8; w];
            let maxs_r = vec![255u8; w];
            for src in [&zeros_h, &maxs_h] {
                let (a, b) = with_both_paths(|| {
                    let mut out = vec![0u8; w];
                    row_half_pel_h(src, &mut out, w);
                    out
                });
                cmp("h extreme", w, &a, &b);
            }
            for rows in [mk6(&zeros_r), mk6(&maxs_r)] {
                let (a, b) = with_both_paths(|| {
                    let mut out = vec![0u8; w];
                    row_half_pel_v(rows, &mut out, w);
                    out
                });
                cmp("v extreme", w, &a, &b);
            }
            for rows in [mk6(&zeros_h), mk6(&maxs_h)] {
                let (a, b) = with_both_paths(|| {
                    let mut out = vec![0u8; w];
                    row_half_pel_hv(rows, &mut out, w);
                    out
                });
                cmp("hv extreme", w, &a, &b);
            }
        }
    }

    /// Every implicit weight on every pair of samples.
    #[test]
    fn sse2_implicit_weights_match_scalar_on_all_samples() {
        let b: Vec<u8> = (0..=255).collect();
        for w0 in -64..=128 {
            for x in 0..=255u8 {
                let (mut got, mut want) = ([0; 256], [0; 256]);
                weighted_bi_implicit(&[x; 256], &b, &mut got, w0, 64 - w0);
                scalar::weighted_bi_implicit(&[x; 256], &b, &mut want, w0, 64 - w0);
                assert!(got == want, "w0={w0} a={x}");
            }
        }
    }

    /// Every size, any stride and any parameters, those of the standard or
    /// not, on slices that end at the last sample.
    #[test]
    fn sse2_explicit_weights_match_scalar() {
        let mut rng = Rng(0x5eed_3200);
        for _ in 0..30_000 {
            let mut below = |n: u32| (rng.next_u32() % n) as i32;
            let w = [1, 2, 3, 4, 4, 5, 8, 8, 15, 16, 16, 17][below(12) as usize];
            let (h, off) = (below(18) as usize, below(7) as usize);
            let stride = if below(4) == 0 {
                below(16)
            } else {
                17 + below(9)
            } as usize;
            let denom = below(9) as u32;
            let mut params = || match below(5) {
                0 => (1 << denom, 0),
                1 => (below(2000) - 1000, below(2000) - 1000),
                _ => (below(260) - 130, below(260) - 130),
            };
            let ((w0, o0), (w1, o1)) = (params(), params());

            let (a, b) = (rng.bytes(w * h), rng.bytes(w * h));
            let len = off + h.saturating_sub(1) * stride + w;
            let (mut got, mut want) = (vec![0x5A; len], vec![0x5A; len]);
            weighted_bi_strided(&a, &b, &mut got, off, stride, w, h, denom, w0, o0, w1, o1);
            scalar::weighted_bi_strided(
                &a, &b, &mut want, off, stride, w, h, denom, w0, o0, w1, o1,
            );
            assert_eq!(
                got, want,
                "{w}x{h} stride={stride} d={denom} {w0} {o0} {w1} {o1}"
            );

            let (mut got, mut want) = (a.clone(), a.clone());
            weighted_bi(&a, &b, &mut got, denom, w0, o0, w1, o1);
            scalar::weighted_bi(&a, &b, &mut want, denom, w0, o0, w1, o1);
            assert_eq!(got, want, "n={} d={denom} {w0} {o0} {w1} {o1}", w * h);

            let (mut got, mut want) = (a.clone(), a);
            weighted_uni(&mut got, denom, w0, o0);
            scalar::weighted_uni(&mut want, denom, w0, o0);
            assert_eq!(got, want, "n={} d={denom} {w0} {o0}", w * h);
        }
    }

    #[test]
    #[should_panic(expected = "assertion failed")]
    fn sse2_block_past_the_plane_is_refused() {
        bi_pred_avg_strided(&[0; 64], &[0; 64], &mut [0; 3 + 7 * 20 + 7], 3, 20, 8, 8);
    }

    #[test]
    #[should_panic(expected = "assertion failed")]
    fn sse2_block_from_a_short_prediction_is_refused() {
        weighted_bi_implicit_strided(&[0; 64], &[0; 63], &mut [0; 160], 0, 20, 8, 8, 20, 44);
    }

    /// 15 times this stride wraps around to 14.
    #[test]
    #[should_panic(expected = "assertion failed")]
    fn sse2_block_with_a_wrapping_stride_is_refused() {
        let stride = usize::MAX / 15 + 1;
        bi_pred_avg_strided(&[0; 256], &[0; 256], &mut [0; 512], 0, stride, 16, 16);
    }

    /// Whole pictures through the deblocking pass of the decoder: it does
    /// call the SSE2 kernel, and gives the samples of the scalar path.
    #[test]
    fn sse2_pictures_match_on_both_paths() {
        use crate::deblock::{filter_frame_params, Blocks, MbInfo, MbType};
        use crate::decoder::Frame;

        const COLS: usize = 5;
        const ROWS: usize = 4;
        let mut rng = Rng(0x5eed_3003);
        for qp_y in 16..=51 {
            // Strengths 3 and 4 beside an intra MB, 2 where there are
            // coefficients, 1 where only the motion changes
            let mbs: Vec<MbInfo> = (0..COLS * ROWS)
                .map(|_| MbInfo {
                    mb_type: if rng.next_u32().is_multiple_of(4) {
                        MbType::Intra
                    } else {
                        MbType::Inter
                    },
                    qp_y,
                    coded: (rng.next_u32() & rng.next_u32()) as u16,
                    is_8x8dct: rng.next_u32().is_multiple_of(2),
                    ..Default::default()
                })
                .collect();
            let mut mvs = vec![[0; 2]; 16 * COLS * ROWS];
            for mb in mvs.chunks_exact_mut(16) {
                mb.fill([(rng.next_u32() % 2 * 8) as i16, 0]);
            }
            let blocks = Blocks {
                info: &mbs,
                mv: [&mvs, &mvs],
            };
            let mut samples = |n: usize| -> Vec<u8> {
                (0..n).map(|_| (100 + rng.next_u32() % 10) as u8).collect()
            };
            let y = samples(256 * COLS * ROWS);
            let (u, v) = (samples(64 * COLS * ROWS), samples(64 * COLS * ROWS));
            let ((reference, none), (simd, edges)) = with_both_paths(|| {
                let before = SSE2_EDGES.get();
                let mut frame = Frame {
                    width: 16 * COLS as u32,
                    height: 16 * ROWS as u32,
                    y: y.clone(),
                    u: u.clone(),
                    v: v.clone(),
                    pic_order_cnt: 0,
                    chroma_format: Default::default(),
                    bit_depth: 8,
                };
                filter_frame_params(&mut frame, blocks, COLS, 0, 0, 0, 0);
                let after = SSE2_EDGES.get();
                let edges = [after[0] - before[0], after[1] - before[1]];
                ([frame.y, frame.u, frame.v], edges)
            });
            assert!(
                none == [0; 2] && edges[0] > 0 && edges[1] > 0,
                "qp={qp_y}: {none:?}, then {edges:?} SSE2 edges"
            );
            assert!(simd == reference, "qp={qp_y}");
            let same = simd[0] == y || simd[1] == u || simd[2] == v;
            assert!(qp_y < 40 || !same, "a plane is unchanged at qp={qp_y}");
        }
    }
}
