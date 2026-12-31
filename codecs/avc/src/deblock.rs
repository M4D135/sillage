//! H.264 deblocking filter (spec section 8.7).
//!
//! Applied after all macroblocks in a slice are decoded. For each MB in raster
//! order, vertical edges are filtered left-to-right, then horizontal edges
//! top-to-bottom. Each edge consists of 4-sample segments filtered independently.

use alloc::vec::Vec;

use crate::decoder::Frame;
use crate::pixel::Pixel;
use crate::simd::EdgeLimits;
use crate::slice::SliceHeader;

/// Macroblock type for boundary strength derivation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MbType {
    #[default]
    Intra,
    Ipcm,
    Inter,
}

/// One slice's deblocking settings from its header. Each MB's edges are
/// filtered as its own slice says (spec 8.7).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SliceDeblock {
    pub disable_deblocking_filter_idc: u32,
    pub slice_alpha_c0_offset_div2: i32,
    pub slice_beta_offset_div2: i32,
}

/// What the filter needs to know about an MB besides its motion vectors. A
/// picture has one for each of its MBs, so it is kept small.
#[derive(Clone, Copy, Debug, Default)]
pub struct MbInfo {
    pub mb_type: MbType,
    /// True if this MB uses 8x8 transform (High profile transform_size_8x8_flag).
    pub is_8x8dct: bool,
    /// The whole MB has one motion: same references, same vectors.
    pub(crate) uniform: bool,
    /// QPY, from -QpBdOffsetY to 51.
    pub qp_y: i8,
    /// 4x4 blocks with coefficients, one bit each in raster order.
    pub(crate) coded: u16,
    /// References of the 8x8 quadrants, per list.
    pub(crate) refs: [Refs; 2],
}

/// Reference picture of a block, as the number that [`RefKeys`] gives it, or
/// [`RefKey::UNUSED`]. Two equal keys of a picture mean one reference.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct RefKey(u8);

impl RefKey {
    /// The list isn't used.
    pub(crate) const UNUSED: Self = Self(0);
}

/// A picture that MBs refer to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Reference {
    /// What tells it from the other references of MBs of the same kind,
    /// frame or field ones.
    pub(crate) id: i32,
    /// What temporal direct prediction looks for in the lists of a later
    /// picture: `id` as well, but the POC of its frame for the field that an
    /// MBAFF field MB refers to.
    pub(crate) poc: i32,
}

impl Reference {
    /// One that goes by its POC alone.
    pub(crate) fn of(poc: i32) -> Self {
        Self { id: poc, poc }
    }

    /// The top or the bottom (`parity` 1) field of a frame, for an MBAFF
    /// field MB: told from the other fields by its POC and parity.
    pub(crate) fn field(frame_poc: i32, field_poc: [i32; 2], parity: usize) -> Self {
        Self {
            id: (field_poc[parity].wrapping_mul(2)).wrapping_add(parity as i32),
            poc: frame_poc,
        }
    }

    /// Stands for the indices that have no picture.
    pub(crate) const MISSING: Self = Self { id: -1, poc: -1 };
}

/// The references of a picture. The key of one is its place here, from 1 on.
#[derive(Clone, Debug, Default)]
pub(crate) struct RefKeys(Vec<Reference>);

impl RefKeys {
    /// The key of `reference`, which it gets now if it had none.
    pub(crate) fn key(&mut self, reference: Reference) -> RefKey {
        let known = self.0.iter().position(|&r| r == reference);
        let place = known.unwrap_or_else(|| {
            self.0.push(reference);
            self.0.len() - 1
        });
        // A full DPB has 16 frames, or 48 references with their fields
        RefKey(u8::try_from(place + 1).unwrap_or(u8::MAX))
    }

    /// The POC of a reference (see [`Reference::poc`]), -1 for no reference.
    pub(crate) fn poc(&self, key: RefKey) -> i32 {
        let place = usize::from(key.0).checked_sub(1);
        place.and_then(|at| self.0.get(at)).map_or(-1, |r| r.poc)
    }
}

/// Keys of the four 8x8 quadrants of an MB in one list, a byte each, that of
/// quadrant 0 lowest.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Refs(u32);

impl Refs {
    #[inline(always)]
    pub(crate) fn new(keys: [RefKey; 4]) -> Self {
        Self(u32::from_le_bytes(keys.map(|key| key.0)))
    }

    #[inline(always)]
    pub(crate) fn quadrant(self, index: usize) -> RefKey {
        RefKey(self.0.to_le_bytes()[index])
    }

    /// Whether the quadrants have the same reference, or none.
    #[inline(always)]
    pub(crate) fn same(self) -> bool {
        self.0 == self.0.rotate_left(8)
    }

    /// What is on the left of each quadrant: another one of these, or one of
    /// `left` beyond the edge of the MB.
    #[inline(always)]
    fn beside(self, left: Self) -> Self {
        Self((self.0 & 0x00ff_00ff) << 8 | left.0 >> 8 & 0x00ff_00ff)
    }

    /// What is above each quadrant, `top` being the MB above.
    #[inline(always)]
    fn above(self, top: Self) -> Self {
        Self(self.0 << 16 | top.0 >> 16)
    }

    /// The quadrants whose keys differ from those of `other`, one bit each.
    #[inline(always)]
    fn differing(self, other: Self) -> usize {
        const LOW: u32 = 0x7f7f_7f7f;
        let x = self.0 ^ other.0;
        // The top bit of each nonzero byte, then all four side by side
        let set = (((x & LOW) + LOW) | x) >> 7 & 0x0101_0101;
        (set.wrapping_mul(0x0102_0408) >> 24) as usize & 15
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
    /// One motion for the whole MB, an inter one then, and no coefficient:
    /// none of its internal edges has a non-zero bS.
    #[inline(always)]
    fn is_flat(&self) -> bool {
        self.info.uniform && self.info.coded == 0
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

    /// The vertical (`dir` 0) or horizontal edges, 4 bits each from edge 0
    /// on, one per segment from the top or from the left: those of bS 1 in
    /// the low half, those of bS 2 in the high half.
    #[inline(always)]
    fn by_edge(&self, dir: usize) -> u32 {
        let two = self.coded[dir];
        let edges = u32::from(self.moved[dir] & !two) | u32::from(two) << 16;
        if dir == 0 {
            transpose(edges)
        } else {
            edges
        }
    }
}

/// Swap the rows and the columns of a 4x4 matrix of bits in each half.
#[inline(always)]
const fn transpose(x: u32) -> u32 {
    // First inside each 2x2 quarter, then the quarters
    let swap = (x ^ x >> 3) & 0x0a0a_0a0a;
    let x = x ^ swap ^ swap << 3;
    let swap = (x ^ x >> 6) & 0x00cc_00cc;
    x ^ swap ^ swap << 6
}

/// Edges with different motion on both sides (spec 8.7.2.1, conditions for
/// bS 1): other reference pictures, or vectors 4 or more apart horizontally
/// or `mvy_limit` or more vertically. The lists don't matter, only pictures
/// do, so the lists of one side may match those of the other crosswise.
#[inline]
fn moved_edges(cur: &Mb, left: &Mb, top: &Mb, mvy_limit: u16) -> [u16; 2] {
    if cur.info.uniform {
        // Only the edges with other MBs can be. `step` bits from a segment
        // to the next, `beside` being the blocks on the other side.
        let side = |p: &Mb, beside: &[usize; 4], step: usize| {
            let moved = |block| u16::from(motion_differs(p, cur, block, 0, mvy_limit.into()));
            if p.info.uniform {
                return moved(0) * (1 | 1 << step | 1 << (2 * step) | 1 << (3 * step));
            }
            (0..4).fold(0, |edges, i| edges | moved(beside[i]) << (i * step))
        };
        return [
            side(left, &[5, 7, 13, 15], 4),
            side(top, &[10, 11, 14, 15], 1),
        ];
    }
    let or = |a: [u16; 2], b: [u16; 2]| [a[0] | b[0], a[1] | b[1]];
    let refs = |a: usize, b: usize| {
        let [cur_a, cur_b] = [a, b].map(|list| cur.info.refs[list]);
        ref_edges(cur_a, cur_b, left.info.refs[b], top.info.refs[b])
    };
    let vectors = |a: usize, b: usize| {
        // The vectors of an unused list have no meaning
        let used = cur.info.refs[a].differing(Refs::default());
        if used == 0 {
            return [0; 2];
        }
        crate::simd::mv_edges(cur.mv[a], cur.mv[b], left.mv[b], top.mv[b], mvy_limit)
            .map(|edges| edges & ALL_BLOCKS[used])
    };
    let straight = or(or(refs(0, 0), vectors(0, 0)), or(refs(1, 1), vectors(1, 1)));
    let crossed = or(refs(0, 1), refs(1, 0));
    if straight[0] & !crossed[0] | straight[1] & !crossed[1] == 0 {
        return straight;
    }
    let crossed = or(crossed, or(vectors(0, 1), vectors(1, 0)));
    [straight[0] & crossed[0], straight[1] & crossed[1]]
}

/// For each set of quadrants, some blocks of theirs in raster order: `blocks`
/// are those of quadrant 0.
const fn in_quadrants(blocks: u16) -> [u16; 16] {
    let mut table = [0; 16];
    let mut i = 0;
    while i < 64 {
        let (set, quadrant) = (i / 4, i % 4);
        if set >> quadrant & 1 != 0 {
            table[set] |= blocks << (quadrant % 2 * 2 + quadrant / 2 * 8);
        }
        i += 1;
    }
    table
}

static LEFT_BLOCKS: [u16; 16] = in_quadrants(0x0011);
static TOP_BLOCKS: [u16; 16] = in_quadrants(0x0003);
static ALL_BLOCKS: [u16; 16] = in_quadrants(0x0033);

/// Left and top edges of 4x4 blocks with different references on both sides,
/// from those of an MB in one list (`cur`), and in the other list to compare:
/// those of the same MB (`across`), of the left and of the top MB.
#[inline(always)]
fn ref_edges(cur: Refs, across: Refs, left: Refs, top: Refs) -> [u16; 2] {
    let inside = cur.differing(across);
    [
        LEFT_BLOCKS[cur.differing(across.beside(left))] | LEFT_BLOCKS[inside] << 1,
        TOP_BLOCKS[cur.differing(across.above(top))] | TOP_BLOCKS[inside] << 4,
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

/// What the filter takes from the average QP of an edge, in 8-bit units. All
/// zero if that QP leaves the edge alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(align(8))]
struct Thresholds {
    /// tC0 + 1 for bS 1 to 3, after 0 for bS 0.
    tc: [u8; 4],
    limits: EdgeLimits,
}

impl Thresholds {
    fn new(qp: i32, slice: &SliceDeblock) -> Self {
        let [index_a, index_b] = [
            slice.slice_alpha_c0_offset_div2,
            slice.slice_beta_offset_div2,
        ]
        .map(|offset| (qp + offset.wrapping_mul(2)).clamp(0, 51) as usize);
        let (alpha, beta) = (ALPHA_TABLE[index_a], BETA_TABLE[index_b]);
        if alpha == 0 || beta == 0 {
            return Self::default();
        }
        let [one, two, three] = TC0_TABLE[index_a].map(|tc0| tc0 as u8 + 1);
        Self {
            tc: [0, one, two, three],
            limits: EdgeLimits {
                gap: (alpha - 1) as u8,
                step: (beta - 1) as u8,
            },
        }
    }

    /// tC0 + 1 of the four segments of an edge, a byte each: those with a bit
    /// set in `bs` have bS 1, or 2 if it is in the high half.
    #[inline(always)]
    fn segments(&self, bs: u32) -> u32 {
        // The product puts copies of the four bits 7 places apart
        let spread = |bits: u32| ((bits & 15) * 0x0020_4081) & EACH;
        spread(bs) * u32::from(self.tc[1]) + spread(bs >> 16) * u32::from(self.tc[2])
    }

    /// The same for an edge of bS 3.
    #[inline(always)]
    fn three(&self) -> u32 {
        u32::from(self.tc[3]) * EACH
    }
}

/// 1 in each byte.
const EACH: u32 = 0x0101_0101;

/// QPs of the three planes for each QPY, a byte each from the lowest one on.
/// These and the QPY count from -QpBdOffset, so that none is negative.
fn plane_qps<P: Pixel>(chroma_qp_offsets: [i32; 2]) -> [u32; 64] {
    core::array::from_fn(|i| {
        let qp_y = i as i32 - P::QP_BD_OFFSET;
        let [cb, cr] = chroma_qp_offsets
            .map(|offset| crate::residual::chroma_qp_bd(qp_y, offset, P::QP_BD_OFFSET));
        let [y, cb, cr] = [qp_y, cb, cr].map(|qp| (qp + P::QP_BD_OFFSET) as u8);
        u32::from_le_bytes([y, cb, cr, 0])
    })
}

/// The thresholds of the three planes for their QPs, as [`plane_qps`] packs
/// them.
#[inline(always)]
fn for_planes(by_qp: &[Thresholds; 64], qps: u32) -> [Thresholds; 3] {
    [0, 8, 16].map(|i| by_qp[(qps >> i) as usize & 63])
}

/// Average, rounded up, of each byte of `a` and `b`.
#[inline(always)]
fn average(a: u32, b: u32) -> u32 {
    (a | b) - ((a ^ b) >> 1 & 0x7f7f_7f7f)
}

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

#[allow(clippy::too_many_arguments)]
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
    let mbs = mbs.start..mbs.end.min(blocks.info.len());
    if mbs.is_empty() {
        return;
    }
    if let Some(mb_field) = interlace.mbaff_field {
        for m in mbs {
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
    // Vertical MV differences are in field units in a field picture (spec
    // 8.7.2.1)
    let mvy_limit = if interlace.field_pic { 2 } else { 4 };
    // The frame is still at its coded size here (cropping happens on output),
    // so a row is mb_width MBs long whatever frame.width says
    let strides = [mb_width * 16, mb_width * 8];
    // 4:2:2 chroma has a line per luma line (16 per MB) and transform
    // block edges every 4 of them
    let c422 = frame.chroma_format == crate::decoder::ChromaFormat::Yuv422;
    let chroma_lines = if c422 { 16 } else { 8 };

    let qps = plane_qps::<P>([chroma_qp_index_offset, second_chroma_qp_index_offset]);
    // Each MB's edges are filtered as its own slice's header says: the
    // settings of slice `slice_id`, with the thresholds for each of these QPs
    let mut slice_id = None;
    let mut slice = SliceDeblock::default();
    let mut by_qp = [Thresholds::default(); 64];

    let (mut col, mut row) = (mbs.start % mb_width, mbs.start / mb_width);
    for mb_idx in mbs {
        let (mb_col, mb_row) = (col, row);
        col += 1;
        if col == mb_width {
            (col, row) = (0, row + 1);
        }
        let cur = blocks.mb(mb_idx);
        let left = (mb_col > 0).then(|| blocks.mb(mb_idx - 1));
        let top = (mb_row > 0).then(|| blocks.mb(mb_idx - mb_width));

        // With identical flat neighbours every internal and external
        // strength is zero. Slice boundaries may suppress an edge but
        // cannot turn a zero strength into a nonzero one.
        if cur.is_flat() && [left, top].iter().flatten().all(|p| p.same_flat(&cur)) {
            #[cfg(test)]
            {
                let bs = Strengths::new(&cur, &left.unwrap_or(cur), &top.unwrap_or(cur), mvy_limit);
                assert_eq!((bs.coded, bs.moved), ([0; 2], [0; 2]));
            }
            continue;
        }

        let id = mb_slice_id.get(mb_idx).copied().unwrap_or(0);
        if slice_id != Some(id) {
            slice_id = Some(id);
            let found = slices.get(usize::from(id)).or(slices.last());
            slice = found.copied().unwrap_or_default();
            by_qp = core::array::from_fn(|i| Thresholds::new(i as i32 - P::QP_BD_OFFSET, &slice));
        }
        if slice.disable_deblocking_filter_idc == 1 {
            continue;
        }
        // With 2, edges shared with an MB of another slice aren't filtered
        let shared = |neighbour: usize| {
            slice.disable_deblocking_filter_idc != 2
                || mb_slice_id.get(neighbour).is_none_or(|&other| other == id)
        };
        let left = left.filter(|_| shared(mb_idx - 1));
        let top = top.filter(|_| shared(mb_idx - mb_width));

        // An edge that isn't filtered needs no neighbour: any MB stands in
        // for it. All segments of an intra MB have the same bS instead.
        let [vertical, horizontal] = if is_intra(cur.info) {
            [ALL_SEGMENTS; 2]
        } else {
            let (left, top) = (left.unwrap_or(cur), top.unwrap_or(cur));
            let bs = Strengths::new(&cur, &left, &top, mvy_limit);
            [bs.by_edge(0), bs.by_edge(1)]
        };
        let place = Place {
            luma: mb_row * 16 * strides[0] + mb_col * 16,
            chroma: mb_row * chroma_lines * strides[1] + mb_col * 8,
            strides,
            c422,
            field_pic: interlace.field_pic,
        };
        let (left, top) = (left.map(|p| p.info), top.map(|p| p.info));
        filter_direction::<P, true>(frame, &place, left, cur.info, vertical, &qps, &by_qp);
        filter_direction::<P, false>(frame, &place, top, cur.info, horizontal, &qps, &by_qp);
    }
}

/// Where an MB is in the planes of a picture that is not MBAFF.
struct Place {
    /// Its first luma sample.
    luma: usize,
    /// Its first sample in both chroma planes.
    chroma: usize,
    /// Length of the luma and chroma rows.
    strides: [usize; 2],
    c422: bool,
    field_pic: bool,
}

/// The four segments of edge 0, in both halves of [`Strengths::by_edge`].
const EDGE: u32 = 0x000f_000f;
/// Those of edges 0 and 2.
const EVEN_EDGES: u32 = 0x0f0f_0f0f;
/// Those of all edges, in the low half.
const ALL_SEGMENTS: u32 = 0xffff;

/// Filter the vertical or the horizontal edges of MB `q`: first the one with
/// its neighbour `p`, unless that is `None`, then those inside.
///
/// `bs` has the strengths of the edges as [`Strengths::by_edge`] gives them.
/// Those of an intra MB have [`ALL_SEGMENTS`]. `qps` is [`plane_qps`], and
/// `by_qp` the thresholds for each of these QPs.
#[inline(always)]
fn filter_direction<P: Pixel, const VERTICAL: bool>(
    frame: &mut Frame,
    place: &Place,
    p: Option<&MbInfo>,
    q: &MbInfo,
    bs: u32,
    qps: &[u32; 64],
    by_qp: &[Thresholds; 64],
) {
    let qp = |mb: &MbInfo| qps[(i32::from(mb.qp_y) + P::QP_BD_OFFSET) as usize & 63];
    let intra = is_intra(q);
    if let Some(p) = p {
        let intra = intra || is_intra(p);
        if intra || bs & EDGE != 0 {
            let at = &for_planes(by_qp, average(qp(q), qp(p)));
            if !intra {
                filter_edge::<P, VERTICAL, false>(frame, place, 0, true, at, |t| t.segments(bs));
            } else if place.field_pic && !VERTICAL {
                // bS 3 between two rows of MBs of a field picture (8.7.2.1)
                filter_edge::<P, VERTICAL, false>(frame, place, 0, true, at, Thresholds::three);
            } else {
                filter_edge::<P, VERTICAL, true>(frame, place, 0, true, at, Thresholds::three);
            }
        }
    }

    // Edges 1 and 3 are inside 8x8 transform blocks, but 4:2:2 chroma still
    // has 4x4 blocks above and below them
    let luma = if q.is_8x8dct { EVEN_EDGES } else { !0 };
    let chroma = if !VERTICAL && place.c422 {
        !0
    } else {
        EVEN_EDGES
    };
    let bs = bs & (luma | chroma) & !EDGE;
    if bs == 0 {
        return;
    }
    let mut at = for_planes(by_qp, qp(q));
    if intra {
        // bS 3 is what the bits of its segments stand for
        at.iter_mut().for_each(|t| t.tc[1] = t.tc[3]);
    }
    for edge in 1..4 {
        let segments = EDGE << (4 * edge);
        if bs & segments != 0 {
            let luma = luma & segments != 0;
            filter_edge::<P, VERTICAL, false>(frame, place, edge, luma, &at, |t| {
                t.segments(bs >> (4 * edge))
            });
        }
    }
}

/// Filter one edge of an MB in the three planes: luma edge `edge`, unless
/// `luma` is false, and the chroma edge at the same place, if there is one.
/// Each plane has its thresholds in `at`, and `tc` makes those of the four
/// segments of them. `STRONG` is the filter for bS 4.
#[inline(always)]
fn filter_edge<P: Pixel, const VERTICAL: bool, const STRONG: bool>(
    frame: &mut Frame,
    place: &Place,
    edge: usize,
    luma: bool,
    at: &[Thresholds; 3],
    tc: impl Fn(&Thresholds) -> u32,
) {
    let [stride, stride_c] = place.strides;
    let [y, cb, cr] = at;
    if luma {
        let tc = tc(y);
        if tc != 0 {
            let off = place.luma + 4 * edge * if VERTICAL { 1 } else { stride };
            P::deblock_luma_edge::<VERTICAL, STRONG>(
                &mut frame.y,
                off,
                stride,
                y.limits,
                tc.to_le_bytes(),
            );
        }
    }
    // 4:2:2 chroma has a horizontal edge every 4 of its lines, one for each
    // luma edge. Otherwise there is one for every other luma edge.
    let off = if !VERTICAL && place.c422 {
        4 * edge * stride_c
    } else if edge.is_multiple_of(2) {
        2 * edge * if VERTICAL { 1 } else { stride_c }
    } else {
        return;
    };
    let tc = [tc(cb), tc(cr)];
    if tc == [0; 2] {
        return;
    }
    let mut filter = |off: usize, tc: [u32; 2]| {
        P::deblock_chroma_edges::<VERTICAL, STRONG>(
            &mut frame.u,
            &mut frame.v,
            place.chroma + off,
            stride_c,
            [cb.limits, cr.limits],
            tc.map(u32::to_le_bytes),
        );
    };
    if VERTICAL && place.c422 {
        // 16 lines, so 4 for each segment: two halves of 8
        let twice = |tc: u32| (tc & 0xff | (tc & 0xff00) << 8) * 0x0101;
        filter(off, tc.map(twice));
        filter(off + 8 * stride_c, tc.map(|tc| twice(tc >> 16)));
    } else {
        filter(off, tc);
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
    /// The parameters of an edge between two MBs.
    fn between<P: Pixel>(
        p: &MbInfo,
        q: &MbInfo,
        off_a: i32,
        off_b: i32,
        cqp_offset: [i32; 2],
    ) -> Self {
        Self::new::<P>(p.qp_y.into(), q.qp_y.into(), off_a, off_b, cqp_offset)
    }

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
                EdgeQp::between::<P>(p.info, q.info, off_a, off_b, cqp_offset),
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
            EdgeQp::between::<P>(q.info, q.info, off_a, off_b, cqp_offset),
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
                    EdgeQp::between::<P>(p.info, q.info, off_a, off_b, cqp_offset),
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
                EdgeQp::between::<P>(p.info, q.info, off_a, off_b, cqp_offset),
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
            EdgeQp::between::<P>(q.info, q.info, off_a, off_b, cqp_offset),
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
    let qps = left.map(|l| EdgeQp::between::<P>(l.info, q.info, off_a, off_b, cqp_offset));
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
        let key_p = p.info.refs[a].quadrant(blk_p / 4);
        let key_q = q.info.refs[b].quadrant(blk_q / 4);
        key_p == key_q
            && (key_p == RefKey::UNUSED || !mv_differs(p.mv[a][blk_p], q.mv[b][blk_q], mvy_limit))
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

/// Edges filtered in place give what the per-sample filters give segment by
/// segment, for every index and strengths of all kinds in each plane, and
/// nothing around them changes.
#[test]
fn edges_in_place_match_sample_filters() {
    const STRIDE: usize = 29;
    // Lines 5 onwards of a Y, a Cb and a Cr plane, q0 in column (or row) 6.
    // Each plane has its indices for alpha and tC0, and for beta.
    fn check<P: Pixel, const VERTICAL: bool>(
        samples: &[Vec<i32>; 3],
        bs: [i32; 4],
        indices: [[usize; 2]; 3],
    ) -> bool {
        let planes = samples.each_ref().map(|samples| {
            let mut plane = vec![0; samples.len() * P::BYTES];
            for (i, &v) in samples.iter().enumerate() {
                P::store(&mut plane, i, P::clip(v));
            }
            plane
        });
        let off = if VERTICAL {
            5 * STRIDE + 6
        } else {
            6 * STRIDE + 5
        };
        let (mut got, mut want) = (planes.clone(), planes.clone());
        let limits = indices.map(|[a, b]| EdgeLimits {
            gap: ALPHA_TABLE[a].max(1) as u8 - 1,
            step: BETA_TABLE[b].max(1) as u8 - 1,
        });
        // The strong filter is for whole edges
        let strong = bs[0] == 4;
        let tc = indices.map(|[a, b]| {
            bs.map(|bs| match bs {
                _ if ALPHA_TABLE[a] == 0 || BETA_TABLE[b] == 0 => 0,
                0 => 0,
                4 => 1,
                bs => TC0_TABLE[a][bs as usize - 1] as u8 + 1,
            })
        });
        let [y, u, v] = &mut got;
        if strong {
            if tc[0][0] != 0 {
                P::deblock_luma_edge::<VERTICAL, true>(y, off, STRIDE, limits[0], tc[0]);
            }
            let (limits, tc) = ([limits[1], limits[2]], [tc[1], tc[2]]);
            P::deblock_chroma_edges::<VERTICAL, true>(u, v, off, STRIDE, limits, tc);
        } else {
            P::deblock_luma_edge::<VERTICAL, false>(y, off, STRIDE, limits[0], tc[0]);
            let (limits, tc) = ([limits[1], limits[2]], [tc[1], tc[2]]);
            P::deblock_chroma_edges::<VERTICAL, false>(u, v, off, STRIDE, limits, tc);
        }
        for (k, (plane, [a, b])) in want.iter_mut().zip(indices).enumerate() {
            let n = if k == 0 { 4 } else { 2 };
            let (alpha, beta) = (scaled_alpha::<P>(a), scaled_beta::<P>(b));
            for (seg, bs) in bs.into_iter().enumerate().filter(|&(_, bs)| bs != 0) {
                let (at, tc0) = (5 + n * seg, tc0_for::<P>(a, bs));
                if VERTICAL {
                    filter_edge_v_inner::<P>(plane, STRIDE, 6, at, n, bs, alpha, beta, tc0, k > 0);
                } else {
                    filter_edge_h_inner::<P>(plane, STRIDE, at, 6, n, bs, alpha, beta, tc0, k > 0);
                }
            }
        }
        assert_eq!(got, want, "{VERTICAL} indices={indices:?} bs={bs:?}");
        want.iter().zip(&planes).all(|(want, plane)| want != plane)
    }

    let mut seed = 0x51A6_E026_DEB1_0C4Bu64;
    let mut next = |m: i32| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed >> 32) % m as u64) as i32
    };
    let mut changed = 0;
    for index in 0..52 {
        for round in 0..60 {
            let bs = if round < 5 {
                [round; 4]
            } else {
                core::array::from_fn(|_| next(4))
            };
            let near = |v: i32| v.clamp(0, 51) as usize;
            let indices =
                core::array::from_fn(|_| [near(index + next(7) - 3), near(index + next(25) - 12)]);
            for depth in [8, 10] {
                for vertical in [true, false] {
                    // Noise up to about beta, and a step up to about alpha
                    let [a, b] = indices[next(3) as usize];
                    let (alpha, beta) = (ALPHA_TABLE[a], BETA_TABLE[b]);
                    let scale = depth - 8;
                    let level = next(256 << scale);
                    let noise = 1 + next((beta + 2) << scale);
                    let step = next((2 * alpha + 9) << scale) - ((alpha + 4) << scale);
                    let samples = core::array::from_fn(|_| {
                        let samples = (0..STRIDE * 25).map(|i| {
                            let across = if vertical { i % STRIDE } else { i / STRIDE };
                            level + next(noise) + if across < 6 { 0 } else { step }
                        });
                        samples.collect()
                    });
                    changed += usize::from(match (depth, vertical) {
                        (8, true) => check::<u8, true>(&samples, bs, indices),
                        (8, _) => check::<u8, false>(&samples, bs, indices),
                        (_, true) => check::<u16, true>(&samples, bs, indices),
                        _ => check::<u16, false>(&samples, bs, indices),
                    });
                }
            }
        }
    }
    assert!(changed > 2500, "{changed}");
}

/// The filter of whole pictures that are not MBAFF, one step at a time: each
/// edge has the strengths of [`edge_bs`] and goes through the per-sample
/// filters.
#[cfg(test)]
fn filter_by_the_specification<P: Pixel>(
    frame: &mut Frame,
    blocks: Blocks,
    mb_width: usize,
    slice_ids: &[u16],
    slices: &[SliceDeblock],
    cqp: [i32; 2],
    field_pic: bool,
) {
    let sy = frame.chroma_format.shift_y() as usize;
    let limit = if field_pic { 2 } else { 4 };
    for m in 0..blocks.info.len() {
        let (col, row) = (m % mb_width, m / mb_width);
        let g = MbGeom {
            x0: col * 16,
            y0: row * 16,
            ls: mb_width * 16,
            cx0: col * 8,
            cy0: row * (16 >> sy),
            cls: mb_width * 8,
        };
        let q = &blocks.mb(m);
        let slice = slices[usize::from(slice_ids[m])];
        let idc = slice.disable_deblocking_filter_idc;
        if idc == 1 {
            continue;
        }
        let (off_a, off_b) = (
            2 * slice.slice_alpha_c0_offset_div2,
            2 * slice.slice_beta_offset_div2,
        );
        let filtered = |p: usize| idc == 0 || slice_ids[p] == slice_ids[m];
        for vertical in [true, false] {
            let beside = match vertical {
                true => (col > 0).then(|| m - 1),
                false => (row > 0).then(|| m - mb_width),
            };
            for edge in 0..4 {
                let (p, intra_bs, before) = match (edge, beside) {
                    (0, Some(p)) if filtered(p) => {
                        (blocks.mb(p), if field_pic && !vertical { 3 } else { 4 }, 3)
                    }
                    (0, _) => continue,
                    _ => (*q, 3, edge - 1),
                };
                let luma = edge % 2 == 0 || !q.info.is_8x8dct;
                let qp = EdgeQp::between::<P>(p.info, q.info, off_a, off_b, cqp);
                if vertical {
                    let (left, right) = (|s| blk_idx(before, s), |s| blk_idx(edge, s));
                    let bs = edge_bs(&p, q, left, right, intra_bs, false, limit);
                    if luma {
                        filter_v_edge::<P>(frame, g, 4 * edge, bs, qp);
                    }
                } else {
                    let (above, below) = (|s| blk_idx(s, before), |s| blk_idx(s, edge));
                    let bs = edge_bs(&p, q, above, below, intra_bs, false, limit);
                    if luma || sy == 0 {
                        filter_h_edge::<P>(frame, g, 4 * edge, bs, qp, luma);
                    }
                }
            }
        }
    }
}

/// Whole pictures, filtered at once or in several parts, match the filter
/// written from the specification: MBs of all types, QPs, references, slices
/// with settings of their own, frames and fields, both bit depths and chroma
/// formats.
#[test]
fn pictures_match_the_specification() {
    use crate::decoder::ChromaFormat;
    const COLS: usize = 5;
    const ROWS: usize = 6;
    fn check<P: Pixel>(seed: u64) -> [bool; 3] {
        let mut seed = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 20) as usize % n
        };
        let field_pic = next(2) == 0;
        let chroma_format = [ChromaFormat::Yuv420, ChromaFormat::Yuv422][next(2)];
        let calm = 1 + next(4);
        let base_qp = 20 + next(28) as i32;
        let mut mvs = [
            vec![[0i16; 2]; 16 * COLS * ROWS],
            vec![[0i16; 2]; 16 * COLS * ROWS],
        ];
        let infos: Vec<MbInfo> = (0..COLS * ROWS)
            .map(|mb| {
                let mb_type = match next(8 * calm) {
                    0 | 1 => MbType::Intra,
                    2 => MbType::Ipcm,
                    _ => MbType::Inter,
                };
                let qp_y = match next(8) {
                    0 => next(52 + P::QP_BD_OFFSET as usize) as i32 - P::QP_BD_OFFSET,
                    1..4 => (base_qp + next(9) as i32 - 4).min(51),
                    _ => base_qp,
                } as i8;
                let is_8x8dct = next(2) == 0;
                if mb_type != MbType::Inter {
                    return MbInfo {
                        mb_type,
                        is_8x8dct,
                        qp_y,
                        ..Default::default()
                    };
                }
                let split = next(3) == 0;
                let two_lists = next(3) == 0;
                let mut one_motion = true;
                let mut refs = [Refs::default(); 2];
                for list in 0..1 + usize::from(two_lists) {
                    let mut key = || RefKey(1 + (next(calm * 3) == 0) as u8);
                    let first = key();
                    let keys = core::array::from_fn(|_| if split { key() } else { first });
                    refs[list] = Refs::new(keys);
                    let mut mv = || {
                        [next(calm * 4) == 0, next(calm * 4) == 0]
                            .map(|far| far as i16 * 4 - 2 * (far as i16 & 1))
                    };
                    let first = mv();
                    let blocks = &mut mvs[list][mb * 16..][..16];
                    blocks.fill_with(|| if split { mv() } else { first });
                    one_motion &= keys == [keys[0]; 4] && blocks.iter().all(|v| *v == blocks[0]);
                }
                let mut counts = [0u8; 16];
                if next(calm) == 0 {
                    counts.fill_with(|| (next(4) == 0) as u8);
                }
                MbInfo {
                    mb_type,
                    is_8x8dct,
                    // Only a hint: the filter doesn't need it
                    uniform: one_motion && next(8) != 0,
                    qp_y,
                    coded: coded_blocks(&counts, is_8x8dct),
                    refs,
                }
            })
            .collect();
        let mut offset = |most: usize| next(2 * most + 1) as i32 - most as i32;
        let cqp = [offset(12), offset(12)];
        let settings: [[i32; 2]; 3] = core::array::from_fn(|_| [offset(6) / 2, offset(6) / 2]);
        let slices = settings.map(|[a, b]| SliceDeblock {
            disable_deblocking_filter_idc: [0, 0, 0, 2, 2, 1][next(6)],
            slice_alpha_c0_offset_div2: a,
            slice_beta_offset_div2: b,
        });
        let (second, third) = (next(COLS * ROWS), next(COLS * ROWS));
        let slice_ids: Vec<u16> = (0..COLS * ROWS)
            .map(|mb| (mb >= second) as u16 + (mb >= third) as u16)
            .collect();
        // A level for each 4x4 block, close to its neighbours', and noise
        let scale = P::BIT_DEPTH - 8;
        let level = 40 + next(170);
        let mut plane = |width: usize, height: usize| {
            let levels: Vec<usize> = (0..width * height / 16).map(|_| level + next(14)).collect();
            let mut plane = vec![0; width * height * P::BYTES];
            for y in 0..height {
                for x in 0..width {
                    let v = levels[y / 4 * (width / 4) + x / 4] + next(4);
                    P::store(&mut plane, y * width + x, P::from_i32((v as i32) << scale));
                }
            }
            plane
        };
        let chroma_height = (16 * ROWS) >> chroma_format.shift_y();
        let picture = Frame {
            width: 16 * COLS as u32,
            height: 16 * ROWS as u32,
            y: plane(16 * COLS, 16 * ROWS),
            u: plane(8 * COLS, chroma_height),
            v: plane(8 * COLS, chroma_height),
            pic_order_cnt: 0,
            chroma_format,
            bit_depth: P::BIT_DEPTH as u8,
        };
        let blocks = Blocks {
            info: &infos,
            mv: [&mvs[0], &mvs[1]],
        };
        let mut want = picture.clone();
        filter_by_the_specification::<P>(
            &mut want, blocks, COLS, &slice_ids, &slices, cqp, field_pic,
        );
        let split = next(COLS * ROWS);
        for parts in [&[0, COLS * ROWS][..], &[0, split, COLS * ROWS + 9]] {
            let mut got = picture.clone();
            for part in parts.windows(2) {
                filter_mb_range(
                    &mut got,
                    blocks,
                    COLS,
                    &slice_ids,
                    &slices,
                    cqp[0],
                    cqp[1],
                    Interlace {
                        mbaff_field: None,
                        field_pic,
                    },
                    part[0]..part[1],
                );
            }
            assert!(got.y == want.y, "luma {slices:?} {cqp:?} {field_pic}");
            assert!(got.u == want.u, "Cb {slices:?} {cqp:?} {field_pic}");
            assert!(got.v == want.v, "Cr {slices:?} {cqp:?} {field_pic}");
        }
        [
            want.y != picture.y,
            want.u != picture.u,
            want.v != picture.v,
        ]
    }
    let mut changed = [0; 3];
    for seed in 0..1200 {
        let planes = if seed % 3 == 0 {
            check::<u16>(seed)
        } else {
            check::<u8>(seed)
        };
        for (n, changes) in changed.iter_mut().zip(planes) {
            *n += usize::from(changes);
        }
    }
    assert!(changed.iter().all(|&n| n > 600), "{changed:?}");
}

/// The thresholds of the three planes are those of the per-sample path, for
/// QPs and offsets of all kinds.
#[test]
fn thresholds_match_the_edge_parameters() {
    fn check<P: Pixel>() {
        let mut seed = 0x0000_BEEF_CAFE_0123u64;
        let mut next = |low: i32, high: i32| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            low + ((seed >> 32) as i32).rem_euclid(high - low + 1)
        };
        for _ in 0..600 {
            let cqp = [next(-12, 12), next(-12, 12)];
            let slice = SliceDeblock {
                disable_deblocking_filter_idc: 0,
                slice_alpha_c0_offset_div2: next(-6, 6),
                slice_beta_offset_div2: next(-6, 6),
            };
            let qps = plane_qps::<P>(cqp);
            let by_qp =
                core::array::from_fn(|i| Thresholds::new(i as i32 - P::QP_BD_OFFSET, &slice));
            for _ in 0..100 {
                let [p, q] = [0; 2].map(|_| next(-P::QP_BD_OFFSET, 51));
                let packed = |qp: i32| qps[(qp + P::QP_BD_OFFSET) as usize];
                let got = for_planes(&by_qp, average(packed(p), packed(q)));
                let want = EdgeQp::new::<P>(
                    p,
                    q,
                    2 * slice.slice_alpha_c0_offset_div2,
                    2 * slice.slice_beta_offset_div2,
                    cqp,
                );
                let [cb, cr] = want.chroma;
                for (got, (index_a, alpha, beta)) in got.into_iter().zip([want.luma, cb, cr]) {
                    let mut thresholds = Thresholds::default();
                    if alpha != 0 && beta != 0 {
                        let scale = P::BIT_DEPTH - 8;
                        thresholds.limits.gap = ((alpha >> scale) - 1) as u8;
                        thresholds.limits.step = ((beta >> scale) - 1) as u8;
                        for bs in 1..4 {
                            thresholds.tc[bs as usize] =
                                (tc0_for::<P>(index_a, bs) >> scale) as u8 + 1;
                        }
                    }
                    assert_eq!(got, thresholds, "{p} {q} {slice:?} {cqp:?}");
                    // Of the four segments, by strength
                    for code in 0..81u32 {
                        let bs = [1, 3, 9, 27].map(|n| code / n % 3);
                        let bits = (0..4).fold(0, |bits, i| match bs[i] {
                            0 => bits,
                            b => bits | 1 << (16 * (b - 1) + i as u32),
                        });
                        let tc = bs.map(|bs| got.tc[bs as usize]);
                        assert_eq!(got.segments(bits | 0xfff0_fff0).to_le_bytes(), tc);
                    }
                    assert_eq!(got.three().to_le_bytes(), [got.tc[3]; 4]);
                }
            }
        }
    }
    check::<u8>();
    check::<u16>();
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

    fn intra(qp_y: i8) -> MbInfo {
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
    let mut keys = RefKeys::default();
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
            // One of the two lists at least
            let [l0, l1] = &mut refs[mb];
            for (r0, r1) in l0.iter_mut().zip(l1) {
                if *r0 < 0 && *r1 < 0 {
                    *r0 = 0;
                }
            }
            let counts: [u8; 16] = core::array::from_fn(|_| (next(6) == 0) as u8 * 16);
            info[mb] = MbInfo {
                mb_type: MbType::Inter,
                coded: coded_blocks(&counts, false),
                // Only a hint, left out at times
                uniform: !split && next(4) != 0,
                refs: core::array::from_fn(|list| {
                    Refs::new(refs[mb][list].map(|r| match usize::try_from(r) {
                        Ok(r) => keys.key(Reference::of(pocs[list].get(r).copied().unwrap_or(77))),
                        Err(_) => RefKey::UNUSED,
                    }))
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
            // The bits of an edge are those of bS 1 and 2, never both
            let got = |dir: usize, edge: usize| -> [i32; 4] {
                let bits = got.by_edge(dir) >> (4 * edge);
                core::array::from_fn(|s| (bits >> s & 1 | (bits >> (16 + s) & 1) << 1) as i32)
            };
            for edge in 0..4 {
                let (p, side) = if edge == 0 {
                    ([1, 2], 3)
                } else {
                    ([0, 0], edge - 1)
                };
                let beside =
                    core::array::from_fn(|s| bs(p[0], blk_idx(side, s), blk_idx(edge, s), limit));
                let above =
                    core::array::from_fn(|s| bs(p[1], blk_idx(s, side), blk_idx(s, edge), limit));
                assert_eq!(got(0, edge), beside, "round {round} vertical {edge}");
                assert_eq!(got(1, edge), above, "round {round} horizontal {edge}");
                beside
                    .iter()
                    .chain(&above)
                    .for_each(|&b| seen[b as usize] += 1);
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
    for (blk, place) in RASTER.into_iter().enumerate() {
        assert_eq!(blk_idx(place % 4, place / 4), blk);
    }
}

#[test]
fn reference_keys_tell_pocs_and_unused_lists_apart() {
    let pocs = [0, -1, 1, i32::MIN, i32::MAX];
    let mut keys = RefKeys::default();
    let first = pocs.map(|poc| keys.key(Reference::of(poc)));
    for (a, &poc) in first.iter().zip(&pocs) {
        assert_eq!(keys.poc(*a), poc);
        assert_ne!(*a, RefKey::UNUSED);
        assert_eq!(first.iter().filter(|b| a == *b).count(), 1);
    }
    // Fields of frames are apart even with one POC, and stand for the frame
    let fields = [(8, 0), (8, 1), (9, 0), (9, 1)]
        .map(|(poc, parity)| keys.key(Reference::field(poc, [9, 9], parity)));
    for (i, (field, poc)) in fields.iter().zip([8, 8, 9, 9]).enumerate() {
        assert!(!first.contains(field) && !fields[..i].contains(field));
        assert_eq!(keys.poc(*field), poc);
    }
    assert_eq!(Reference::field(3, [5, 7], 1), Reference { id: 15, poc: 3 });
    // The same again, whatever comes in between
    assert_eq!(pocs.map(|poc| keys.key(Reference::of(poc))), first);
    assert_eq!(keys.key(Reference::MISSING), first[1]);
    assert_eq!(keys.poc(RefKey::UNUSED), -1);
    assert_eq!(RefKey::default(), RefKey::UNUSED);
    // More than there can be: no two of the first 254 are mixed up
    let many: Vec<RefKey> = (100..500).map(|poc| keys.key(Reference::of(poc))).collect();
    for (i, key) in many[..254 - first.len() - fields.len()].iter().enumerate() {
        assert_eq!(keys.poc(*key), 100 + i as i32);
    }
    assert_eq!(many[300], many[399]);
}

#[test]
fn quadrants_are_compared_one_by_one() {
    let refs = |code: usize| {
        let keys = [1, 3, 9, 27].map(|n| RefKey([0, 1, 129][code / n % 3]));
        (keys, Refs::new(keys))
    };
    for (a, b) in (0..81 * 81).map(|i| (i / 81, i % 81)) {
        let ((a, x), (b, y)) = (refs(a), refs(b));
        assert_eq!([0, 1, 2, 3].map(|i| x.quadrant(i)), a);
        assert_eq!(x.same(), a == [a[0]; 4]);
        for i in 0..4 {
            assert_eq!(x.differing(y) >> i & 1 != 0, a[i] != b[i]);
        }
        let beside = [b[1], a[0], b[3], a[2]];
        assert_eq!(x.beside(y), Refs::new(beside));
        let above = [b[2], b[3], a[0], a[1]];
        assert_eq!(x.above(y), Refs::new(above));
    }
}
