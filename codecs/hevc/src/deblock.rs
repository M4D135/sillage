// The Q0/P0 = `0 * xstride` and `(-1) * xstride` patterns are intentional
// for clarity — they mirror the FFmpeg `P3 P2 P1 P0 Q0 Q1 Q2 Q3` macro layout.
#![allow(clippy::erasing_op)]
#![allow(clippy::identity_op)]
#![allow(clippy::neg_multiply)]
#![allow(clippy::needless_range_loop)]
#![allow(clippy::too_many_arguments)]

//! HEVC deblocking filter (spec 8.7.2).
//!
//! Filters the reconstructed picture in-place to soften block-edge artifacts.
//! For Phase 3b-1 we implement the intra-slice path: every internal TU/CU
//! 8×8 edge inside the picture gets boundary strength `bS = 2` (because both
//! sides are intra), and the strong/normal luma filters and chroma filter
//! are applied per spec 8.7.2.4 / 8.7.2.5.
//!
//! Reference: FFmpeg `libavcodec/hevc/filter.c::deblocking_filter_CTB` and
//! `libavcodec/hevc/dsp_template.c::hevc_loop_filter_*`.

use crate::blocks::bytes_mut;
use crate::cu_tree::PictureState;
use crate::pixel::Pixel;
use crate::pps::Pps;
use crate::simd;
use crate::slice::SliceHeader;
use crate::sps::Sps;
#[cfg(target_arch = "x86_64")]
use crate::x86;

/// HEVC β table indexed by clipped QP, spec table 8-13.
#[rustfmt::skip]
static BETA_TABLE: [u8; 52] = [
     0,  0,  0,  0,  0,  0,  0,  0,  0,  0,
     0,  0,  0,  0,  0,  0,  6,  7,  8,  9,
    10, 11, 12, 13, 14, 15, 16, 17, 18, 20,
    22, 24, 26, 28, 30, 32, 34, 36, 38, 40,
    42, 44, 46, 48, 50, 52, 54, 56, 58, 60,
    62, 64,
];

/// HEVC tc table indexed by clipped (QP + 2*(bS-1) + tc_offset), spec table 8-14.
#[rustfmt::skip]
static TC_TABLE: [u8; 54] = [
    0, 0, 0, 0, 0, 0, 0,  0,  0,  0,  0,  0,  0,  0,  0,  0, 0, 0, 1,
    1, 1, 1, 1, 1, 1, 1,  1,  2,  2,  2,  2,  3,  3,  3,  3, 4, 4, 4,
    5, 5, 6, 6, 7, 8, 9, 10, 11, 13, 14, 16, 18, 20, 22, 24,
];

const MAX_QP: i32 = 51;

/// Compute β for the given QP and offset, scaled for bit depth.
fn beta_lookup(qp: i32, beta_offset: i32, bit_depth: u8) -> i32 {
    let idx = (qp + beta_offset).clamp(0, MAX_QP) as usize;
    (BETA_TABLE[idx] as i32) << (bit_depth - 8)
}

/// Compute tc for the given QP, boundary strength, and offset, scaled for bit depth.
fn tc_lookup(qp: i32, bs: i32, tc_offset: i32, bit_depth: u8) -> i32 {
    // For intra deblocking the offset is 2*(bS - 1) per spec 8.7.2.5.
    let idx = (qp + 2 * (bs - 1) + tc_offset).clamp(0, 53) as usize;
    (TC_TABLE[idx] as i32) << (bit_depth - 8)
}

/// Map a luma QP to the chroma QP via spec table 8-9 (chroma_format_idc=1).
fn chroma_qp_table(qp_i: i32) -> i32 {
    const QP_C: [i32; 14] = [29, 30, 31, 32, 33, 33, 34, 34, 35, 35, 36, 36, 37, 37];
    if qp_i < 30 {
        qp_i
    } else if qp_i > 43 {
        qp_i - 6
    } else {
        QP_C[(qp_i - 30) as usize]
    }
}

/// Compute chroma tc for an intra edge (bS == 2), scaled for bit depth.
/// ChromaArrayType 1 (4:2:0) maps qPi via table 8-9; 4:2:2/4:4:4 use
/// `Min(qPi, 51)` (spec 8.6.1 / 8.7.2.5.5).
fn chroma_tc(
    qp_y: i32,
    qp_offset: i32,
    tc_offset: i32,
    bit_depth: u8,
    chroma_array_type: u32,
) -> i32 {
    let qp_i = (qp_y + qp_offset).clamp(0, 57);
    let qp = if chroma_array_type == 1 {
        chroma_qp_table(qp_i)
    } else {
        qp_i.min(51)
    };
    // Intra deblocking: bS - 1 = 1, so tc table index gets +2.
    let idx = (qp + 2 + tc_offset).clamp(0, 53) as usize;
    (TC_TABLE[idx] as i32) << (bit_depth - 8)
}

// ---- Inner luma kernels (per "filter unit" of 4 pixels along the edge) ----

/// One 4-line luma deblocking segment, tap-major: `seg[t][l]` is tap `t`
/// (0 = p3, 1 = p2, 2 = p1, 3 = p0, 4 = q0, 5 = q1, 6 = q2, 7 = q3) on line
/// `l`. Holding a segment as lanes lets the filters below run all four
/// lines at once, which LLVM vectorises.
type LumaSeg = [[i32; 4]; 8];

/// Load the 8-tap × 4-line segment whose q0 on line 0 is `plane[base]`.
/// `xstride` crosses the edge, `ystride` runs along it. Each contiguous run
/// (a line for a vertical edge, a tap for a horizontal one) is read as one
/// slice, so there is one bounds check per run rather than per sample.
#[inline(always)]
fn load_luma_seg<P: Pixel>(plane: &[P], base: usize, xstride: isize, ystride: isize) -> LumaSeg {
    let mut seg = [[0i32; 4]; 8];
    if xstride == 1 {
        // Vertical edge: each line is 8 contiguous samples p3..q3.
        for l in 0..4 {
            let start = (base as isize + l as isize * ystride - 4) as usize;
            let line = &plane[start..start + 8];
            for t in 0..8 {
                seg[t][l] = line[t].to_i32();
            }
        }
    } else {
        // Horizontal edge (ystride == 1): each tap is 4 contiguous samples.
        for (t, tap) in seg.iter_mut().enumerate() {
            let start = (base as isize + (t as isize - 4) * xstride) as usize;
            for (v, &p) in tap.iter_mut().zip(&plane[start..start + 4]) {
                *v = p.to_i32();
            }
        }
    }
    seg
}

/// Store taps `taps` of `seg` back to the plane (inverse of
/// `load_luma_seg`), clipping to the sample range.
#[inline(always)]
fn store_luma_seg<P: Pixel>(
    plane: &mut [P],
    base: usize,
    xstride: isize,
    ystride: isize,
    seg: &LumaSeg,
    taps: std::ops::Range<usize>,
    bit_depth: u8,
) {
    if xstride == 1 {
        for l in 0..4 {
            let start = (base as isize + l as isize * ystride - 4) as usize;
            let line = &mut plane[start..start + 8];
            for t in taps.clone() {
                line[t] = P::from_i32_clamped(seg[t][l], bit_depth);
            }
        }
    } else {
        for t in taps {
            let start = (base as isize + (t as isize - 4) * xstride) as usize;
            for (p, &v) in plane[start..start + 4].iter_mut().zip(&seg[t]) {
                *p = P::from_i32_clamped(v, bit_depth);
            }
        }
    }
}

/// Strong luma filter (spec 8.7.2.5.7, dE == 2) on all four lines of a
/// segment: modifies p2..q2, each change clipped to ±`tc2` (= 2·tC).
#[inline(always)]
fn luma_strong_seg(seg: &mut LumaSeg, tc2: i32) {
    let [p3, p2, p1, p0, q0, q1, q2, q3] = *seg;
    for l in 0..4 {
        let (p3, p2, p1, p0) = (p3[l], p2[l], p1[l], p0[l]);
        let (q0, q1, q2, q3) = (q0[l], q1[l], q2[l], q3[l]);
        let c = |new: i32, old: i32| old + (new - old).clamp(-tc2, tc2);
        seg[1][l] = c((2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3, p2);
        seg[2][l] = c((p2 + p1 + p0 + q0 + 2) >> 2, p1);
        seg[3][l] = c((p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3, p0);
        seg[4][l] = c((p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4) >> 3, q0);
        seg[5][l] = c((p0 + q0 + q1 + q2 + 2) >> 2, q1);
        seg[6][l] = c((2 * q3 + 3 * q2 + q1 + q0 + p0 + 4) >> 3, q2);
    }
}

/// Weak luma filter (spec 8.7.2.5.7, dE == 1) on all four lines of a
/// segment: modifies p0/q0, and p1/q1 when `nd_p` / `nd_q` is 2. A line
/// whose |Δ| reaches 10·tC is left unchanged.
#[inline(always)]
fn luma_weak_seg(seg: &mut LumaSeg, tc: i32, nd_p: i32, nd_q: i32) {
    let tc_2 = tc >> 1;
    let (mod_p1, mod_q1) = (nd_p > 1, nd_q > 1);
    let [_, p2, p1, p0, q0, q1, q2, _] = *seg;
    // Branch-free: compute every line's filtered values, then select per
    // line between filtered and original, so the four lines vectorise.
    for l in 0..4 {
        let (p2, p1, p0, q0, q1, q2) = (p2[l], p1[l], p0[l], q0[l], q1[l], q2[l]);
        let raw = (9 * (q0 - p0) - 3 * (q1 - p1) + 8) >> 4;
        let on = raw.abs() < 10 * tc;
        let delta0 = raw.clamp(-tc, tc);
        let np1 = p1 + ((((p2 + p0 + 1) >> 1) - p1 + delta0) >> 1).clamp(-tc_2, tc_2);
        let nq1 = q1 + ((((q2 + q0 + 1) >> 1) - q1 - delta0) >> 1).clamp(-tc_2, tc_2);
        seg[3][l] = if on { p0 + delta0 } else { p0 };
        seg[4][l] = if on { q0 - delta0 } else { q0 };
        seg[2][l] = if on && mod_p1 { np1 } else { p1 };
        seg[5][l] = if on && mod_q1 { nq1 } else { q1 };
    }
}

/// Chroma weak filter (the only chroma filter HEVC has). 4 lines.
fn loop_filter_chroma_weak<P: Pixel>(
    plane: &mut [P],
    base: usize,
    xstride: isize,
    ystride: isize,
    tc: i32,
    bit_depth: u8,
    [no_p, no_q]: [bool; 2],
) {
    for d in 0..4 {
        let line_off = d * ystride;
        let p1 = plane[(base as isize + line_off + (-2) * xstride) as usize].to_i32();
        let p0 = plane[(base as isize + line_off + (-1) * xstride) as usize].to_i32();
        let q0 = plane[(base as isize + line_off + 0 * xstride) as usize].to_i32();
        let q1 = plane[(base as isize + line_off + 1 * xstride) as usize].to_i32();
        let delta0 = ((((q0 - p0) * 4) + p1 - q1 + 4) >> 3).clamp(-tc, tc);
        if !no_p {
            plane[(base as isize + line_off + (-1) * xstride) as usize] =
                P::from_i32_clamped(p0 + delta0, bit_depth);
        }
        if !no_q {
            plane[(base as isize + line_off + 0 * xstride) as usize] =
                P::from_i32_clamped(q0 - delta0, bit_depth);
        }
    }
}

// ---- Per-edge dispatch (8 pixels along the edge = 2 filter units of 4) ----

/// Filter one 8-pixel luma edge given strength flags `bs0`, `bs1` for the
/// two halves of the edge. `pix_base` is the index of the first sample
/// of the second-side first row (Q0[0]). Specialize the two layouts
/// so all loads and stores in the same segment share one direction.
#[allow(clippy::too_many_arguments)]
fn filter_luma_edge<P: Pixel, const VERTICAL: bool>(
    plane: &mut [P],
    pix_base: usize,
    stride: isize,
    qp_avg: i32,
    bs0: i32,
    bs1: i32,
    beta_offset: i32,
    tc_offset: i32,
    bit_depth: u8,
    no_filter: [[bool; 2]; 2],
) {
    let (xstride, ystride) = if VERTICAL { (1, stride) } else { (stride, 1) };
    let beta = beta_lookup(qp_avg, beta_offset, bit_depth);
    // The sum of the four absolute gradients cannot be below zero.
    if beta == 0 {
        return;
    }
    let tcs = [
        if bs0 != 0 {
            tc_lookup(qp_avg, bs0, tc_offset, bit_depth)
        } else {
            0
        },
        if bs1 != 0 {
            tc_lookup(qp_avg, bs1, tc_offset, bit_depth)
        } else {
            0
        },
    ];

    if bit_depth == 8
        && no_filter == [[false; 2]; 2]
        && simd::available()
        && let Some(plane) = bytes_mut(plane)
        && let Some(first) = pix_base.checked_sub(4 * xstride as usize)
        // SAFETY: the kernels are available.
        && unsafe { simd::filters::luma_edge::<VERTICAL>(plane, first, stride as usize, beta, tcs) }
    {
        return;
    }

    for (j, &tc) in tcs.iter().enumerate() {
        if tc == 0 || no_filter[j] == [true; 2] {
            continue;
        }
        // Each j-half is 4 lines along the edge, starting at line j*4.
        let j_base = (pix_base as isize + (j as isize * 4) * ystride) as usize;
        let mut seg = load_luma_seg(plane, j_base, xstride, ystride);
        let [p3, p2, p1, p0, q0, q1, q2, q3] = seg;

        // Decisions use lines 0 and 3 only (spec 8.7.2.5.3).
        let dp = |l: usize| (p2[l] - 2 * p1[l] + p0[l]).abs();
        let dq = |l: usize| (q2[l] - 2 * q1[l] + q0[l]).abs();
        let (d0_p, d0_q, d3_p, d3_q) = (dp(0), dq(0), dp(3), dq(3));
        let d0 = d0_p + d0_q;
        let d3 = d3_p + d3_q;
        if d0 + d3 >= beta {
            continue;
        }
        let beta_3 = beta >> 3;
        let beta_2 = beta >> 2;
        let tc25 = (tc * 5 + 1) >> 1;
        let strong_line = |l: usize, d: i32| {
            (p3[l] - p0[l]).abs() + (q3[l] - q0[l]).abs() < beta_3
                && (p0[l] - q0[l]).abs() < tc25
                && (d << 1) < beta_2
        };
        if strong_line(0, d0) && strong_line(3, d3) {
            luma_strong_seg(&mut seg, tc << 1);
            // P/Q samples of a lossless or PCM-protected block stay unchanged.
            match no_filter[j] {
                [false, false] => {
                    store_luma_seg(plane, j_base, xstride, ystride, &seg, 1..7, bit_depth)
                }
                [false, true] => {
                    store_luma_seg(plane, j_base, xstride, ystride, &seg, 1..4, bit_depth)
                }
                [true, false] => {
                    store_luma_seg(plane, j_base, xstride, ystride, &seg, 4..7, bit_depth)
                }
                [true, true] => {}
            }
        } else {
            let side = (beta + (beta >> 1)) >> 3;
            let nd_p = if d0_p + d3_p < side { 2 } else { 1 };
            let nd_q = if d0_q + d3_q < side { 2 } else { 1 };
            luma_weak_seg(&mut seg, tc, nd_p, nd_q);
            // P/Q samples of a lossless or PCM-protected block stay unchanged.
            match no_filter[j] {
                [false, false] => {
                    store_luma_seg(plane, j_base, xstride, ystride, &seg, 2..6, bit_depth)
                }
                [false, true] => {
                    store_luma_seg(plane, j_base, xstride, ystride, &seg, 2..4, bit_depth)
                }
                [true, false] => {
                    store_luma_seg(plane, j_base, xstride, ystride, &seg, 4..6, bit_depth)
                }
                [true, true] => {}
            }
        }
    }
}

/// Filter one 8-pixel chroma edge (in chroma samples). `bs0` and `bs1`
/// must both be 2 (otherwise this function isn't called).
#[allow(clippy::too_many_arguments)]
fn filter_chroma_edge<P: Pixel>(
    plane: &mut [P],
    pix_base: usize,
    xstride: isize,
    ystride: isize,
    qp0_avg: i32,
    qp1_avg: i32,
    qp_offset: i32,
    tc_offset: i32,
    bs0: i32,
    bs1: i32,
    bit_depth: u8,
    chroma_array_type: u32,
    no_filter: [[bool; 2]; 2],
) {
    let tcs = [
        if bs0 == 2 {
            chroma_tc(qp0_avg, qp_offset, tc_offset, bit_depth, chroma_array_type)
        } else {
            0
        },
        if bs1 == 2 {
            chroma_tc(qp1_avg, qp_offset, tc_offset, bit_depth, chroma_array_type)
        } else {
            0
        },
    ];
    #[cfg(target_arch = "x86_64")]
    if bit_depth == 8
        && tcs != [0; 2]
        && no_filter == [[false; 2]; 2]
        && x86::available()
        && let Some(plane) = bytes_mut(plane)
        && let Some(first) = pix_base.checked_sub(2 * xstride as usize)
    {
        use x86::filters::chroma_edge;
        // SAFETY: AVX2 is available.
        let done = unsafe {
            if xstride == 1 {
                chroma_edge::<true>(plane, first, ystride as usize, tcs)
            } else {
                chroma_edge::<false>(plane, first, xstride as usize, tcs)
            }
        };
        if done {
            return;
        }
    }
    for j in 0..2 {
        if tcs[j] == 0 {
            continue;
        }
        let j_base = (pix_base as isize + (j as isize * 4) * ystride) as usize;
        loop_filter_chroma_weak(
            plane,
            j_base,
            xstride,
            ystride,
            tcs[j],
            bit_depth,
            no_filter[j],
        );
    }
}

// ---- Top-level dispatch ----

/// Get the per-min-CB QP at luma sample position `(x, y)`.
/// Whether the luma sample at `(x, y)` belongs to a block that the loop
/// filters must not modify (see `PictureState::tab_no_filter`).
#[inline]
fn no_filter_at<P: Pixel>(state: &PictureState<P>, x: usize, y: usize) -> bool {
    state.any_no_filter
        && state
            .tab_no_filter
            .get((y >> 2) * state.min_pu_width + (x >> 2))
            .is_some_and(|&v| v != 0)
}

/// `[segment][side]` no-filter flags for the two 4-line segments of an
/// 8-sample edge: side 0 is P (before the edge), side 1 is Q. `p0` / `q0`
/// are the luma positions of segment 0's P and Q samples; `step` moves to
/// segment 1 along the edge.
#[inline]
fn edge_no_filter<P: Pixel>(
    state: &PictureState<P>,
    p0: (usize, usize),
    q0: (usize, usize),
    step: (usize, usize),
) -> [[bool; 2]; 2] {
    if !state.any_no_filter {
        return [[false; 2]; 2];
    }
    let at = |(x, y): (usize, usize), k: usize| no_filter_at(state, x + k * step.0, y + k * step.1);
    [[at(p0, 0), at(q0, 0)], [at(p0, 1), at(q0, 1)]]
}

/// Deblocking (beta_offset, tc_offset) for an edge whose Q side starts at
/// luma `(x, y)`: those of the slice containing that sample (spec 8.7.2.5.3).
fn deblock_offsets<P: Pixel>(state: &PictureState<P>, x: usize, y: usize) -> (i32, i32) {
    let log2_ctb = state.log2_ctb_size as usize;
    let w_ctbs = state.width_in_ctbs;
    let rs = (y >> log2_ctb) * w_ctbs + (x >> log2_ctb);
    let (b, t) = state.tab_deblock_offsets.get(rs).copied().unwrap_or((0, 0));
    (b as i32, t as i32)
}

fn get_qp_y<P: Pixel>(state: &PictureState<P>, x: i32, y: i32) -> i32 {
    let xc = (x.max(0) >> state.log2_min_cb_size) as usize;
    let yc = (y.max(0) >> state.log2_min_cb_size) as usize;
    state.tab_qp_y[yc * state.min_cb_width + xc] as i32
}

/// Read a boundary strength from `state.bs_vertical` (or `bs_horizontal`),
/// indexed by 4-pixel grid coordinates.
fn read_bs(bs: &[u8], pic_w: usize, x: usize, y: usize) -> i32 {
    bs[(y >> 2) * (pic_w >> 2) + (x >> 2)] as i32
}

/// Pack the two strengths of each 8-pixel edge into one 16-bit lane.
/// Horizontal strengths are adjacent. Vertical ones share a column in
/// successive 4-pixel rows. Visit only active lanes, in filtering order.
#[inline(always)]
fn luma_edges<const VERTICAL: bool>(
    bs: &[u8],
    width: usize,
    y: usize,
    mut filter: impl FnMut(usize, i32, i32),
) {
    let stride = width >> 2;
    let mut x = if VERTICAL { 8 } else { 0 };
    while x + 32 <= width {
        let start = (y >> 2) * stride + (x >> 2);
        let load = |i: usize| u64::from_le_bytes(bs[i..i + 8].try_into().unwrap());
        let mut lanes = load(start);
        if VERTICAL {
            const EVEN: u64 = 0x00ff_00ff_00ff_00ff;
            lanes = (lanes & EVEN) | ((load(start + stride) & EVEN) << 8);
        }
        while lanes != 0 {
            let shift = lanes.trailing_zeros() & !15;
            let pair = lanes >> shift;
            filter(
                x + (shift / 2) as usize,
                (pair & 255) as i32,
                ((pair >> 8) & 255) as i32,
            );
            lanes &= !(0xffffu64 << shift);
        }
        x += 32;
    }
    while x < width {
        let a = read_bs(bs, width, x, y);
        let b = if VERTICAL {
            read_bs(bs, width, x, y + 4)
        } else {
            read_bs(bs, width, x + 4, y)
        };
        if a | b != 0 {
            filter(x, a, b);
        }
        x += 8;
    }
}

#[test]
fn active_luma_edges_match_individual_reads() {
    for width in (8usize..=160).step_by(8) {
        for seed in 0..11 {
            let bs: Vec<u8> = (0..width)
                .map(|i| ((i * 13 + seed * 5) % 11 % 4).saturating_sub(1) as u8)
                .collect();
            for y in [0, 8] {
                for vertical in [true, false] {
                    let mut expected = Vec::new();
                    for x in (if vertical { 8 } else { 0 }..width).step_by(8) {
                        let a = read_bs(&bs, width, x, y);
                        let b = if vertical {
                            read_bs(&bs, width, x, y + 4)
                        } else {
                            read_bs(&bs, width, x + 4, y)
                        };
                        if a != 0 || b != 0 {
                            expected.push((x, a, b));
                        }
                    }
                    let mut actual = Vec::new();
                    let push = |x, a, b| actual.push((x, a, b));
                    if vertical {
                        luma_edges::<true>(&bs, width, y, push);
                    } else {
                        luma_edges::<false>(&bs, width, y, push);
                    }
                    assert_eq!(actual, expected);
                }
            }
        }
    }
}

/// Check whether a vertical edge at luma x crosses a slice boundary and
/// should be skipped because `slice_loop_filter_across_slices_enabled_flag`
/// is false on either side.
#[inline]
fn skip_vertical_slice_boundary<P: Pixel>(state: &PictureState<P>, x: usize, y: usize) -> bool {
    let log2_ctb = state.log2_ctb_size as usize;
    let left_ctb_col = (x - 1) >> log2_ctb;
    let right_ctb_col = x >> log2_ctb;
    if left_ctb_col == right_ctb_col {
        return false; // not at a CTB column boundary
    }
    let ctb_width = state.width_in_ctbs;
    let ctb_row = y >> log2_ctb;
    let left_rs = ctb_row * ctb_width + left_ctb_col;
    let right_rs = ctb_row * ctb_width + right_ctb_col;
    if !state.filter_across_tiles && state.tab_tile_id[left_rs] != state.tab_tile_id[right_rs] {
        return true; // tile boundary, filtering across tiles disabled
    }
    if state.tab_slice_addr_rs[left_rs] == state.tab_slice_addr_rs[right_rs] {
        return false; // same slice
    }
    // The left edge of a slice is filtered unless the slice containing the
    // Q sample (the current block) disables it (spec 8.7.2.3).
    !state.filter_slice_edges[right_rs]
}

/// Check whether a horizontal edge at luma y crosses a slice or tile
/// boundary and should be skipped.
#[inline]
fn skip_horizontal_slice_boundary<P: Pixel>(state: &PictureState<P>, x: usize, y: usize) -> bool {
    let log2_ctb = state.log2_ctb_size as usize;
    let top_ctb_row = (y - 1) >> log2_ctb;
    let bot_ctb_row = y >> log2_ctb;
    if top_ctb_row == bot_ctb_row {
        return false; // not at a CTB row boundary
    }
    let ctb_width = state.width_in_ctbs;
    let ctb_col = x >> log2_ctb;
    let top_rs = top_ctb_row * ctb_width + ctb_col;
    let bot_rs = bot_ctb_row * ctb_width + ctb_col;
    if !state.filter_across_tiles && state.tab_tile_id[top_rs] != state.tab_tile_id[bot_rs] {
        return true; // tile boundary, filtering across tiles disabled
    }
    if state.tab_slice_addr_rs[top_rs] == state.tab_slice_addr_rs[bot_rs] {
        return false; // same slice
    }
    // As above: the Q (lower) side's slice decides.
    !state.filter_slice_edges[bot_rs]
}

/// Apply the deblocking filter to the entire reconstructed picture, using
/// up to `threads` threads. The boundary strength tables must already be
/// filled by the CU/TU decode.
///
/// Spec 8.7.2 filters every vertical edge of the picture before any
/// horizontal edge. Both passes split into bands of 16 luma rows that run
/// in parallel:
///
/// - Vertical edges change samples only in their own rows, so band
///   `[y0, y1)` owns rows `[y0, y1)` of every plane.
/// - A horizontal luma edge at row `y` (a multiple of 8) reads rows
///   `y - 4 ..= y + 3` and writes `y - 3 ..= y + 2`; a chroma edge at chroma
///   row `yc` (a multiple of 8) touches `yc - 2 ..= yc + 1`. So the band of
///   edges `y0 <= y < y1` owns rows `[y0 - 4, y1 - 4)` of each plane (in its
///   own row units), which contain everything its edges touch and no row
///   another band's edges touch.
///
/// The result is identical for any thread count.
pub fn deblock_picture<P: Pixel>(
    state: &mut PictureState<P>,
    sps: &Sps,
    pps: &Pps,
    _sh: &SliceHeader,
    threads: usize,
) {
    let pic_h = state.height as usize;
    let mut planes = [
        std::mem::take(&mut state.y_plane),
        std::mem::take(&mut state.u_plane),
        std::mem::take(&mut state.v_plane),
    ];
    let strides = [state.y_stride, state.uv_stride, state.uv_stride];
    let cshift_h = state.chroma_shift_h as usize;
    let st: &PictureState<P> = state;
    let bands: Vec<(usize, usize)> = crate::parallel::split_units(pic_h.div_ceil(16), threads)
        .into_iter()
        .map(|r| (r.start * 16, (r.end * 16).min(pic_h)))
        .collect();
    let starts = |margin: usize| -> Vec<[usize; 3]> {
        bands
            .iter()
            .enumerate()
            .map(|(i, &(y0, _))| {
                if i == 0 {
                    [0; 3]
                } else {
                    [
                        y0 - margin,
                        (y0 >> cshift_h) - margin,
                        (y0 >> cshift_h) - margin,
                    ]
                }
            })
            .collect()
    };
    crate::parallel::for_each_band(&mut planes, strides, &starts(0), |i, band| {
        let (y0, y1) = bands[i];
        let [(y_band, y_row0), (u_band, c_row0), (v_band, _)] = band;
        luma_vertical_edges(st, sps, y_band, y_row0, y0..y1);
        chroma_edges::<P, true>(st, sps, pps, [u_band, v_band], c_row0, y0..y1);
    });
    crate::parallel::for_each_band(&mut planes, strides, &starts(4), |i, band| {
        let (y0, y1) = bands[i];
        let [(y_band, y_row0), (u_band, c_row0), (v_band, _)] = band;
        luma_horizontal_edges(st, sps, y_band, y_row0, y0..y1);
        chroma_edges::<P, false>(st, sps, pps, [u_band, v_band], c_row0, y0..y1);
    });
    let [y, u, v] = planes;
    state.y_plane = y;
    state.u_plane = u;
    state.v_plane = v;
}

/// Luma vertical edges in luma rows `rows` (multiples of 8). `plane` holds
/// the plane from row `row0` on.
pub(crate) fn luma_vertical_edges<P: Pixel>(
    state: &PictureState<P>,
    sps: &Sps,
    plane: &mut [P],
    row0: usize,
    rows: std::ops::Range<usize>,
) {
    let pic_w = state.width as usize;
    let stride_y = state.y_stride;
    for y in rows.step_by(8) {
        luma_edges::<true>(&state.bs_vertical, pic_w, y, |x, bs0, bs1| {
            if !skip_vertical_slice_boundary(state, x, y) {
                let qp_avg = (get_qp_y(state, x as i32 - 1, y as i32)
                    + get_qp_y(state, x as i32, y as i32)
                    + 1)
                    >> 1;
                let nf = edge_no_filter(state, (x - 1, y), (x, y), (0, 4));
                let (beta_offset, tc_offset) = deblock_offsets(state, x, y);
                filter_luma_edge::<P, true>(
                    plane,
                    (y - row0) * stride_y + x,
                    stride_y as isize,
                    qp_avg,
                    bs0,
                    bs1,
                    beta_offset,
                    tc_offset,
                    sps.bit_depth_luma,
                    nf,
                );
            }
        });
    }
}

/// Luma horizontal edges at luma rows in `rows` (the first picture row has
/// none). `plane` holds the plane from row `row0` on.
pub(crate) fn luma_horizontal_edges<P: Pixel>(
    state: &PictureState<P>,
    sps: &Sps,
    plane: &mut [P],
    row0: usize,
    rows: std::ops::Range<usize>,
) {
    let pic_w = state.width as usize;
    let stride_y = state.y_stride;
    for y in rows.step_by(8).filter(|&y| y > 0) {
        luma_edges::<false>(&state.bs_horizontal, pic_w, y, |x, bs0, bs1| {
            if !skip_horizontal_slice_boundary(state, x, y) {
                let qp_avg = (get_qp_y(state, x as i32, y as i32 - 1)
                    + get_qp_y(state, x as i32, y as i32)
                    + 1)
                    >> 1;
                let nf = edge_no_filter(state, (x, y - 1), (x, y), (4, 0));
                let (beta_offset, tc_offset) = deblock_offsets(state, x, y);
                filter_luma_edge::<P, false>(
                    plane,
                    (y - row0) * stride_y + x,
                    stride_y as isize,
                    qp_avg,
                    bs0,
                    bs1,
                    beta_offset,
                    tc_offset,
                    sps.bit_depth_luma,
                    nf,
                );
            }
        });
    }
}

/// Chroma edges (vertical when `VERT`, else horizontal) whose luma row lies
/// in `rows`, on both chroma planes. `planes` hold the Cb and Cr planes
/// from chroma row `row0` on.
///
/// Chroma edges lie on the 8×8 chroma-sample grid; in luma coordinates that
/// is every `8 << SubWidthC-shift` columns / `8 << SubHeightC-shift` rows,
/// and the two boundary-strength probes along an edge sit `4 << shift` luma
/// samples apart (4:2:0 → the 16-luma grid; 4:4:4 → the 8-luma grid).
pub(crate) fn chroma_edges<P: Pixel, const VERT: bool>(
    state: &PictureState<P>,
    sps: &Sps,
    pps: &Pps,
    planes: [&mut [P]; 2],
    row0: usize,
    rows: std::ops::Range<usize>,
) {
    let chroma_array_type = sps.chroma_array_type();
    if chroma_array_type == 0 {
        return;
    }
    let pic_w = state.width as usize;
    let stride_uv = state.uv_stride;
    let cshift_w = state.chroma_shift_w as usize;
    let cshift_h = state.chroma_shift_h as usize;
    let step_x = 8usize << cshift_w; // vertical-edge column spacing (luma)
    let step_y = 8usize << cshift_h; // horizontal-edge row spacing (luma)
    let bs_dx = 4usize << cshift_w; // 2nd bS probe offset along a horiz edge
    let bs_dy = 4usize << cshift_h; // 2nd bS probe offset along a vert edge
    let offsets = [pps.pps_cb_qp_offset, pps.pps_cr_qp_offset];
    let [u_plane, v_plane] = planes;
    let mut planes = [u_plane, v_plane];

    // Band boundaries are multiples of 16 luma rows, so of `step_y` too.
    for y_l in rows.step_by(step_y).filter(|&y| VERT || y > 0) {
        let mut x_l = if VERT { step_x } else { 0 };
        while x_l < pic_w {
            // P / Q sample positions (luma) of the edge's first segment and
            // the second probe position along it.
            let (p, q, second) = if VERT {
                ((x_l - 1, y_l), (x_l, y_l), (x_l, y_l + bs_dy))
            } else {
                ((x_l, y_l - 1), (x_l, y_l), (x_l + bs_dx, y_l))
            };
            let bs_tab = if VERT {
                &state.bs_vertical
            } else {
                &state.bs_horizontal
            };
            let bs0 = read_bs(bs_tab, pic_w, x_l, y_l);
            let bs1 = read_bs(bs_tab, pic_w, second.0, second.1);
            if bs0 == 2 || bs1 == 2 {
                let skip = if VERT {
                    skip_vertical_slice_boundary(state, x_l, y_l)
                } else {
                    skip_horizontal_slice_boundary(state, x_l, y_l)
                };
                if skip {
                    x_l += step_x;
                    continue;
                }
                let avg = |(px, py): (usize, usize), (qx, qy): (usize, usize)| {
                    (get_qp_y(state, px as i32, py as i32)
                        + get_qp_y(state, qx as i32, qy as i32)
                        + 1)
                        >> 1
                };
                let along = if VERT { (0, bs_dy) } else { (bs_dx, 0) };
                let qp0_avg = avg(p, q);
                let qp1_avg = avg((p.0 + along.0, p.1 + along.1), second);
                let no_filter = edge_no_filter(state, p, q, along);
                let tc_offset = deblock_offsets(state, x_l, y_l).1;
                let pix_base = ((y_l >> cshift_h) - row0) * stride_uv + (x_l >> cshift_w);
                let (xstride, ystride) = if VERT {
                    (1, stride_uv as isize)
                } else {
                    (stride_uv as isize, 1)
                };
                for (plane, &qp_offset) in planes.iter_mut().zip(&offsets) {
                    filter_chroma_edge::<P>(
                        plane,
                        pix_base,
                        xstride,
                        ystride,
                        qp0_avg,
                        qp1_avg,
                        qp_offset,
                        tc_offset,
                        bs0,
                        bs1,
                        sps.bit_depth_chroma,
                        chroma_array_type,
                        no_filter,
                    );
                }
            }
            x_l += step_x;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::simd::available;
    use crate::simd::filters::luma_edge;

    /// xorshift64.
    pub(crate) struct Random(pub u64);

    impl Random {
        pub fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 >> 8
        }
        /// A number from `low` to `high`, both included.
        pub fn within(&mut self, low: i32, high: i32) -> i32 {
            low + (self.next() % (high - low + 1) as u64) as i32
        }
        pub fn bytes(&mut self, n: usize) -> Vec<u8> {
            (0..n).map(|_| self.next() as u8).collect()
        }
    }

    /// The luma samples of a line across an edge, p3 to q3, and whether it
    /// goes through the strong filter, for a segment of 4 (spec 8.7.2.5).
    fn luma_reference(lines: &mut [[i32; 8]; 4], beta: i32, tc: i32) -> &'static str {
        let bend = |l: &[i32; 8], at: [usize; 3]| (l[at[0]] - 2 * l[at[1]] + l[at[2]]).abs();
        let dp = |l: &[i32; 8]| bend(l, [1, 2, 3]);
        let dq = |l: &[i32; 8]| bend(l, [6, 5, 4]);
        let (first, last) = (lines[0], lines[3]);
        if tc == 0 || dp(&first) + dq(&first) + dp(&last) + dq(&last) >= beta {
            return "none";
        }
        let strong = [first, last].iter().all(|l| {
            2 * (dp(l) + dq(l)) < beta >> 2
                && (l[0] - l[3]).abs() + (l[7] - l[4]).abs() < beta >> 3
                && (l[3] - l[4]).abs() < (5 * tc + 1) >> 1
        });
        let side = (beta + (beta >> 1)) >> 3;
        let (more_p, more_q) = (dp(&first) + dp(&last) < side, dq(&first) + dq(&last) < side);
        for l in lines {
            let [p3, p2, p1, p0, q0, q1, q2, q3] = *l;
            if strong {
                let near = |new: i32, old: i32| new.clamp(old - 2 * tc, old + 2 * tc);
                l[1] = near((2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3, p2);
                l[2] = near((p2 + p1 + p0 + q0 + 2) >> 2, p1);
                l[3] = near((p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3, p0);
                l[4] = near((p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4) >> 3, q0);
                l[5] = near((p0 + q0 + q1 + q2 + 2) >> 2, q1);
                l[6] = near((p0 + q0 + q1 + 3 * q2 + 2 * q3 + 4) >> 3, q2);
                continue;
            }
            let delta = (9 * (q0 - p0) - 3 * (q1 - p1) + 8) >> 4;
            if delta.abs() < 10 * tc {
                let (delta, half) = (delta.clamp(-tc, tc), tc >> 1);
                let clip = |v: i32| v.clamp(0, 255);
                (l[3], l[4]) = (clip(p0 + delta), clip(q0 - delta));
                if more_p {
                    let by = (((p2 + p0 + 1) >> 1) - p1 + delta) >> 1;
                    l[2] = clip(p1 + by.clamp(-half, half));
                }
                if more_q {
                    let by = (((q2 + q0 + 1) >> 1) - q1 - delta) >> 1;
                    l[5] = clip(q1 + by.clamp(-half, half));
                }
            }
        }
        if strong { "strong" } else { "weak" }
    }

    /// Where sample `k` of line `l` of a block across an edge is.
    pub(crate) fn at(vertical: bool, first: usize, stride: usize, l: usize, k: usize) -> usize {
        let (r, c) = if vertical { (l, k) } else { (k, l) };
        first + r * stride + c
    }

    #[test]
    fn luma_kernel_matches_the_specification() {
        if !available() {
            return;
        }
        let mut random = Random(0x3114_0101);
        let mut seen = std::collections::BTreeMap::new();
        for round in 0..60_000 {
            // From flat to noisy sides, with a step between them
            let vertical = round % 2 == 0;
            let (stride, first) = (random.within(8, 20) as usize, random.within(0, 9) as usize);
            let mut plane = random.bytes(first + 7 * stride + 8);
            let noise = [0, 1, 2, 4, 9, 40][round / 2 % 6];
            for half in 0..2 {
                let base = random.within(0, 255);
                let step = random.within(-1, 1) * random.within(0, [3, 12, 60][round % 3]);
                let slope = random.within(-2, 2);
                for (l, k) in (0..32).map(|i| (half * 4 + i / 8, i % 8)) {
                    let far = if k < 4 { 0 } else { step };
                    let v = base + far + slope * k as i32 + random.within(-noise, noise);
                    plane[at(vertical, first, stride, l, k)] = v.clamp(0, 255) as u8;
                }
            }
            // At times a sample so far off that sums with it don't fit a byte
            if random.within(0, 3) == 0 {
                let (l, k) = (random.within(0, 7) as usize, random.within(0, 7) as usize);
                plane[at(vertical, first, stride, l, k)] ^= 128;
            }
            let beta = random.within(1, 64);
            let tc = [(); 2].map(|()| random.within(0, 24) * random.within(0, 3).min(1));
            let mut want = plane.clone();
            let kinds = [0, 1].map(|half| {
                let place = |l: usize, k: usize| at(vertical, first, stride, 4 * half + l, k);
                let mut lines: [[i32; 8]; 4] =
                    std::array::from_fn(|l| std::array::from_fn(|k| i32::from(plane[place(l, k)])));
                let kind = luma_reference(&mut lines, beta, tc[half]);
                for (l, k) in (0..32).map(|i| (i / 8, i % 8)) {
                    want[place(l, k)] = lines[l][k] as u8;
                }
                kind
            });
            *seen.entry(kinds).or_insert(0) += 1;
            // SAFETY: the kernels are available.
            let done = unsafe {
                if vertical {
                    luma_edge::<true>(&mut plane, first, stride, beta, tc)
                } else {
                    luma_edge::<false>(&mut plane, first, stride, beta, tc)
                }
            };
            assert!(done);
            assert_eq!(plane, want, "{kinds:?}, beta {beta}, tc {tc:?}, {vertical}");
        }
        assert_eq!(seen.len(), 9, "{seen:?}");
        assert!(seen.values().all(|&n| n > 100), "{seen:?}");
    }

    #[test]
    fn luma_kernel_refuses_a_block_past_the_plane() {
        if !available() {
            return;
        }
        let mut plane = [7; 100];
        // SAFETY: the kernels are available.
        unsafe {
            for (first, stride) in [(23, 10), (0, 14), (usize::MAX, 10), (0, usize::MAX / 7 + 1)] {
                assert!(!luma_edge::<true>(&mut plane, first, stride, 64, [24; 2]));
                assert!(!luma_edge::<false>(&mut plane, first, stride, 64, [24; 2]));
            }
            assert!(luma_edge::<true>(&mut plane, 22, 10, 64, [24; 2]));
            assert!(luma_edge::<false>(&mut plane, 22, 10, 64, [24; 2]));
        }
        assert_eq!(plane, [7; 100]);
    }
}
