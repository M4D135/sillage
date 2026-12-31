//! Inter macroblocks: the parts they are cut into and the motion of these, as
//! CABAC slices code it (spec 7.3.5.1, 7.3.5.2 and 8.4.1).

use alloc::sync::Arc;

use crate::cabac::CabacReader;
use crate::dpb::DecodedPicture;
use crate::error::DecodeError;
use crate::mv_pred::{
    colocated_is_still, derive_spatial_direct_base, derive_temporal_direct_blk, median_mv,
    predict_mv, predict_mv_skip, predict_mv_sub, ref_pic_safe, MbaffCtx,
};
use crate::neighbor::{cabac_amvd, cabac_neighbor_ref, context_mvd};
use crate::partition::PartMotion;
use crate::pixel::Pixel;
use crate::residual::{BLOCK_INDEX_TO_OFFSET, OFFSET_TO_BLOCK};
use crate::slice_context::{SliceContext, SliceParams};

/// Width and height of a part of an MB, in luma samples.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shape {
    S16x16,
    S16x8,
    S8x16,
    S8x8,
    S8x4,
    S4x8,
    S4x4,
}
use Shape::*;

/// A part of an MB.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Part {
    /// Its first 4x4 block, that at the top left. Blocks go by their decoding
    /// order everywhere, so that the four of a quadrant follow each other.
    first: usize,
    shape: Shape,
}

const WHOLE: Part = Part {
    first: 0,
    shape: S16x16,
};

impl Part {
    fn quadrant(index: usize) -> Self {
        Self {
            first: 4 * index,
            shape: S8x8,
        }
    }

    /// Its place in the MB and its size: x, y, width, height.
    #[inline]
    fn area(self) -> (usize, usize, usize, usize) {
        let (y, x) = BLOCK_INDEX_TO_OFFSET[self.first & 15];
        let (w, h) = match self.shape {
            S16x16 => (16, 16),
            S16x8 => (16, 8),
            S8x16 => (8, 16),
            S8x8 => (8, 8),
            S8x4 => (8, 4),
            S4x8 => (4, 8),
            S4x4 => (4, 4),
        };
        (x, y, w, h)
    }

    /// The 4x4 block at its top right.
    #[inline(always)]
    fn right(self) -> usize {
        let blocks = match self.shape {
            S16x16 | S16x8 => 5,
            S8x16 | S8x8 | S8x4 => 1,
            S4x8 | S4x4 => 0,
        };
        (self.first + blocks) & 15
    }

    /// Give its 4x4 blocks a value, among those of the MB.
    #[inline(always)]
    fn fill<T: Copy>(self, blocks: &mut [T; 16], value: T) {
        let first = self.first;
        match self.shape {
            S16x16 => *blocks = [value; 16],
            S16x8 => blocks[first & 8..][..8].fill(value),
            S8x16 => {
                blocks[first & 4..][..4].fill(value);
                blocks[8 + (first & 4)..][..4].fill(value);
            }
            S8x8 => blocks[first & 12..][..4].fill(value),
            S8x4 => blocks[first & 14..][..2].fill(value),
            S4x8 => {
                blocks[first & 13] = value;
                blocks[(first & 13) + 2] = value;
            }
            S4x4 => blocks[first & 15] = value,
        }
    }
}

/// The lists that a part is predicted from: list 0, list 1.
const LIST: [u8; 2] = [1, 2];
const BOTH: u8 = 3;

/// The parts that inter MBs are cut into and the lists of each, by mb_type
/// (spec Table 7-13), but for the types cut into quadrants.
static P_TYPES: [(Shape, [u8; 2]); 3] = [(S16x16, [1, 0]), (S16x8, [1, 1]), (S8x16, [1, 1])];
/// The same for B slices (spec Table 7-14). Type 0 is direct.
static B_TYPES: [(Shape, [u8; 2]); 22] = [
    (S16x16, [0, 0]),
    (S16x16, [1, 0]),
    (S16x16, [2, 0]),
    (S16x16, [BOTH, 0]),
    (S16x8, [1, 1]),
    (S8x16, [1, 1]),
    (S16x8, [2, 2]),
    (S8x16, [2, 2]),
    (S16x8, [1, 2]),
    (S8x16, [1, 2]),
    (S16x8, [2, 1]),
    (S8x16, [2, 1]),
    (S16x8, [1, BOTH]),
    (S8x16, [1, BOTH]),
    (S16x8, [2, BOTH]),
    (S8x16, [2, BOTH]),
    (S16x8, [BOTH, 1]),
    (S8x16, [BOTH, 1]),
    (S16x8, [BOTH, 2]),
    (S8x16, [BOTH, 2]),
    (S16x8, [BOTH, BOTH]),
    (S8x16, [BOTH, BOTH]),
];
/// mb_type of the MBs cut into quadrants.
const P_8X8: u32 = 3;
const B_8X8: u32 = 22;

/// What a quadrant is cut into and its lists, by sub_mb_type (spec Tables
/// 7-17 and 7-18). Type 0 of B slices is direct.
static P_QUADRANTS: [(Shape, u8); 4] = [(S8x8, 1), (S8x4, 1), (S4x8, 1), (S4x4, 1)];
static B_QUADRANTS: [(Shape, u8); 13] = [
    (S8x8, 0),
    (S8x8, 1),
    (S8x8, 2),
    (S8x8, BOTH),
    (S8x4, 1),
    (S4x8, 1),
    (S8x4, 2),
    (S4x8, 2),
    (S8x4, BOTH),
    (S4x8, BOTH),
    (S4x4, 1),
    (S4x4, 2),
    (S4x4, BOTH),
];

/// A part of an MB with references of its own, cut into parts with motion
/// vectors of their own: itself, unless it is a quadrant.
#[derive(Clone, Copy)]
struct Division {
    part: Part,
    cut: Shape,
    /// See [`LIST`]; none for a direct quadrant.
    lists: u8,
}

impl Division {
    #[inline(always)]
    fn parts(self) -> impl Iterator<Item = Part> {
        let (count, apart) = match (self.part.shape, self.cut) {
            (S8x8, S8x4) => (2, 2),
            (S8x8, S4x8) => (2, 1),
            (S8x8, S4x4) => (4, 1),
            _ => (1, 0),
        };
        (0..count).map(move |i| Part {
            first: self.part.first + i * apart,
            shape: self.cut,
        })
    }
}

/// The divisions with a reference in list `L`. The blocks of the others keep
/// what an MB starts with there: no reference and zero vectors.
#[inline(always)]
fn divisions_of<const L: usize>(divisions: &[Division]) -> impl Iterator<Item = Division> + '_ {
    let uses = |division: &Division| division.lists & LIST[L] != 0;
    divisions.iter().copied().filter(uses)
}

/// The MBs that neighbouring blocks can be in: the first 4x4 blocks, in the
/// arrays of the picture, of the MB being decoded and of those around it.
/// Those that aren't available (spec 6.4.9) are past the end of any array.
/// Not for MBAFF frames.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Around([usize; 8]);

const HERE: usize = 0;
const LEFT: usize = 1;
const ABOVE: usize = 2;
const ABOVE_RIGHT: usize = 3;
const ABOVE_LEFT: usize = 4;
const NOWHERE: usize = 5;

/// With a block index, up to 15, it still doesn't overflow.
const FAR: usize = !15;

impl Around {
    pub(crate) const NONE: Self = Self([FAR; 8]);

    /// Around MB `mb` of a slice, the MB in column `column` of a picture
    /// `width` MBs wide. `slices` has the slice of each MB.
    #[inline]
    pub(crate) fn new(mb: usize, column: usize, width: usize, slices: &[u16], slice: u16) -> Self {
        let first = |inside: bool, back: usize| {
            let at = mb.wrapping_sub(back);
            if inside && slices.get(at) == Some(&slice) {
                at * 16
            } else {
                FAR
            }
        };
        let mut around = Self::NONE;
        around.0[HERE] = mb * 16;
        around.0[LEFT] = first(column > 0, 1);
        around.0[ABOVE] = first(true, width);
        around.0[ABOVE_RIGHT] = first(column + 1 < width, width - 1);
        around.0[ABOVE_LEFT] = first(column > 0, width + 1);
        around
    }

    #[inline]
    pub(crate) fn left(&self) -> Option<usize> {
        (self.0[LEFT] != FAR).then_some(self.0[LEFT] / 16)
    }

    #[inline]
    pub(crate) fn above(&self) -> Option<usize> {
        (self.0[ABOVE] != FAR).then_some(self.0[ABOVE] / 16)
    }

    /// Index in the arrays of the picture of a block from [`beside`].
    #[inline(always)]
    fn at(&self, place: u8) -> usize {
        self.0[usize::from(place >> 4) & 7] + usize::from(place & 15)
    }
}

/// For each 4x4 block, where the one `right` columns and `down` rows further
/// is: its number in its MB and, above these four bits, which MB that is in
/// [`Around`]. One that comes later in decoding order is nowhere.
const fn beside(right: isize, down: isize) -> [u8; 16] {
    let mut places = [0; 16];
    let mut block = 0;
    while block < 16 {
        let (y, x) = BLOCK_INDEX_TO_OFFSET[block];
        let (row, column) = (y as isize / 4 + down, x as isize / 4 + right);
        let there = OFFSET_TO_BLOCK[(row & 3) as usize][(column & 3) as usize];
        let mb = match (row < 0, column) {
            (false, -1) => LEFT,
            (false, 0..=3) if there < block => HERE,
            (false, _) => NOWHERE,
            (true, -1) => ABOVE_LEFT,
            (true, 0..=3) => ABOVE,
            (true, _) => ABOVE_RIGHT,
        };
        places[block] = (mb << 4 | there) as u8;
        block += 1;
    }
    places
}

static ON_THE_LEFT: [u8; 16] = beside(-1, 0);
static JUST_ABOVE: [u8; 16] = beside(0, -1);
static ABOVE_TO_THE_RIGHT: [u8; 16] = beside(1, -1);
static ABOVE_TO_THE_LEFT: [u8; 16] = beside(-1, -1);

/// Motion of a neighbouring block in one list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Nearby {
    /// -1 if it doesn't use the list.
    ref_idx: i8,
    mv: [i16; 2],
}

impl Nearby {
    /// A block that isn't available.
    const ABSENT: Self = Self {
        ref_idx: -2,
        mv: [0; 2],
    };
}

/// The motion vectors and reference indices of a picture in one list, by 4x4
/// block, seen from the MB being decoded.
#[derive(Clone, Copy)]
pub(crate) struct ListMotion<'a> {
    pub(crate) mvs: &'a [[i16; 2]],
    pub(crate) refs: &'a [i8],
    pub(crate) around: &'a Around,
}

impl ListMotion<'_> {
    #[inline(always)]
    fn nearby(&self, place: u8) -> Nearby {
        let at = self.around.at(place);
        match (self.refs.get(at), self.mvs.get(at)) {
            (Some(&ref_idx), Some(&mv)) => Nearby { ref_idx, mv },
            _ => Nearby::ABSENT,
        }
    }

    /// Neighbours A, B and C of a part (spec 8.4.1.3.2): on its left, above
    /// it, and above to its right or else to its left.
    #[inline(always)]
    fn neighbours(&self, part: Part) -> [Nearby; 3] {
        let first = part.first & 15;
        let c = match self.nearby(ABOVE_TO_THE_RIGHT[part.right()]) {
            Nearby::ABSENT => self.nearby(ABOVE_TO_THE_LEFT[first]),
            c => c,
        };
        [
            self.nearby(ON_THE_LEFT[first]),
            self.nearby(JUST_ABOVE[first]),
            c,
        ]
    }

    /// Predicted motion vector of a part that refers to `ref_idx`, which is
    /// not negative (spec 8.4.1.3).
    #[inline(always)]
    fn predict(&self, part: Part, ref_idx: i8) -> [i16; 2] {
        let [a, b, c] = self.neighbours(part);
        let first_choice = match part.shape {
            S16x8 if part.first == 0 => b,
            S16x8 => a,
            S8x16 if part.first == 0 => a,
            S8x16 => c,
            _ => Nearby::ABSENT,
        };
        if first_choice.ref_idx == ref_idx {
            return first_choice.mv;
        }
        from_neighbours([a, b, c], ref_idx)
    }

    /// Motion vector of a P_Skip MB (spec 8.4.1.1).
    pub(crate) fn predict_skip(&self) -> [i16; 2] {
        let still = |n: &Nearby| *n == Nearby::ABSENT || (n.ref_idx, n.mv) == (0, [0; 2]);
        let near = self.neighbours(WHOLE);
        if near[..2].iter().any(still) {
            return [0; 2];
        }
        from_neighbours(near, 0)
    }

    /// Reference index, -1 for none, and motion vector of an MB in spatial
    /// direct mode (spec 8.4.1.2.2).
    fn predict_direct(&self) -> (i8, [i16; 2]) {
        let near @ [a, b, _] = self.neighbours(WHOLE);
        // C changes neither the smallest index nor the median
        if a.ref_idx == 0 && a == b {
            return (0, a.mv);
        }
        // The smallest index, any negative one counting as the largest
        let ref_idx = near.map(|n| n.ref_idx as u8).into_iter().min();
        match ref_idx.map(|r| r as i8) {
            Some(ref_idx @ 0..) => (ref_idx, from_neighbours(near, ref_idx)),
            _ => (-1, [0; 2]),
        }
    }
}

/// Median prediction from neighbours A, B and C (spec 8.4.1.3.1): the only one
/// with this reference, or A if there is no other, or their median.
#[inline(always)]
fn from_neighbours([a, b, c]: [Nearby; 3], ref_idx: i8) -> [i16; 2] {
    match [a, b, c].map(|n| n.ref_idx == ref_idx) {
        [true, false, false] => a.mv,
        [false, true, false] => b.mv,
        [false, false, true] => c.mv,
        _ if (b.ref_idx, c.ref_idx) == (Nearby::ABSENT.ref_idx, Nearby::ABSENT.ref_idx) => a.mv,
        _ => median_mv(a.mv, b.mv, c.mv),
    }
}

/// Motion of a block: for each list the reference index, -1 if it doesn't use
/// the list, and the motion vector.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct BlockMotion {
    pub(crate) refs: [i8; 2],
    pub(crate) mvs: [[i16; 2]; 2],
}

/// Motion of an MB in spatial direct mode, before what depends on the
/// co-located blocks (spec 8.4.1.2.2).
fn spatial_direct(lists: [ListMotion; 2]) -> BlockMotion {
    let [(r0, mv0), (r1, mv1)] = [lists[0].predict_direct(), lists[1].predict_direct()];
    if (r0, r1) == (-1, -1) {
        return BlockMotion {
            refs: [0; 2],
            mvs: [[0; 2]; 2],
        };
    }
    BlockMotion {
        refs: [r0, r1],
        mvs: [mv0, mv1],
    }
}

/// Reference indices on the left and above a part, as the contexts of its own
/// see them (spec 9.3.3.1.1.6): direct blocks refer to the first picture.
#[inline(always)]
fn references_beside(refs: &[i8], direct: &[bool], around: &Around, part: Part) -> [i8; 2] {
    [&ON_THE_LEFT, &JUST_ABOVE].map(|places| {
        let at = around.at(places[part.first & 15]);
        match (refs.get(at), direct.get(at)) {
            (Some(&ref_idx), Some(false)) => ref_idx,
            _ => 0,
        }
    })
}

/// Sum of the vector differences on the left and above a part, component by
/// component (spec 9.3.3.1.1.7).
#[inline(always)]
fn differences_beside(mvds: &[[u8; 2]], around: &Around, part: Part) -> [u32; 2] {
    let [left, above] = [&ON_THE_LEFT, &JUST_ABOVE].map(|places| {
        let at = around.at(places[part.first & 15]);
        mvds.get(at).copied().unwrap_or([0; 2]).map(u32::from)
    });
    [left[0] + above[0], left[1] + above[1]]
}

/// The MB being decoded: its index, and the place of its first luma sample.
#[derive(Clone, Copy)]
pub(crate) struct CurrentMb {
    pub(crate) index: usize,
    pub(crate) x: usize,
    pub(crate) y: usize,
}

/// The 16 blocks of an MB in an array of the picture.
#[inline(always)]
fn blocks_of<T>(array: &mut [T], mb: usize) -> &mut [T; 16] {
    let blocks = array[mb * 16..].first_chunk_mut();
    blocks.expect("the arrays end with an MB")
}

/// All four quadrants of an MB, a bit each.
const ALL: u32 = 0b1111;

/// The quadrants of a set.
fn quadrants(set: u32) -> impl Iterator<Item = usize> {
    (0..4).filter(move |i| set >> i & 1 != 0)
}

impl<P: Pixel> SliceContext<'_, P> {
    /// The motion of list `L`.
    #[inline(always)]
    fn list_motion<const L: usize>(&self) -> ListMotion<'_> {
        let (mvs, refs) = if L == 0 {
            (&*self.mv_store_l0, &*self.ref_idx_store_l0)
        } else {
            (&*self.mv_store_l1, &*self.ref_idx_store_l1)
        };
        ListMotion {
            mvs,
            refs,
            around: &self.around,
        }
    }

    fn mbaff_ctx(&self) -> MbaffCtx<'_> {
        MbaffCtx {
            mbaff: self.mbaff,
            mb_field_decoding: self.mb_field_decoding,
        }
    }

    /// Motion of block `block` of MB `mb`.
    #[inline(always)]
    fn motion(&self, mb: usize, block: usize) -> BlockMotion {
        let at = mb * 16 + block;
        BlockMotion {
            refs: [self.ref_idx_store_l0[at], self.ref_idx_store_l1[at]],
            mvs: [self.mv_store_l0[at], self.mv_store_l1[at]],
        }
    }

    #[inline(always)]
    fn set_motion(&mut self, mb: usize, part: Part, motion: BlockMotion) {
        part.fill(blocks_of(self.ref_idx_store_l0, mb), motion.refs[0]);
        part.fill(blocks_of(self.ref_idx_store_l1, mb), motion.refs[1]);
        part.fill(blocks_of(self.mv_store_l0, mb), motion.mvs[0]);
        part.fill(blocks_of(self.mv_store_l1, mb), motion.mvs[1]);
    }

    /// Decode a skipped MB: predicted motion, no residual. Without any
    /// reference picture the samples stay as they are.
    #[inline]
    pub(crate) fn decode_skip_mb(&mut self, mb: CurrentMb, sp: &SliceParams) {
        let _ = if sp.is_p_slice {
            self.decode_p_skip_mb(mb, sp)
        } else {
            self.decode_direct_mb(mb, sp)
        };
    }

    fn decode_p_skip_mb(&mut self, mb: CurrentMb, sp: &SliceParams) -> Result<(), DecodeError> {
        let mv = if self.mbaff {
            self.predict_skip_mbaff(mb.index)
        } else {
            self.list_motion::<0>().predict_skip()
        };
        *blocks_of(self.mv_store_l0, mb.index) = [mv; 16];
        *blocks_of(self.ref_idx_store_l0, mb.index) = [0; 16];
        self.predict_whole(mb, sp)
    }

    /// The motion and the prediction of a B_Skip or B_Direct_16x16 MB.
    fn decode_direct_mb(&mut self, mb: CurrentMb, sp: &SliceParams) -> Result<(), DecodeError> {
        self.mb_is_direct[mb.index] = true;
        *blocks_of(self.blk_is_direct, mb.index) = [true; 16];
        if self.derive_direct_motion(mb, ALL, sp) {
            return self.predict_whole(mb, sp);
        }
        self.predict_quadrants(mb, ALL, sp)
    }

    /// Give the quadrants of `set`, a bit each, their motion in direct mode
    /// (spec 8.4.1.2). Returns whether it is known to be one for the whole MB.
    pub(crate) fn derive_direct_motion(
        &mut self,
        mb: CurrentMb,
        set: u32,
        sp: &SliceParams,
    ) -> bool {
        // With the flag, one co-located block stands for the four of a
        // quadrant
        let inference = sp.direct_8x8_inference_flag;
        let (shape, apart) = if inference { (S8x8, 4) } else { (S4x4, 1) };
        let parts = (0..16)
            .step_by(apart)
            .filter(|block| set >> (block / 4) & 1 != 0)
            .map(|first| Part { first, shape });
        let col_pic = sp.ref_pic_list_l1.first();
        if !sp.direct_spatial_mv_pred_flag {
            let Some(col_pic) = col_pic else {
                return false; // malformed: temporal direct requires L1 ref list
            };
            for part in parts {
                let (mv0, mv1, r0, r1, _, _) = derive_temporal_direct_blk(
                    col_pic,
                    sp.ref_pic_list_l0,
                    sp.long_term_l0,
                    (sp.current_poc, sp.current_field_poc),
                    mb.index,
                    part.first,
                    inference,
                    self.mbaff_ctx(),
                    self.bottom_field_flag,
                );
                let (refs, mvs) = ([r0, r1], [mv0, mv1]);
                self.set_motion(mb.index, part, BlockMotion { refs, mvs });
            }
            return false;
        }

        let motion = if self.mbaff {
            self.spatial_direct_mbaff(mb.index)
        } else {
            spatial_direct([self.list_motion::<0>(), self.list_motion::<1>()])
        };
        // Where the co-located block is still, so are those that refer to
        // the first picture of a list, unless that of list 1 is a long-term
        // reference
        let mut still = motion;
        for (mv, ref_idx) in still.mvs.iter_mut().zip(motion.refs) {
            if ref_idx == 0 {
                *mv = [0; 2];
            }
        }
        let long_term = sp.long_term_l1.first().copied().unwrap_or(false);
        let col_pic = col_pic.filter(|_| still != motion && !long_term);
        let known = match col_pic {
            Some(col_pic) if inference && !self.mbaff => {
                col_pic.still_quadrants(mb.y / 16, mb.x / 16).map(u32::from)
            }
            Some(_) => None,
            None => Some(0),
        };
        if let Some(stopped) = known {
            for (set, motion) in [(set & !stopped, motion), (set & stopped, still)] {
                if set == ALL {
                    self.set_motion(mb.index, WHOLE, motion);
                    return true;
                }
                for i in quadrants(set) {
                    self.set_motion(mb.index, Part::quadrant(i), motion);
                }
            }
            return false;
        }
        for (part, col_pic) in parts.zip(col_pic.into_iter().cycle()) {
            let stopped = colocated_is_still(
                col_pic,
                mb.index,
                part.first,
                inference,
                self.mbaff_ctx(),
                sp.current_poc,
                self.bottom_field_flag,
            );
            self.set_motion(mb.index, part, if stopped { still } else { motion });
        }
        false
    }

    /// Decode the motion of an inter MB that isn't skipped and predict its
    /// samples. Returns whether it can have 8x8 transforms, being cut into
    /// nothing smaller (spec 7.3.5).
    pub(crate) fn decode_inter_motion(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        mb: CurrentMb,
        mb_type: u32,
        sp: &SliceParams,
    ) -> Result<bool, DecodeError> {
        let b_slice = sp.is_b_slice;
        if b_slice && mb_type == 0 {
            self.decode_direct_mb(mb, sp)?;
            return Ok(sp.direct_8x8_inference_flag);
        }
        if mb_type == if b_slice { B_8X8 } else { P_8X8 } {
            return self.decode_quadrants(cr, st, mb, sp);
        }
        let types = if b_slice { &B_TYPES[..] } else { &P_TYPES[..] };
        let Some(&(shape, lists)) = types.get(mb_type as usize) else {
            return Err(DecodeError::InvalidSyntax("invalid CABAC inter mb_type"));
        };
        let second = if shape == S16x8 { 8 } else { 4 };
        let divisions = [(0, lists[0]), (second, lists[1])].map(|(first, lists)| Division {
            part: Part { first, shape },
            cut: shape,
            lists,
        });
        let divisions = &divisions[..if shape == S16x16 { 1 } else { 2 }];
        self.decode_references::<0>(cr, st, mb.index, divisions, sp);
        if b_slice {
            self.decode_references::<1>(cr, st, mb.index, divisions, sp);
        }
        self.decode_vectors::<0>(cr, st, mb.index, divisions);
        if b_slice {
            self.decode_vectors::<1>(cr, st, mb.index, divisions);
        }
        if shape == S16x16 {
            self.predict_whole(mb, sp)?;
            return Ok(true);
        }
        for division in divisions {
            self.predict(mb, division.part, sp)?;
        }
        Ok(true)
    }

    /// [`SliceContext::decode_inter_motion`] for the types cut into quadrants.
    fn decode_quadrants(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        mb: CurrentMb,
        sp: &SliceParams,
    ) -> Result<bool, DecodeError> {
        let b_slice = sp.is_b_slice;
        // Sets of quadrants: those in direct mode, and those that aren't cut
        let (mut direct, mut whole) = (0, 0);
        let divisions = [0, 1, 2, 3].map(|i| {
            let (cut, lists) = if b_slice {
                B_QUADRANTS[cr.decode_b_sub_mb_type(st) as usize]
            } else {
                P_QUADRANTS[cr.decode_p_sub_mb_type(st) as usize]
            };
            direct |= u32::from(lists == 0) << i;
            whole |= u32::from(cut == S8x8) << i;
            Division {
                part: Part::quadrant(i),
                cut,
                lists,
            }
        });
        self.decode_references::<0>(cr, st, mb.index, &divisions, sp);
        if b_slice {
            self.decode_references::<1>(cr, st, mb.index, &divisions, sp);
        }
        if direct != 0 {
            // Before the vectors, whose prediction uses these
            self.derive_direct_motion(mb, direct, sp);
            let flags = blocks_of(self.blk_is_direct, mb.index);
            for i in quadrants(direct) {
                Part::quadrant(i).fill(flags, true);
            }
        }
        self.decode_vectors::<0>(cr, st, mb.index, &divisions);
        if b_slice {
            self.decode_vectors::<1>(cr, st, mb.index, &divisions);
        }
        for i in quadrants(!whole) {
            for part in divisions[i].parts() {
                self.predict(mb, part, sp)?;
            }
        }
        self.predict_quadrants(mb, whole, sp)?;
        Ok(whole == ALL && (direct == 0 || sp.direct_8x8_inference_flag))
    }

    /// Decode the reference indices of an MB in list `L`.
    #[inline(always)]
    fn decode_references<const L: usize>(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        mb: usize,
        divisions: &[Division],
        sp: &SliceParams,
    ) {
        let active = [sp.num_ref_idx_l0_active, sp.num_ref_idx_l1_active][L];
        let choice = self.effective_num_ref(mb, active) > 1;
        for Division { part, .. } in divisions_of::<L>(divisions) {
            let ref_idx = if choice {
                let refs = self.list_motion::<L>().refs;
                let [left, above] = if self.mbaff {
                    self.references_beside_mbaff(refs, mb, part, sp)
                } else {
                    references_beside(refs, self.blk_is_direct, &self.around, part)
                };
                cr.decode_ref_idx(st, left, above)
            } else {
                0
            };
            let refs = if L == 0 {
                &mut *self.ref_idx_store_l0
            } else {
                &mut *self.ref_idx_store_l1
            };
            part.fill(blocks_of(refs, mb), ref_idx);
        }
    }

    /// Decode the motion vectors of an MB in list `L`, but in its direct
    /// quadrants.
    #[inline(always)]
    fn decode_vectors<const L: usize>(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        mb: usize,
        divisions: &[Division],
    ) {
        for division in divisions_of::<L>(divisions) {
            for part in division.parts() {
                let list = self.list_motion::<L>();
                let mvds = if L == 0 {
                    &*self.mvd_store
                } else {
                    &*self.mvd_store_l1
                };
                let ref_idx = list.refs[mb * 16 + part.first];
                let (beside, predicted) = if self.mbaff {
                    (
                        self.differences_beside_mbaff(mvds, mb, part),
                        self.predict_vector_mbaff(list, mb, part, ref_idx),
                    )
                } else {
                    (
                        differences_beside(mvds, &self.around, part),
                        list.predict(part, ref_idx),
                    )
                };
                let x = cr.decode_mvd_comp(st, 40, beside[0]) as i16;
                let y = cr.decode_mvd_comp(st, 47, beside[1]) as i16;
                let mv = [predicted[0].wrapping_add(x), predicted[1].wrapping_add(y)];
                let (mvs, mvds) = self.vectors::<L>(mb);
                part.fill(mvs, mv);
                part.fill(mvds, context_mvd(x, y));
            }
        }
    }

    /// The motion vectors of an MB in list `L`, and what the contexts need of
    /// their differences from the predictions.
    #[inline(always)]
    fn vectors<const L: usize>(&mut self, mb: usize) -> (&mut [[i16; 2]; 16], &mut [[u8; 2]; 16]) {
        if L == 0 {
            (
                blocks_of(self.mv_store_l0, mb),
                blocks_of(self.mvd_store, mb),
            )
        } else {
            let mvds = blocks_of(self.mvd_store_l1, mb);
            (blocks_of(self.mv_store_l1, mb), mvds)
        }
    }

    /// [`references_beside`] in MBAFF frames.
    #[inline(never)]
    fn references_beside_mbaff(
        &self,
        refs: &[i8],
        mb: usize,
        part: Part,
        sp: &SliceParams,
    ) -> [i8; 2] {
        let (x, y, _, _) = part.area();
        let (left, above) = cabac_neighbor_ref(
            refs,
            mb,
            self.mb_width as usize,
            y,
            x,
            self.mb_slice_id,
            self.this_slice_id,
            self.mb_is_direct,
            self.blk_is_direct,
            sp.is_b_slice,
            true,
            self.mb_field_decoding,
        );
        [left, above]
    }

    /// [`differences_beside`] in MBAFF frames.
    #[inline(never)]
    fn differences_beside_mbaff(&self, mvds: &[[u8; 2]], mb: usize, part: Part) -> [u32; 2] {
        let (x, y, _, _) = part.area();
        cabac_amvd(
            mvds,
            mb,
            self.mb_width as usize,
            y,
            x,
            self.mb_slice_id,
            self.this_slice_id,
            true,
            self.mb_field_decoding,
        )
    }

    /// [`ListMotion::predict`] in MBAFF frames.
    #[inline(never)]
    fn predict_vector_mbaff(
        &self,
        ListMotion { mvs, refs, .. }: ListMotion,
        mb: usize,
        part: Part,
        ref_idx: i8,
    ) -> [i16; 2] {
        let (x, y, w, h) = part.area();
        let width = self.mb_width as usize;
        let (slices, slice, mbaff) = (&*self.mb_slice_id, self.this_slice_id, self.mbaff_ctx());
        let (x, y) = if w == 16 || h == 16 {
            let index = usize::from(part.first != 0);
            predict_mv(
                mvs, refs, mb, width, index, w, h, ref_idx, slices, slice, mbaff,
            )
        } else {
            predict_mv_sub(
                mvs, refs, mb, width, x, y, w, h, ref_idx, slices, slice, mbaff,
            )
        };
        [x, y]
    }

    /// [`ListMotion::predict_skip`] in MBAFF frames.
    #[inline(never)]
    fn predict_skip_mbaff(&self, mb: usize) -> [i16; 2] {
        let (x, y) = predict_mv_skip(
            self.mv_store_l0,
            self.ref_idx_store_l0,
            mb,
            self.mb_width as usize,
            self.mb_slice_id,
            self.this_slice_id,
            self.mbaff_ctx(),
        );
        [x, y]
    }

    /// [`spatial_direct`] in MBAFF frames.
    #[inline(never)]
    fn spatial_direct_mbaff(&self, mb: usize) -> BlockMotion {
        let (mv0, mv1, r0, r1, _, _) = derive_spatial_direct_base(
            [
                (self.mv_store_l0, self.ref_idx_store_l0),
                (self.mv_store_l1, self.ref_idx_store_l1),
            ],
            mb,
            self.mb_width as usize,
            self.mb_slice_id,
            self.this_slice_id,
            self.mbaff_ctx(),
        );
        BlockMotion {
            refs: [r0, r1],
            mvs: [mv0, mv1],
        }
    }

    /// Predict the samples of a part from the motion of its first block.
    #[inline]
    fn predict(&mut self, mb: CurrentMb, part: Part, sp: &SliceParams) -> Result<(), DecodeError> {
        let [l0, l1] = self.part_motion(mb.index, part, sp)?;
        self.predict_part(mb.index, mb.x, mb.y, sp, part.area(), l0, l1);
        Ok(())
    }

    /// Predict the samples of an MB whose blocks all have the same motion.
    fn predict_whole(&mut self, mb: CurrentMb, sp: &SliceParams) -> Result<(), DecodeError> {
        let [l0, l1] = self.part_motion(mb.index, WHOLE, sp)?;
        let still = |list: Option<PartMotion>| list.is_none_or(|(_, _, mv)| mv == [0; 2]);
        if !(still(l0) && still(l1) && self.predict_still(mb, l0, l1, sp)) {
            self.predict_part(mb.index, mb.x, mb.y, sp, WHOLE.area(), l0, l1);
        }
        Ok(())
    }

    /// Predict the samples of an MB that doesn't move from those at its place
    /// in its references. Returns false if it takes the general way.
    fn predict_still(
        &mut self,
        mb: CurrentMb,
        l0: Option<PartMotion>,
        l1: Option<PartMotion>,
        sp: &SliceParams,
    ) -> bool {
        if sp.monochrome || self.mbaff {
            return false;
        }
        let weights = sp.wctx.mb(false, mb.index);
        match (l0, l1) {
            (Some((a, r0, _)), Some((b, r1, _))) => weights
                .share(r0 as usize, r1 as usize)
                .is_some_and(|share| self.stationary_skip(mb.x, mb.y, a, Some(b), share)),
            (Some((a, ref_idx, _)), None) | (None, Some((a, ref_idx, _))) => {
                let (list, ref_idx) = (usize::from(l0.is_none()), ref_idx as usize);
                weights.keeps(list, ref_idx, false)
                    && weights.keeps(list, ref_idx, true)
                    && self.stationary_skip(mb.x, mb.y, a, None, 64)
            }
            (None, None) => false,
        }
    }

    /// What a part is predicted from: the motion of its first block, by list.
    #[inline(always)]
    fn part_motion<'r>(
        &self,
        mb: usize,
        part: Part,
        sp: &SliceParams<'r>,
    ) -> Result<[Option<PartMotion<'r>>; 2], DecodeError> {
        let at = mb * 16 + part.first;
        let from = |pictures: &'r [Arc<DecodedPicture>], ref_idx: i8, mv| {
            if ref_idx < 0 {
                return Ok(None);
            }
            match ref_pic_safe(pictures, self.frame_ref_idx(mb, ref_idx)) {
                Some(picture) => Ok(Some((&**picture, ref_idx, mv))),
                None => Err(DecodeError::InvalidSyntax("empty ref list")),
            }
        };
        let (r0, mv0) = (self.ref_idx_store_l0[at], self.mv_store_l0[at]);
        if !sp.is_b_slice {
            return Ok([from(sp.ref_pic_list, r0, mv0)?, None]);
        }
        let (r1, mv1) = (self.ref_idx_store_l1[at], self.mv_store_l1[at]);
        Ok([
            from(sp.ref_pic_list_l0, r0, mv0)?,
            from(sp.ref_pic_list_l1, r1, mv1)?,
        ])
    }

    /// Predict the samples of the quadrants of `set`, a bit each. They are not
    /// cut, but the blocks of a direct one can move apart without
    /// direct_8x8_inference_flag. Neighbours that move together are predicted
    /// together.
    fn predict_quadrants(
        &mut self,
        mb: CurrentMb,
        mut set: u32,
        sp: &SliceParams,
    ) -> Result<(), DecodeError> {
        if sp.is_b_slice && !sp.direct_8x8_inference_flag {
            for i in quadrants(set) {
                let blocks = 4 * i..4 * i + 4;
                let motion = self.motion(mb.index, 4 * i);
                if blocks.clone().all(|b| self.motion(mb.index, b) == motion) {
                    continue;
                }
                set &= !(1 << i);
                for first in blocks {
                    let shape = S4x4;
                    self.predict(mb, Part { first, shape }, sp)?;
                }
            }
        }
        let motions = [0, 4, 8, 12].map(|block| self.motion(mb.index, block));
        let together =
            |a: usize, b: usize| set >> a & set >> b & 1 != 0 && motions[a] == motions[b];
        let rows = [together(0, 1), together(2, 3)];
        let columns = [together(0, 2), together(1, 3)];
        if rows == [true; 2] && columns == [true; 2] {
            return self.predict_whole(mb, sp);
        }
        let by_columns = columns == [true; 2] || rows == [false; 2];
        let (pairs, shape) = if by_columns {
            ([(0, 2, columns[0]), (1, 3, columns[1])], S8x16)
        } else {
            ([(0, 1, rows[0]), (2, 3, rows[1])], S16x8)
        };
        for (a, b, together) in pairs {
            if together {
                let first = 4 * a;
                self.predict(mb, Part { first, shape }, sp)?;
                continue;
            }
            for i in quadrants(set & (1 << a | 1 << b)) {
                self.predict(mb, Part::quadrant(i), sp)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode_cavlc::{B_PART_TABLE, B_SUB_TABLE};
    use alloc::vec::Vec;

    /// Every part that MBs are cut into.
    fn parts() -> Vec<Part> {
        let mut parts = alloc::vec![WHOLE];
        for (shape, second) in [(S16x8, 8), (S8x16, 4)] {
            parts.extend([0, second].map(|first| Part { first, shape }));
        }
        for i in 0..4 {
            let part = Part::quadrant(i);
            for cut in [S8x8, S8x4, S4x8, S4x4] {
                let lists = BOTH;
                parts.extend(Division { part, cut, lists }.parts());
            }
        }
        parts
    }

    /// Blocks covered by a part, by position.
    fn covered(part: Part) -> [bool; 16] {
        let (x, y, w, h) = part.area();
        BLOCK_INDEX_TO_OFFSET
            .map(|(row, column)| (x..x + w).contains(&column) && (y..y + h).contains(&row))
    }

    #[test]
    fn parts_fill_their_blocks() {
        let all = parts();
        assert_eq!(all.len(), 1 + 2 + 2 + 4 * (1 + 2 + 2 + 4));
        for part in all {
            let covered = covered(part);
            let mut blocks = [false; 16];
            part.fill(&mut blocks, true);
            assert_eq!(blocks, covered, "{part:?}");
            assert_eq!(covered.iter().position(|&c| c), Some(part.first));
            let (x, y, w, _) = part.area();
            let right = BLOCK_INDEX_TO_OFFSET[part.right()];
            assert_eq!(right, (y, x + w - 4), "{part:?}");
        }
    }

    /// The parts of the types with one or two, against spec Tables 7-13, 7-14.
    #[test]
    fn types_cover_the_macroblock_once() {
        let mut seen = Vec::new();
        for (i, (shape, lists)) in P_TYPES.iter().chain(&B_TYPES).copied().enumerate() {
            let count = if shape == S16x16 { 1 } else { 2 };
            if i != P_TYPES.len() {
                assert!(lists[..count].iter().all(|l| (1..=BOTH).contains(l)));
            }
            assert!(lists[count..].iter().all(|&l| l == 0));
            if i >= P_TYPES.len() {
                assert!(!seen.contains(&(shape, lists)));
                seen.push((shape, lists));
            }
        }
        // All the ways to use the lists, for each shape
        assert_eq!(seen.len(), 1 + 3 + 2 * 9);
        // 16x8 and 8x16 alternate from type 4 on
        for (i, (shape, _)) in B_TYPES.into_iter().enumerate().skip(4) {
            assert_eq!(shape, [S16x8, S8x16][i % 2]);
        }
        // The CAVLC path has tables of its own
        let size = |shape| {
            let (_, _, w, h) = Part { first: 0, shape }.area();
            (w, h)
        };
        let flags = |lists: u8| (lists & LIST[0] != 0, lists & LIST[1] != 0);
        for (&(shape, lists), (w, h, used)) in B_TYPES[4..].iter().zip(B_PART_TABLE) {
            assert_eq!((size(shape), lists.map(flags)), ((w, h), used));
        }
        for ((cut, lists), (w, h, l0, l1)) in B_QUADRANTS.into_iter().zip(B_SUB_TABLE) {
            assert_eq!((size(cut), flags(lists)), ((w, h), (l0, l1)));
        }
    }

    /// Everything read from the neighbours is what the searches that MBAFF
    /// frames and CAVLC slices use find, in pictures of random motion.
    #[test]
    fn neighbours_match_the_general_search() {
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut random = |n: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 20) % n
        };
        let mbaff = MbaffCtx {
            mbaff: false,
            mb_field_decoding: &[],
        };
        let parts = parts();
        let mut found = [0; 6];
        for _ in 0..400 {
            let width = 1 + random(4) as usize;
            let mbs = width * (1 + random(3) as usize);
            // Slices follow each other; the MB being decoded is in the last
            let mut slices = alloc::vec![0u16; mbs];
            for mb in 1..mbs {
                slices[mb] = slices[mb - 1] + u16::from(random(6) == 0);
            }
            let vector = |v: u64| [v as i16 % 3 - 1, (v / 3) as i16 - 1];
            // Neighbours often move together, as in real pictures
            let mut refs = [(); 2].map(|()| alloc::vec![0i8; mbs * 16]);
            let mut mvs = [(); 2].map(|()| alloc::vec![[0i16; 2]; mbs * 16]);
            for list in 0..2 {
                let usual = (random(4) as i8 - 1, vector(random(9)));
                for at in 0..mbs * 16 {
                    let (ref_idx, mv) = match random(3) {
                        0 => (random(4) as i8 - 1, vector(random(9))),
                        _ => usual,
                    };
                    refs[list][at] = ref_idx;
                    mvs[list][at] = if ref_idx < 0 { [0; 2] } else { mv };
                }
            }
            let mvds: Vec<[u8; 2]> = (0..mbs * 16)
                .map(|_| [random(256) as u8, random(256) as u8])
                .collect();
            let direct: Vec<bool> = (0..mbs * 16).map(|_| random(4) == 0).collect();

            for mb in 0..mbs {
                let slice = slices[mb];
                let around = Around::new(mb, mb % width, width, &slices, slice);
                assert_eq!(around.0[HERE], mb * 16);
                let near = |back: usize, inside: bool| {
                    (inside && mb >= back && slices[mb - back] == slice).then(|| mb - back)
                };
                assert_eq!(around.left(), near(1, !mb.is_multiple_of(width)));
                assert_eq!(around.above(), near(width, true));
                let lists = [0, 1].map(|l| ListMotion {
                    mvs: &mvs[l],
                    refs: &refs[l],
                    around: &around,
                });
                let list = lists[0];
                for &part in &parts {
                    let (x, y, w, h) = part.area();
                    let ref_idx = random(3) as i8;
                    let index = usize::from(part.first != 0);
                    let expected = if w == 16 || h == 16 {
                        predict_mv(
                            &mvs[0], &refs[0], mb, width, index, w, h, ref_idx, &slices, slice,
                            mbaff,
                        )
                    } else {
                        predict_mv_sub(
                            &mvs[0], &refs[0], mb, width, x, y, w, h, ref_idx, &slices, slice,
                            mbaff,
                        )
                    };
                    let mv = list.predict(part, ref_idx);
                    assert_eq!((mv[0], mv[1]), expected, "{part:?} of {mb}");
                    found[0] += usize::from(mv != [0; 2]);

                    let (left, above) = cabac_neighbor_ref(
                        &refs[0],
                        mb,
                        width,
                        y,
                        x,
                        &slices,
                        slice,
                        &[],
                        &direct,
                        true,
                        false,
                        &[],
                    );
                    let beside = references_beside(&refs[0], &direct, &around, part);
                    // An unavailable block counts as one without a reference
                    let expected = [left, above].map(|r| r > 0);
                    assert_eq!(beside.map(|r| r > 0), expected, "{part:?} of {mb}");
                    found[1] += usize::from(expected != [false; 2]);

                    let expected = cabac_amvd(&mvds, mb, width, y, x, &slices, slice, false, &[]);
                    let sums = differences_beside(&mvds, &around, part);
                    assert_eq!(sums, expected, "{part:?} of {mb}");
                    found[2] += usize::from(sums != [0; 2]);
                }

                let mv = list.predict_skip();
                let expected = predict_mv_skip(&mvs[0], &refs[0], mb, width, &slices, slice, mbaff);
                assert_eq!((mv[0], mv[1]), expected, "skipped {mb}");
                found[3] += usize::from(mv != [0; 2]);

                let motion = spatial_direct(lists);
                let stores = [0, 1].map(|l| (&mvs[l][..], &refs[l][..]));
                let (mv0, mv1, r0, r1, _, _) =
                    derive_spatial_direct_base(stores, mb, width, &slices, slice, mbaff);
                let expected = BlockMotion {
                    refs: [r0, r1],
                    mvs: [mv0, mv1],
                };
                assert_eq!(motion, expected, "direct {mb}");
                found[4] += usize::from(motion.mvs != [[0; 2]; 2]);
                found[5] += usize::from(motion.refs.contains(&-1));
            }
        }
        // The cases above really occur
        assert!(found.into_iter().all(|n| n > 200), "{found:?}");
    }
}
