//! H.264 deblocking filter (spec section 8.7).
//!
//! Applied after all macroblocks in a slice are decoded. For each MB in raster
//! order, vertical edges are filtered left-to-right, then horizontal edges
//! top-to-bottom. Each edge consists of 4-sample segments filtered independently.

use crate::decoder::Frame;
use crate::pixel::Pixel;
use crate::slice::SliceHeader;
use alloc::boxed::Box;

/// Macroblock type for boundary strength derivation.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum MbType {
    #[default]
    Intra,
    Ipcm,
    Inter,
}

/// Per-macroblock metadata needed by the deblocking filter.
/// One slice's deblocking settings from its header. Each MB's edges are
/// filtered as its own slice says (spec 8.7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SliceDeblock {
    pub disable_deblocking_filter_idc: u32,
    pub slice_alpha_c0_offset_div2: i32,
    pub slice_beta_offset_div2: i32,
}

#[derive(Clone, Default)]
pub struct MbInfo {
    pub mb_type: MbType,
    pub qp_y: i32,
    pub motion: BlockMotion,
    /// Per-4x4-block non-zero coefficient count. True if any coefficients were coded.
    pub nnz: [bool; 16],
    /// Number of reference lists used (1 for P-slice, 2 for B-slice, 0 for I-slice).
    pub list_count: u8,
    /// True if this MB uses 8x8 transform (High profile transform_size_8x8_flag).
    pub is_8x8dct: bool,
}

/// A skipped or uniformly predicted MB only needs one motion tuple. Keep
/// heterogeneous predictions at full 4x4 precision, in block scan order.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Prediction {
    pub mv: [[i16; 2]; 2],
    pub refs: [i8; 2],
    pub poc: [i32; 2],
}

#[derive(Clone)]
pub(crate) enum BlockMotion {
    Uniform(Prediction),
    Split(Box<[Prediction; 16]>),
}

impl Default for BlockMotion {
    fn default() -> Self {
        Self::Uniform(Prediction::default())
    }
}

impl BlockMotion {
    #[inline]
    fn uniform(&self) -> bool {
        matches!(self, Self::Uniform(_))
    }

    #[inline]
    fn at(&self, block: usize) -> &Prediction {
        match self {
            Self::Uniform(p) => p,
            Self::Split(parts) => &parts[block],
        }
    }

    /// Spatial direct with direct_8x8_inference_flag uses the four outside
    /// corners in scan order. A nonnegative L0 index always takes priority.
    pub(crate) fn spatial_zero_mask(&self) -> u8 {
        let still = |p: &Prediction| {
            let list = usize::from(p.refs[0] < 0);
            let [x, y] = p.mv[list];
            p.refs[list] == 0 && x.unsigned_abs() <= 1 && y.unsigned_abs() <= 1
        };
        match self {
            Self::Uniform(p) => u8::from(still(p)) * 15,
            Self::Split(parts) => {
                let mut mask = 0;
                for (i, &block) in [0, 5, 10, 15].iter().enumerate() {
                    mask |= u8::from(still(&parts[block])) << i;
                }
                mask
            }
        }
    }

    pub(crate) fn write_pocs(&self, l0: &mut [i32], l1: &mut [i32]) {
        match self {
            Self::Uniform(p) => {
                l0.fill(p.poc[0]);
                l1.fill(p.poc[1]);
            }
            Self::Split(parts) => {
                for ((a, b), p) in l0.iter_mut().zip(l1).zip(parts.iter()) {
                    [*a, *b] = p.poc;
                }
            }
        }
    }
}

// H.264 Table 8-16a: alpha threshold indexed by indexA = clamp(0..51, QPavg + offset_a)
#[rustfmt::skip]
const ALPHA_TABLE: [i32; 52] = [
     0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,
     4,  4,  5,  6,  7,  8,  9, 10, 12, 13, 15, 17, 20, 22, 25, 28,
    32, 36, 40, 45, 50, 56, 63, 71, 80, 90,101,113,127,144,162,182,
   203,226,255,255,
];

// H.264 Table 8-16b: beta threshold
#[rustfmt::skip]
const BETA_TABLE: [i32; 52] = [
     0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,
     2,  2,  2,  3,  3,  3,  3,  4,  4,  4,  6,  6,  7,  7,  8,  8,
     9,  9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 15, 16, 16,
    17, 17, 18, 18,
];

// H.264 Table 8-16c: tc0 indexed by [indexA][bS-1] for bS=1..3
#[rustfmt::skip]
const TC0_TABLE: [[i32; 3]; 52] = [
    [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0],
    [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0],
    [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 0], [ 0, 0, 1],
    [ 0, 0, 1], [ 0, 0, 1], [ 0, 0, 1], [ 0, 1, 1], [ 0, 1, 1], [ 1, 1, 1],
    [ 1, 1, 1], [ 1, 1, 1], [ 1, 1, 1], [ 1, 1, 2], [ 1, 1, 2], [ 1, 1, 2],
    [ 1, 1, 2], [ 1, 2, 3], [ 1, 2, 3], [ 2, 2, 3], [ 2, 2, 4], [ 2, 3, 4],
    [ 2, 3, 4], [ 3, 3, 5], [ 3, 4, 6], [ 3, 4, 6], [ 4, 5, 7], [ 4, 5, 8],
    [ 4, 6, 9], [ 5, 7,10], [ 6, 8,11], [ 6, 8,13], [ 7,10,14], [ 8,11,16],
    [ 9,12,18], [10,13,20], [11,15,23], [13,17,25],
];

/// Apply the deblocking filter to a fully decoded frame.
pub fn filter_frame(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    _mb_height: usize,
    header: &SliceHeader,
    chroma_qp_index_offset: i32,
) {
    filter_frame_params(
        frame,
        mb_info,
        mb_width,
        header.disable_deblocking_filter_idc,
        header.slice_alpha_c0_offset_div2,
        header.slice_beta_offset_div2,
        chroma_qp_index_offset,
    );
}

/// Apply deblocking with explicit parameters (no SliceHeader needed).
#[allow(clippy::needless_range_loop)]
pub fn filter_frame_params(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    disable_deblocking_filter_idc: u32,
    slice_alpha_c0_offset_div2: i32,
    slice_beta_offset_div2: i32,
    chroma_qp_index_offset: i32,
) {
    filter_frame_inner(
        frame,
        mb_info,
        mb_width,
        &vec![0; mb_info.len()],
        &[SliceDeblock {
            disable_deblocking_filter_idc,
            slice_alpha_c0_offset_div2,
            slice_beta_offset_div2,
        }],
        chroma_qp_index_offset,
        chroma_qp_index_offset,
        Interlace::default(),
        0..mb_info.len(),
    );
}

/// Apply deblocking with MBAFF and field picture support. `mb_slice_id`
/// gives each MB's slice, an index into `slices`; Cr uses the second chroma
/// QP offset.
#[allow(clippy::too_many_arguments)]
pub(crate) fn filter_frame_mbaff(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    chroma_qp_index_offset: i32,
    second_chroma_qp_index_offset: i32,
    interlace: Interlace,
) {
    filter_frame_inner(
        frame,
        mb_info,
        mb_width,
        mb_slice_id,
        slices,
        chroma_qp_index_offset,
        second_chroma_qp_index_offset,
        interlace,
        0..mb_info.len(),
    );
}

/// Deblock only macroblocks `mbs` (in decoding order). Filtering is a single
/// raster-order pass where each MB filters its left and top edges, so
/// calling this on consecutive ranges gives exactly the result of
/// [`filter_frame_mbaff`], provided each range's MBs and their left/top
/// neighbours are final when it runs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn filter_mb_range(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    chroma_qp_index_offset: i32,
    second_chroma_qp_index_offset: i32,
    interlace: Interlace,
    mbs: core::ops::Range<usize>,
) {
    filter_frame_inner(
        frame,
        mb_info,
        mb_width,
        mb_slice_id,
        slices,
        chroma_qp_index_offset,
        second_chroma_qp_index_offset,
        interlace,
        mbs,
    );
}

#[allow(clippy::too_many_arguments)]
fn filter_frame_inner(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    chroma_qp_index_offset: i32,
    second_chroma_qp_index_offset: i32,
    interlace: Interlace,
    mbs: core::ops::Range<usize>,
) {
    // Sample type by bit depth: the 8-bit filter is its own instantiation
    if frame.bit_depth > 8 {
        filter_frame_inner_px::<u16>(
            frame,
            mb_info,
            mb_width,
            mb_slice_id,
            slices,
            chroma_qp_index_offset,
            second_chroma_qp_index_offset,
            interlace,
            mbs,
        )
    } else {
        filter_frame_inner_px::<u8>(
            frame,
            mb_info,
            mb_width,
            mb_slice_id,
            slices,
            chroma_qp_index_offset,
            second_chroma_qp_index_offset,
            interlace,
            mbs,
        )
    }
}

#[allow(clippy::needless_range_loop, clippy::too_many_arguments)]
fn filter_frame_inner_px<P: Pixel>(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    chroma_qp_index_offset: i32,
    second_chroma_qp_index_offset: i32,
    interlace: Interlace,
    mbs: core::ops::Range<usize>,
) {
    if let Some(mb_field) = interlace.mbaff_field {
        for m in mbs.start..mbs.end.min(mb_info.len()) {
            filter_mb_mbaff::<P>(
                frame,
                mb_info,
                mb_width,
                mb_slice_id,
                slices,
                [chroma_qp_index_offset, second_chroma_qp_index_offset],
                mb_field,
                m,
            );
        }
        return;
    }
    // Field pictures: intra horizontal MB edges get bS 3 and vertical MV
    // differences are in field units (spec 8.7.2.1)
    let mvy_limit = if interlace.field_pic { 2 } else { 4 };
    // The frame is still at its coded size here (cropping happens on output),
    // so a row is mb_width MBs long whatever frame.width says
    let stride_y = mb_width * 16;
    let stride_c = mb_width * 8;
    // 4:2:2 chroma has a line per luma line (16 per MB) and transform
    // block edges every 4 of them
    let c422 = frame.chroma_format == crate::decoder::ChromaFormat::Yuv422;
    let sy = frame.chroma_format.shift_y() as usize;

    // 4x4 block index layout within an MB (raster scan):
    //  0  1  4  5
    //  2  3  6  7
    //  8  9 12 13
    // 10 11 14 15
    // For vertical edges: blocks to the left of edge column
    // For horizontal edges: blocks above edge row

    let cqp = [chroma_qp_index_offset, second_chroma_qp_index_offset];
    // Edge parameters memo: internal edges and equal-QP MB edges share one
    // set, kept across macroblocks.
    let mut qp_memo = QpMemo::default();

    for mb_idx in mbs.start..mbs.end.min(mb_info.len()) {
        // Compute spatial position and column/row for neighbor checks
        let (mb_col, mb_row) = (mb_idx % mb_width, mb_idx / mb_width);
        let (mb_x, mb_y) = (mb_col * 16, mb_row * 16);
        let mb_q = &mb_info[mb_idx];

        // With identical flat neighbours every internal and external
        // strength is zero. Slice boundaries may suppress an edge but
        // cannot turn a zero strength into a nonzero one.
        let flat_q = is_flat(mb_q);
        if flat_q {
            let prediction = mb_q.motion.at(0);
            let same = |other: &MbInfo| {
                let equal = same_flat_prediction(other, prediction);
                #[cfg(test)]
                if equal {
                    assert_eq!(flat_pair_bs(other, mb_q, mvy_limit), Some([0; 4]));
                }
                equal
            };
            if (mb_col == 0 || same(&mb_info[mb_idx - 1]))
                && (mb_row == 0 || same(&mb_info[mb_idx - mb_width]))
            {
                continue;
            }
        }

        // This MB's edges are filtered as its own slice's header says
        let slice_id = mb_slice_id.get(mb_idx).copied().unwrap_or(0);
        let slice = slices
            .get(usize::from(slice_id))
            .or(slices.last())
            .copied()
            .unwrap_or_default();
        if slice.disable_deblocking_filter_idc == 1 {
            continue;
        }
        let filter_offset_a = slice.slice_alpha_c0_offset_div2.wrapping_mul(2);
        let filter_offset_b = slice.slice_beta_offset_div2.wrapping_mul(2);
        // With 2, edges shared with an MB of another slice aren't filtered
        let other_slice = |neighbour: usize| {
            slice.disable_deblocking_filter_idc == 2
                && mb_slice_id.get(neighbour).copied().unwrap_or(slice_id) != slice_id
        };

        // All internal strengths vanish together when no coefficient is
        // present and the entire inter MB shares one motion tuple.
        let edges = if flat_q { 1 } else { 4 };
        // -- Vertical edges (left to right) --
        for edge in 0..edges {
            let edge_x = mb_x + edge * 4;
            if edge == 0 && mb_col == 0 {
                continue;
            }

            let is_mb_edge = edge == 0;

            // 8x8 transform: skip internal odd edges (spec 8.7.2.1).
            // Edges 1 and 3 fall inside 8x8 transform blocks, so no filtering.
            if !is_mb_edge && (edge & 1) != 0 && mb_q.is_8x8dct {
                continue;
            }

            // Left neighbor MB
            let left_mb_idx = if is_mb_edge { mb_idx - 1 } else { mb_idx };
            if is_mb_edge && other_slice(left_mb_idx) {
                continue;
            }
            let mb_p = &mb_info[left_mb_idx];
            // Two flat MBs: all four segments share one bS (1, or 0 which
            // skips the edge); no per-segment derivation.
            let flat_bs = if is_mb_edge && flat_q {
                flat_pair_bs(mb_p, mb_q, mvy_limit)
            } else {
                None
            };
            let seg_bs = flat_bs.unwrap_or_else(|| {
                edge_seg_bs(
                    mb_p,
                    mb_q,
                    !is_mb_edge && mb_q.motion.uniform(),
                    |seg| {
                        if is_mb_edge {
                            BLK_COL[3][seg]
                        } else {
                            BLK_COL[edge - 1][seg]
                        }
                    },
                    |seg| BLK_COL[edge][seg],
                    if is_mb_edge { 4 } else { 3 },
                    mvy_limit,
                )
            });
            if seg_bs == [0; 4] {
                continue;
            }

            let eqp = qp_memo.get::<P>(mb_p.qp_y, mb_q.qp_y, filter_offset_a, filter_offset_b, cqp);
            let (index_a, alpha, beta) = eqp.luma;
            let [cb, cr] = eqp.chroma;

            // Luma: the 16 lines of the edge at once, line i taking the bS
            // of its segment
            if alpha != 0 && beta != 0 {
                if P::BYTES == 1 {
                    let off = mb_y * stride_y + edge_x;
                    filter_luma_edge::<true>(&mut frame.y, off, stride_y, seg_bs, eqp.luma);
                } else {
                    let lp = LineParams::segments::<P, 4>(index_a, seg_bs);
                    filter_v_lines::<P>(
                        &mut frame.y,
                        stride_y,
                        edge_x,
                        mb_y,
                        16,
                        &lp,
                        (alpha, beta),
                        true,
                    );
                }
            }

            // Chroma: each line takes the bS of the luma segment beside it
            if edge % 2 == 0 {
                let c_edge_x = mb_col * 8 + (edge / 2) * 4;
                let rows = 16 >> sy;
                if P::BYTES == 1 && rows == 8 && cb == cr {
                    filter_uv_pair::<true>(
                        &mut frame.u,
                        &mut frame.v,
                        (mb_y >> sy) * stride_c + c_edge_x,
                        stride_c,
                        seg_bs,
                        cb,
                    );
                    continue;
                }
                // Cb and Cr often share index_a: build the line parameters once.
                let mut prev: Option<(usize, LineParams)> = None;
                for (plane, (c_index_a, c_alpha, c_beta)) in
                    [(&mut frame.u, cb), (&mut frame.v, cr)]
                {
                    if c_alpha == 0 || c_beta == 0 {
                        continue;
                    }
                    let lp = match prev {
                        Some((ia, lp)) if ia == c_index_a => lp,
                        _ => {
                            let lp = if rows == 8 {
                                LineParams::segments::<P, 2>(c_index_a, seg_bs)
                            } else {
                                LineParams::segments::<P, 4>(c_index_a, seg_bs)
                            };
                            prev = Some((c_index_a, lp));
                            lp
                        }
                    };
                    filter_v_lines::<P>(
                        plane,
                        stride_c,
                        c_edge_x,
                        mb_y >> sy,
                        rows,
                        &lp,
                        (c_alpha, c_beta),
                        false,
                    );
                }
            }
        }

        // -- Horizontal edges (top to bottom) --
        for edge in 0..edges {
            let edge_y = mb_y + edge * 4;

            let is_mb_edge = edge == 0;

            // Check if there's an above neighbor
            if is_mb_edge && mb_row == 0 {
                continue;
            }

            // 8x8 transform: skip internal odd edges (spec 8.7.2.1),
            // except for 4:2:2 chroma, whose 4x4 blocks still have edges there
            let skip_luma = !is_mb_edge && (edge & 1) != 0 && mb_q.is_8x8dct;
            if skip_luma && !c422 {
                continue;
            }

            // Above neighbor MB
            let above_mb_idx = if is_mb_edge {
                mb_idx - mb_width
            } else {
                mb_idx
            };
            if is_mb_edge && other_slice(above_mb_idx) {
                continue;
            }
            let mb_p = &mb_info[above_mb_idx];
            // Two flat MBs: all four segments share one bS (see above).
            let flat_bs = if is_mb_edge && flat_q {
                flat_pair_bs(mb_p, mb_q, mvy_limit)
            } else {
                None
            };
            let seg_bs = flat_bs.unwrap_or_else(|| {
                edge_seg_bs(
                    mb_p,
                    mb_q,
                    !is_mb_edge && mb_q.motion.uniform(),
                    |seg| {
                        if is_mb_edge {
                            BLK_COL[seg][3]
                        } else {
                            BLK_COL[seg][edge - 1]
                        }
                    },
                    |seg| BLK_COL[seg][edge],
                    if is_mb_edge && !interlace.field_pic {
                        4
                    } else {
                        3
                    },
                    mvy_limit,
                )
            });

            if seg_bs == [0; 4] {
                continue;
            }

            let eqp = qp_memo.get::<P>(mb_p.qp_y, mb_q.qp_y, filter_offset_a, filter_offset_b, cqp);
            let (index_a, alpha, beta) = eqp.luma;
            let [cb, cr] = eqp.chroma;

            // Luma: the 16 lines (columns) of the edge at once, line i taking
            // the bS of its segment
            if !skip_luma && alpha != 0 && beta != 0 {
                let off = edge_y * stride_y + mb_x;
                if P::BYTES == 1 {
                    filter_luma_edge::<false>(&mut frame.y, off, stride_y, seg_bs, eqp.luma);
                } else {
                    let lp = LineParams::segments::<P, 4>(index_a, seg_bs);
                    filter_h_lines::<P>(&mut frame.y, off, stride_y, 16, &lp, (alpha, beta), true);
                }
            }

            // Chroma: each column takes the bS of the luma segment above it.
            // 4:2:0 chroma has an edge every other luma edge, 4:2:2 one at each.
            if c422 || edge % 2 == 0 {
                let c_edge_y = (mb_y >> sy) + (edge >> sy) * 4;
                let off = c_edge_y * stride_c + mb_x / 2;
                if P::BYTES == 1 && cb == cr {
                    filter_uv_pair::<false>(&mut frame.u, &mut frame.v, off, stride_c, seg_bs, cb);
                    continue;
                }
                let mut prev: Option<(usize, LineParams)> = None;
                for (plane, (c_index_a, c_alpha, c_beta)) in
                    [(&mut frame.u, cb), (&mut frame.v, cr)]
                {
                    if c_alpha == 0 || c_beta == 0 {
                        continue;
                    }
                    let lp = match prev {
                        Some((ia, lp)) if ia == c_index_a => lp,
                        _ => {
                            let lp = LineParams::segments::<P, 2>(c_index_a, seg_bs);
                            prev = Some((c_index_a, lp));
                            lp
                        }
                    };
                    filter_h_lines::<P>(plane, off, stride_c, 8, &lp, (c_alpha, c_beta), false);
                }
            }
        }
    }
}

/// Interlaced structure of the picture being deblocked.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Interlace<'a> {
    /// MBAFF frame: `mb_field_decoding_flag` of each macroblock pair.
    pub(crate) mbaff_field: Option<&'a [bool]>,
    /// Field picture: horizontal MB edges next to intra MBs get bS 3 and
    /// vertical MV differences count from 2 (field units).
    pub(crate) field_pic: bool,
}

/// alpha' scaled to the bit depth (spec 8.7.2.2: alpha = alpha' << (BitDepth - 8)).
#[inline(always)]
fn scaled_alpha<P: Pixel>(index_a: usize) -> i32 {
    ALPHA_TABLE[index_a] << (P::BIT_DEPTH - 8)
}

/// beta' scaled to the bit depth.
#[inline(always)]
fn scaled_beta<P: Pixel>(index_b: usize) -> i32 {
    BETA_TABLE[index_b] << (P::BIT_DEPTH - 8)
}

/// tC0' scaled to the bit depth, for bS `bs_minus1 + 1`.
#[inline(always)]
fn scaled_tc0<P: Pixel>(index_a: usize, bs_minus1: usize) -> i32 {
    TC0_TABLE[index_a][bs_minus1] << (P::BIT_DEPTH - 8)
}

#[inline]
fn is_intra(mb: &MbInfo) -> bool {
    mb.mb_type == MbType::Intra || mb.mb_type == MbType::Ipcm
}

/// Sample layout of one macroblock: rows `y0 + r` at line step `ls`
/// starting at column offset `x0` (the line step and offset place an MBAFF
/// field MB on every other frame line), and likewise for chroma.
#[derive(Clone, Copy)]
struct MbGeom {
    x0: usize,
    y0: usize,
    ls: usize,
    cx0: usize,
    cy0: usize,
    cls: usize,
}

impl MbGeom {
    fn mbaff(mb_idx: usize, mb_width: usize, field: bool, sy: usize) -> Self {
        let (stride_y, stride_c) = (mb_width * 16, mb_width * 8);
        // Chroma lines per MB: 8 for 4:2:0, 16 for 4:2:2
        let ch = 16 >> sy;
        let pair = mb_idx / 2;
        let (col, prow, bottom) = (pair % mb_width, pair / mb_width, mb_idx % 2);
        if field {
            MbGeom {
                x0: bottom * stride_y + col * 16,
                y0: prow * 16,
                ls: 2 * stride_y,
                cx0: bottom * stride_c + col * 8,
                cy0: prow * ch,
                cls: 2 * stride_c,
            }
        } else {
            MbGeom {
                x0: col * 16,
                y0: prow * 32 + 16 * bottom,
                ls: stride_y,
                cx0: col * 8,
                cy0: prow * 2 * ch + ch * bottom,
                cls: stride_c,
            }
        }
    }
}

/// Edge filter parameters for luma and both chroma planes.
#[derive(Clone, Copy)]
struct EdgeQp {
    luma: (usize, i32, i32),
    chroma: [(usize, i32, i32); 2],
}

impl EdgeQp {
    fn new<P: Pixel>(qp_p: i32, qp_q: i32, off_a: i32, off_b: i32, cqp_offset: [i32; 2]) -> Self {
        let params = |qp: i32| {
            let index_a = (qp + off_a).clamp(0, 51) as usize;
            let index_b = (qp + off_b).clamp(0, 51) as usize;
            (
                index_a,
                scaled_alpha::<P>(index_a),
                scaled_beta::<P>(index_b),
            )
        };
        let chroma = cqp_offset.map(|o| {
            params(
                (crate::residual::chroma_qp_bd(qp_p, o, P::QP_BD_OFFSET)
                    + crate::residual::chroma_qp_bd(qp_q, o, P::QP_BD_OFFSET)
                    + 1)
                    >> 1,
            )
        });
        EdgeQp {
            luma: params((qp_p.wrapping_add(qp_q).wrapping_add(1)) >> 1),
            chroma,
        }
    }
}

#[inline]
fn tc0_for<P: Pixel>(index_a: usize, bs: i32) -> i32 {
    if bs < 4 {
        scaled_tc0::<P>(index_a, (bs - 1) as usize)
    } else {
        0
    }
}

/// Filter the vertical edge at luma column `ex` (chroma `ex / 2` when even)
/// of an MB with geometry `g`; `bs[k]` covers luma rows `4k..4k + 4`.
fn filter_v_edge<P: Pixel>(frame: &mut Frame, g: MbGeom, ex: usize, bs: [i32; 4], qp: EdgeQp) {
    let (index_a, alpha, beta) = qp.luma;
    for (seg, &b) in bs.iter().enumerate() {
        if b != 0 {
            let tc0 = tc0_for::<P>(index_a, b);
            filter_edge_v::<P>(
                &mut frame.y,
                g.ls,
                g.x0 + ex,
                g.y0 + seg * 4,
                4,
                b,
                alpha,
                beta,
                tc0,
            );
        }
    }
    if ex.is_multiple_of(8) {
        let sy = frame.chroma_format.shift_y() as usize;
        for (plane, (c_index_a, c_alpha, c_beta)) in
            [(&mut frame.u, qp.chroma[0]), (&mut frame.v, qp.chroma[1])]
        {
            for cy in 0..(16 >> sy) {
                let b = bs[(cy << sy) / 4];
                if b != 0 {
                    let tc0 = tc0_for::<P>(c_index_a, b);
                    filter_edge_v_chroma::<P>(
                        plane,
                        g.cls,
                        g.cx0 + ex / 2,
                        g.cy0 + cy,
                        1,
                        b,
                        c_alpha,
                        c_beta,
                        tc0,
                    );
                }
            }
        }
    }
}

/// Filter the horizontal edge at luma row `ey` of an MB with geometry `g`;
/// `bs[k]` covers luma columns `4k..4k + 4`. Chroma has an edge there at
/// every other luma edge for 4:2:0 and at each for 4:2:2; `luma` false
/// filters only chroma (4:2:2 edges inside an 8x8 luma transform block).
fn filter_h_edge<P: Pixel>(
    frame: &mut Frame,
    g: MbGeom,
    ey: usize,
    bs: [i32; 4],
    qp: EdgeQp,
    luma: bool,
) {
    let (index_a, alpha, beta) = qp.luma;
    let sy = frame.chroma_format.shift_y() as usize;
    for (seg, &b) in bs.iter().enumerate() {
        if b != 0 && luma {
            let tc0 = tc0_for::<P>(index_a, b);
            filter_edge_h::<P>(
                &mut frame.y,
                g.ls,
                g.x0 + seg * 4,
                g.y0 + ey,
                4,
                b,
                alpha,
                beta,
                tc0,
            );
        }
    }
    if sy == 0 || ey.is_multiple_of(8) {
        for (plane, (c_index_a, c_alpha, c_beta)) in
            [(&mut frame.u, qp.chroma[0]), (&mut frame.v, qp.chroma[1])]
        {
            for cx in 0..8 {
                let b = bs[cx / 2];
                if b != 0 {
                    let tc0 = tc0_for::<P>(c_index_a, b);
                    filter_edge_h_chroma::<P>(
                        plane,
                        g.cls,
                        g.cx0 + cx,
                        g.cy0 + (ey >> sy),
                        1,
                        b,
                        c_alpha,
                        c_beta,
                        tc0,
                    );
                }
            }
        }
    }
}

/// bS of the four segments of an edge between `p` and `q` (blocks `blk_p`
/// / `blk_q` per segment). `intra_bs` is used when either MB is intra;
/// `mixed` marks a frame/field MB edge, which gets at least 1.
#[allow(clippy::too_many_arguments)]
fn edge_bs(
    p: &MbInfo,
    q: &MbInfo,
    blk_p: impl Fn(usize) -> usize,
    blk_q: impl Fn(usize) -> usize,
    intra_bs: i32,
    mixed: bool,
    mvy_limit: i32,
) -> [i32; 4] {
    if is_intra(p) || is_intra(q) {
        return [intra_bs; 4];
    }
    core::array::from_fn(|seg| {
        let (bp, bq) = (blk_p(seg), blk_q(seg));
        if p.nnz[bp] || q.nnz[bq] {
            2
        } else if mixed || check_mv_diff(p, q, bp, bq, mvy_limit) {
            1
        } else {
            0
        }
    })
}

/// Deblock macroblock `m` of an MBAFF frame (spec 8.7 with MbaffFrameFlag,
/// following FFmpeg's `ff_h264_filter_mb`). Field MBs are filtered on their
/// own field lines; edges between a frame and a field pair use the sample
/// geometry of spec Table 6-4:
/// - a left edge to a pair of the other kind takes, per row, the left MB and
///   QP that hold the neighbouring sample (bS 4 next to intra, else 1 or 2);
/// - the top edge of a frame MB below a field pair is filtered twice, once
///   against each field of that pair;
/// - the top edge of a field MB uses the same-parity lines of the pair above.
#[allow(clippy::too_many_arguments)]
fn filter_mb_mbaff<P: Pixel>(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    cqp_offset: [i32; 2],
    mb_field: &[bool],
    m: usize,
) {
    let pair = m / 2;
    let (col, prow, bottom) = (pair % mb_width, pair / mb_width, m % 2 == 1);
    let Some(&field) = mb_field.get(pair) else {
        return;
    };
    let sy = frame.chroma_format.shift_y() as usize;
    let g = MbGeom::mbaff(m, mb_width, field, sy);
    let q = &mb_info[m];
    let slice_id = mb_slice_id.get(m).copied().unwrap_or(0);
    let slice = slices
        .get(usize::from(slice_id))
        .or(slices.last())
        .copied()
        .unwrap_or_default();
    if slice.disable_deblocking_filter_idc == 1 {
        return;
    }
    let off_a = slice.slice_alpha_c0_offset_div2.wrapping_mul(2);
    let off_b = slice.slice_beta_offset_div2.wrapping_mul(2);
    let other_slice = |n: usize| {
        slice.disable_deblocking_filter_idc == 2
            && mb_slice_id.get(n).copied().unwrap_or(slice_id) != slice_id
    };
    let mvy_limit = if field { 2 } else { 4 };
    let pair_field = |mb: usize| mb_field.get(mb / 2).copied().unwrap_or(false);

    // -- Left MB edge --
    if col > 0 && !other_slice((pair - 1) * 2) {
        let lp = pair - 1;
        if pair_field(lp * 2) == field {
            let p = &mb_info[lp * 2 + bottom as usize];
            let bs = edge_bs(
                p,
                q,
                |s| blk_idx(3, s),
                |s| blk_idx(0, s),
                4,
                false,
                mvy_limit,
            );
            filter_v_edge::<P>(
                frame,
                g,
                0,
                bs,
                EdgeQp::new::<P>(p.qp_y, q.qp_y, off_a, off_b, cqp_offset),
            );
        } else {
            filter_mixed_left_edge::<P>(
                frame, mb_info, g, q, lp, field, bottom, off_a, off_b, cqp_offset,
            );
        }
    }
    // -- Internal vertical edges --
    for edge in 1..4 {
        if (edge & 1) != 0 && q.is_8x8dct {
            continue;
        }
        let bs = edge_bs(
            q,
            q,
            |s| blk_idx(edge - 1, s),
            |s| blk_idx(edge, s),
            3,
            false,
            mvy_limit,
        );
        filter_v_edge::<P>(
            frame,
            g,
            edge * 4,
            bs,
            EdgeQp::new::<P>(q.qp_y, q.qp_y, off_a, off_b, cqp_offset),
        );
    }

    // -- Top MB edge --
    let above = if !field && bottom {
        Some(m - 1)
    } else if prow > 0 {
        let ap = pair - mb_width;
        Some(if field && !bottom && pair_field(ap * 2) {
            ap * 2
        } else {
            ap * 2 + 1
        })
    } else {
        None
    };
    if let Some(pm) = above.filter(|&pm| !other_slice(pm)) {
        if !field && !bottom && pair_field(pm) {
            // Frame MB below a field pair: filter against each field
            let ap = pm / 2;
            for j in 0..2 {
                let p = &mb_info[ap * 2 + j];
                let bs = if is_intra(p) || is_intra(q) {
                    [3; 4]
                } else {
                    core::array::from_fn(|s| {
                        1 + (q.nnz[blk_idx(s, 0)] || p.nnz[blk_idx(s, 3)]) as i32
                    })
                };
                let gj = MbGeom {
                    x0: j * g.ls + g.x0,
                    y0: g.y0 / 2,
                    ls: 2 * g.ls,
                    cx0: j * g.cls + g.cx0,
                    cy0: g.cy0 / 2,
                    cls: 2 * g.cls,
                };
                filter_h_edge::<P>(
                    frame,
                    gj,
                    0,
                    bs,
                    EdgeQp::new::<P>(p.qp_y, q.qp_y, off_a, off_b, cqp_offset),
                    true,
                );
            }
        } else {
            let p = &mb_info[pm];
            let p_field = pair_field(pm);
            let intra_bs = if field || p_field { 3 } else { 4 };
            let bs = edge_bs(
                p,
                q,
                |s| blk_idx(s, 3),
                |s| blk_idx(s, 0),
                intra_bs,
                p_field != field,
                mvy_limit,
            );
            filter_h_edge::<P>(
                frame,
                g,
                0,
                bs,
                EdgeQp::new::<P>(p.qp_y, q.qp_y, off_a, off_b, cqp_offset),
                true,
            );
        }
    }
    // -- Internal horizontal edges --
    for edge in 1..4 {
        // Inside an 8x8 transform block: no luma edge, but 4:2:2 chroma
        // still has one
        let luma = (edge & 1) == 0 || !q.is_8x8dct;
        if !luma && sy != 0 {
            continue;
        }
        let bs = edge_bs(
            q,
            q,
            |s| blk_idx(s, edge - 1),
            |s| blk_idx(s, edge),
            3,
            false,
            mvy_limit,
        );
        filter_h_edge::<P>(
            frame,
            g,
            edge * 4,
            bs,
            EdgeQp::new::<P>(q.qp_y, q.qp_y, off_a, off_b, cqp_offset),
            luma,
        );
    }
}

/// Left MB edge of `q` next to left pair `lp` coded the other way (frame vs
/// field). Each of the 16 rows of `q` borders the left MB holding the
/// sample beside it: for a field `q` the left frame pair's top MB for rows
/// 0-7 and bottom MB for rows 8-15, for a frame `q` the left field pair's
/// MB of the row's parity. bS is 4 next to an intra MB, else 1, or 2 with
/// coefficients on either side; the QP is that of the row's left MB.
#[allow(clippy::too_many_arguments)]
fn filter_mixed_left_edge<P: Pixel>(
    frame: &mut Frame,
    mb_info: &[MbInfo],
    g: MbGeom,
    q: &MbInfo,
    lp: usize,
    field: bool,
    bottom: bool,
    off_a: i32,
    off_b: i32,
    cqp_offset: [i32; 2],
) {
    let left = [&mb_info[lp * 2], &mb_info[lp * 2 + 1]];
    // bS per pair of rows (index i), as FFmpeg orders them
    let bs8: [i32; 8] = core::array::from_fn(|i| {
        let l = left[if field { i >> 2 } else { i & 1 }];
        if is_intra(q) || is_intra(l) {
            return 4;
        }
        let l_row = if field {
            i & 3
        } else {
            (i >> 2) + if bottom { 2 } else { 0 }
        };
        1 + (q.nnz[blk_idx(0, i >> 1)] || l.nnz[blk_idx(3, l_row)]) as i32
    });
    let qps = left.map(|l| EdgeQp::new::<P>(l.qp_y, q.qp_y, off_a, off_b, cqp_offset));
    for r in 0..16 {
        let (i, j) = if field {
            (r >> 1, r >> 3)
        } else {
            (2 * (r >> 2) + (r & 1), r & 1)
        };
        let (index_a, alpha, beta) = qps[j].luma;
        let b = bs8[i];
        filter_edge_v::<P>(
            &mut frame.y,
            g.ls,
            g.x0,
            g.y0 + r,
            1,
            b,
            alpha,
            beta,
            tc0_for::<P>(index_a, b),
        );
    }
    let c422 = frame.chroma_format == crate::decoder::ChromaFormat::Yuv422;
    for (c, plane) in [&mut frame.u, &mut frame.v].into_iter().enumerate() {
        // As FFmpeg: 4:2:0 chroma row cy takes the bS of row pair cy; 4:2:2
        // rows go two per bS, in field order for a frame MB
        for cy in 0..if c422 { 16 } else { 8 } {
            let (i, j) = match (c422, field) {
                (false, true) => (cy, cy >> 2),
                (false, false) => (cy, cy & 1),
                (true, true) => (cy >> 1, cy >> 3),
                (true, false) => (2 * (cy >> 2) + (cy & 1), cy & 1),
            };
            let b = bs8[i];
            let (c_index_a, c_alpha, c_beta) = qps[j].chroma[c];
            filter_edge_v_chroma::<P>(
                plane,
                g.cls,
                g.cx0,
                g.cy0 + cy,
                1,
                b,
                c_alpha,
                c_beta,
                tc0_for::<P>(c_index_a, b),
            );
        }
    }
}

/// Flat macroblock: one motion for the whole inter MB and no coefficient,
/// so none of its internal edges has a non-zero bS.
#[inline]
fn is_flat(m: &MbInfo) -> bool {
    m.motion.uniform() && !is_intra(m) && m.nnz == [false; 16]
}

#[inline]
fn same_flat_prediction(mb: &MbInfo, prediction: &Prediction) -> bool {
    is_flat(mb) && mb.motion.at(0) == prediction
}

/// bS of an MB edge between two flat MBs: every segment compares block 0
/// of one with block 0 of the other (all their blocks are alike), so the
/// four strengths are equal: 1 when the motion differs, else 0 (never 2:
/// no coefficients; never intra). `None` unless both MBs are flat.
#[inline]
fn flat_pair_bs(mb_p: &MbInfo, mb_q: &MbInfo, mvy_limit: i32) -> Option<[i32; 4]> {
    (is_flat(mb_p) && is_flat(mb_q))
        .then(|| [i32::from(check_mv_diff(mb_p, mb_q, 0, 0, mvy_limit)); 4])
}

/// Four-entry direct-mapped memo of `EdgeQp::new` for equal P and Q QP
/// (internal edges and MB edges between equal-QP MBs, the usual case).
/// The result depends only on the arguments, so a hit is exact. `cqp` and
/// the sample type must stay the same for the life of the memo.
#[derive(Clone, Copy, Default)]
struct QpMemo {
    entries: [(i32, i32, i32, Option<EdgeQp>); 4],
}

impl QpMemo {
    #[inline]
    fn get<P: Pixel>(
        &mut self,
        qp_p: i32,
        qp_q: i32,
        off_a: i32,
        off_b: i32,
        cqp: [i32; 2],
    ) -> EdgeQp {
        if qp_p != qp_q {
            return EdgeQp::new::<P>(qp_p, qp_q, off_a, off_b, cqp);
        }
        let idx = ((qp_q as u32).wrapping_mul(53) ^ off_a as u32 ^ ((off_b as u32) << 1)) as usize
            & 3;
        if let Some(e) = self.entries[idx].3 {
            if (
                self.entries[idx].0,
                self.entries[idx].1,
                self.entries[idx].2,
            ) == (qp_q, off_a, off_b)
            {
                return e;
            }
        }
        let e = EdgeQp::new::<P>(qp_p, qp_q, off_a, off_b, cqp);
        self.entries[idx] = (qp_q, off_a, off_b, Some(e));
        e
    }
}

/// `BLK_COL[col][row]` = `blk_idx(col, row)`, as a table.
const BLK_COL: [[usize; 4]; 4] = {
    let mut t = [[0usize; 4]; 4];
    let mut c = 0;
    while c < 4 {
        let mut r = 0;
        while r < 4 {
            t[c][r] = blk_idx(c, r);
            r += 1;
        }
        c += 1;
    }
    t
};

/// bS of the four segments of an edge of `mb_q` (frame-picture path).
/// Same values as calling `derive_bs` (or `derive_bs_same_motion` when
/// `same_motion`, an internal edge of an MB with one motion) per segment,
/// but the intra test is made once for the whole edge.
#[inline(always)]
fn edge_seg_bs(
    mb_p: &MbInfo,
    mb_q: &MbInfo,
    same_motion: bool,
    blk_p: impl Fn(usize) -> usize,
    blk_q: impl Fn(usize) -> usize,
    intra_bs: i32,
    mvy_limit: i32,
) -> [i32; 4] {
    if is_intra(mb_p) || is_intra(mb_q) {
        return [intra_bs; 4];
    }
    // Two uniform predictors need just one motion test, even with residuals.
    if same_motion || (mb_p.motion.uniform() && mb_q.motion.uniform()) {
        let diff = i32::from(!same_motion && check_mv_diff(mb_p, mb_q, 0, 0, mvy_limit));
        return core::array::from_fn(|seg| {
            if mb_p.nnz[blk_p(seg)] | mb_q.nnz[blk_q(seg)] {
                2
            } else {
                diff
            }
        });
    }
    core::array::from_fn(|seg| {
        let (bp, bq) = (blk_p(seg), blk_q(seg));
        if mb_p.nnz[bp] || mb_q.nnz[bq] {
            2
        } else if check_mv_diff(mb_p, mb_q, bp, bq, mvy_limit) {
            1
        } else {
            0
        }
    })
}

/// Convert (column, row) in 4x4-block units to raster-scan 4x4 block index.
/// Layout: col 0-1 = left 8x8, col 2-3 = right 8x8; row 0-1 = top 8x8, row 2-3 = bottom.
/// Raster: 0,1,4,5 / 2,3,6,7 / 8,9,12,13 / 10,11,14,15
const fn blk_idx(col: usize, row: usize) -> usize {
    let x8 = col / 2; // 8x8 block column (0 or 1)
    let y8 = row / 2; // 8x8 block row (0 or 1)
    let x4 = col % 2; // position within 8x8
    let y4 = row % 2;
    (y8 * 2 + x8) * 4 + y4 * 2 + x4
}

/// Derive boundary strength for an edge between two 4x4 blocks (spec 8.7.2.1).
///
/// `mb_p`/`mb_q`: macroblock info for each side of the edge.
/// `blk_p`/`blk_q`: 4x4 block index (0-15 raster) within each MB.
/// `intra_bs`: bS when either MB is intra (4 on most MB edges, else 3).
/// `mvy_limit`: vertical MV difference that counts as different motion, 4
/// quarter samples, or 2 for field MBs whose MVs are in field units.
#[cfg(test)]
fn derive_bs(
    mb_p: &MbInfo,
    mb_q: &MbInfo,
    blk_p: usize,
    blk_q: usize,
    intra_bs: i32,
    mvy_limit: i32,
) -> i32 {
    if is_intra(mb_p) || is_intra(mb_q) {
        return intra_bs;
    }

    // bS=2: either side has non-zero coded coefficients
    if mb_p.nnz[blk_p] || mb_q.nnz[blk_q] {
        return 2;
    }

    // bS=1 or 0: check reference indices and motion vectors
    if check_mv_diff(mb_p, mb_q, blk_p, blk_q, mvy_limit) {
        return 1;
    }

    0
}

/// bS of an internal edge of `mb`, whose blocks all share one motion: the
/// motion test can't give 1, leaving intra (`intra_bs`) and coefficients.
#[inline]
#[cfg(test)]
fn derive_bs_same_motion(mb: &MbInfo, blk_p: usize, blk_q: usize, intra_bs: i32) -> i32 {
    if is_intra(mb) {
        intra_bs
    } else if mb.nnz[blk_p] || mb.nnz[blk_q] {
        2
    } else {
        0
    }
}

/// Check if two 4x4 blocks have different motion (spec 8.7.2.1 conditions for bS=1).
/// Returns true if reference pictures differ or the MVs differ by 4 or more
/// horizontally or `mvy_limit` or more vertically.
fn check_mv_diff(mb_p: &MbInfo, mb_q: &MbInfo, blk_p: usize, blk_q: usize, mvy_limit: i32) -> bool {
    let list_count = mb_p.list_count.max(mb_q.list_count);
    let p = mb_p.motion.at(blk_p);
    let q = mb_q.motion.at(blk_q);

    if list_count <= 1 {
        // P-slice: single list comparison by picture identity (POC).
        // With ref_pic_list_modification, different ref_idx values can map
        // to the same reference picture (e.g., [POC4, POC4, POC0]).
        let rp = p.refs[0];
        let rq = q.refs[0];
        if rp < 0 && rq < 0 {
            return false; // both unused
        }
        if (rp < 0) != (rq < 0) {
            return true; // one used, one not
        }
        if p.poc[0] != q.poc[0] {
            return true;
        }
        if mv_differs(p.mv[0], q.mv[0], mvy_limit) {
            return true;
        }
        return false;
    }

    // B-slice: two-list comparison by actual picture identity (POC).
    // Spec 8.7.2.1: compare reference pictures (not list indices) and MVs.
    // First check straight (p_L0 vs q_L0, p_L1 vs q_L1).
    // If not, check swapped (p_L0 vs q_L1, p_L1 vs q_L0).
    let straight_match = refs_and_mvs_match(
        p.refs[0], p.poc[0], p.mv[0], q.refs[0], q.poc[0], q.mv[0], mvy_limit,
    ) && refs_and_mvs_match(
        p.refs[1], p.poc[1], p.mv[1], q.refs[1], q.poc[1], q.mv[1], mvy_limit,
    );

    if straight_match {
        return false;
    }

    // Try swapped: p_L0 vs q_L1 and p_L1 vs q_L0
    let swapped_match = refs_and_mvs_match(
        p.refs[0], p.poc[0], p.mv[0], q.refs[1], q.poc[1], q.mv[1], mvy_limit,
    ) && refs_and_mvs_match(
        p.refs[1], p.poc[1], p.mv[1], q.refs[0], q.poc[0], q.mv[0], mvy_limit,
    );

    !swapped_match
}

/// Check if reference picture and MV match between two blocks.
/// Compares by POC (picture identity) rather than list index.
fn refs_and_mvs_match(
    ref_a: i8,
    poc_a: i32,
    mv_a: [i16; 2],
    ref_b: i8,
    poc_b: i32,
    mv_b: [i16; 2],
    mvy_limit: i32,
) -> bool {
    if ref_a < 0 && ref_b < 0 {
        return true; // both unused
    }
    if ref_a < 0 || ref_b < 0 {
        return false; // one used, one not
    }
    if poc_a != poc_b {
        return false; // different pictures
    }
    !mv_differs(mv_a, mv_b, mvy_limit)
}

/// Returns true if the MVs differ by 4 or more horizontally or `mvy_limit`
/// or more vertically (quarter-pel).
#[inline]
fn mv_differs(mv_a: [i16; 2], mv_b: [i16; 2], mvy_limit: i32) -> bool {
    (mv_a[0] as i32 - mv_b[0] as i32).abs() >= 4
        || (mv_a[1] as i32 - mv_b[1] as i32).abs() >= mvy_limit
}

/// Filter one 4-sample segment of a vertical edge.
/// `x` is the column of q0; p samples are at x-1, x-2, x-3. q samples at x, x+1, x+2.
/// `y` is the row of the first of `count` consecutive rows to filter.
#[allow(clippy::too_many_arguments)]
fn filter_edge_v<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
) {
    filter_edge_v_inner::<P>(plane, stride, x, y, count, bs, alpha, beta, tc0, false);
}

#[allow(clippy::too_many_arguments)]
fn filter_edge_v_chroma<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
) {
    filter_edge_v_inner::<P>(plane, stride, x, y, count, bs, alpha, beta, tc0, true);
}

#[allow(clippy::too_many_arguments)]
fn filter_edge_v_inner<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
    is_chroma: bool,
) {
    for i in 0..count {
        let row = y + i;
        let idx_q0 = row * stride + x;
        // Guard against frame buffer overrun from malformed streams
        if x < 3 || idx_q0 + 3 >= plane.len() / P::BYTES {
            continue;
        }
        let idx_p0 = idx_q0 - 1;

        let p0 = P::load(plane, idx_p0).to_i32();
        let p1 = P::load(plane, idx_p0 - 1).to_i32();
        let q0 = P::load(plane, idx_q0).to_i32();
        let q1 = P::load(plane, idx_q0 + 1).to_i32();

        if !should_filter(p0, p1, q0, q1, alpha, beta) {
            continue;
        }

        let p2 = P::load(plane, idx_p0 - 2).to_i32();
        let q2 = P::load(plane, idx_q0 + 2).to_i32();

        if bs == 4 {
            if is_chroma {
                // Spec 8.7.2.4: chroma strong filter only modifies p0 and q0
                P::store(plane, idx_p0, P::from_i32((2 * p1 + p0 + q1 + 2) >> 2));
                P::store(plane, idx_q0, P::from_i32((2 * q1 + q0 + p1 + 2) >> 2));
            } else {
                let (np0, np1, np2, nq0, nq1, nq2) = strong_filter::<P>(
                    p0,
                    p1,
                    p2,
                    P::load(plane, idx_p0 - 3).to_i32(),
                    q0,
                    q1,
                    q2,
                    P::load(plane, idx_q0 + 3).to_i32(),
                    alpha,
                    beta,
                );
                P::store(plane, idx_p0, P::from_i32(np0));
                P::store(plane, idx_p0 - 1, P::from_i32(np1));
                P::store(plane, idx_p0 - 2, P::from_i32(np2));
                P::store(plane, idx_q0, P::from_i32(nq0));
                P::store(plane, idx_q0 + 1, P::from_i32(nq1));
                P::store(plane, idx_q0 + 2, P::from_i32(nq2));
            }
        } else if is_chroma {
            // Spec 8.7.2.3: chroma normal filter — tc = tc0 + 1, only p0/q0 modified
            let tc = tc0 + 1;
            let delta = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-tc, tc);
            P::store(plane, idx_p0, P::from_i32((p0 + delta).clamp(0, P::MAX)));
            P::store(plane, idx_q0, P::from_i32((q0 - delta).clamp(0, P::MAX)));
        } else {
            let (np0, np1, nq0, nq1) = normal_filter::<P>(p0, p1, p2, q0, q1, q2, tc0, beta);
            P::store(plane, idx_p0, P::from_i32(np0));
            P::store(plane, idx_p0 - 1, P::from_i32(np1));
            P::store(plane, idx_q0, P::from_i32(nq0));
            P::store(plane, idx_q0 + 1, P::from_i32(nq1));
        }
    }
}

/// Filter one 4-sample segment of a horizontal edge.
/// `y` is the row of q0; p samples are at y-1, y-2, y-3. q samples at y, y+1, y+2.
#[allow(clippy::too_many_arguments)]
fn filter_edge_h<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
) {
    filter_edge_h_inner::<P>(plane, stride, x, y, count, bs, alpha, beta, tc0, false);
}

#[allow(clippy::too_many_arguments)]
fn filter_edge_h_chroma<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
) {
    filter_edge_h_inner::<P>(plane, stride, x, y, count, bs, alpha, beta, tc0, true);
}

#[allow(clippy::too_many_arguments)]
fn filter_edge_h_inner<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    count: usize,
    bs: i32,
    alpha: i32,
    beta: i32,
    tc0: i32,
    is_chroma: bool,
) {
    for i in 0..count {
        let col = x + i;
        let idx_q0 = y * stride + col;
        // Guard against frame buffer overrun from malformed streams
        if y < 3 || idx_q0 + 3 * stride >= plane.len() / P::BYTES {
            continue;
        }
        let idx_p0 = idx_q0 - stride;

        let p0 = P::load(plane, idx_p0).to_i32();
        let p1 = P::load(plane, idx_p0 - stride).to_i32();
        let q0 = P::load(plane, idx_q0).to_i32();
        let q1 = P::load(plane, idx_q0 + stride).to_i32();

        if !should_filter(p0, p1, q0, q1, alpha, beta) {
            continue;
        }

        let p2 = P::load(plane, idx_p0 - 2 * stride).to_i32();
        let q2 = P::load(plane, idx_q0 + 2 * stride).to_i32();

        if bs == 4 {
            if is_chroma {
                // Spec 8.7.2.4: chroma strong filter only modifies p0 and q0
                P::store(plane, idx_p0, P::from_i32((2 * p1 + p0 + q1 + 2) >> 2));
                P::store(plane, idx_q0, P::from_i32((2 * q1 + q0 + p1 + 2) >> 2));
            } else {
                let (np0, np1, np2, nq0, nq1, nq2) = strong_filter::<P>(
                    p0,
                    p1,
                    p2,
                    P::load(plane, idx_p0 - 3 * stride).to_i32(),
                    q0,
                    q1,
                    q2,
                    P::load(plane, idx_q0 + 3 * stride).to_i32(),
                    alpha,
                    beta,
                );
                P::store(plane, idx_p0, P::from_i32(np0));
                P::store(plane, idx_p0 - stride, P::from_i32(np1));
                P::store(plane, idx_p0 - 2 * stride, P::from_i32(np2));
                P::store(plane, idx_q0, P::from_i32(nq0));
                P::store(plane, idx_q0 + stride, P::from_i32(nq1));
                P::store(plane, idx_q0 + 2 * stride, P::from_i32(nq2));
            }
        } else if is_chroma {
            // Spec 8.7.2.3: chroma normal filter modifies only p0 and q0
            // with tc = tc0 + 1 (no ap/aq adjustment)
            let tc = tc0 + 1;
            let delta = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-tc, tc);
            P::store(plane, idx_p0, P::from_i32((p0 + delta).clamp(0, P::MAX)));
            P::store(plane, idx_q0, P::from_i32((q0 - delta).clamp(0, P::MAX)));
        } else {
            let (np0, np1, nq0, nq1) = normal_filter::<P>(p0, p1, p2, q0, q1, q2, tc0, beta);
            P::store(plane, idx_p0, P::from_i32(np0));
            P::store(plane, idx_p0 - stride, P::from_i32(np1));
            P::store(plane, idx_q0, P::from_i32(nq0));
            P::store(plane, idx_q0 + stride, P::from_i32(nq1));
        }
    }
}

/// Check whether filtering should be applied (spec 8.7.2.3 condition).
#[inline]
fn should_filter(p0: i32, p1: i32, q0: i32, q1: i32, alpha: i32, beta: i32) -> bool {
    (p0 - q0).abs() < alpha && (p1 - p0).abs() < beta && (q1 - q0).abs() < beta
}

#[inline]
fn clip<P: Pixel>(v: i32) -> i32 {
    v.clamp(0, P::MAX)
}

/// Samples of up to 16 lines across one edge, by position: `s[k][i]` is
/// p3, p2, p1, p0, q0, q1, q2, q3 for k = 0..8 of line i.
type EdgeLines<P> = [[P; 16]; 8];

/// Per-line filter parameters of an edge: bS (0 leaves the line alone, 4
/// is the strong filter) and tC0 for bS 1..3.
#[derive(Clone, Copy)]
struct LineParams {
    bs: [i8; 16],
    tc0: [i8; 16],
}

const fn uniform_line_params<const SHIFT: u32>() -> [[LineParams; 5]; 52] {
    let mut table = [[LineParams {
        bs: [0; 16],
        tc0: [0; 16],
    }; 5]; 52];
    let mut ia = 0;
    while ia < 52 {
        let tc = [
            0i8,
            (TC0_TABLE[ia][0] << SHIFT) as i8,
            (TC0_TABLE[ia][1] << SHIFT) as i8,
            (TC0_TABLE[ia][2] << SHIFT) as i8,
            0i8,
        ];
        let mut bs = 0;
        while bs < 5 {
            table[ia][bs] = LineParams {
                bs: [bs as i8; 16],
                tc0: [tc[bs]; 16],
            };
            bs += 1;
        }
        ia += 1;
    }
    table
}

const UNIFORM_LINE_PARAMS_U8: [[LineParams; 5]; 52] = uniform_line_params::<0>();
const UNIFORM_LINE_PARAMS_U10: [[LineParams; 5]; 52] = uniform_line_params::<2>();

impl LineParams {
    // All lines of a segment use the same clipping threshold. Expand
    // four strengths by two or four lanes instead of looking it up per line.
    #[inline]
    fn segments<P: Pixel, const LANES: usize>(index_a: usize, strengths: [i32; 4]) -> Self {
        let s0 = strengths[0];
        if LANES == 4
            && s0 == strengths[1]
            && s0 == strengths[2]
            && s0 == strengths[3]
            && (0..=4).contains(&s0)
        {
            if P::BIT_DEPTH == 8 {
                return UNIFORM_LINE_PARAMS_U8[index_a][s0 as usize];
            }
            if P::BIT_DEPTH == 10 {
                return UNIFORM_LINE_PARAMS_U10[index_a][s0 as usize];
            }
        }
        let mut p = Self {
            bs: [0; 16],
            tc0: [0; 16],
        };
        // A zero or strong edge has no tC0. Select four thresholds out
        // of a single table row, including when only one segment is active.
        let [a, b, c] = TC0_TABLE[index_a].map(|v| (v << (P::BIT_DEPTH - 8)) as i8);
        let tc = [0, a, b, c, 0];
        for (i, b) in strengths.into_iter().enumerate() {
            let lanes = i * LANES..(i + 1) * LANES;
            p.bs[lanes.clone()].fill(b as i8);
            p.tc0[lanes].fill(tc[b as usize]);
        }
        p
    }

    /// `n` lines, line i taking bS `bs(i)`; tC0 from `index_a`.
    fn new<P: Pixel>(n: usize, index_a: usize, bs: impl Fn(usize) -> i32) -> Self {
        let mut p = LineParams {
            bs: [0; 16],
            tc0: [0; 16],
        };
        for i in 0..n {
            let b = bs(i);
            p.bs[i] = b as i8;
            if (1..4).contains(&b) {
                p.tc0[i] = scaled_tc0::<P>(index_a, (b - 1) as usize) as i8;
            }
        }
        p
    }
}

/// Luma deblocking of up to 16 lines across one edge (spec 8.7.2.3-4),
/// written lane by lane without data-dependent branches so it
/// vectorizes. Line i is filtered when its bS is non-zero and the sample
/// test passes, with the strong filter for bS 4. Bit-exact with
/// `normal_filter`/`strong_filter`.
fn luma_edge_lines<P: Pixel>(s: &mut EdgeLines<P>, lp: &LineParams, alpha: i32, beta: i32) {
    P::deblock_luma_lines(s, &lp.bs, &lp.tc0, alpha, beta);
}

/// Chroma deblocking of up to 16 lines across one edge (spec 8.7.2.3-4):
/// only p0 and q0 change. Line i is filtered when its bS is non-zero and
/// the sample test passes: bS 4 strong, else tC = tC0 + 1.
fn chroma_edge_lines<P: Pixel>(s: &mut EdgeLines<P>, lp: &LineParams, alpha: i32, beta: i32) {
    P::deblock_chroma_lines(s, &lp.bs, &lp.tc0, alpha, beta);
}

/// Filter `n` lines across a horizontal edge whose q0 row starts at `off`
/// (rows `stride` apart): each line is a column, so whole rows load into
/// the lanes. `luma` filters p2..q2 (and reads p3/q3), chroma p0/q0.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_range_loop)]
fn filter_h_lines<P: Pixel>(
    plane: &mut [u8],
    off: usize,
    stride: usize,
    n: usize,
    lp: &LineParams,
    (alpha, beta): (i32, i32),
    luma: bool,
) {
    let (first, last) = if luma { (0, 8) } else { (2, 6) };
    // Rows p3 (k = 0) .. q3 (k = 7); a malformed stream may put them out
    // of the plane
    let Some(top) = off.checked_sub(4 * stride) else {
        return;
    };
    if top + 7 * stride + n > plane.len() / P::BYTES {
        return;
    }
    let mut s: EdgeLines<P> = [[P::default(); 16]; 8];
    for k in first..last {
        let o = top + k * stride;
        P::load_row(plane, o, &mut s[k][..n]);
    }
    if luma {
        luma_edge_lines::<P>(&mut s, lp, alpha, beta);
    } else {
        chroma_edge_lines::<P>(&mut s, lp, alpha, beta);
    }
    let (first, last) = if luma { (1, 7) } else { (3, 5) };
    for k in first..last {
        let o = top + k * stride;
        P::store_row(plane, o, &s[k][..n]);
    }
}

/// Filter `n` lines across a vertical edge at column `x`, lines starting
/// at row `y`: line i is row y + i, its samples gathered into the lanes.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::needless_range_loop)]
fn filter_v_lines<P: Pixel>(
    plane: &mut [u8],
    stride: usize,
    x: usize,
    y: usize,
    n: usize,
    lp: &LineParams,
    (alpha, beta): (i32, i32),
    luma: bool,
) {
    let (reach, first, last) = if luma { (4, 0, 8) } else { (2, 2, 6) };
    if x < reach || (y + n - 1) * stride + x + reach > plane.len() / P::BYTES {
        return;
    }
    if n == 16 && x >= 4 && (y + 15) * stride + x + 4 <= plane.len() / P::BYTES {
        // A whole luma MB edge (or 4:2:2 chroma): transposed loads
        let base = y * stride + x - 4;
        let mut s = P::load_edge_lines_v(plane, base, stride);
        if luma {
            luma_edge_lines::<P>(&mut s, lp, alpha, beta);
        } else {
            chroma_edge_lines::<P>(&mut s, lp, alpha, beta);
        }
        P::store_edge_lines_v(plane, base, stride, &s);
        return;
    }
    let mut s: EdgeLines<P> = [[P::default(); 16]; 8];
    for i in 0..n {
        let o = (y + i) * stride + x - 4;
        for k in first..last {
            s[k][i] = P::load(plane, o + k);
        }
    }
    if luma {
        luma_edge_lines::<P>(&mut s, lp, alpha, beta);
    } else {
        chroma_edge_lines::<P>(&mut s, lp, alpha, beta);
    }
    let (first, last) = if luma { (1, 7) } else { (3, 5) };
    for i in 0..n {
        let o = (y + i) * stride + x - 4;
        for k in first..last {
            P::store(plane, o + k, s[k][i]);
        }
    }
}

/// `TC0_TABLE` by bS itself: 0 for bS 0 and 4, which have no tC0. Rows of 8
/// so that a masked bS indexes them without a bounds check.
static TC0_BY_BS: [[u8; 8]; 52] = {
    let mut table = [[0; 8]; 52];
    let mut ia = 0;
    while ia < 52 {
        let [a, b, c] = TC0_TABLE[ia];
        table[ia] = [0, a as u8, b as u8, c as u8, 0, 0, 0, 0];
        ia += 1;
    }
    table
};

/// bS and tC0 of the lines of an 8-bit edge, a byte per line with line 0
/// lowest, from the bS of its four segments. `LANES` lines per segment: 4
/// for the 16 lines of a luma edge, 2 for the 8 lines of a Cb edge followed
/// by the same ones for Cr.
#[inline]
fn line_bytes<const LANES: usize>(index_a: usize, strengths: [i32; 4]) -> (u128, u128) {
    // The products copy each byte to the lines after it, without carries
    let spread = |values: [u8; 4]| {
        let [a, b, c, d] = values.map(u64::from);
        let (low, high) = if LANES == 4 {
            ((a | (b << 32)) * 0x0101_0101, (c | (d << 32)) * 0x0101_0101)
        } else {
            let lines = (a | (b << 16) | (c << 32) | (d << 48)) * 0x0101;
            (lines, lines)
        };
        u128::from(low) | (u128::from(high) << 64)
    };
    let tc0 = &TC0_BY_BS[index_a];
    (
        spread(strengths.map(|b| b as u8)),
        spread(strengths.map(|b| tc0[b as usize & 7])),
    )
}

/// Deblock the 16 lines of one luma edge of an 8-bit plane, in place. `off`
/// is the position of its first q0 sample; as in `filter_v_lines` and
/// `filter_h_lines`, an edge that is not entirely in the plane (malformed
/// stream) is left alone.
fn filter_luma_edge<const VERTICAL: bool>(
    plane: &mut [u8],
    off: usize,
    stride: usize,
    bs: [i32; 4],
    (index_a, alpha, beta): (usize, i32, i32),
) {
    // From sample p3 of the first line to sample q3 of the last one
    let (across, along) = if VERTICAL { (1, stride) } else { (stride, 1) };
    let Some(first) = off.checked_sub(4 * across) else {
        return;
    };
    let Some(edge) = plane.get_mut(first..first + 7 * across + 15 * along + 1) else {
        return;
    };
    let (bs, tc0) = line_bytes::<4>(index_a, bs);
    crate::simd::deblock_luma_edge::<VERTICAL>(edge, stride, bs, tc0, alpha, beta);
}

/// With equal QPs, the two 8-sample chroma edges share all parameters: one
/// SIMD pass filters both, in place.
fn filter_uv_pair<const VERTICAL: bool>(
    u: &mut [u8],
    v: &mut [u8],
    off: usize,
    stride: usize,
    bs: [i32; 4],
    (index, alpha, beta): (usize, i32, i32),
) {
    if alpha == 0 || beta == 0 {
        return;
    }
    let extent = if VERTICAL { 2 } else { 4 * stride };
    let Some(top) = off.checked_sub(extent) else {
        return;
    };
    let end = if VERTICAL {
        off + 7 * stride + 2
    } else {
        top + 7 * stride + 8
    };
    if end > u.len().min(v.len()) {
        // Preserve the single-plane bounds policy on truncated chroma.
        let lp = LineParams::segments::<u8, 2>(index, bs);
        for plane in [u, v] {
            if VERTICAL {
                filter_v_lines::<u8>(
                    plane,
                    stride,
                    off % stride,
                    off / stride,
                    8,
                    &lp,
                    (alpha, beta),
                    false,
                );
            } else {
                filter_h_lines::<u8>(plane, off, stride, 8, &lp, (alpha, beta), false);
            }
        }
        return;
    }
    // The first sample the chroma filter reads is p1, two before q0
    let first = if VERTICAL { top } else { top + 2 * stride };
    let (bs, tc0) = line_bytes::<2>(index, bs);
    crate::simd::deblock_chroma_pair::<VERTICAL>(
        &mut u[first..],
        &mut v[first..],
        stride,
        bs,
        tc0,
        alpha,
        beta,
    );
}

#[test]
fn paired_chroma_matches_independent_planes() {
    for qp in 16..=51 {
        let alpha = scaled_alpha::<u8>(qp);
        let beta = scaled_beta::<u8>(qp);
        for bs in [[4; 4], [0; 4], [1, 2, 0, 3], [3, 1, 2, 1]] {
            let lp = LineParams::segments::<u8, 2>(qp, bs);
            for vertical in [true, false] {
                for n in [112, 165, 256] {
                    let mut u: Vec<u8> = (0..256).map(|i| (90 + i * 3 % 13) as u8).collect();
                    let mut v: Vec<u8> = (0..n).map(|i| (147 + i * 5 % 17) as u8).collect();
                    let mut expected = [u.clone(), v.clone()];
                    for p in &mut expected {
                        if vertical {
                            filter_v_lines::<u8>(p, 16, 8, 4, 8, &lp, (alpha, beta), false);
                        } else {
                            filter_h_lines::<u8>(p, 72, 16, 8, &lp, (alpha, beta), false);
                        }
                    }
                    if vertical {
                        filter_uv_pair::<true>(&mut u, &mut v, 72, 16, bs, (qp, alpha, beta));
                    } else {
                        filter_uv_pair::<false>(&mut u, &mut v, 72, 16, bs, (qp, alpha, beta));
                    }
                    assert_eq!([u, v], expected);
                }
            }
        }
    }
}

/// `line_bytes` packs the parameters `LineParams` spells out line by line.
#[test]
fn line_bytes_match_line_params() {
    for index in 0..52 {
        for code in 0..625 {
            let bs = [code % 5, code / 5 % 5, code / 25 % 5, code / 125];
            let luma = LineParams::segments::<u8, 4>(index, bs);
            let mut pair = LineParams::segments::<u8, 2>(index, bs);
            pair.bs.copy_within(..8, 8);
            pair.tc0.copy_within(..8, 8);
            let packed =
                |lp: LineParams| [lp.bs, lp.tc0].map(|v| u128::from_le_bytes(v.map(|b| b as u8)));
            assert_eq!(<[u128; 2]>::from(line_bytes::<4>(index, bs)), packed(luma));
            assert_eq!(<[u128; 2]>::from(line_bytes::<2>(index, bs)), packed(pair));
        }
    }
}

/// Edges filtered in place give what the per-sample filters give segment by
/// segment, for every index and strengths of all kinds, and nothing around
/// them changes.
#[test]
fn edges_in_place_match_sample_filters() {
    const STRIDE: usize = 29;
    // Lines 5 onwards of a Y, a Cb and a Cr plane, q0 in column (or row) 6
    fn check<const VERTICAL: bool>(
        planes: [Vec<u8>; 3],
        bs: [i32; 4],
        (index, alpha, beta): (usize, i32, i32),
    ) {
        let off = if VERTICAL {
            5 * STRIDE + 6
        } else {
            6 * STRIDE + 5
        };
        let (mut got, mut want) = (planes.clone(), planes);
        let [y, u, v] = &mut got;
        filter_luma_edge::<VERTICAL>(y, off, STRIDE, bs, (index, alpha, beta));
        filter_uv_pair::<VERTICAL>(u, v, off, STRIDE, bs, (index, alpha, beta));
        for (k, plane) in want.iter_mut().enumerate() {
            let n = if k == 0 { 4 } else { 2 };
            for (seg, b) in bs.into_iter().enumerate().filter(|&(_, b)| b != 0) {
                let (at, tc0) = (5 + n * seg, tc0_for::<u8>(index, b));
                if VERTICAL {
                    filter_edge_v_inner::<u8>(plane, STRIDE, 6, at, n, b, alpha, beta, tc0, k > 0);
                } else {
                    filter_edge_h_inner::<u8>(plane, STRIDE, at, 6, n, b, alpha, beta, tc0, k > 0);
                }
            }
        }
        assert_eq!(got, want, "{VERTICAL} index={index} beta={beta} bs={bs:?}");
    }

    let mut seed = 0x51A6_E026_DEB1_0C4Bu64;
    let mut next = |m: i32| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed >> 32) % m as u64) as i32
    };
    for index in 0..52 {
        let alpha = scaled_alpha::<u8>(index);
        for round in 0..60 {
            let bs = if round < 5 {
                [round; 4]
            } else {
                core::array::from_fn(|_| next(5))
            };
            let beta = scaled_beta::<u8>(next(52) as usize);
            for vertical in [true, false] {
                // Noise up to about beta, and a step up to about alpha
                let (level, noise) = (next(256), 1 + next(beta + 2));
                let step = next(2 * alpha + 9) - alpha - 4;
                let planes = core::array::from_fn(|_| {
                    let samples = (0..STRIDE * 25).map(|i| {
                        let across = if vertical { i % STRIDE } else { i / STRIDE };
                        let v = level + next(noise) + if across < 6 { 0 } else { step };
                        v.clamp(0, 255) as u8
                    });
                    samples.collect()
                });
                if vertical {
                    check::<true>(planes, bs, (index, alpha, beta));
                } else {
                    check::<false>(planes, bs, (index, alpha, beta));
                }
            }
        }
    }
}

/// An edge that does not fit in the plane is left alone, by the same rule as
/// in `filter_v_lines` and `filter_h_lines`.
#[test]
fn edges_outside_the_plane_are_left_alone() {
    const STRIDE: usize = 24;
    let (index, bs) = (40, [3, 1, 4, 2]);
    let (alpha, beta) = (scaled_alpha::<u8>(index), scaled_beta::<u8>(index));
    let lp = LineParams::segments::<u8, 4>(index, bs);
    for len in 0..STRIDE * 20 {
        let samples: Vec<u8> = (0..len).map(|i| (100 + i * 7 % 11) as u8).collect();
        for (x, y) in (0..12).map(|i| (4 + i % 2 * 4, i / 2)) {
            let off = y * STRIDE + x;
            let (mut got, mut want) = (samples.clone(), samples.clone());
            filter_luma_edge::<true>(&mut got, off, STRIDE, bs, (index, alpha, beta));
            filter_v_lines::<u8>(&mut want, STRIDE, x, y, 16, &lp, (alpha, beta), true);
            assert_eq!(got, want, "vertical len={len} x={x} y={y}");
            let (mut got, mut want) = (samples.clone(), samples.clone());
            filter_luma_edge::<false>(&mut got, off, STRIDE, bs, (index, alpha, beta));
            filter_h_lines::<u8>(&mut want, off, STRIDE, 16, &lp, (alpha, beta), true);
            assert_eq!(got, want, "horizontal len={len} x={x} y={y}");
        }
    }
}

/// Normal filter for bS=1..3 (H.264 spec 8.7.2.3).
/// Returns (p0', p1', q0', q1').
#[allow(clippy::too_many_arguments)]
fn normal_filter<P: Pixel>(
    p0: i32,
    p1: i32,
    p2: i32,
    q0: i32,
    q1: i32,
    q2: i32,
    tc0: i32,
    beta: i32,
) -> (i32, i32, i32, i32) {
    let ap = (p2 - p0).abs();
    let aq = (q2 - q0).abs();
    let avg = (p0 + q0 + 1) >> 1;

    // p1' and q1' are computed first; tc is incremented as a side effect
    let mut tc = tc0;

    let new_p1 = if ap < beta {
        tc += 1;
        if tc0 != 0 {
            p1 + (((p2 + avg) >> 1) - p1).clamp(-tc0, tc0)
        } else {
            p1
        }
    } else {
        p1
    };

    let new_q1 = if aq < beta {
        tc += 1;
        if tc0 != 0 {
            q1 + (((q2 + avg) >> 1) - q1).clamp(-tc0, tc0)
        } else {
            q1
        }
    } else {
        q1
    };

    // p0' and q0' use the final tc (after increments)
    let delta = ((((q0 - p0) << 2) + (p1 - q1) + 4) >> 3).clamp(-tc, tc);
    let new_p0 = clip::<P>(p0 + delta);
    let new_q0 = clip::<P>(q0 - delta);

    (new_p0, new_p1, new_q0, new_q1)
}

/// Strong filter for bS=4 (spec 8.7.2.4).
/// Returns (p0', p1', p2', q0', q1', q2').
#[allow(clippy::too_many_arguments)]
fn strong_filter<P: Pixel>(
    p0: i32,
    p1: i32,
    p2: i32,
    p3: i32,
    q0: i32,
    q1: i32,
    q2: i32,
    q3: i32,
    alpha: i32,
    beta: i32,
) -> (i32, i32, i32, i32, i32, i32) {
    let ap = (p2 - p0).abs();
    let aq = (q2 - q0).abs();
    let small_gap = (p0 - q0).abs() < ((alpha >> 2) + 2);

    // p-side
    let (np0, np1, np2) = if small_gap && ap < beta {
        (
            (p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3,
            (p2 + p1 + p0 + q0 + 2) >> 2,
            (2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3,
        )
    } else {
        ((2 * p1 + p0 + q1 + 2) >> 2, p1, p2)
    };

    // q-side (mirror)
    let (nq0, nq1, nq2) = if small_gap && aq < beta {
        (
            (q2 + 2 * q1 + 2 * q0 + 2 * p0 + p1 + 4) >> 3,
            (q2 + q1 + q0 + p0 + 2) >> 2,
            (2 * q3 + 3 * q2 + q1 + q0 + p0 + 4) >> 3,
        )
    } else {
        ((2 * q1 + q0 + p1 + 2) >> 2, q1, q2)
    };

    (np0, np1, np2, nq0, nq1, nq2)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 16-line edge kernels match the per-sample scalar filters on
    /// random lines of every bS, including samples near the thresholds.
    #[test]
    #[allow(clippy::needless_range_loop)]
    /// The 10-bit line kernels against the per-segment filters, with
    /// thresholds scaled to the bit depth.
    fn edge_line_kernels_match_scalar_filters_10bit() {
        let mut seed = 0x1234_5678_9ABC_DEF1u64;
        let mut next = |m: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % m
        };
        for round in 0..20_000 {
            let index_a = next(52) as usize;
            let alpha = scaled_alpha::<u16>(index_a);
            let beta = scaled_beta::<u16>(next(52) as usize);
            let mut s: EdgeLines<u16> = [[0; 16]; 8];
            for i in 0..16 {
                let mut v = next(1024) as i32;
                for k in 0..8 {
                    v = (v + next(33) as i32 - 16).clamp(0, 1023);
                    s[k][i] = v as u16;
                }
            }
            let bss: [i32; 16] = core::array::from_fn(|_| next(5) as i32);
            let lp = LineParams::new::<u16>(16, index_a, |i| bss[i]);
            for luma in [true, false] {
                let mut got = s;
                if luma {
                    luma_edge_lines::<u16>(&mut got, &lp, alpha, beta);
                } else {
                    chroma_edge_lines::<u16>(&mut got, &lp, alpha, beta);
                }
                for i in 0..16 {
                    let mut row = [0u8; 16];
                    for k in 0..8 {
                        u16::store(&mut row, k, s[k][i]);
                    }
                    let bs = lp.bs[i] as i32;
                    if bs > 0 {
                        let tc0 = if bs < 4 { lp.tc0[i] as i32 } else { 0 };
                        filter_edge_v_inner::<u16>(
                            &mut row, 8, 4, 0, 1, bs, alpha, beta, tc0, !luma,
                        );
                    }
                    let want: [u16; 8] = core::array::from_fn(|k| u16::load(&row, k));
                    let got_line: [u16; 8] = core::array::from_fn(|k| got[k][i]);
                    assert_eq!(
                        got_line, want,
                        "round {round} line {i} luma {luma} bs {bs} a {alpha} b {beta}"
                    );
                }
            }
        }
    }

    #[test]
    #[allow(clippy::needless_range_loop)]
    fn edge_line_kernels_match_scalar_filters() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut next = |m: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % m
        };
        for round in 0..20_000 {
            let index_a = next(52) as usize;
            let alpha = ALPHA_TABLE[index_a];
            let beta = BETA_TABLE[next(52) as usize];
            // Smooth lines so the filters' conditions are often met
            let mut s: EdgeLines<u8> = [[0; 16]; 8];
            for i in 0..16 {
                let mut v = next(256) as i32;
                for k in 0..8 {
                    v = (v + next(9) as i32 - 4).clamp(0, 255);
                    s[k][i] = v as u8;
                }
            }
            let bss: [i32; 16] = core::array::from_fn(|_| next(5) as i32);
            let lp = LineParams::new::<u8>(16, index_a, |i| bss[i]);
            for luma in [true, false] {
                let mut got = s;
                if luma {
                    luma_edge_lines::<u8>(&mut got, &lp, alpha, beta);
                } else {
                    chroma_edge_lines::<u8>(&mut got, &lp, alpha, beta);
                }
                for i in 0..16 {
                    // The scalar filter on one line laid out as a row
                    let mut row: [u8; 8] = core::array::from_fn(|k| s[k][i]);
                    let bs = lp.bs[i] as i32;
                    if bs > 0 {
                        let tc0 = if bs < 4 { lp.tc0[i] as i32 } else { 0 };
                        filter_edge_v_inner::<u8>(
                            &mut row, 8, 4, 0, 1, bs, alpha, beta, tc0, !luma,
                        );
                    }
                    let want: [u8; 8] = row;
                    let got_line: [u8; 8] = core::array::from_fn(|k| got[k][i]);
                    assert_eq!(got_line, want, "round {round} line {i} luma {luma} bs {bs}");
                }
            }
        }
    }

    #[test]
    fn test_should_filter() {
        // Large difference → filter
        assert!(should_filter(100, 100, 200, 200, 255, 18));
        // p0-q0 difference >= alpha → no filter
        assert!(!should_filter(0, 0, 255, 255, 100, 18));
        // p1-p0 difference >= beta → no filter
        assert!(!should_filter(100, 80, 110, 110, 255, 5));
    }

    #[test]
    fn test_strong_filter_uniform() {
        // Uniform block: all 128. Filter should not change anything meaningful.
        let (p0, p1, p2, q0, q1, q2) =
            strong_filter::<u8>(128, 128, 128, 128, 128, 128, 128, 128, 255, 18);
        assert_eq!((p0, p1, p2, q0, q1, q2), (128, 128, 128, 128, 128, 128));
    }

    #[test]
    fn test_strong_filter_step_edge() {
        // Sharp step: p-side=0, q-side=255
        let (p0, _p1, _p2, q0, _q1, _q2) =
            strong_filter::<u8>(0, 0, 0, 0, 255, 255, 255, 255, 255, 18);
        // small_gap = |0-255| < (255/4 + 2) = 65 → false
        // ap = |0 - 0| = 0 < 18 → true, but small_gap is false
        // So weak path: p0' = (2*0 + 0 + 255 + 2) >> 2 = 64
        //               q0' = (2*255 + 255 + 0 + 2) >> 2 = 192 (actually 191)
        assert_eq!(p0, 64);
        // q0' = (510 + 255 + 0 + 2) >> 2 = 767 >> 2 = 191
        assert_eq!(q0, 191);
    }

    #[test]
    fn test_normal_filter() {
        // Small step across edge with bS=3, moderate QP
        let (p0, _p1, q0, _q1) = normal_filter::<u8>(120, 120, 120, 130, 130, 130, 1, 18);
        // ap = 0 < 18, aq = 0 < 18 → tc = 1 + 1 + 1 = 3
        // delta = ((10*4 + 120-130 + 4) >> 3) clamped to [-3,3]
        //       = (40 - 10 + 4) >> 3 = 34 >> 3 = 4, clamped to 3
        assert_eq!(p0, 123);
        assert_eq!(q0, 127);
    }

    #[test]
    fn test_filter_vertical_edge() {
        // 8x4 plane with a step at column 4
        let mut plane = vec![0u8; 8 * 4];
        let stride = 8;
        for row in 0..4 {
            for col in 0..4 {
                plane[row * stride + col] = 100;
            }
            for col in 4..8 {
                plane[row * stride + col] = 200;
            }
        }

        // bS=3, generous thresholds so filtering occurs
        filter_edge_v::<u8>(&mut plane, stride, 4, 0, 4, 3, 255, 255, 3);

        // After filtering, the step should be smoothed
        // p0 (col 3) should increase, q0 (col 4) should decrease
        for row in 0..4 {
            assert!(plane[row * stride + 3] > 100, "p0 should increase");
            assert!(plane[row * stride + 4] < 200, "q0 should decrease");
        }
    }

    /// Two macroblocks side by side, coded 32 columns wide, with a step at x = 16,
    /// that say they're `width` wide once cropped.
    fn two_mb_frame(width: u32) -> Frame {
        let mut y = vec![0u8; 32 * 16];
        for row in 0..16 {
            for col in 0..32 {
                y[row * 32 + col] = if col < 16 { 100 } else { 120 };
            }
        }
        Frame {
            width,
            height: 16,
            y,
            u: vec![128; 16 * 8],
            v: vec![128; 16 * 8],
            pic_order_cnt: 0,
            chroma_format: Default::default(),
            bit_depth: 8,
        }
    }

    #[test]
    fn test_cropped_frame_is_filtered_at_its_coded_width() {
        // Cropping happens on output: until then the planes are laid out at the
        // coded width, so a frame cropped to 22 columns must be filtered exactly
        // like the uncropped one.
        let mb = MbInfo {
            mb_type: MbType::Intra,
            qp_y: 40,
            ..Default::default()
        };
        let mbs = [mb.clone(), mb];
        let mut whole = two_mb_frame(32);
        let mut cropped = two_mb_frame(22);
        filter_frame_params(&mut whole, &mbs, 2, 0, 0, 0, 0);
        filter_frame_params(&mut cropped, &mbs, 2, 0, 0, 0, 0);
        assert_ne!(
            whole.y,
            two_mb_frame(32).y,
            "the edge between the MBs is filtered"
        );
        assert_eq!(cropped.y, whole.y);
    }

    /// Two intra MBs side by side whose luma and both chroma planes step up
    /// across the edge between them.
    fn two_mb_steps() -> Frame {
        let mut frame = two_mb_frame(32);
        for row in 0..8 {
            for col in 0..16 {
                let level = if col < 8 { 100 } else { 120 };
                frame.u[row * 16 + col] = level;
                frame.v[row * 16 + col] = level;
            }
        }
        frame
    }

    fn intra(qp_y: i32) -> MbInfo {
        MbInfo {
            mb_type: MbType::Intra,
            qp_y,
            ..Default::default()
        }
    }

    fn deblock(slice_ids: [u16; 2], slices: &[SliceDeblock], cb: i32, cr: i32) -> Frame {
        let mut frame = two_mb_steps();
        filter_frame_mbaff(
            &mut frame,
            &[intra(40), intra(40)],
            2,
            &slice_ids,
            slices,
            cb,
            cr,
            Interlace::default(),
        );
        frame
    }

    const FILTER: SliceDeblock = SliceDeblock {
        disable_deblocking_filter_idc: 0,
        slice_alpha_c0_offset_div2: 0,
        slice_beta_offset_div2: 0,
    };
    const OFF: SliceDeblock = SliceDeblock {
        disable_deblocking_filter_idc: 1,
        ..FILTER
    };
    const NOT_ACROSS_SLICES: SliceDeblock = SliceDeblock {
        disable_deblocking_filter_idc: 2,
        ..FILTER
    };

    #[test]
    fn test_idc_2_leaves_edges_between_slices_alone() {
        let unfiltered = two_mb_steps();
        // In one slice the edge between the two MBs is filtered
        let one_slice = deblock([0, 0], &[NOT_ACROSS_SLICES], 0, 0);
        assert_ne!(one_slice.y, unfiltered.y);
        // In two slices it's left alone (spec 8.7: filterLeftMbEdgeFlag)
        let two_slices = deblock([0, 1], &[NOT_ACROSS_SLICES, NOT_ACROSS_SLICES], 0, 0);
        assert_eq!(two_slices.y, unfiltered.y);
        assert_eq!(two_slices.u, unfiltered.u);
    }

    #[test]
    fn test_each_mb_filters_as_its_own_slice_says() {
        let unfiltered = two_mb_steps();
        // The edge between the MBs belongs to the right-hand one, so its
        // slice decides: filtered when that slice says so...
        let filtered = deblock([0, 1], &[OFF, FILTER], 0, 0);
        assert_ne!(filtered.y, unfiltered.y);
        // ...and not when it says not to, whatever the first slice says
        let left_alone = deblock([0, 1], &[FILTER, OFF], 0, 0);
        assert_eq!(left_alone.y, unfiltered.y);
    }

    #[test]
    fn test_cr_uses_the_second_chroma_qp_offset() {
        // At QP 40 an offset of -12 lowers Cr's QP enough that its 20-level
        // step is above alpha and isn't filtered, while Cb's is
        let unfiltered = two_mb_steps();
        let frame = deblock([0, 0], &[FILTER], 0, -12);
        assert_ne!(frame.u, unfiltered.u);
        assert_eq!(frame.v, unfiltered.v);
    }

    #[test]
    fn test_filter_horizontal_edge() {
        // 4x8 plane with a step at row 4
        let mut plane = vec![0u8; 4 * 8];
        let stride = 4;
        for row in 0..4 {
            for col in 0..4 {
                plane[row * stride + col] = 100;
            }
        }
        for row in 4..8 {
            for col in 0..4 {
                plane[row * stride + col] = 200;
            }
        }

        filter_edge_h::<u8>(&mut plane, stride, 0, 4, 4, 3, 255, 255, 3);

        for col in 0..4 {
            assert!(plane[3 * stride + col] > 100, "p0 should increase");
            assert!(plane[4 * stride + col] < 200, "q0 should decrease");
        }
    }
}

#[test]
fn sillage_edge_segments_match_individual_strengths() {
    let mut p = MbInfo::default();
    let mut q = MbInfo::default();
    for bits in 0u32..256 {
        p.mb_type = if bits & 1 == 0 {
            MbType::Inter
        } else {
            MbType::Intra
        };
        q.mb_type = MbType::Inter;
        p.list_count = 1;
        q.list_count = 1;
        let mut parts = [Prediction::default(); 16];
        for i in 0..16 {
            p.nnz[i] = bits & (1 << (i % 8)) != 0;
            q.nnz[i] = bits & (1 << ((i + 3) % 8)) != 0;
            parts[i].mv[0][0] = ((bits + i as u32) % 7) as i16;
        }
        q.motion = BlockMotion::Split(Box::new(parts));
        for e in 0..4 {
            let a = |i| blk_idx((e + 3) % 4, i);
            let b = |i| blk_idx(e, i);
            for limit in [2, 4] {
                assert_eq!(
                    edge_seg_bs(&p, &q, false, a, b, 4, limit),
                    core::array::from_fn(|i| derive_bs(&p, &q, a(i), b(i), 4, limit))
                );
                assert_eq!(
                    edge_seg_bs(&p, &p, true, a, b, 3, limit),
                    core::array::from_fn(|i| derive_bs_same_motion(&p, a(i), b(i), 3))
                );
            }
        }
    }
}

#[test]
fn sillage_segment_params_match_per_line_thresholds() {
    fn check<P: Pixel, const LANES: usize>() {
        for qp in 0..52 {
            for mut code in 0..625 {
                let bs = core::array::from_fn(|_| {
                    let n = code % 5;
                    code /= 5;
                    n
                });
                let per_line = LineParams::new::<P>(4 * LANES, qp, |i| bs[i / LANES]);
                let grouped = LineParams::segments::<P, LANES>(qp, bs);
                assert_eq!(per_line.bs, grouped.bs);
                assert_eq!(per_line.tc0, grouped.tc0);
            }
        }
    }
    check::<u8, 2>();
    check::<u8, 4>();
    check::<u16, 2>();
    check::<u16, 4>();
}

/// Differential test: `flat_pair_bs` equals the per-segment derivation for
/// flat MBs (same motion in all 16 blocks), over lists, references, POCs,
/// motion differences around both thresholds, and frame/field limits.
#[test]
fn sillage_flat_pair_bs_matches_segment_derivation() {
    let mk = |list_count: u8, refs: [i8; 2], pocs: [i32; 2], mv0: [i16; 2], mv1: [i16; 2]| MbInfo {
        mb_type: MbType::Inter,
        list_count,
        motion: BlockMotion::Uniform(Prediction {
            refs,
            poc: pocs,
            mv: [mv0, mv1],
        }),
        ..Default::default()
    };
    let mvs: [[i16; 2]; 5] = [[0, 0], [3, 3], [4, 0], [0, 4], [-4, 2]];
    let mut n = 0;
    for lc in [1u8, 2] {
        for refs in [[0i8, -1], [0, 0], [-1, 0], [1, 0]] {
            for pocs in [[0, 8], [8, 0], [4, 4]] {
                for (a, b) in [(0, 0), (0, 1), (1, 1), (2, 3), (3, 4), (4, 0)] {
                    let p = mk(lc, refs, pocs, mvs[a], mvs[b]);
                    let q = mk(lc, [refs[1].max(0), refs[0].max(0)], pocs, mvs[b], mvs[a]);
                    for (x, y) in [(&p, &p), (&p, &q), (&q, &p)] {
                        for limit in [2, 4] {
                            for e in 0..4 {
                                let (ba, bb) = (|i| blk_idx((e + 3) % 4, i), |i| blk_idx(e, i));
                                let want = edge_seg_bs(x, y, false, ba, bb, 4, limit);
                                let got = flat_pair_bs(x, y, limit).expect("both flat");
                                assert_eq!(got, want);
                                if same_flat_prediction(x, y.motion.at(0)) {
                                    assert_eq!(want, [0; 4]);
                                }
                                n += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(n > 0);
    // Not flat: coefficients, intra, or non-uniform motion give `None`.
    let flat = mk(1, [0, -1], [0, 0], [0, 0], [0, 0]);
    let mut coded = flat.clone();
    coded.nnz[5] = true;
    let mut nonuni = flat.clone();
    nonuni.motion = BlockMotion::Split(Box::new([Prediction::default(); 16]));
    let mut intra = flat.clone();
    intra.mb_type = MbType::Intra;
    for other in [&coded, &nonuni, &intra] {
        assert!(flat_pair_bs(&flat, other, 4).is_none());
        assert!(flat_pair_bs(other, &flat, 4).is_none());
    }
}

/// Differential test: `QpMemo` returns exactly `EdgeQp::new`, for hits,
/// misses and changed slice offsets, 8 and 16-bit samples.
#[test]
fn sillage_qp_memo_matches_fresh_edge_qp() {
    fn check<P: Pixel>() {
        let cqp = [3, -2];
        let mut memo = QpMemo::default();
        let mut seed = 12345u32;
        let mut next = |m: u32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) % m
        };
        for _ in 0..20000 {
            let qp_q = next(52) as i32;
            let qp_p = if next(3) == 0 { next(52) as i32 } else { qp_q };
            let (oa, ob) = (next(3) as i32 * 2 - 2, next(3) as i32 * 2 - 2);
            let got = memo.get::<P>(qp_p, qp_q, oa, ob, cqp);
            let want = EdgeQp::new::<P>(qp_p, qp_q, oa, ob, cqp);
            assert_eq!(got.luma, want.luma);
            assert_eq!(got.chroma, want.chroma);
        }
    }
    check::<u8>();
    check::<u16>();
}

#[test]
fn sillage_motion_storage_preserves_both_poc_lists() {
    let parts: [Prediction; 16] = core::array::from_fn(|i| Prediction {
        refs: [i as i8, -1],
        poc: [i as i32 * 2, 4 - i as i32],
        mv: [[i as i16, -12], [-4, i as i16]],
    });
    let mut l0 = [-1; 16];
    let mut l1 = [-1; 16];
    for motion in [
        BlockMotion::Uniform(parts[3]),
        BlockMotion::Split(Box::new(parts)),
    ] {
        motion.write_pocs(&mut l0, &mut l1);
        for i in 0..16 {
            let expected = if motion.uniform() { parts[3] } else { parts[i] };
            assert_eq!(*motion.at(i), expected);
            assert_eq!([l0[i], l1[i]], expected.poc);
        }
    }
}
