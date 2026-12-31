//! H.264 deblocking filter (spec section 8.7).
//!
//! Applied after all macroblocks in a slice are decoded. For each MB in raster
//! order, vertical edges are filtered left-to-right, then horizontal edges
//! top-to-bottom. Each edge consists of 4-sample segments filtered independently.

use crate::decoder::Frame;
use crate::pixel::Pixel;
use crate::slice::SliceHeader;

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

/// What the filter needs to know about an MB besides its motion vectors.
#[derive(Clone, Copy, Default)]
pub struct MbInfo {
    pub mb_type: MbType,
    /// True if this MB uses 8x8 transform (High profile transform_size_8x8_flag).
    pub is_8x8dct: bool,
    /// The whole MB has one motion: same references, same vectors.
    pub(crate) uniform: bool,
    /// 4x4 blocks with coefficients, one bit each in raster order.
    pub(crate) coded: u16,
    pub qp_y: i32,
    /// Reference of each 8x8 quadrant, per list.
    pub(crate) refs: [[RefKey; 4]; 2],
}

/// Identity of a reference picture: its POC, which tells the references of a
/// picture apart, or [`RefKey::UNUSED`]. Two equal keys mean one picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RefKey(i64);

impl Default for RefKey {
    fn default() -> Self {
        Self::UNUSED
    }
}

impl RefKey {
    /// The list isn't used. No picture has this key, whatever its POC.
    pub(crate) const UNUSED: Self = Self(u32::MAX as i64);

    #[inline(always)]
    pub(crate) const fn of(poc: i32) -> Self {
        Self(1 << 32 | poc as u32 as i64)
    }

    /// The POC, or -1 for an unused list.
    #[inline(always)]
    pub(crate) const fn poc(self) -> i32 {
        self.0 as i32
    }
}

/// 4x4 blocks with coefficients, one bit each in raster order, from their
/// coefficient counts in block order. An 8x8 transform block has some if any
/// of its 4x4 blocks does (CAVLC codes it as four interleaved 4x4 parts).
#[inline]
pub(crate) fn coded_blocks(counts: &[u8; 16], dct8: bool) -> u16 {
    const LOW: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    let [a, b] = [0, 8].map(|i| {
        let x = u64::from_le_bytes(core::array::from_fn(|k| counts[i + k]));
        // The top bit of each nonzero byte, then all eight side by side
        let set = (((x & LOW) + LOW) | x) >> 7 & 0x0101_0101_0101_0101;
        (set.wrapping_mul(0x0102_0408_1020_4080) >> 56) as u16
    });
    let mut blocks = a | b << 8;
    if dct8 {
        blocks = ((blocks | blocks >> 1 | blocks >> 2 | blocks >> 3) & 0x1111) * 15;
    }
    // Block order and raster order swap blocks 2, 3 with 4, 5 in each half
    blocks & 0xc3c3 | (blocks & 0x0c0c) << 2 | blocks >> 2 & 0x0c0c
}

/// Raster index of each block in block order, and the other way round.
const RASTER: [usize; 16] = [0, 1, 4, 5, 2, 3, 6, 7, 8, 9, 12, 13, 10, 11, 14, 15];

/// The MBs of a picture as the filter sees them: their information, and per
/// list the motion vectors, 16 per MB in block order.
#[derive(Clone, Copy)]
pub(crate) struct Blocks<'a> {
    pub(crate) info: &'a [MbInfo],
    pub(crate) mv: [&'a [[i16; 2]]; 2],
}

impl<'a> Blocks<'a> {
    #[inline(always)]
    fn mb(&self, index: usize) -> Mb<'a> {
        Mb {
            info: &self.info[index],
            mv: self.mv.map(|mvs| &mvs.as_chunks::<16>().0[index]),
        }
    }
}

/// One MB of [`Blocks`].
#[derive(Clone, Copy)]
struct Mb<'a> {
    info: &'a MbInfo,
    mv: [&'a [[i16; 2]; 16]; 2],
}

impl Mb<'_> {
    /// One motion for the whole inter MB and no coefficient, so none of its
    /// internal edges has a non-zero bS.
    #[inline(always)]
    fn is_flat(&self) -> bool {
        self.info.uniform && self.info.coded == 0 && !is_intra(self.info)
    }

    /// Whether this MB is flat with the motion of the flat MB `other`: bS is
    /// 0 between them.
    #[inline(always)]
    fn same_flat(&self, other: &Self) -> bool {
        self.is_flat()
            && self.info.refs == other.info.refs
            && self.mv[0][0] == other.mv[0][0]
            && self.mv[1][0] == other.mv[1][0]
    }

    /// Whether 4x4 block `blk` (in block order) has coefficients.
    #[inline(always)]
    fn coded(&self, blk: usize) -> bool {
        self.info.coded >> RASTER[blk] & 1 != 0
    }
}

/// Boundary strengths 0 to 2 of the edges between the 4x4 blocks of an inter
/// MB and next to it. One bit per block in raster order, for its left edge
/// and for its top edge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Strengths {
    /// Coefficients on either side: bS 2.
    coded: [u16; 2],
    /// Different motion on both sides: at least bS 1.
    moved: [u16; 2],
}

impl Strengths {
    #[inline]
    fn new(cur: &Mb, left: &Mb, top: &Mb, mvy_limit: u16) -> Self {
        let n = cur.info.coded;
        Self {
            coded: [
                n | (n & 0x7777) << 1 | left.info.coded >> 3 & 0x1111,
                n | n << 4 | top.info.coded >> 12,
            ],
            moved: moved_edges(cur, left, top, mvy_limit),
        }
    }

    /// bS of the four segments of vertical (`dir` 0) or horizontal edge
    /// `edge`, from the top or from the left.
    #[inline(always)]
    fn edge(&self, dir: usize, edge: usize) -> [i32; 4] {
        const SEGMENTS: [[i32; 4]; 16] = {
            let mut t = [[0; 4]; 16];
            let mut i = 0;
            while i < 64 {
                t[i / 4][i % 4] = (i / 4 >> (i % 4) & 1) as i32;
                i += 1;
            }
            t
        };
        let four = |mask: u16| {
            if dir == 0 {
                // Bits 0, 4, 8 and 12 side by side
                (u32::from(mask >> edge & 0x1111) * 0x1248 >> 12 & 15) as usize
            } else {
                usize::from(mask >> (4 * edge) & 15)
            }
        };
        let (two, one) = (four(self.coded[dir]), four(self.moved[dir]));
        let (two, one) = (&SEGMENTS[two], &SEGMENTS[one & !two]);
        core::array::from_fn(|i| 2 * two[i] + one[i])
    }
}

/// Edges with different motion on both sides (spec 8.7.2.1, conditions for
/// bS 1): other reference pictures, or vectors 4 or more apart horizontally
/// or `mvy_limit` or more vertically. The lists don't matter, only pictures
/// do, so the lists of one side may match those of the other crosswise.
#[inline]
fn moved_edges(cur: &Mb, left: &Mb, top: &Mb, mvy_limit: u16) -> [u16; 2] {
    let or = |a: [u16; 2], b: [u16; 2]| [a[0] | b[0], a[1] | b[1]];
    let refs = |a: usize, b: usize| {
        ref_edges(
            &cur.info.refs[a],
            &cur.info.refs[b],
            &left.info.refs[b],
            &top.info.refs[b],
        )
    };
    let vectors = |a: usize, b: usize| {
        // The vectors of an unused list have no meaning
        let used = |quadrant: usize, blocks: u16| match cur.info.refs[a][quadrant] {
            RefKey::UNUSED => 0,
            _ => blocks,
        };
        let used = used(0, 0x0033) | used(1, 0x00cc) | used(2, 0x3300) | used(3, 0xcc00);
        crate::simd::mv_edges(cur.mv[a], cur.mv[b], left.mv[b], top.mv[b], mvy_limit)
            .map(|edges| edges & used)
    };
    let mut straight = or(refs(0, 0), vectors(0, 0));
    if cur.info.refs[1] != [RefKey::UNUSED; 4] {
        straight = or(straight, vectors(1, 1));
    }
    straight = or(straight, refs(1, 1));
    let crossed = or(refs(0, 1), refs(1, 0));
    let open = [straight[0] & !crossed[0], straight[1] & !crossed[1]];
    if open == [0; 2] {
        return straight;
    }
    let crossed = or(crossed, or(vectors(0, 1), vectors(1, 0)));
    [straight[0] & crossed[0], straight[1] & crossed[1]]
}

/// Left and top edges of 4x4 blocks with different references on both sides,
/// from the four quadrants of an MB in one list (`cur`), and in the other list to
/// compare: those of the same MB (`across`), of the left and of the top MB.
#[inline(always)]
fn ref_edges(
    cur: &[RefKey; 4],
    across: &[RefKey; 4],
    left: &[RefKey; 4],
    top: &[RefKey; 4],
) -> [u16; 2] {
    let edges = |a: RefKey, b: RefKey, blocks: u16| if a != b { blocks } else { 0 };
    [
        edges(cur[0], left[1], 0x0011)
            | edges(cur[2], left[3], 0x1100)
            | edges(cur[0], across[0], 0x0022)
            | edges(cur[2], across[2], 0x2200)
            | edges(cur[1], across[0], 0x0044)
            | edges(cur[3], across[2], 0x4400)
            | edges(cur[1], across[1], 0x0088)
            | edges(cur[3], across[3], 0x8800),
        edges(cur[0], top[2], 0x0003)
            | edges(cur[1], top[3], 0x000c)
            | edges(cur[0], across[0], 0x0030)
            | edges(cur[1], across[1], 0x00c0)
            | edges(cur[2], across[0], 0x0300)
            | edges(cur[3], across[1], 0x0c00)
            | edges(cur[2], across[2], 0x3000)
            | edges(cur[3], across[3], 0xc000),
    ]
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
pub(crate) fn filter_frame(
    frame: &mut Frame,
    blocks: Blocks,
    mb_width: usize,
    _mb_height: usize,
    header: &SliceHeader,
    chroma_qp_index_offset: i32,
) {
    filter_frame_params(
        frame,
        blocks,
        mb_width,
        header.disable_deblocking_filter_idc,
        header.slice_alpha_c0_offset_div2,
        header.slice_beta_offset_div2,
        chroma_qp_index_offset,
    );
}

/// Apply deblocking with explicit parameters (no SliceHeader needed).
#[allow(clippy::needless_range_loop)]
pub(crate) fn filter_frame_params(
    frame: &mut Frame,
    blocks: Blocks,
    mb_width: usize,
    disable_deblocking_filter_idc: u32,
    slice_alpha_c0_offset_div2: i32,
    slice_beta_offset_div2: i32,
    chroma_qp_index_offset: i32,
) {
    filter_frame_inner(
        frame,
        blocks,
        mb_width,
        &vec![0; blocks.info.len()],
        &[SliceDeblock {
            disable_deblocking_filter_idc,
            slice_alpha_c0_offset_div2,
            slice_beta_offset_div2,
        }],
        chroma_qp_index_offset,
        chroma_qp_index_offset,
        Interlace::default(),
        0..blocks.info.len(),
    );
}

/// Apply deblocking with MBAFF and field picture support. `mb_slice_id`
/// gives each MB's slice, an index into `slices`; Cr uses the second chroma
/// QP offset.
#[allow(clippy::too_many_arguments)]
pub(crate) fn filter_frame_mbaff(
    frame: &mut Frame,
    blocks: Blocks,
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    chroma_qp_index_offset: i32,
    second_chroma_qp_index_offset: i32,
    interlace: Interlace,
) {
    filter_frame_inner(
        frame,
        blocks,
        mb_width,
        mb_slice_id,
        slices,
        chroma_qp_index_offset,
        second_chroma_qp_index_offset,
        interlace,
        0..blocks.info.len(),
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
    blocks: Blocks,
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
        blocks,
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
    blocks: Blocks,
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
            blocks,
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
            blocks,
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
    blocks: Blocks,
    mb_width: usize,
    mb_slice_id: &[u16],
    slices: &[SliceDeblock],
    chroma_qp_index_offset: i32,
    second_chroma_qp_index_offset: i32,
    interlace: Interlace,
    mbs: core::ops::Range<usize>,
) {
    if let Some(mb_field) = interlace.mbaff_field {
        for m in mbs.start..mbs.end.min(blocks.info.len()) {
            filter_mb_mbaff::<P>(
                frame,
                blocks,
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
    let intra_top = if interlace.field_pic { 3 } else { 4 };
    // The frame is still at its coded size here (cropping happens on output),
    // so a row is mb_width MBs long whatever frame.width says
    let stride_y = mb_width * 16;
    let stride_c = mb_width * 8;
    // 4:2:2 chroma has a line per luma line (16 per MB) and transform
    // block edges every 4 of them
    let c422 = frame.chroma_format == crate::decoder::ChromaFormat::Yuv422;
    let sy = frame.chroma_format.shift_y() as usize;

    let cqp = [chroma_qp_index_offset, second_chroma_qp_index_offset];
    // Edge parameters memo: internal edges and equal-QP MB edges share one
    // set, kept across macroblocks.
    let mut qp_memo = QpMemo::default();

    for mb_idx in mbs.start..mbs.end.min(blocks.info.len()) {
        // Compute spatial position and column/row for neighbor checks
        let (mb_col, mb_row) = (mb_idx % mb_width, mb_idx / mb_width);
        let (mb_x, mb_y) = (mb_col * 16, mb_row * 16);
        let cur = blocks.mb(mb_idx);
        let left = (mb_col > 0).then(|| blocks.mb(mb_idx - 1));
        let top = (mb_row > 0).then(|| blocks.mb(mb_idx - mb_width));
        let mb_q = cur.info;

        // With identical flat neighbours every internal and external
        // strength is zero. Slice boundaries may suppress an edge but
        // cannot turn a zero strength into a nonzero one.
        if cur.is_flat() && [left, top].iter().flatten().all(|p| p.same_flat(&cur)) {
            #[cfg(test)]
            {
                let bs = Strengths::new(
                    &cur,
                    &left.unwrap_or(cur),
                    &top.unwrap_or(cur),
                    mvy_limit,
                );
                assert_eq!((bs.coded, bs.moved), ([0; 2], [0; 2]));
            }
            continue;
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

        // A missing neighbour has no edge to filter: any MB stands in for it
        let strengths = (!is_intra(mb_q)).then(|| {
            Strengths::new(&cur, &left.unwrap_or(cur), &top.unwrap_or(cur), mvy_limit)
        });
        // bS of edge `edge` in direction `dir`, with MB `p` on the other side,
        // and `outer` between two MBs one of which is intra
        let edge_bs = |dir: usize, edge: usize, p: &MbInfo, outer: i32| match &strengths {
            Some(s) if edge > 0 || !is_intra(p) => s.edge(dir, edge),
            _ => [if edge == 0 { outer } else { 3 }; 4],
        };
        // All internal edges share their thresholds
        let mut inner = None;

        // -- Vertical edges (left to right) --
        for edge in 0..4 {
            let edge_x = mb_x + edge * 4;
            let is_mb_edge = edge == 0;

            // 8x8 transform: skip internal odd edges (spec 8.7.2.1).
            // Edges 1 and 3 fall inside 8x8 transform blocks, so no filtering.
            if (edge & 1) != 0 && mb_q.is_8x8dct {
                continue;
            }
            let mb_p = if is_mb_edge {
                match left {
                    Some(left) if !other_slice(mb_idx - 1) => left.info,
                    _ => continue,
                }
            } else {
                mb_q
            };
            let seg_bs = edge_bs(0, edge, mb_p, 4);
            if seg_bs == [0; 4] {
                continue;
            }

            let thresholds = |memo: &mut QpMemo| {
                memo.get::<P>(mb_p.qp_y, mb_q.qp_y, filter_offset_a, filter_offset_b, cqp)
            };
            let eqp = if is_mb_edge {
                thresholds(&mut qp_memo)
            } else {
                *inner.get_or_insert_with(|| thresholds(&mut qp_memo))
            };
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
        for edge in 0..4 {
            let edge_y = mb_y + edge * 4;
            let is_mb_edge = edge == 0;

            // 8x8 transform: skip internal odd edges (spec 8.7.2.1),
            // except for 4:2:2 chroma, whose 4x4 blocks still have edges there
            let skip_luma = (edge & 1) != 0 && mb_q.is_8x8dct;
            if skip_luma && !c422 {
                continue;
            }
            let mb_p = if is_mb_edge {
                match top {
                    Some(top) if !other_slice(mb_idx - mb_width) => top.info,
                    _ => continue,
                }
            } else {
                mb_q
            };
            let seg_bs = edge_bs(1, edge, mb_p, intra_top);
            if seg_bs == [0; 4] {
                continue;
            }

            let thresholds = |memo: &mut QpMemo| {
                memo.get::<P>(mb_p.qp_y, mb_q.qp_y, filter_offset_a, filter_offset_b, cqp)
            };
            let eqp = if is_mb_edge {
                thresholds(&mut qp_memo)
            } else {
                *inner.get_or_insert_with(|| thresholds(&mut qp_memo))
            };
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
    p: &Mb,
    q: &Mb,
    blk_p: impl Fn(usize) -> usize,
    blk_q: impl Fn(usize) -> usize,
    intra_bs: i32,
    mixed: bool,
    mvy_limit: i32,
) -> [i32; 4] {
    if is_intra(p.info) || is_intra(q.info) {
        return [intra_bs; 4];
    }
    core::array::from_fn(|seg| {
        let (bp, bq) = (blk_p(seg), blk_q(seg));
        if p.coded(bp) || q.coded(bq) {
            2
        } else if mixed || motion_differs(p, q, bp, bq, mvy_limit) {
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
    blocks: Blocks,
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
    let q = &blocks.mb(m);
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
            let p = &blocks.mb(lp * 2 + bottom as usize);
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
                EdgeQp::new::<P>(p.info.qp_y, q.info.qp_y, off_a, off_b, cqp_offset),
            );
        } else {
            filter_mixed_left_edge::<P>(
                frame, blocks, g, q, lp, field, bottom, off_a, off_b, cqp_offset,
            );
        }
    }
    // -- Internal vertical edges --
    for edge in 1..4 {
        if (edge & 1) != 0 && q.info.is_8x8dct {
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
            EdgeQp::new::<P>(q.info.qp_y, q.info.qp_y, off_a, off_b, cqp_offset),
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
                let p = &blocks.mb(ap * 2 + j);
                let bs = if is_intra(p.info) || is_intra(q.info) {
                    [3; 4]
                } else {
                    core::array::from_fn(|s| {
                        1 + (q.coded(blk_idx(s, 0)) || p.coded(blk_idx(s, 3))) as i32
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
                    EdgeQp::new::<P>(p.info.qp_y, q.info.qp_y, off_a, off_b, cqp_offset),
                    true,
                );
            }
        } else {
            let p = &blocks.mb(pm);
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
                EdgeQp::new::<P>(p.info.qp_y, q.info.qp_y, off_a, off_b, cqp_offset),
                true,
            );
        }
    }
    // -- Internal horizontal edges --
    for edge in 1..4 {
        // Inside an 8x8 transform block: no luma edge, but 4:2:2 chroma
        // still has one
        let luma = (edge & 1) == 0 || !q.info.is_8x8dct;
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
            EdgeQp::new::<P>(q.info.qp_y, q.info.qp_y, off_a, off_b, cqp_offset),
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
    blocks: Blocks,
    g: MbGeom,
    q: &Mb,
    lp: usize,
    field: bool,
    bottom: bool,
    off_a: i32,
    off_b: i32,
    cqp_offset: [i32; 2],
) {
    let left = [blocks.mb(lp * 2), blocks.mb(lp * 2 + 1)];
    // bS per pair of rows (index i), as FFmpeg orders them
    let bs8: [i32; 8] = core::array::from_fn(|i| {
        let l = &left[if field { i >> 2 } else { i & 1 }];
        if is_intra(q.info) || is_intra(l.info) {
            return 4;
        }
        let l_row = if field {
            i & 3
        } else {
            (i >> 2) + if bottom { 2 } else { 0 }
        };
        1 + (q.coded(blk_idx(0, i >> 1)) || l.coded(blk_idx(3, l_row))) as i32
    });
    let qps = left.map(|l| EdgeQp::new::<P>(l.info.qp_y, q.info.qp_y, off_a, off_b, cqp_offset));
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

/// Whether two 4x4 blocks have different motion: the conditions of
/// [`moved_edges`], for block `blk_p` of `p` and block `blk_q` of `q` (in
/// block order).
fn motion_differs(p: &Mb, q: &Mb, blk_p: usize, blk_q: usize, mvy_limit: i32) -> bool {
    let same = |a: usize, b: usize| {
        let (key_p, key_q) = (p.info.refs[a][blk_p / 4], q.info.refs[b][blk_q / 4]);
        key_p == key_q
            && (key_p == RefKey::UNUSED
                || !mv_differs(p.mv[a][blk_p], q.mv[b][blk_q], mvy_limit))
    };
    !(same(0, 0) && same(1, 1) || same(0, 1) && same(1, 0))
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
        let mbs = Blocks {
            info: &[mb, mb],
            mv: [&[[0; 2]; 32]; 2],
        };
        let mut whole = two_mb_frame(32);
        let mut cropped = two_mb_frame(22);
        filter_frame_params(&mut whole, mbs, 2, 0, 0, 0, 0);
        filter_frame_params(&mut cropped, mbs, 2, 0, 0, 0, 0);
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
            Blocks {
                info: &[intra(40), intra(40)],
                mv: [&[[0; 2]; 32]; 2],
            },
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

/// The strengths of a whole MB equal those of each pair of blocks as the
/// specification derives them (8.7.2.1), over references, POCs, lists, MVs
/// around both limits, coefficients and uniform or split motion.
#[test]
fn sillage_mb_strengths_match_the_specification() {
    let mut seed = 0x5111_A6E8_0D07_4C41u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 9) as usize % n
    };
    // POC of a list's reference index: some pictures are in both lists, one
    // twice, and one has the POC given to missing pictures.
    let pocs = [[8, -1, 8, i32::MIN], [-1, 8, 40, 0]];
    let mut seen = [0usize; 3];
    for round in 0..6000 {
        let two_lists = round % 3 != 0;
        let spread = [1, 2, 5][next(3)];
        let mut refs = [[[-1i32; 4]; 2]; 3];
        let mut mv = [[[[0i16; 2]; 16]; 2]; 3];
        let mut info = [MbInfo::default(); 3];
        for mb in 0..3 {
            let split = next(4) != 0;
            for list in 0..2 {
                for quadrant in 0..4 {
                    refs[mb][list][quadrant] = if quadrant > 0 && !split {
                        refs[mb][list][0]
                    } else if list == 1 && !two_lists {
                        -1
                    } else {
                        next(1 + spread) as i32 - 1
                    };
                }
                for block in 0..16 {
                    mv[mb][list][block] = if block > 0 && !split {
                        mv[mb][list][0]
                    } else {
                        // Unused lists have any vector as well
                        [next(spread) as i16 * 3 - 5, next(spread) as i16 - 2]
                    };
                }
            }
            for quadrant in 0..4 {
                // One of the two lists at least
                if refs[mb][0][quadrant] < 0 && refs[mb][1][quadrant] < 0 {
                    refs[mb][0][quadrant] = 0;
                }
            }
            let counts: [u8; 16] = core::array::from_fn(|_| (next(6) == 0) as u8 * 16);
            info[mb] = MbInfo {
                mb_type: MbType::Inter,
                coded: coded_blocks(&counts, false),
                uniform: false,
                refs: core::array::from_fn(|list| {
                    refs[mb][list].map(|r| match usize::try_from(r) {
                        Ok(r) => RefKey::of(pocs[list].get(r).copied().unwrap_or(77)),
                        Err(_) => RefKey::UNUSED,
                    })
                }),
                ..Default::default()
            };
            for block in 0..16 {
                let coded = info[mb].coded >> RASTER[block] & 1 != 0;
                assert_eq!(coded, counts[block] != 0);
            }
        }
        let mbs: [Mb; 3] = core::array::from_fn(|mb| Mb {
            info: &info[mb],
            mv: [&mv[mb][0], &mv[mb][1]],
        });
        let bs = |p: usize, blk_p: usize, blk_q: usize, limit: i32| {
            if mbs[p].coded(blk_p) || mbs[0].coded(blk_q) {
                return 2;
            }
            // The pictures and vectors of a block, as a set
            let motion = |mb: usize, blk: usize| {
                [0, 1].map(|list| {
                    let r = usize::try_from(refs[mb][list][blk / 4]).ok()?;
                    let poc = pocs[list].get(r).copied().unwrap_or(77);
                    Some((poc, mv[mb][list][blk]))
                })
            };
            let same = |a: Option<(i32, [i16; 2])>, b: Option<(i32, [i16; 2])>| match (a, b) {
                (None, None) => true,
                (Some((pa, a)), Some((pb, b))) => pa == pb && !mv_differs(a, b, limit),
                _ => false,
            };
            let ([p0, p1], [q0, q1]) = (motion(p, blk_p), motion(0, blk_q));
            let differs = !(same(p0, q0) && same(p1, q1) || same(p0, q1) && same(p1, q0));
            assert_eq!(
                motion_differs(&mbs[p], &mbs[0], blk_p, blk_q, limit),
                differs
            );
            i32::from(differs)
        };
        for limit in [2, 4] {
            let got = Strengths::new(&mbs[0], &mbs[1], &mbs[2], limit as u16);
            for edge in 0..4 {
                let (p, side) = if edge == 0 { ([1, 2], 3) } else { ([0, 0], edge - 1) };
                let beside =
                    core::array::from_fn(|s| bs(p[0], blk_idx(side, s), blk_idx(edge, s), limit));
                let above =
                    core::array::from_fn(|s| bs(p[1], blk_idx(s, side), blk_idx(s, edge), limit));
                assert_eq!(got.edge(0, edge), beside, "round {round} vertical {edge}");
                assert_eq!(got.edge(1, edge), above, "round {round} horizontal {edge}");
                beside.iter().chain(&above).for_each(|&b| seen[b as usize] += 1);
            }
        }
    }
    assert!(seen.iter().all(|&n| n > 10_000), "{seen:?}");
}

#[test]
fn coded_blocks_follow_the_transform_size() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    for _ in 0..5000 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let counts: [u8; 16] = core::array::from_fn(|i| match seed >> (3 * i) & 7 {
            0 => 255,
            1 => 1,
            2 => 128,
            3 => 16,
            _ => 0,
        });
        for dct8 in [false, true] {
            let mask = coded_blocks(&counts, dct8);
            for (blk, &raster) in RASTER.iter().enumerate() {
                let quadrant = &counts[blk / 4 * 4..][..4];
                let coded = if dct8 {
                    quadrant.iter().any(|&n| n != 0)
                } else {
                    counts[blk] != 0
                };
                assert_eq!(mask >> raster & 1 != 0, coded);
            }
        }
    }
    for blk in 0..16 {
        let (col, row) = (RASTER[blk] % 4, RASTER[blk] / 4);
        assert_eq!(blk_idx(col, row), blk);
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
fn reference_keys_tell_pocs_and_unused_lists_apart() {
    let pocs = [0, -1, 1, i32::MIN, i32::MAX];
    for a in pocs {
        assert_eq!(RefKey::of(a).poc(), a);
        assert_ne!(RefKey::of(a), RefKey::UNUSED);
        for b in pocs {
            assert_eq!(RefKey::of(a) == RefKey::of(b), a == b);
        }
    }
    assert_eq!(RefKey::UNUSED.poc(), -1);
    assert_eq!(RefKey::default(), RefKey::UNUSED);
}
