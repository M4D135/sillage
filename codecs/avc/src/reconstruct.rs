//! Residual of the coded blocks: scaling of their levels, inverse transform,
//! and sum with the prediction already in the picture (spec 8.5.9 to 8.5.14).
//!
//! 8-bit pictures use the 16-bit transforms of [`crate::simd`], exact as
//! long as no intermediate value leaves 16 bits. The sum of the magnitudes of
//! the coefficients tells: every block of a valid stream is far below the
//! limits. Beyond them, and for deeper pictures, the 32-bit transforms of
//! [`crate::residual`] take over, with the same result.

use crate::pixel::Pixel;
use crate::residual::{
    add_residual, dequant_luma_dc_i16x16, inverse_dct_4x4, inverse_dct_8x8, inverse_hadamard_4x4,
    position_category, BLOCK_INDEX_TO_OFFSET, DEQUANT_8X8_POS_CAT, LEVEL_SCALE, LEVEL_SCALE_8X8,
    RASTER_TO_ZIGZAG_4X4, RASTER_TO_ZIGZAG_8X8, ZIGZAG_4X4, ZIGZAG_4X4_FIELD, ZIGZAG_8X8,
    ZIGZAG_8X8_FIELD,
};
use crate::simd::{add_dc, add_dct4, add_dct8};
use crate::slice_context::{SliceContext, SliceParams};

/// A coded level: its scan position, its value.
pub(crate) type Level = (u32, i32);

/// Largest sum of the magnitudes of the coefficients of an 8x8 block for
/// which 16 bits are enough. A pass gives at most 1.5 times the sum of its
/// inputs, plus 2 for the bits its shifts drop, and no intermediate value is
/// larger. With the 32 that rounds the result, that is `1.5 * (sum + 32) + 16`
/// for a column after the first pass, and `2.25 * sum + 98` after both.
const MAX_SUM_8X8: u64 = (32767 - 98) * 4 / 9;
/// The same for a 4x4 block, whose passes give at most the sum of their
/// inputs, plus 1.
const MAX_SUM_4X4: u64 = 32767 - 32 - 5;

/// Places of the scan positions of the blocks of a macroblock: `N * column +
/// row`, as the transforms take whole columns.
struct Scans {
    four: [u8; 16],
    eight: [u8; 64],
}

impl Scans {
    const fn new(four: &[(usize, usize); 16], eight: &[usize; 64]) -> Self {
        let mut scans = Scans {
            four: [0; 16],
            eight: [0; 64],
        };
        let mut pos = 0;
        while pos < 64 {
            if pos < 16 {
                let (row, column) = four[pos];
                scans.four[pos] = (4 * column + row) as u8;
            }
            scans.eight[pos] = (8 * (eight[pos] % 8) + eight[pos] / 8) as u8;
            pos += 1;
        }
        scans
    }
}

/// Frame scans, then field scans.
static SCANS: [Scans; 2] = [
    Scans::new(&ZIGZAG_4X4, &ZIGZAG_8X8),
    Scans::new(&ZIGZAG_4X4_FIELD, &ZIGZAG_8X8_FIELD),
];

/// `LevelScale4x4` and `LevelScale8x8` (spec 8.5.9) for the scaling matrices
/// of a PPS: by list, by QP modulo 6, and by place in the block.
#[derive(Debug)]
pub(crate) struct ScaleTables {
    four: [[[u16; 16]; 6]; 6],
    eight: [[[u16; 64]; 6]; 2],
}

impl ScaleTables {
    pub(crate) fn new(four: &[[u8; 16]; 6], eight: &[[u8; 64]; 2]) -> Self {
        // Of the lists in zigzag order. The products fit: 29 or 58 times 255
        let four = four.map(|list| {
            LEVEL_SCALE.map(|norm| {
                core::array::from_fn(|place| {
                    let (row, column) = (place % 4, place / 4);
                    let weight = list[usize::from(RASTER_TO_ZIGZAG_4X4[4 * row + column])];
                    norm[position_category(row, column)] as u16 * u16::from(weight)
                })
            })
        });
        let eight = eight.map(|list| {
            LEVEL_SCALE_8X8.map(|norm| {
                core::array::from_fn(|place| {
                    let (row, column) = (place % 8, place / 8);
                    let weight = list[usize::from(RASTER_TO_ZIGZAG_8X8[8 * row + column])];
                    let category = DEQUANT_8X8_POS_CAT[row % 4 * 4 + column % 4];
                    norm[category] as u16 * u16::from(weight)
                })
            })
        });
        ScaleTables { four, eight }
    }

    /// Scaling of the 4x4 blocks of a frame or `field` macroblock with
    /// scaling list `list`, at `qp` (bit depth offset included).
    #[inline]
    pub(crate) fn four(&self, list: usize, qp: i32, field: bool) -> Scaling<'_, 16> {
        debug_assert!((0..64).contains(&qp));
        let qp = qp as u32;
        Scaling {
            places: &SCANS[usize::from(field)].four,
            factors: &self.four[list][(qp % 6) as usize],
            shift: qp / 6,
        }
    }

    /// The same for 8x8 blocks, with list 0 (intra) or 1 (inter).
    #[inline]
    pub(crate) fn eight(&self, list: usize, qp: i32, field: bool) -> Scaling<'_, 64> {
        debug_assert!((0..64).contains(&qp));
        let qp = qp as u32;
        Scaling {
            places: &SCANS[usize::from(field)].eight,
            factors: &self.eight[list][(qp % 6) as usize],
            shift: qp / 6,
        }
    }
}

/// What makes the coefficients of a block of `N` out of its levels.
#[derive(Clone, Copy)]
pub(crate) struct Scaling<'a, const N: usize> {
    places: &'a [u8; N],
    factors: &'a [u16; N],
    shift: u32,
}

impl<const N: usize> Scaling<'_, N> {
    /// Fraction bits of a scaled level, rounded off.
    const FRACTION: u32 = if N == 16 { 4 } else { 6 };

    /// Place of a scan position.
    #[inline(always)]
    fn place(&self, pos: usize) -> usize {
        usize::from(self.places[pos % N]) % N
    }

    /// The coefficient of a level, whatever the level.
    #[inline(always)]
    fn exact(&self, place: usize, level: i32) -> i64 {
        let scaled = (i64::from(level) * i64::from(self.factors[place])) << self.shift;
        (scaled + (1 << (Self::FRACTION - 1))) >> Self::FRACTION
    }

    /// The same in 32 bits, which a corrupt stream can exceed.
    #[inline(always)]
    fn wrapping(&self, place: usize, level: i32) -> i32 {
        let scaled = level.wrapping_mul(i32::from(self.factors[place]));
        match self.shift.checked_sub(Self::FRACTION) {
            Some(shift) => scaled.wrapping_shl(shift),
            None => {
                let drop = Self::FRACTION - self.shift;
                scaled.wrapping_add(1 << (drop - 1)) >> drop
            }
        }
    }

    /// The block in raster order, transformed in 32 bits later.
    #[inline(always)]
    fn raster(&self, skipped: usize, levels: &[Level]) -> [i32; N] {
        let side = if N == 16 { 4 } else { 8 };
        let mut block = [0; N];
        for &(pos, level) in levels {
            let place = self.place(pos as usize + skipped);
            block[place % side * side + place / side] = self.wrapping(place, level);
        }
        block
    }
}

/// The residual of a block that only has a DC, as 8-bit samples need it.
#[inline(always)]
fn flat(dc: i32) -> i16 {
    (dc.wrapping_add(32) >> 6).clamp(-255, 255) as i16
}

/// Add the residual of an 8x8 block to the samples from `first` on. `levels`
/// are its coded levels, in any order.
#[inline(never)]
pub(crate) fn add_8x8<P: Pixel>(
    plane: &mut [u8],
    first: usize,
    stride: usize,
    levels: &[Level],
    scaling: &Scaling<'_, 64>,
) {
    if P::BIT_DEPTH == 8 {
        if let &[(0, level)] = levels {
            let dc = flat(scaling.wrapping(0, level));
            return add_dc::<8, 8>(&mut plane[first..], stride, [dc; 2]);
        }
        let mut coeffs = [0; 64];
        let mut sum = 0;
        for &(pos, level) in levels {
            let place = scaling.place(pos as usize);
            let coeff = scaling.exact(place, level);
            coeffs[place] = coeff as i16;
            sum += coeff.unsigned_abs();
        }
        if sum <= MAX_SUM_8X8 {
            return add_dct8(&mut plane[first..], stride, &coeffs);
        }
    }
    let mut block = scaling.raster(0, levels);
    inverse_dct_8x8(&mut block);
    add_residual::<P>(plane, first, stride, &block, 8, (8, 8));
}

/// Scale the levels of a 4x4 block, those of the scan positions from
/// `skipped` on, into every other one of `coeffs` from `start` on. Returns the
/// sum of the magnitudes, and the union of the places.
#[inline(always)]
fn scale_4x4<const N: usize>(
    coeffs: &mut [i16; N],
    start: usize,
    skipped: usize,
    levels: &[Level],
    scaling: &Scaling<'_, 16>,
) -> (u64, usize) {
    let (mut sum, mut places) = (0, 0);
    for &(pos, level) in levels {
        let place = scaling.place(pos as usize + skipped);
        let coeff = scaling.exact(place, level);
        coeffs[(start + 2 * place) % N] = coeff as i16;
        sum += coeff.unsigned_abs();
        places |= place;
    }
    (sum, places)
}

/// The residual of a 4x4 block in 32 bits, for [`add_4x4`] and [`Quad`].
#[inline(never)]
fn add_wide_4x4<P: Pixel>(
    plane: &mut [u8],
    first: usize,
    stride: usize,
    dc: Option<i32>,
    levels: &[Level],
    scaling: &Scaling<'_, 16>,
) {
    let mut block = scaling.raster(usize::from(dc.is_some()), levels);
    if let Some(dc) = dc {
        block[0] = dc;
    }
    inverse_dct_4x4(&mut block);
    add_residual::<P>(plane, first, stride, &block, 4, (4, 4));
}

/// Add the residual of a 4x4 block to the samples from `first` on. `levels`
/// are its coded levels, in any order.
#[inline(never)]
pub(crate) fn add_4x4<P: Pixel>(
    plane: &mut [u8],
    first: usize,
    stride: usize,
    levels: &[Level],
    scaling: &Scaling<'_, 16>,
) {
    if P::BIT_DEPTH == 8 {
        let mut coeffs = [0; 32];
        let (sum, places) = scale_4x4(&mut coeffs, 0, 0, levels, scaling);
        if sum <= MAX_SUM_4X4 {
            let dst = &mut plane[first..];
            return if places == 0 {
                add_dc::<4, 4>(dst, stride, [flat(i32::from(coeffs[0])); 2])
            } else {
                add_dct4::<4>(dst, stride, &coeffs)
            };
        }
    }
    add_wide_4x4::<P>(plane, first, stride, None, levels, scaling);
}

/// The four 4x4 blocks of 8x8 samples, whose transforms are done two by two
/// once all their levels are known.
pub(crate) struct Quad {
    /// The two upper blocks, in turn, then the two lower ones
    coeffs: [i16; 64],
    /// Union of the places of the coefficients of each pair
    places: [usize; 2],
}

impl Quad {
    #[inline(always)]
    pub(crate) fn new() -> Self {
        Quad {
            coeffs: [0; 64],
            places: [0; 2],
        }
    }

    /// Take the levels of block `n`, in any order. If its DC is coded apart,
    /// `dc` is that coefficient, scaled, and the levels start after it. The
    /// samples of the four blocks start at `first`: a block too large for the
    /// 16-bit transforms is added to them at once.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    pub(crate) fn block<P: Pixel>(
        &mut self,
        n: usize,
        dc: Option<i32>,
        levels: &[Level],
        scaling: &Scaling<'_, 16>,
        plane: &mut [u8],
        first: usize,
        stride: usize,
    ) {
        let (right, low) = (n % 2, n / 2 % 2);
        if P::BIT_DEPTH == 8 {
            let start = 32 * low + right;
            let skipped = usize::from(dc.is_some());
            let (mut sum, places) = scale_4x4(&mut self.coeffs, start, skipped, levels, scaling);
            if let Some(dc) = dc {
                self.coeffs[start] = dc as i16;
                sum += u64::from(dc.unsigned_abs());
            }
            if sum <= MAX_SUM_4X4 {
                self.places[low] |= places;
                return;
            }
            for place in 0..16 {
                self.coeffs[start + 2 * place] = 0;
            }
        }
        let first = first + low * 4 * stride + right * 4;
        add_wide_4x4::<P>(plane, first, stride, dc, levels, scaling);
    }

    /// Add the residual of the blocks taken to the samples from `first` on.
    #[inline(always)]
    pub(crate) fn add_to(&self, plane: &mut [u8], first: usize, stride: usize) {
        for (low, coeffs) in self.coeffs.as_chunks::<32>().0.iter().enumerate() {
            let dc = [coeffs[0], coeffs[1]];
            if self.places[low] == 0 && dc == [0; 2] {
                continue;
            }
            let dst = &mut plane[first + low * 4 * stride..];
            if self.places[low] == 0 {
                add_dc::<8, 4>(dst, stride, dc.map(|dc| flat(i32::from(dc))));
            } else {
                add_dct4::<8>(dst, stride, coeffs);
            }
        }
    }
}

impl<P: Pixel> SliceContext<'_, P> {
    /// First sample, in the luma plane, of the 4x4 block `blk` of the
    /// current MB.
    #[inline(always)]
    pub(crate) fn luma_block(&self, mb_x: usize, blk: usize) -> usize {
        let (row, column) = BLOCK_INDEX_TO_OFFSET[blk];
        self.ly_offset + row * self.ly_stride + mb_x + column
    }

    /// DCs of the 4x4 blocks of an Intra_16x16 MB, by block, from their
    /// coded levels (spec 8.5.10). `qp` includes the bit depth offset.
    pub(crate) fn luma_dcs(levels: &[Level], qp: i32, field: bool, sp: &SliceParams) -> [i32; 16] {
        let mut dcs = [0; 16];
        for &(pos, level) in levels {
            let place = usize::from(SCANS[usize::from(field)].four[pos as usize % 16]);
            dcs[place % 4 * 4 + place / 4] = level;
        }
        inverse_hadamard_4x4(&mut dcs);
        dequant_luma_dc_i16x16(&mut dcs, qp, sp.scaling_list_4x4[0][0]);
        BLOCK_INDEX_TO_OFFSET.map(|(row, column)| dcs[row + column / 4])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::residual::{dequant_4x4_full, dequant_8x8};
    use alloc::vec::Vec;

    /// xorshift64
    fn random(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    /// Up to `room` levels: small, large, or beyond any valid stream.
    fn levels(seed: &mut u64, room: usize) -> Vec<Level> {
        let kind = random(seed) % 8;
        let count = match kind {
            0 => 1,
            1 | 2 => 1 + random(seed) as usize % room.min(4),
            _ => 1 + random(seed) as usize % room,
        };
        let mut free: Vec<u32> = (0..room as u32).collect();
        let bits = match random(seed) % 8 {
            0 => 31,
            1 => 16,
            2 | 3 => 10,
            _ => 3,
        };
        (0..count)
            .map(|_| {
                // Half the time the lowest frequency left
                let at = random(seed) as usize % (2 * free.len());
                let pos = free.remove(if at < free.len() { at } else { 0 });
                let level = (random(seed) as i32 >> (31 - bits)).max(-(i32::MAX));
                (pos, if level == 0 { 1 } else { level })
            })
            .collect()
    }

    fn lists<const N: usize, const L: usize>(seed: &mut u64) -> [[u8; N]; L] {
        if random(seed).is_multiple_of(2) {
            return [[16; N]; L];
        }
        [(); L].map(|_| [(); N].map(|_| (random(seed) as u8).max(1)))
    }

    fn plane<P: Pixel>(seed: &mut u64, samples: usize) -> Vec<u8> {
        let mut plane = alloc::vec![0; samples * P::BYTES];
        for i in 0..samples {
            let v = random(seed) as i32 & ((1 << P::BIT_DEPTH) - 1);
            P::store(&mut plane, i, P::clip(v));
        }
        plane
    }

    /// Every block against the transforms that handle all the coefficients
    /// in 32 bits, from the raster scans of the spec.
    fn blocks_match<P: Pixel>() {
        let mut seed = 0xDEAD_BEEF_CAFE;
        for i in 0..20000 {
            let (four, eight) = (lists(&mut seed), lists(&mut seed));
            let scales = ScaleTables::new(&four, &eight);
            let qp = (random(&mut seed) % 64) as i32;
            let field = random(&mut seed).is_multiple_of(2);
            let list = random(&mut seed) as usize;
            let stride = 8 + i % 7;
            let first = i % 11;
            let before = plane::<P>(&mut seed, first + 7 * stride + 8);

            let coded = levels(&mut seed, 64);
            let scan = if field {
                &ZIGZAG_8X8_FIELD
            } else {
                &ZIGZAG_8X8
            };
            let mut block = [0; 64];
            for &(pos, level) in &coded {
                block[scan[pos as usize]] = level;
            }
            dequant_8x8(&mut block, qp, &eight[list % 2]);
            inverse_dct_8x8(&mut block);
            let mut expected = before.clone();
            add_residual::<P>(&mut expected, first, stride, &block, 8, (8, 8));
            let mut got = before.clone();
            let scaling = scales.eight(list % 2, qp, field);
            add_8x8::<P>(&mut got, first, stride, &coded, &scaling);
            assert_eq!(got, expected, "8x8, QP {qp}, {coded:?}");

            // Four 4x4 blocks, some without levels, some with their DC apart
            let scan = if field {
                &ZIGZAG_4X4_FIELD
            } else {
                &ZIGZAG_4X4
            };
            let scaling = scales.four(list % 6, qp, field);
            let mut expected = before.clone();
            let mut got = before.clone();
            let mut quad = Quad::new();
            for n in 0..4 {
                let kind = random(&mut seed);
                let dc = kind
                    .is_multiple_of(3)
                    .then(|| random(&mut seed) as i32 >> (kind >> 8 & 31));
                let skipped = usize::from(dc.is_some());
                let coded = if kind.is_multiple_of(4) {
                    Vec::new()
                } else {
                    levels(&mut seed, 16 - skipped)
                };
                let mut block = [0; 16];
                for &(pos, level) in &coded {
                    let (row, column) = scan[pos as usize + skipped];
                    block[4 * row + column] = level;
                }
                dequant_4x4_full(&mut block, qp, &four[list % 6]);
                if let Some(dc) = dc {
                    block[0] = dc;
                }
                inverse_dct_4x4(&mut block);
                let at = first + n / 2 * 4 * stride + n % 2 * 4;
                add_residual::<P>(&mut expected, at, stride, &block, 4, (4, 4));
                quad.block::<P>(n, dc, &coded, &scaling, &mut got, first, stride);
                if dc.is_none() && !coded.is_empty() {
                    let mut expected = before.clone();
                    add_residual::<P>(&mut expected, at, stride, &block, 4, (4, 4));
                    let mut got = before.clone();
                    add_4x4::<P>(&mut got, at, stride, &coded, &scaling);
                    assert_eq!(got, expected, "4x4, QP {qp}, {coded:?}");
                }
            }
            quad.add_to(&mut got, first, stride);
            assert_eq!(got, expected, "four 4x4, QP {qp}");
        }
    }

    #[test]
    fn blocks_match_the_dense_transforms() {
        blocks_match::<u8>();
    }

    #[test]
    fn deeper_blocks_match_the_dense_transforms() {
        blocks_match::<u16>();
    }
}
