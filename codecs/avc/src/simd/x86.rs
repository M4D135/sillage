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
//! The 8-bit luma deblocking filter is the SSE2 counterpart of the one in
//! `neon.rs`. Chroma deblocking still runs the scalar kernels here.

// Whether an SSE2 intrinsic call needs an `unsafe` block depends on the
// toolchain's target_feature rules; keep the blocks and silence the lint
// where they turn out to be redundant.
#![allow(unused_unsafe)]

use core::arch::x86_64::*;

use crate::inter_pred::{avg, clip_u8, fir6};
use crate::once::OnceLock;

use super::scalar::{self, hv_sample, v_sample};

pub use super::scalar::{
    deblock_chroma_lines, deblock_chroma_pair, load_edge_lines_v, store_edge_lines_v, weighted_bi,
    weighted_bi_implicit, weighted_bi_implicit_strided, weighted_bi_strided, weighted_uni,
};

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
/// The SIMD path uses `pmaddubsw` (SSSE3) and runs only when SSSE3 was
/// detected at runtime; otherwise the scalar reference is used.
#[allow(clippy::too_many_arguments)]
pub fn chroma_bilinear_block(
    ref_plane: &[u8],
    top_off: usize,
    ref_width: usize,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
    c00: u8,
    c01: u8,
    c10: u8,
    c11: u8,
) {
    if block_w == 0 || block_h == 0 {
        return;
    }
    if level() >= SimdLevel::Ssse3 && matches!(block_w, 4 | 8) {
        let span = block_h
            .checked_mul(ref_width)
            .and_then(|n| n.checked_add(block_w))
            .expect("chroma span");
        assert!(top_off < ref_plane.len() && span < ref_plane.len() - top_off);
        assert!(block_h <= output.len() / block_w);
        // SAFETY: SSSE3 is available, all rows include the final neighbour,
        // and the destination has block_h complete rows.
        unsafe {
            ssse3_chroma_bilinear_block(
                ref_plane, top_off, ref_width, block_w, block_h, output, c00, c01, c10, c11,
            )
        }
    } else {
        scalar::chroma_bilinear_block(
            ref_plane, top_off, ref_width, block_w, block_h, output, c00, c01, c10, c11,
        );
    }
}

#[allow(clippy::too_many_arguments)]
#[target_feature(enable = "ssse3")]
#[inline(never)]
unsafe fn ssse3_chroma_bilinear_block(
    ref_plane: &[u8],
    top_off: usize,
    ref_width: usize,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
    c00: u8,
    c01: u8,
    c10: u8,
    c11: u8,
) {
    // Weight vectors as u8 pairs for maddubs: [c00, c01] and [c10, c11].
    let wa = _mm_set1_epi16(((c01 as i16) << 8) | c00 as i16);
    let wb = _mm_set1_epi16(((c11 as i16) << 8) | c10 as i16);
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
    let base = ref_plane.as_ptr().add(top_off);
    let mut above = pairs(base);
    let bias = _mm_set1_epi16(32);
    for row in 0..block_h {
        let below = pairs(base.add((row + 1) * ref_width));
        let a = _mm_maddubs_epi16(above, wa);
        let b = _mm_maddubs_epi16(below, wb);
        let sum = _mm_add_epi16(_mm_add_epi16(a, b), bias);
        let word = _mm_srli_epi16::<6>(sum);
        let bytes = _mm_packus_epi16(word, word);
        let dst = output.as_mut_ptr().add(row * block_w);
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
/// destination buffer.
#[allow(clippy::too_many_arguments)]
pub fn luma_mc_block(
    ref_y: &[u8],
    src_stride: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    frac_x: i32,
    frac_y: i32,
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
) {
    let row = |dy: isize, dx: isize, len: usize| -> &[u8] {
        let off = (y as isize + dy) as usize * src_stride + (x as isize + dx) as usize;
        &ref_y[off..off + len]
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

/// Bi-prediction averaging writing directly into a strided destination buffer.
#[allow(clippy::too_many_arguments)]
pub fn bi_pred_avg_strided(
    pred_l0: &[u8],
    pred_l1: &[u8],
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
    w: usize,
    h: usize,
) {
    for r in 0..h {
        let src = r * w..r * w + w;
        let out = dst_off + r * dst_stride..dst_off + r * dst_stride + w;
        bi_pred_avg(&pred_l0[src.clone()], &pred_l1[src], &mut dst[out]);
    }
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

/// Luma deblocking of the 16 lines of one edge, in place; see
/// `scalar::deblock_luma_edge`. Whatever that one accepts gives the same
/// samples here.
#[inline]
pub fn deblock_luma_edge<const VERTICAL: bool>(
    edge: &mut [u8],
    stride: usize,
    bs: u128,
    tc0: u128,
    alpha: i32,
    beta: i32,
) {
    // Where rows overlap, which those of a picture never do, the order of
    // the scalar stores shows. The level is `Scalar` in tests alone: a
    // release build doesn't look it up for every edge.
    let width = if VERTICAL { 8 } else { 16 };
    if stride < width || (cfg!(test) && level() == SimdLevel::Scalar) {
        return scalar::deblock_luma_edge::<VERTICAL>(edge, stride, bs, tc0, alpha, beta);
    }
    sse2_luma_edge::<VERTICAL>(edge, stride, bs, tc0, alpha, beta);
}

// Edges that the calling thread filtered with SSE2, for the test that
// pictures do take this path
#[cfg(test)]
std::thread_local! {
    static SSE2_EDGES: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// [`deblock_luma_edge`] for rows that don't overlap. All 16 lines are
/// processed at once, the per-line decisions applied as lane masks, as in
/// the NEON kernel.
///
/// Real edges have bS 4 everywhere or nowhere, so only the filter that is
/// needed runs: the usual one works on bytes throughout and writes back the
/// four samples it can change. Nothing is written when no line passes the
/// sample test.
#[inline(never)]
fn sse2_luma_edge<const VERTICAL: bool>(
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
    #[cfg(test)]
    SSE2_EDGES.set(SSE2_EDGES.get() + 1);
    if alpha <= 0 || beta <= 0 {
        return;
    }
    // SAFETY: SSE2 is always present on x86-64. The assert covers every load
    // and store, and none of them needs an alignment: 8 bytes in each of 16
    // rows for a vertical edge, 16 bytes in each of 8 for a horizontal one.
    unsafe {
        let base = edge.as_mut_ptr();
        let row = |i: usize| base.add(i * stride);
        let put_row = |k: usize, v: __m128i| _mm_storeu_si128(row(k) as *mut __m128i, v);
        let samples = if VERTICAL {
            load_columns(base, stride)
        } else {
            core::array::from_fn(|k| _mm_loadu_si128(row(k) as *const __m128i))
        };
        let [p3, p2, p1, p0, q0, q1, q2, q3] = samples;
        let lanes = |v: u128| _mm_set_epi64x((v >> 64) as i64, v as i64);
        let (bsv, tc0v) = (lanes(bs), lanes(tc0));

        let zero = _mm_setzero_si128();
        let is_zero = |x: __m128i| _mm_cmpeq_epi8(x, zero);
        let diff = |a: __m128i, b: __m128i| _mm_or_si128(_mm_subs_epu8(a, b), _mm_subs_epu8(b, a));
        // SSE2 has no unsigned comparison: x < limit, for a limit of at
        // least 1, is x - (limit - 1) saturating to 0
        let over = |x: __m128i, limit: i32| {
            _mm_subs_epu8(x, _mm_set1_epi8((limit - 1).min(255) as u8 as i8))
        };

        // Line test: bS > 0, |p0 - q0| < alpha, |p1 - p0| < beta, |q1 - q0| < beta
        let gap = diff(p0, q0);
        let sides = _mm_or_si128(over(diff(p1, p0), beta), over(diff(q1, q0), beta));
        let passes = is_zero(_mm_or_si128(over(gap, alpha), sides));
        let filt = _mm_and_si128(passes, _mm_cmpgt_epi8(bsv, zero));
        let strong = _mm_and_si128(filt, _mm_cmpeq_epi8(bsv, _mm_set1_epi8(4)));
        let (filt_lines, strong_lines) = (_mm_movemask_epi8(filt), _mm_movemask_epi8(strong));
        if filt_lines == 0 {
            return;
        }
        let ap = is_zero(over(diff(p2, p0), beta));
        let aq = is_zero(over(diff(q2, q0), beta));

        let (mut np1, mut np0, mut nq0, mut nq1) = (p1, p0, q0, q1);
        if filt_lines != strong_lines {
            // --- Normal filter (bS 1..3) ---
            // The other lines get limits of 0, which leave them as they are
            let normal = _mm_andnot_si128(strong, filt);
            let tc0v = _mm_and_si128(tc0v, normal);
            // p1' = clamp((p2 + mid) >> 1, p1 - tc0, p1 + tc0), mid = (p0 + q0 + 1) >> 1
            let mid = _mm_avg_epu8(p0, q0);
            let toward_mid = |x2: __m128i, x1: __m128i, close: __m128i| {
                let limit = _mm_and_si128(tc0v, close);
                let x = _mm_max_epu8(half_sum(x2, mid), _mm_subs_epu8(x1, limit));
                _mm_min_epu8(x, _mm_adds_epu8(x1, limit))
            };
            np1 = toward_mid(p2, p1, ap);
            nq1 = toward_mid(q2, q1, aq);
            // tc = tc0 + ap + aq (a true mask is -1)
            let tc = _mm_and_si128(_mm_sub_epi8(_mm_sub_epi8(tc0v, ap), aq), normal);
            // delta = (((q0 - p0) << 2) + (p1 - q1) + 4) >> 3, clamped to
            // -tc..=tc. With a = q0 - p0 and b = p1 - q1 it is
            //   (a >> 1) + (((a & 1) + (b >> 2) + 1) >> 1)
            // and averaging a sample with the complement of another halves
            // their difference, offset by 128. So delta is half_a - origin,
            // two bytes that never saturate: a saturating subtraction each
            // way gives its magnitude, exact for any tc.
            let ones = _mm_set1_epi8(-1);
            let half_a = _mm_avg_epu8(q0, _mm_xor_si128(p0, ones)); // 128 + (a >> 1)
            let half_b = _mm_avg_epu8(p1, _mm_xor_si128(q1, ones)); // 128 + (b >> 1)
            let quarter_b = _mm_avg_epu8(half_b, _mm_set1_epi8(3)); // 66 + (b >> 2)
            let odd_a = _mm_and_si128(_mm_xor_si128(p0, q0), _mm_set1_epi8(1)); // a & 1
            let rest = _mm_avg_epu8(quarter_b, odd_a); // 33 + the second term
            let origin = _mm_sub_epi8(_mm_set1_epi8(161u8 as i8), rest); // 96 to 160
            let up = _mm_min_epu8(_mm_subs_epu8(half_a, origin), tc); // a positive delta
            let down = _mm_min_epu8(_mm_subs_epu8(origin, half_a), tc); // a negative one
            np0 = _mm_subs_epu8(_mm_adds_epu8(p0, up), down);
            nq0 = _mm_subs_epu8(_mm_adds_epu8(q0, down), up);
        }
        if strong_lines == 0 {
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

        // --- Strong filter (bS 4) ---
        let select = |mask: __m128i, a: __m128i, b: __m128i| {
            _mm_or_si128(_mm_and_si128(mask, a), _mm_andnot_si128(mask, b))
        };
        // (2p1 + p0 + q1 + 2) >> 2: 2p1 + 2 is even, so the bit that
        // `half_sum` drops never counts
        let weak_p0 = _mm_avg_epu8(p1, half_sum(p0, q1));
        let weak_q0 = _mm_avg_epu8(q1, half_sum(q0, p1));
        // The sides that are smooth up to p2 or q2 change more, with a small gap
        let near = _mm_and_si128(strong, is_zero(over(gap, (alpha >> 2) + 2)));
        let (sp, sq) = (_mm_and_si128(near, ap), _mm_and_si128(near, aq));
        let low = strong_samples(samples.map(widen8));
        let high = strong_samples(samples.map(widen8_hi));
        let wide = |k: usize| _mm_packus_epi16(low[k], high[k]);

        let np2 = select(sp, wide(0), p2);
        let np1 = select(sp, wide(1), np1);
        let np0 = select(sp, wide(2), select(strong, weak_p0, np0));
        let nq0 = select(sq, wide(3), select(strong, weak_q0, nq0));
        let nq1 = select(sq, wide(4), nq1);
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
                let c00 = ((8 - frac_x) * (8 - frac_y)) as u8;
                let c01 = (frac_x * (8 - frac_y)) as u8;
                let c10 = ((8 - frac_x) * frac_y) as u8;
                let c11 = (frac_x * frac_y) as u8;
                for (bw, bh) in [(2, 4), (4, 2), (4, 4), (4, 8), (8, 4), (8, 8), (8, 16)] {
                    let w = bw + 3;
                    let top_off = 3;
                    let plane: Vec<u8> =
                        (0..top_off + bh * w + bw + 1).map(|_| rng.byte()).collect();
                    let (a, b) = with_both_paths(|| {
                        let mut out = vec![0u8; bw * bh];
                        chroma_bilinear_block(
                            &plane, top_off, w, bw, bh, &mut out, c00, c01, c10, c11,
                        );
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

    /// One value for the edge, one per 4 lines or one per line.
    fn per_line(rng: &mut Rng, values: u32) -> [u8; 16] {
        let mut lines = [0u8; 16];
        let run = [16, 4, 1][rng.next_u32() as usize % 3];
        for chunk in lines.chunks_mut(run) {
            chunk.fill((rng.next_u32() % values) as u8);
        }
        lines
    }

    /// Bytes from sample p3 of the first line of an edge to q3 of the last.
    fn edge_span<const VERTICAL: bool>(stride: usize) -> usize {
        if VERTICAL {
            15 * stride + 8
        } else {
            7 * stride + 16
        }
    }

    /// An edge at `start`: noise and a step, on both sides of the usual
    /// thresholds. A few bytes follow the last sample.
    fn plane_with_edge<const VERTICAL: bool>(
        rng: &mut Rng,
        start: usize,
        stride: usize,
    ) -> Vec<u8> {
        let (level, noise) = (rng.next_u32() % 256, 1 + rng.next_u32() % 24);
        let step = rng.next_u32() % 80;
        (0..start + edge_span::<VERTICAL>(stride) + 5)
            .map(|i| {
                let at = i.wrapping_sub(start);
                let across = if VERTICAL { at % stride } else { at / stride };
                let side = if across < 4 { step } else { 40 };
                let v = level + side + rng.next_u32() % noise;
                v.saturating_sub(50).min(255) as u8
            })
            .collect()
    }

    /// Filter the edge at `start` of `plane` with the SSE2 kernel and with
    /// the scalar one, both on a slice that ends at the last sample of the
    /// edge. Whole planes are compared, so that stray writes show up too.
    /// `params` holds bS and tC0.
    fn check_luma_edge<const VERTICAL: bool>(
        plane: &[u8],
        start: usize,
        stride: usize,
        params: [[u8; 16]; 2],
        (alpha, beta): (i32, i32),
    ) {
        let edge = start..start + edge_span::<VERTICAL>(stride);
        let [bs, tc0] = params.map(u128::from_le_bytes);
        let (mut got, mut want) = (plane.to_vec(), plane.to_vec());
        sse2_luma_edge::<VERTICAL>(&mut got[edge.clone()], stride, bs, tc0, alpha, beta);
        scalar::deblock_luma_edge::<VERTICAL>(&mut want[edge], stride, bs, tc0, alpha, beta);
        assert!(
            got == want,
            "vertical={VERTICAL} start={start} stride={stride} \
             bs={bs:032x} tc0={tc0:032x} alpha={alpha} beta={beta}"
        );
    }

    /// Every alignment of the first sample and of the rows, with parameters
    /// that a stream can give.
    #[test]
    fn sse2_luma_edge_matches_scalar_at_every_alignment() {
        fn check<const VERTICAL: bool>(rng: &mut Rng) {
            let width = if VERTICAL { 8 } else { 16 };
            for start in 0..16 {
                for stride in (width..width + 17).chain([1920]) {
                    for _ in 0..8 {
                        let plane = plane_with_edge::<VERTICAL>(rng, start, stride);
                        let params = [per_line(rng, 5), per_line(rng, 26)];
                        let alpha = (rng.next_u32() % 256) as i32;
                        let beta = (rng.next_u32() % 19) as i32;
                        check_luma_edge::<VERTICAL>(&plane, start, stride, params, (alpha, beta));
                    }
                }
            }
        }
        let mut rng = Rng(0x5eed_3000);
        check::<true>(&mut rng);
        check::<false>(&mut rng);
    }

    /// Any byte as a strength, any tC0 the scalar kernel accepts (it panics
    /// on a negative one) and any limits: nothing relies on the values being
    /// those of the standard.
    #[test]
    fn sse2_luma_edge_matches_scalar_for_all_parameters() {
        // Where the range of a byte ends, for alpha and for alpha / 4 + 2
        const LIMITS: [i32; 12] = [
            i32::MIN,
            -1,
            0,
            1,
            2,
            5,
            255,
            256,
            257,
            1015,
            1016,
            i32::MAX,
        ];
        fn check<const VERTICAL: bool>(rng: &mut Rng, round: usize) {
            let width = if VERTICAL { 8 } else { 16 };
            let start = rng.next_u32() as usize % 16;
            let stride = width + rng.next_u32() as usize % 9;
            let plane = if round % 3 == 0 {
                rng.bytes(start + edge_span::<VERTICAL>(stride) + 5)
            } else {
                plane_with_edge::<VERTICAL>(rng, start, stride)
            };
            let params = [per_line(rng, [5, 256][round % 2]), per_line(rng, 128)];
            let mut limit = || match rng.next_u32() % 3 {
                0 => LIMITS[rng.next_u32() as usize % LIMITS.len()],
                _ => (rng.next_u32() % 260) as i32,
            };
            let limits = (limit(), limit());
            check_luma_edge::<VERTICAL>(&plane, start, stride, params, limits);
        }
        let mut rng = Rng(0x5eed_3001);
        for round in 0..15_000 {
            check::<true>(&mut rng, round);
            check::<false>(&mut rng, round);
        }
    }

    /// Every comparison of the filter, for all differences and all limits
    /// around those of a byte: |p0 - q0| against alpha and alpha / 4 + 2,
    /// then |p2 - p0|, |p1 - p0|, |q1 - q0| and |q2 - q0| against beta.
    #[test]
    fn sse2_luma_thresholds_match_scalar() {
        for limit in -1..=257 {
            // The rows that differ from the others, then alpha and beta
            let cases = [
                (4..8usize, (limit, 12)),
                (1..2, (60, limit)),
                (2..3, (60, limit)),
                (5..6, (60, limit)),
                (6..7, (60, limit)),
            ];
            for (moved, limits) in cases {
                for first in (0..256usize).step_by(16) {
                    let mut rows = [[0u8; 16]; 8];
                    for row in &mut rows[moved.clone()] {
                        *row = core::array::from_fn(|i| (first + i) as u8);
                    }
                    // The same differences with the other sign
                    if limit % 2 == 0 {
                        rows = rows.map(|row| row.map(|v| 255 - v));
                    }
                    for bs in [3, 4] {
                        let params = [[bs; 16], [9; 16]];
                        check_luma_edge::<false>(rows.as_flattened(), 0, 16, params, limits);
                    }
                }
            }
        }
    }

    /// The byte arithmetic of p0 and q0 is exact for every pair of
    /// differences q0 - p0 and p1 - q1, with the widest tC: 127 + 1 + 1.
    #[test]
    fn sse2_luma_delta_matches_scalar_for_all_differences() {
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
                let params = [[3; 16], [127; 16]];
                check_luma_edge::<false>(rows.as_flattened(), 0, 16, params, (256, 256));
            }
        }
    }

    /// Rows that overlap: the order of the stores shows, so that the scalar
    /// kernel has to run.
    #[test]
    fn sse2_overlapping_rows_match_scalar() {
        fn check<const VERTICAL: bool>(rng: &mut Rng) {
            let width = if VERTICAL { 8 } else { 16 };
            for stride in 0..width {
                let plane = rng.bytes(edge_span::<VERTICAL>(stride));
                let [bs, tc0] = [per_line(rng, 5), per_line(rng, 26)].map(u128::from_le_bytes);
                let (mut got, mut want) = (plane.clone(), plane);
                deblock_luma_edge::<VERTICAL>(&mut got, stride, bs, tc0, 256, 256);
                scalar::deblock_luma_edge::<VERTICAL>(&mut want, stride, bs, tc0, 256, 256);
                assert_eq!(got, want, "vertical={VERTICAL} stride={stride}");
            }
        }
        let mut rng = Rng(0x5eed_3002);
        for _ in 0..50 {
            check::<true>(&mut rng);
            check::<false>(&mut rng);
        }
    }

    #[test]
    #[should_panic(expected = "assertion failed")]
    fn sse2_vertical_edge_one_byte_short_is_refused() {
        sse2_luma_edge::<true>(&mut [0; 15 * 16 + 7], 16, 0, 0, 1, 1);
    }

    #[test]
    #[should_panic(expected = "assertion failed")]
    fn sse2_horizontal_edge_one_byte_short_is_refused() {
        sse2_luma_edge::<false>(&mut [0; 7 * 16 + 15], 16, 0, 0, 1, 1);
    }

    /// 15 times this stride wraps around to 14.
    #[test]
    #[should_panic(expected = "assertion failed")]
    fn sse2_wrapping_stride_is_refused() {
        sse2_luma_edge::<true>(&mut [0; 256], usize::MAX / 15 + 1, 0, 0, 1, 1);
    }

    /// Whole pictures through the deblocking pass of the decoder: it does
    /// call the SSE2 kernel, and gives the samples of the scalar path.
    #[test]
    fn sse2_pictures_match_on_both_paths() {
        use crate::deblock::{filter_frame_params, BlockMotion, MbInfo, MbType, Prediction};
        use crate::decoder::Frame;

        const COLS: usize = 5;
        const ROWS: usize = 4;
        let mut rng = Rng(0x5eed_3003);
        for qp_y in 16..=51 {
            // Strengths 3 and 4 beside an intra MB, 2 where there are
            // coefficients, 1 where only the motion changes
            let mbs: Vec<MbInfo> = (0..COLS * ROWS)
                .map(|_| MbInfo {
                    mb_type: if rng.next_u32() % 4 == 0 {
                        MbType::Intra
                    } else {
                        MbType::Inter
                    },
                    qp_y,
                    motion: BlockMotion::Uniform(Prediction {
                        mv: [[(rng.next_u32() % 2 * 8) as i16, 0]; 2],
                        ..Default::default()
                    }),
                    nnz: core::array::from_fn(|_| rng.next_u32() % 3 == 0),
                    list_count: 1,
                    is_8x8dct: rng.next_u32() % 2 == 0,
                })
                .collect();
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
                filter_frame_params(&mut frame, &mbs, COLS, 0, 0, 0, 0);
                ([frame.y, frame.u, frame.v], SSE2_EDGES.get() - before)
            });
            assert!(none == 0 && edges > 0, "qp={qp_y}: {none}, then {edges} SSE2 edges");
            assert!(simd == reference, "qp={qp_y}");
            assert!(qp_y < 40 || simd[0] != y, "nothing filtered at qp={qp_y}");
        }
    }
}
