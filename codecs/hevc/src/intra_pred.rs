//! HEVC intra prediction (spec 8.4.4).
//!
//! Phase 2c-5 scope: reference sample derivation/substitution + PLANAR (mode
//! 0) + DC (mode 1) prediction. Mirrors FFmpeg `pred_template.c`'s
//! `intra_pred`, `pred_planar`, and `pred_dc` for the simplified case our
//! fixture exercises (no neighbors → reference samples filled with the
//! default value, no constrained_intra_pred). Angular modes (2..34) and
//! reference sample smoothing for non-trivial neighbor configurations are
//! deferred until later phases need them.
//!
//! Layout convention: `top` and `left` are slices of length `2 * size + 1`,
//! where index 0 corresponds to the corner sample `p[-1][-1]` (top-left) and
//! indices 1..=size cover the immediate neighbors. The "extended" right and
//! bottom samples occupy indices size+1..=2*size.
//!
//! The decoder's kernels work on whole rows of a fixed width, 8-bit samples
//! in 16-bit lanes, which LLVM vectorises. The per-sample forms they come
//! from (`*_scalar`) are kept in test builds as their reference.

#[cfg(target_arch = "x86_64")]
use std::any::TypeId;
use std::ops::{Index, Range};

use crate::pixel::Pixel;
use crate::shared::Rows;

/// Default reference sample value when nothing is available
/// (`1 << (BitDepth - 1)` per HEVC spec 8.4.4.2.2).
pub fn default_ref_sample(bit_depth: u8) -> u8 {
    1u8 << (bit_depth - 1)
}

/// Reference sample availability flags for a TU. For our Phase 2c-5 fixture
/// (single CTU, no neighbors), all of these are `false`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReferenceAvailability {
    pub up_left: bool,
    pub up: bool,
    pub up_right: bool,
    pub left: bool,
    pub bottom_left: bool,
}

/// Reference samples per side for the largest intra block (32x32): the
/// corner plus 2 * 32 samples. Fixed-size, so building references for a
/// transform block does not allocate; only the first `2 * size + 1`
/// entries are meaningful.
pub const MAX_REF_LEN: usize = 2 * 32 + 1;
/// A `top` or `left` reference array (see `MAX_REF_LEN`).
pub type RefSamples<P> = [P; MAX_REF_LEN];
/// Extended reference row of angular prediction: `3 * size + 4` at 32x32.
const ANGULAR_REF_LEN: usize = 3 * 32 + 4;

/// Prediction angles (spec table 8-5), indexed by `mode - 2`.
static INTRA_PRED_ANGLE: [i32; 33] = [
    32, 26, 21, 17, 13, 9, 5, 2, 0, -2, -5, -9, -13, -17, -21, -26, -32, -26, -21, -17, -13, -9,
    -5, -2, 0, 2, 5, 9, 13, 17, 21, 26, 32,
];
/// Inverse angles (spec table 8-6) of the modes with a negative angle, 11 to
/// 25, indexed by `mode - 11`.
static INV_ANGLE: [i32; 15] = [
    -4096, -1638, -910, -630, -482, -390, -315, -256, -315, -390, -482, -630, -910, -1638, -4096,
];
/// The columns of a block, as 16-bit lanes.
static COLUMNS: [i16; 32] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31,
];

/// A sample from a value computed in a 16-bit lane, for 8-bit samples only.
/// Clipping before widening lets the whole computation stay in such lanes.
#[inline(always)]
fn sample_from_i16<P: Pixel>(v: i16) -> P {
    P::from_i32_clamped(v.clamp(0, 255) as i32, 8)
}

/// Build the `top` and `left` reference sample arrays for a TU at `(x0, y0)`
/// of size `size = 1 << log2_size`. Returns `(top, left)` each of length
/// `2 * size + 1`, where index 0 is the corner.
///
/// `plane` is the picture plane (luma or chroma) the TU lives in, indexed
/// in raster order with row stride `stride`. `pic_w` / `pic_h` are the
/// dimensions of `plane`.
///
/// `avail` reflects which directional neighbors have been **decoded already**
/// (per spec 8.4.4.2.2). For each unavailable group, the substitution rule
/// fills it from the nearest available sample.
///
/// `intra_only` masks single samples of `top` and `left` as unavailable
/// (constrained_intra_pred).
#[allow(clippy::too_many_arguments)]
pub fn build_reference_samples<P, S>(
    plane: &S,
    stride: usize,
    pic_w: usize,
    pic_h: usize,
    x0: usize,
    y0: usize,
    log2_size: u8,
    bit_depth: u8,
    avail: ReferenceAvailability,
    intra_only: Option<(&[bool], &[bool])>,
) -> (RefSamples<P>, RefSamples<P>)
where
    P: Pixel,
    S: Index<usize, Output = P> + Index<Range<usize>, Output = [P]> + ?Sized,
{
    let (pic, at) = ((pic_w, pic_h), (x0, y0));
    match (log2_size, intra_only) {
        (2, None) => reference_groups::<P, S, 4>(plane, stride, pic, at, bit_depth, avail),
        (3, None) => reference_groups::<P, S, 8>(plane, stride, pic, at, bit_depth, avail),
        (4, None) => reference_groups::<P, S, 16>(plane, stride, pic, at, bit_depth, avail),
        (5, None) => reference_groups::<P, S, 32>(plane, stride, pic, at, bit_depth, avail),
        _ => reference_samples_per_sample(
            plane, stride, pic_w, pic_h, x0, y0, log2_size, bit_depth, avail, intra_only,
        ),
    }
}

/// `build_reference_samples` for an `N x N` block without masks. Samples are
/// then available by group (the corner, the left and top neighbours, and
/// the part of each extension inside the picture), so the substitution of
/// spec 8.4.4.2.2 comes down to filling the missing groups.
///
/// Only available samples of the plane are read, the top ones as one range
/// per group: a group lies within one CTB, as a wavefront worker needs.
fn reference_groups<P, S, const N: usize>(
    plane: &S,
    stride: usize,
    (pic_w, pic_h): (usize, usize),
    (x0, y0): (usize, usize),
    bit_depth: u8,
    avail: ReferenceAvailability,
) -> (RefSamples<P>, RefSamples<P>)
where
    P: Pixel,
    S: Index<usize, Output = P> + Index<Range<usize>, Output = [P]> + ?Sized,
{
    let corner = avail.up_left && x0 > 0 && y0 > 0;
    let above = avail.up && y0 > 0;
    let beside = avail.left && x0 > 0;
    // Available samples of the top-right and bottom-left extensions.
    let right = if avail.up_right && y0 > 0 {
        pic_w.saturating_sub(x0 + N).min(N)
    } else {
        0
    };
    let below = if avail.bottom_left && x0 > 0 {
        pic_h.saturating_sub(y0 + N).min(N)
    } else {
        0
    };

    // The spec goes up the left side, from the end of its extension to the
    // corner, then along the top. An unavailable sample repeats the one
    // before it; those before the first available sample take its value.
    let at = |x: usize, y: usize| plane[y * stride + x];
    let first = if below > 0 {
        at(x0 - 1, y0 + N + below - 1)
    } else if beside {
        at(x0 - 1, y0 + N - 1)
    } else if corner {
        at(x0 - 1, y0 - 1)
    } else if above {
        at(x0, y0 - 1)
    } else if right > 0 {
        at(x0 + N, y0 - 1)
    } else {
        let middle = P::from_i32_clamped(crate::pixel::default_ref_sample(bit_depth), bit_depth);
        return ([middle; MAX_REF_LEN], [middle; MAX_REF_LEN]);
    };

    let mut left = [P::zero(); MAX_REF_LEN];
    left[N + 1..2 * N + 1].fill(first);
    for (y, v) in left[N + 1..N + 1 + below].iter_mut().enumerate() {
        *v = at(x0 - 1, y0 + N + y);
    }
    if beside {
        for (y, v) in left[1..N + 1].iter_mut().enumerate() {
            *v = at(x0 - 1, y0 + y);
        }
    } else {
        let previous = left[N + 1];
        left[1..N + 1].fill(previous);
    }
    if corner {
        left[0] = at(x0 - 1, y0 - 1);
    } else {
        left[0] = left[1];
    }

    let mut top = [P::zero(); MAX_REF_LEN];
    top[0] = left[0];
    if above {
        let start = (y0 - 1) * stride + x0;
        top[1..N + 1].copy_from_slice(&plane[start..start + N]);
    } else {
        top[1..N + 1].fill(left[0]);
    }
    if right == N {
        let start = (y0 - 1) * stride + x0 + N;
        top[N + 1..2 * N + 1].copy_from_slice(&plane[start..start + N]);
    } else {
        // Missing, or cut by the right edge of the picture.
        let last = if right > 0 {
            at(x0 + N + right - 1, y0 - 1)
        } else {
            top[N]
        };
        top[N + 1..2 * N + 1].fill(last);
        for (x, v) in top[N + 1..N + 1 + right].iter_mut().enumerate() {
            *v = at(x0 + N + x, y0 - 1);
        }
    }
    (top, left)
}

/// `build_reference_samples` sample by sample, as the spec describes it:
/// needed when constrained_intra_pred masks single samples, and the
/// reference of `reference_groups` in tests.
#[allow(clippy::too_many_arguments)]
fn reference_samples_per_sample<P: Pixel, S: Index<usize, Output = P> + ?Sized>(
    plane: &S,
    stride: usize,
    pic_w: usize,
    pic_h: usize,
    x0: usize,
    y0: usize,
    log2_size: u8,
    bit_depth: u8,
    avail: ReferenceAvailability,
    intra_only: Option<(&[bool], &[bool])>,
) -> (RefSamples<P>, RefSamples<P>) {
    let size = 1usize << log2_size;
    let mut top = [P::zero(); MAX_REF_LEN];
    let mut left = [P::zero(); MAX_REF_LEN];

    // Track per-sample availability so we can substitute the unavailable
    // ones afterwards. `top_avail[i]` covers `top[i]` (i = 0 is the corner).
    let mut top_avail = [false; MAX_REF_LEN];
    let mut left_avail = [false; MAX_REF_LEN];

    // Corner (p[-1][-1]).
    if avail.up_left && x0 > 0 && y0 > 0 {
        let v = plane[(y0 - 1) * stride + (x0 - 1)];
        top[0] = v;
        left[0] = v;
        top_avail[0] = true;
        left_avail[0] = true;
    }

    // Top row (p[0..size-1][-1]).
    if avail.up && y0 > 0 {
        for i in 0..size {
            top[1 + i] = plane[(y0 - 1) * stride + (x0 + i)];
            top_avail[1 + i] = true;
        }
    }

    // Top-right extension (p[size..2*size-1][-1]).
    if avail.up_right && y0 > 0 {
        let avail_x = pic_w.saturating_sub(x0 + size);
        let count = avail_x.min(size);
        for i in 0..count {
            top[1 + size + i] = plane[(y0 - 1) * stride + (x0 + size + i)];
            top_avail[1 + size + i] = true;
        }
    }

    // Left column (p[-1][0..size-1]).
    if avail.left && x0 > 0 {
        for i in 0..size {
            left[1 + i] = plane[(y0 + i) * stride + (x0 - 1)];
            left_avail[1 + i] = true;
        }
    }

    // Bottom-left extension (p[-1][size..2*size-1]).
    if avail.bottom_left && x0 > 0 {
        let avail_y = pic_h.saturating_sub(y0 + size);
        let count = avail_y.min(size);
        for i in 0..count {
            left[1 + size + i] = plane[(y0 + size + i) * stride + (x0 - 1)];
            left_avail[1 + size + i] = true;
        }
    }

    // constrained_intra_pred: samples of non-intra blocks are unavailable.
    if let Some((top_intra, left_intra)) = intra_only {
        for (a, &ok) in top_avail.iter_mut().zip(top_intra) {
            *a &= ok;
        }
        for (a, &ok) in left_avail.iter_mut().zip(left_intra) {
            *a &= ok;
        }
    }

    // ---- Substitution per spec 8.4.4.2.2 ----
    // If everything is unavailable, fill with the default value.
    let any_top_avail = top_avail.iter().any(|&a| a);
    let any_left_avail = left_avail.iter().any(|&a| a);
    if !any_top_avail && !any_left_avail {
        let fill = P::from_i32_clamped(crate::pixel::default_ref_sample(bit_depth), bit_depth);
        for v in top.iter_mut() {
            *v = fill;
        }
        for v in left.iter_mut() {
            *v = fill;
        }
        return (top, left);
    }

    // Concatenate top and left into a single 4*size+1 array, scan from the
    // bottom-left corner upward to find the first available sample, then
    // fill leftward (along the left column upward) and rightward (along the
    // top row) using the nearest available value. This matches the spec's
    // unified substitution loop.
    //
    // Index layout in the unified array:
    //   [0..2*size]       = left[2*size..0]  (bottom-left to top-left, reversed)
    //   [2*size]          = corner
    //   [2*size+1..4*size+1] = top[1..2*size+1]
    let total = 4 * size + 1;
    let mut ref_array = [P::zero(); 2 * MAX_REF_LEN - 1];
    let mut ref_avail = [false; 2 * MAX_REF_LEN - 1];
    // left, reversed: index 0 = left[2*size], index 2*size-1 = left[1]
    for i in 0..2 * size {
        ref_array[i] = left[2 * size - i];
        ref_avail[i] = left_avail[2 * size - i];
    }
    // corner
    ref_array[2 * size] = top[0];
    ref_avail[2 * size] = top_avail[0];
    // top: index 2*size+1..4*size+1 = top[1..2*size+1]
    for i in 0..2 * size {
        ref_array[2 * size + 1 + i] = top[1 + i];
        ref_avail[2 * size + 1 + i] = top_avail[1 + i];
    }

    // Find the first available sample (lowest index).
    let first = ref_avail.iter().position(|&a| a).unwrap();
    let first_val = ref_array[first];
    // Fill everything before `first` with first_val.
    for v in ref_array.iter_mut().take(first) {
        *v = first_val;
    }
    for a in ref_avail.iter_mut().take(first) {
        *a = true;
    }
    // Fill forward: any unavailable sample takes the value of the previous one.
    for i in (first + 1)..total {
        if !ref_avail[i] {
            ref_array[i] = ref_array[i - 1];
            ref_avail[i] = true;
        }
    }

    // Unpack back into top/left.
    for i in 0..2 * size {
        left[2 * size - i] = ref_array[i];
    }
    top[0] = ref_array[2 * size];
    left[0] = ref_array[2 * size];
    for i in 0..2 * size {
        top[1 + i] = ref_array[2 * size + 1 + i];
    }

    (top, left)
}

/// PLANAR intra prediction (spec 8.4.4.2.5 / FFmpeg `pred_planar`).
///
/// `top` is indexed `[0..=2*size]` with `top[0] = p[-1][-1]` (corner) and
/// `top[i+1] = p[i][-1]` for `i = 0..2*size-1`. Same for `left` along the
/// vertical axis.
///
/// `dst` is the destination buffer of `size * size` samples in row-major
/// order with row stride `dst_stride`.
pub fn predict_planar<P: Pixel>(
    dst: &mut [P],
    dst_stride: usize,
    top: &[P],
    left: &[P],
    log2_size: u8,
    bit_depth: u8,
) {
    let size = 1usize << log2_size;
    let shift = log2_size as u32 + 1;
    let n = size as i32;
    let above = &top[1..size + 1];
    let columns = &COLUMNS[..size];
    let (right, below) = (top[size + 1].to_i32(), left[size + 1].to_i32());
    for (y, l) in left[1..size + 1].iter().enumerate() {
        let (y1, l) = (y as i32 + 1, l.to_i32());
        // The sum of spec eq. 8-41, `(n - 1 - x) * l + (x + 1) * right
        // + (n - y1) * above[x] + y1 * below + n`, is `base + x * step
        // + weight * above[x]`.
        let base = (n - 1) * l + right + y1 * below + n;
        let step = right - l;
        let weight = n - y1;
        let row = &mut dst[y * dst_stride..][..size];
        if P::BITS == 8 {
            // Every partial sum lies in 0..=2 * 32 * 255 + 32.
            let (base, step, weight) = (base as i16, step as i16, weight as i16);
            for ((o, t), &x) in row.iter_mut().zip(above).zip(columns) {
                *o = sample_from_i16((base + x * step + weight * t.to_i32() as i16) >> shift);
            }
        } else {
            for ((o, t), &x) in row.iter_mut().zip(above).zip(columns) {
                let v = base + x as i32 * step + weight * t.to_i32();
                *o = P::from_i32_clamped(v >> shift, bit_depth);
            }
        }
    }
}

/// `predict_planar` sample by sample, as the spec writes it.
#[cfg(test)]
fn planar_scalar<P: Pixel>(
    dst: &mut [P],
    dst_stride: usize,
    top: &[P],
    left: &[P],
    log2_size: u8,
    bit_depth: u8,
) {
    let size = 1usize << log2_size;
    let top_p = &top[1..];
    let left_p = &left[1..];

    let shift = log2_size as u32 + 1;
    for y in 0..size {
        for x in 0..size {
            let pred = (size - 1 - x) as i32 * left_p[y].to_i32()
                + (x + 1) as i32 * top_p[size].to_i32()
                + (size - 1 - y) as i32 * top_p[x].to_i32()
                + (y + 1) as i32 * left_p[size].to_i32()
                + size as i32;
            dst[y * dst_stride + x] = P::from_i32_clamped(pred >> shift, bit_depth);
        }
    }
}

/// DC intra prediction (spec 8.4.4.2.4 / FFmpeg `pred_dc`).
///
/// `apply_luma_filter` is true for luma TUs with `size < 32`, in which case
/// the top row, left column, and top-left corner get a simple smoothing
/// filter applied (spec eq. 8-23).
pub fn predict_dc<P: Pixel>(
    dst: &mut [P],
    dst_stride: usize,
    top: &[P],
    left: &[P],
    log2_size: u8,
    apply_luma_filter: bool,
    bit_depth: u8,
) {
    let size = 1usize << log2_size;
    let (above, beside) = (&top[1..size + 1], &left[1..size + 1]);
    let sum: i32 = above
        .iter()
        .zip(beside)
        .map(|(t, l)| t.to_i32() + l.to_i32())
        .sum();
    let dc_val = (sum + size as i32) >> (log2_size as u32 + 1);
    let dc = P::from_i32_clamped(dc_val, bit_depth);
    match log2_size {
        2 => fill_block::<P, 4>(dst, dst_stride, dc),
        3 => fill_block::<P, 8>(dst, dst_stride, dc),
        4 => fill_block::<P, 16>(dst, dst_stride, dc),
        5 => fill_block::<P, 32>(dst, dst_stride, dc),
        _ => unreachable!("transform blocks are 4x4 to 32x32"),
    }

    if apply_luma_filter && size < 32 {
        // Top row and left column: (sample + 3*dc + 2) >> 2.
        let smooth = |v: P| P::from_i32_clamped((v.to_i32() + 3 * dc_val + 2) >> 2, bit_depth);
        for (o, &t) in dst[..size].iter_mut().zip(above) {
            *o = smooth(t);
        }
        for (y, &l) in beside.iter().enumerate() {
            dst[y * dst_stride] = smooth(l);
        }
        // The corner touches both sides: (left[0] + 2*dc + top[0] + 2) >> 2.
        let corner = above[0].to_i32() + beside[0].to_i32() + 2 * dc_val + 2;
        dst[0] = P::from_i32_clamped(corner >> 2, bit_depth);
    }
}

/// Set an `N x N` block to `value`.
#[inline(always)]
fn fill_block<P: Pixel, const N: usize>(dst: &mut [P], dst_stride: usize, value: P) {
    for y in 0..N {
        dst[y * dst_stride..][..N].fill(value);
    }
}

/// `predict_dc` sample by sample.
#[cfg(test)]
fn dc_scalar<P: Pixel>(
    dst: &mut [P],
    dst_stride: usize,
    top: &[P],
    left: &[P],
    log2_size: u8,
    apply_luma_filter: bool,
    bit_depth: u8,
) {
    let size = 1usize << log2_size;
    let top_p = &top[1..];
    let left_p = &left[1..];
    let mut dc_sum: i32 = size as i32;
    for i in 0..size {
        dc_sum += left_p[i].to_i32() + top_p[i].to_i32();
    }
    let dc_val = dc_sum >> (log2_size as u32 + 1);
    let dc = P::from_i32_clamped(dc_val, bit_depth);

    for y in 0..size {
        for x in 0..size {
            dst[y * dst_stride + x] = dc;
        }
    }

    if apply_luma_filter && size < 32 {
        // Top-left corner: (left[0] + 2*dc + top[0] + 2) >> 2
        dst[0] = P::from_i32_clamped(
            ((left_p[0].to_i32()) + 2 * dc_val + (top_p[0].to_i32()) + 2) >> 2,
            bit_depth,
        );
        // Top row x = 1..size: (top[x] + 3*dc + 2) >> 2
        for x in 1..size {
            dst[x] = P::from_i32_clamped(((top_p[x].to_i32()) + 3 * dc_val + 2) >> 2, bit_depth);
        }
        // Left column y = 1..size: (left[y] + 3*dc + 2) >> 2
        for y in 1..size {
            dst[y * dst_stride] =
                P::from_i32_clamped(((left_p[y].to_i32()) + 3 * dc_val + 2) >> 2, bit_depth);
        }
    }
}

/// Angular intra prediction (modes 2..34) (spec 8.4.4.2.6 / FFmpeg
/// `pred_angular`).
///
/// `top` / `left` use the same layout as `predict_planar`: index 0 = corner
/// sample p[-1][-1], indices 1..=2*size = neighbors / extensions.
///
/// `c_idx` is 0 for luma (needed for the boundary smoothing of pure
/// horizontal/vertical modes).
#[allow(clippy::too_many_arguments)]
pub fn predict_angular<P: Pixel>(
    dst: &mut [P],
    dst_stride: usize,
    top: &[P],
    left: &[P],
    log2_size: u8,
    mode: u8,
    c_idx: u8,
    bit_depth: u8,
) {
    debug_assert!((2..=34).contains(&mode));
    match log2_size {
        2 => angular::<P, 4>(dst, dst_stride, top, left, mode, c_idx, bit_depth),
        3 => angular::<P, 8>(dst, dst_stride, top, left, mode, c_idx, bit_depth),
        4 => angular::<P, 16>(dst, dst_stride, top, left, mode, c_idx, bit_depth),
        5 => angular::<P, 32>(dst, dst_stride, top, left, mode, c_idx, bit_depth),
        _ => unreachable!("transform blocks are 4x4 to 32x32"),
    }
}

/// `predict_angular` for one block size. Modes from 18 on predict each row
/// from the top reference. The others predict each column from the left one
/// in the same way, so their lines are transposed at the end.
fn angular<P: Pixel, const N: usize>(
    dst: &mut [P],
    dst_stride: usize,
    top: &[P],
    left: &[P],
    mode: u8,
    c_idx: u8,
    bit_depth: u8,
) {
    let angle = INTRA_PRED_ANGLE[(mode - 2) as usize];
    let by_rows = mode >= 18;
    let (main, side) = if by_rows { (top, left) } else { (left, top) };
    let corner = top[0];

    // `reference[N + k]` is `ref[k]` of the spec, for `k` in `-N..=2 * N`.
    let mut reference = [P::zero(); ANGULAR_REF_LEN];
    reference[N] = corner;
    reference[N + 1..3 * N + 1].copy_from_slice(&main[1..2 * N + 1]);
    let last = (N as i32 * angle) >> 5;
    if last < -1 {
        // A negative angle: samples of the other side, projected.
        let inverse = INV_ANGLE[(mode - 11) as usize];
        for k in last..0 {
            reference[(N as i32 + k) as usize] = side[((k * inverse + 128) >> 8) as usize];
        }
    }

    // Pure vertical and horizontal luma predictions smooth their first
    // column, respectively row.
    let smooth_edge = c_idx == 0 && N < 32;
    if by_rows {
        for y in 0..N {
            let row = angular_line::<P, N>(&reference, angle, y, bit_depth);
            dst[y * dst_stride..][..N].copy_from_slice(&row);
        }
        if mode == 26 && smooth_edge {
            for (y, l) in left[1..N + 1].iter().enumerate() {
                let v = top[1].to_i32() + ((l.to_i32() - corner.to_i32()) >> 1);
                dst[y * dst_stride] = P::from_i32_clamped(v, bit_depth);
            }
        }
    } else if mode == 10 {
        for (y, &l) in left[1..N + 1].iter().enumerate() {
            dst[y * dst_stride..][..N].fill(l);
        }
        if smooth_edge {
            for (o, t) in dst[..N].iter_mut().zip(&top[1..N + 1]) {
                let v = left[1].to_i32() + ((t.to_i32() - corner.to_i32()) >> 1);
                *o = P::from_i32_clamped(v, bit_depth);
            }
        }
    } else {
        let mut columns = [[P::zero(); N]; N];
        for (x, column) in columns.iter_mut().enumerate() {
            *column = angular_line::<P, N>(&reference, angle, x, bit_depth);
        }
        for y in 0..N {
            for (o, column) in dst[y * dst_stride..][..N].iter_mut().zip(&columns) {
                *o = column[y];
            }
        }
    }
}

/// Line `i` of an angular prediction (a row or a column, see `angular`).
#[inline(always)]
fn angular_line<P: Pixel, const N: usize>(
    reference: &[P; ANGULAR_REF_LEN],
    angle: i32,
    i: usize,
    bit_depth: u8,
) -> [P; N] {
    let position = (i as i32 + 1) * angle;
    let start = (N as i32 + (position >> 5) + 1) as usize;
    let fraction = position & 31;
    let near = &reference[start..start + N];
    let mut line = [P::zero(); N];
    if fraction == 0 {
        line.copy_from_slice(near);
        return line;
    }
    let far = &reference[start + 1..start + 1 + N];
    if P::BITS == 8 {
        // At most 32 * 255 + 16.
        let (w0, w1) = ((32 - fraction) as i16, fraction as i16);
        for ((o, a), b) in line.iter_mut().zip(near).zip(far) {
            let v = w0 * a.to_i32() as i16 + w1 * b.to_i32() as i16;
            *o = sample_from_i16((v + 16) >> 5);
        }
    } else {
        for ((o, a), b) in line.iter_mut().zip(near).zip(far) {
            let v = (32 - fraction) * a.to_i32() + fraction * b.to_i32();
            *o = P::from_i32_clamped((v + 16) >> 5, bit_depth);
        }
    }
    line
}

/// `predict_angular` sample by sample.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn angular_scalar<P: Pixel>(
    dst: &mut [P],
    dst_stride: usize,
    top: &[P],
    left: &[P],
    log2_size: u8,
    mode: u8,
    c_idx: u8,
    bit_depth: u8,
) {
    debug_assert!((2..=34).contains(&mode));

    let size = 1usize << log2_size;

    // Angle tables — indexed by (mode - 2).
    static INTRA_PRED_ANGLE: [i32; 33] = [
        32, 26, 21, 17, 13, 9, 5, 2, 0, -2, -5, -9, -13, -17, -21, -26, -32, -26, -21, -17, -13,
        -9, -5, -2, 0, 2, 5, 9, 13, 17, 21, 26, 32,
    ];
    // Inverse angle table — indexed by (mode - 11) for modes 11..25 (the 15
    // modes with negative angles).
    static INV_ANGLE: [i32; 15] = [
        -4096, -1638, -910, -630, -482, -390, -315, -256, -315, -390, -482, -630, -910, -1638,
        -4096,
    ];

    let angle = INTRA_PRED_ANGLE[(mode - 2) as usize];
    let last = ((size as i32) * angle) >> 5;

    let top_p = &top[1..];
    let left_p = &left[1..];
    let corner = top[0];

    if mode >= 18 {
        // ---- Horizontal-like: iterate y (rows), index into top ref ----
        let mut ref_buf = [P::zero(); ANGULAR_REF_LEN];
        let ref_origin = size;

        ref_buf[ref_origin] = corner;
        for i in 0..2 * size {
            ref_buf[ref_origin + 1 + i] = top_p[i];
        }

        if angle < 0 && last < -1 {
            for x in last..=-1 {
                let left_idx = -1 + ((x * INV_ANGLE[(mode - 11) as usize] + 128) >> 8);
                ref_buf[(ref_origin as i32 + x) as usize] = left_p[left_idx as usize];
            }
        }

        for y in 0..size {
            let idx = (((y + 1) as i32) * angle) >> 5;
            let fact = (((y + 1) as i32) * angle) & 31;
            if fact != 0 {
                for x in 0..size {
                    let ri = (ref_origin as i32 + x as i32 + idx + 1) as usize;
                    dst[y * dst_stride + x] = P::from_i32_clamped(
                        ((32 - fact) * ref_buf[ri].to_i32() + fact * ref_buf[ri + 1].to_i32() + 16)
                            >> 5,
                        bit_depth,
                    );
                }
            } else {
                for x in 0..size {
                    let ri = (ref_origin as i32 + x as i32 + idx + 1) as usize;
                    dst[y * dst_stride + x] = ref_buf[ri];
                }
            }
        }

        // Mode 26 (pure vertical) luma boundary filter.
        if mode == 26 && c_idx == 0 && size < 32 {
            for y in 0..size {
                let val = top_p[0].to_i32() + ((left_p[y].to_i32() - corner.to_i32()) >> 1);
                dst[y * dst_stride] = P::from_i32_clamped(val, bit_depth);
            }
        }
    } else {
        // ---- Vertical-like (modes 2..17): iterate x (cols), index into left ref ----
        let mut ref_buf = [P::zero(); ANGULAR_REF_LEN];
        let ref_origin = size;

        ref_buf[ref_origin] = corner;
        for i in 0..2 * size {
            ref_buf[ref_origin + 1 + i] = left_p[i];
        }

        if angle < 0 && last < -1 {
            for x in last..=-1 {
                let top_idx = -1 + ((x * INV_ANGLE[(mode - 11) as usize] + 128) >> 8);
                ref_buf[(ref_origin as i32 + x) as usize] = top_p[top_idx as usize];
            }
        }

        for x in 0..size {
            let idx = (((x + 1) as i32) * angle) >> 5;
            let fact = (((x + 1) as i32) * angle) & 31;
            if fact != 0 {
                for y in 0..size {
                    let ri = (ref_origin as i32 + y as i32 + idx + 1) as usize;
                    dst[y * dst_stride + x] = P::from_i32_clamped(
                        ((32 - fact) * ref_buf[ri].to_i32() + fact * ref_buf[ri + 1].to_i32() + 16)
                            >> 5,
                        bit_depth,
                    );
                }
            } else {
                for y in 0..size {
                    let ri = (ref_origin as i32 + y as i32 + idx + 1) as usize;
                    dst[y * dst_stride + x] = ref_buf[ri];
                }
            }
        }

        // Mode 10 (pure horizontal) luma boundary filter.
        if mode == 10 && c_idx == 0 && size < 32 {
            for x in 0..size {
                let val = left_p[0].to_i32() + ((top_p[x].to_i32() - corner.to_i32()) >> 1);
                dst[x] = P::from_i32_clamped(val, bit_depth);
            }
        }
    }
}

/// Reference sample filtering for angular modes (spec 8.4.4.2.3 /
/// FFmpeg `intra_pred` lines 291-329).
///
/// Applies the [1,2,1]/4 smoothing filter (or strong intra smoothing for
/// 32x32 luma) to `top` and `left` **in place** when the mode / size /
/// distance criteria are met. Must be called BEFORE the prediction function
/// for modes 2..34. Not needed for PLANAR (mode 0) or DC (mode 1).
///
/// `c_idx` = 0 for luma. `strong_intra_smoothing_enabled` comes from SPS.
/// `chroma_format_idc` comes from SPS (1 = 4:2:0, 3 = 4:4:4).
///
/// Note: intra_smoothing_disabled is always false for our supported streams
/// (it's not even exposed in the SPS we parse).
#[allow(clippy::too_many_arguments)]
pub fn filter_reference_samples<P: Pixel>(
    top: &mut RefSamples<P>,
    left: &mut RefSamples<P>,
    log2_size: u8,
    mode: u8,
    strong_intra_smoothing_enabled: bool,
    c_idx: u8,
    chroma_format_idc: u32,
    bit_depth: u8,
) {
    // DC prediction and subsampled chroma use the samples as they are.
    if mode == 1 || (c_idx != 0 && chroma_format_idc != 3) {
        return;
    }
    // So do 4x4 blocks, and larger ones in modes this close to horizontal
    // or vertical (intraHorVerDistThres).
    let threshold = match log2_size {
        3 => 7,
        4 => 1,
        5 => 0,
        _ => return,
    };
    let mode = mode as i32;
    if (mode - 26).abs().min((mode - 10).abs()) <= threshold {
        return;
    }

    if strong_intra_smoothing_enabled
        && c_idx == 0
        && log2_size == 5
        && nearly_linear(top, bit_depth)
        && nearly_linear(left, bit_depth)
    {
        interpolate_reference(top, bit_depth);
        interpolate_reference(left, bit_depth);
        return;
    }

    let last = 2usize << log2_size;
    let corner = left[1].to_i32() + 2 * left[0].to_i32() + top[1].to_i32() + 2;
    let corner = P::from_i32_clamped(corner >> 2, bit_depth);
    *top = smoothed_reference(top, corner, last, bit_depth);
    *left = smoothed_reference(left, corner, last, bit_depth);
}

/// Whether one side of a 32x32 block qualifies for strong smoothing: its
/// middle sample is close to the average of its two ends.
fn nearly_linear<P: Pixel>(side: &RefSamples<P>, bit_depth: u8) -> bool {
    let (first, middle, end) = (side[0].to_i32(), side[32].to_i32(), side[64].to_i32());
    (first + end - 2 * middle).abs() < 1i32 << (bit_depth as i32 - 5)
}

/// Strong smoothing of one side of a 32x32 block: every sample between its
/// two ends is interpolated from them.
fn interpolate_reference<P: Pixel>(side: &mut RefSamples<P>, bit_depth: u8) {
    let (first, end) = (side[0].to_i32(), side[64].to_i32());
    for (i, v) in side[1..64].iter_mut().enumerate() {
        let i = i as i32 + 1;
        *v = P::from_i32_clamped(((64 - i) * first + i * end + 32) >> 6, bit_depth);
    }
}

/// Samples `0..=last` of one side after the [1,2,1]/4 filter. The sample at
/// `last` stays as it is, and the corner, which both sides share, is given.
fn smoothed_reference<P: Pixel>(
    side: &RefSamples<P>,
    corner: P,
    last: usize,
    bit_depth: u8,
) -> RefSamples<P> {
    let mut out = [P::zero(); MAX_REF_LEN];
    out[0] = corner;
    out[last] = side[last];
    for (o, w) in out[1..last].iter_mut().zip(side.windows(3)) {
        if P::BITS == 8 {
            let v = w[0].to_i32() as i16 + 2 * w[1].to_i32() as i16 + w[2].to_i32() as i16;
            *o = sample_from_i16((v + 2) >> 2);
        } else {
            let v = w[0].to_i32() + 2 * w[1].to_i32() + w[2].to_i32();
            *o = P::from_i32_clamped((v + 2) >> 2, bit_depth);
        }
    }
    out
}

/// `filter_reference_samples` sample by sample.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn filter_reference_scalar<P: Pixel>(
    top: &mut RefSamples<P>,
    left: &mut RefSamples<P>,
    log2_size: u8,
    mode: u8,
    strong_intra_smoothing_enabled: bool,
    c_idx: u8,
    chroma_format_idc: u32,
    bit_depth: u8,
) {
    let size = 1usize << log2_size;

    // Only filter for non-DC modes and sizes > 4.
    if mode == 1 || size == 4 {
        return;
    }

    // Only filter luma (c_idx == 0) or 4:4:4 chroma (chroma_format_idc == 3).
    if c_idx != 0 && chroma_format_idc != 3 {
        return;
    }

    // Distance threshold check.
    static INTRA_HOR_VER_DIST_THRESH: [i32; 3] = [7, 1, 0];
    let thresh_idx = (log2_size as usize).saturating_sub(3);
    if thresh_idx >= INTRA_HOR_VER_DIST_THRESH.len() {
        return; // shouldn't happen for valid log2_size
    }
    let min_dist_vert_hor = ((mode as i32) - 26).abs().min(((mode as i32) - 10).abs());
    if min_dist_vert_hor <= INTRA_HOR_VER_DIST_THRESH[thresh_idx] {
        return;
    }

    // Strong intra smoothing for 32x32 luma.
    if strong_intra_smoothing_enabled && c_idx == 0 && log2_size == 5 {
        // threshold = 1 << (BitDepth - 5)
        let threshold = 1i32 << (bit_depth as i32 - 5);
        let top_smooth =
            (top[0].to_i32() + top[2 * size].to_i32() - 2 * top[size].to_i32()).abs() < threshold;
        let left_smooth = (left[0].to_i32() + left[2 * size].to_i32() - 2 * left[size].to_i32())
            .abs()
            < threshold;
        if top_smooth && left_smooth {
            // Strong smoothing: linear interpolation between corner and edge.
            let mut filtered_top = [P::zero(); MAX_REF_LEN];
            filtered_top[0] = top[0]; // corner
            filtered_top[2 * size] = top[2 * size]; // far end
            for i in 0..(2 * size - 1) {
                filtered_top[i + 1] = P::from_i32_clamped(
                    ((64 - (i + 1) as i32) * top[0].to_i32()
                        + (i + 1) as i32 * top[2 * size].to_i32()
                        + 32)
                        >> 6,
                    bit_depth,
                );
            }
            let left_corner = left[0];
            let left_end = left[2 * size];
            for i in 0..(2 * size - 1) {
                left[i + 1] = P::from_i32_clamped(
                    ((64 - (i + 1) as i32) * left_corner.to_i32()
                        + (i + 1) as i32 * left_end.to_i32()
                        + 32)
                        >> 6,
                    bit_depth,
                );
            }
            *top = filtered_top;
            return;
        }
    }

    // Normal [1,2,1]/4 smoothing.
    let mut filtered_top = [P::zero(); MAX_REF_LEN];
    let mut filtered_left = [P::zero(); MAX_REF_LEN];

    // Last element stays unchanged.
    filtered_top[2 * size] = top[2 * size];
    filtered_left[2 * size] = left[2 * size];

    for k in (1..2 * size).rev() {
        filtered_top[k] = P::from_i32_clamped(
            (top[k + 1].to_i32() + 2 * top[k].to_i32() + top[k - 1].to_i32() + 2) >> 2,
            bit_depth,
        );
        filtered_left[k] = P::from_i32_clamped(
            (left[k + 1].to_i32() + 2 * left[k].to_i32() + left[k - 1].to_i32() + 2) >> 2,
            bit_depth,
        );
    }

    // Corner: (left[1] + 2*corner + top[1] + 2) >> 2
    let new_corner = P::from_i32_clamped(
        (left[1].to_i32() + 2 * left[0].to_i32() + top[1].to_i32() + 2) >> 2,
        bit_depth,
    );
    filtered_top[0] = new_corner;
    filtered_left[0] = new_corner;

    *top = filtered_top;
    *left = filtered_left;
}

/// Add a residual block to a prediction in place, clipping to the valid
/// pixel range. `residual` and `dst` are the same shape (`size * size`);
/// `dst_stride` is the row stride of `dst`. Used by callers to combine the
/// intra prediction with the inverse-transformed residual.
pub fn add_residual<P: Pixel>(
    dst: &mut [P],
    dst_stride: usize,
    residual: &[i16],
    log2_size: u8,
    bit_depth: u8,
) {
    add_residual_at(dst, 0, dst_stride, residual, log2_size, bit_depth);
}

/// `add_residual` for the block starting at `dst[off]`. Each access covers
/// one row of the block and nothing else, so `dst` may be the sample plane
/// itself, even a wavefront worker's (see the protocol in `shared`).
pub(crate) fn add_residual_at<P, D>(
    dst: &mut D,
    off: usize,
    stride: usize,
    residual: &[i16],
    log2_size: u8,
    bit_depth: u8,
) where
    P: Pixel,
    D: Rows<P> + ?Sized,
{
    #[cfg(target_arch = "x86_64")]
    {
        let (n, bytes) = (1 << log2_size, TypeId::of::<P>() == TypeId::of::<u8>());
        if bytes
            && matches!(log2_size, 2..=5)
            && crate::x86::available()
            && let Some(to) = dst.rows(off, stride, (n, n))
        {
            // SAFETY: AVX2 is available. `P` is `u8`, and `to` leads to the
            // rows of this block, which this thread alone accesses.
            return unsafe { crate::x86::filters::add_residual(to.cast(), stride, residual, n) };
        }
    }
    match log2_size {
        2 => add_rows::<P, D, 4>(dst, off, stride, residual, bit_depth),
        3 => add_rows::<P, D, 8>(dst, off, stride, residual, bit_depth),
        4 => add_rows::<P, D, 16>(dst, off, stride, residual, bit_depth),
        5 => add_rows::<P, D, 32>(dst, off, stride, residual, bit_depth),
        _ => unreachable!("transform blocks are 4x4 to 32x32"),
    }
}

/// `add_residual_at` for one block size.
#[inline(always)]
fn add_rows<P, D, const N: usize>(
    dst: &mut D,
    off: usize,
    stride: usize,
    residual: &[i16],
    bit_depth: u8,
) where
    P: Pixel,
    D: Rows<P> + ?Sized,
{
    for (y, residual) in residual[..N * N].chunks_exact(N).enumerate() {
        let start = off + y * stride;
        let row = &mut dst[start..start + N];
        // Work on a copy: LLVM then knows it overlaps nothing.
        let mut sum = [P::zero(); N];
        sum.copy_from_slice(row);
        if P::BITS == 8 {
            for (s, &r) in sum.iter_mut().zip(residual) {
                // Saturation is exact here: the sample is not negative, so
                // only sums past i16::MAX saturate, and they clip to 255.
                *s = sample_from_i16((s.to_i32() as i16).saturating_add(r));
            }
        } else {
            for (s, &r) in sum.iter_mut().zip(residual) {
                *s = P::from_i32_clamped(s.to_i32() + r as i32, bit_depth);
            }
        }
        row.copy_from_slice(&sum);
    }
}

/// `add_residual` sample by sample.
#[cfg(test)]
fn add_residual_scalar<P: Pixel>(
    dst: &mut [P],
    dst_stride: usize,
    residual: &[i16],
    log2_size: u8,
    bit_depth: u8,
) {
    let size = 1usize << log2_size;
    for y in 0..size {
        for x in 0..size {
            let pixel = dst[y * dst_stride + x].to_i32() + residual[y * size + x] as i32;
            dst[y * dst_stride + x] = P::from_i32_clamped(pixel, bit_depth);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With no available neighbors, reference samples must be filled with
    /// the bit-depth midpoint (128 for 8-bit).
    #[test]
    fn test_no_neighbors_fills_with_midpoint() {
        let plane = vec![0u8; 0];
        let avail = ReferenceAvailability::default();
        let (top, left) = build_reference_samples(&plane, 0, 0, 0, 0, 0, 4, 8, avail, None);
        // Fixed-size arrays; the first 2 * 16 + 1 entries are meaningful.
        assert_eq!(top.len(), MAX_REF_LEN);
        assert_eq!(left.len(), MAX_REF_LEN);
        assert!(top.iter().all(|&p| p == 128));
        assert!(left.iter().all(|&p| p == 128));
    }

    /// With only the left column available (e.g., CTU 2 of a 32×32 picture
    /// with --ctu 16, where CTU 1 has been decoded), the substitution rule
    /// extends the bottom-most available left sample upward into the
    /// corner and across the top row.
    #[test]
    fn test_left_only_substitution() {
        // 32-wide picture with CTU 1 (cols 0..15) decoded as all 0x7E.
        let stride = 32;
        let plane: Vec<u8> = (0..32 * 16).map(|_| 0x7E).collect();
        let avail = ReferenceAvailability {
            up_left: false,
            up: false,
            up_right: false,
            left: true,
            bottom_left: false,
        };
        // Building refs for CTU 2 at (16, 0), size 16x16. The left column
        // pulls from plane[(0..15) * stride + 15], all 0x7E.
        let (top, left) = build_reference_samples(&plane, stride, 32, 16, 16, 0, 4, 8, avail, None);
        // The 16 immediate left neighbors should be 0x7E.
        for i in 0..16 {
            assert_eq!(left[1 + i], 0x7E, "left[{}]", 1 + i);
        }
        // Substitution: corner and top row inherit the topmost available
        // left value (which is 0x7E since the entire left column is 0x7E).
        assert_eq!(top[0], 0x7E, "corner");
        for i in 0..32 {
            assert_eq!(top[1 + i], 0x7E, "top[{}]", 1 + i);
        }
        // Bottom-left extension: filled by forward propagation from the
        // last available left sample (still 0x7E).
        for i in 16..32 {
            assert_eq!(left[1 + i], 0x7E, "left ext[{}]", 1 + i);
        }
    }

    /// PLANAR with all-128 reference samples must produce all-128 prediction.
    #[test]
    fn test_planar_uniform_neighbors() {
        let top = vec![128u8; 33];
        let left = vec![128u8; 33];
        let mut dst = vec![0u8; 256];
        predict_planar(&mut dst, 16, &top, &left, 4, 8);
        assert!(dst.iter().all(|&p| p == 128), "first row: {:?}", &dst[..16]);
    }

    /// DC with all-128 reference samples must produce all-128 prediction —
    /// the corner-and-edge filter on a uniform input is also a no-op.
    #[test]
    fn test_dc_uniform_neighbors_with_filter() {
        let top = vec![128u8; 33];
        let left = vec![128u8; 33];
        let mut dst = vec![0u8; 256];
        predict_dc(&mut dst, 16, &top, &left, 4, true, 8);
        assert!(dst.iter().all(|&p| p == 128));
    }

    /// `add_residual` clamps to [0, 255] and adds element-by-element.
    #[test]
    fn test_add_residual_basic() {
        let mut dst = vec![128u8; 16];
        let mut residual = vec![0i16; 16];
        residual[0] = 10;
        residual[1] = -200;
        residual[2] = 200;
        add_residual(&mut dst, 4, &residual, 2, 8);
        assert_eq!(dst[0], 138);
        assert_eq!(dst[1], 0); // clamped from -72
        assert_eq!(dst[2], 255); // clamped from 328
        assert_eq!(dst[3], 128);
    }

    /// **End-to-end check for the fixture's luma block**: PLANAR with no
    /// neighbors gives all-128, plus the IDCT residual of all -2, equals
    /// all 0x7E (the reference YUV).
    #[test]
    fn test_fixture_luma_reconstruction() {
        let plane = vec![0u8; 0];
        let avail = ReferenceAvailability::default();
        let (top, left) = build_reference_samples(&plane, 0, 0, 0, 0, 0, 4, 8, avail, None);
        let mut block = vec![0u8; 256];
        predict_planar(&mut block, 16, &top, &left, 4, 8);
        let residual = vec![-2i16; 256];
        add_residual(&mut block, 16, &residual, 4, 8);
        assert!(
            block.iter().all(|&p| p == 0x7E),
            "expected all 0x7E (= 126), got first row: {:?}",
            &block[..16]
        );
    }

    /// **End-to-end check for the fixture's chroma blocks**: PLANAR 8×8 with
    /// no neighbors gives all-128, no chroma residual → all 0x80.
    #[test]
    fn test_fixture_chroma_reconstruction() {
        let plane = vec![0u8; 0];
        let avail = ReferenceAvailability::default();
        let (top, left) = build_reference_samples(&plane, 0, 0, 0, 0, 0, 3, 8, avail, None);
        let mut block = vec![0u8; 64];
        predict_planar(&mut block, 8, &top, &left, 3, 8);
        // No chroma residual in our fixture (cbf_cb = cbf_cr = 0).
        assert!(
            block.iter().all(|&p| p == 0x80),
            "expected all 0x80 (= 128), got first row: {:?}",
            &block[..8]
        );
    }

    // ---- Row kernels against their per-sample reference ----

    /// A deterministic pseudo-random sequence.
    fn random(mut seed: u64) -> impl FnMut() -> u64 {
        move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed >> 11
        }
    }

    /// `n` samples: random ones, random extremes, the maximum everywhere,
    /// or a slow ramp (which qualifies for strong smoothing).
    fn samples<P: Pixel>(
        n: usize,
        kind: usize,
        bit_depth: u8,
        rnd: &mut impl FnMut() -> u64,
    ) -> Vec<P> {
        let max = (1i32 << bit_depth) - 1;
        (0..n)
            .map(|i| {
                let r = rnd() as i32 & max;
                let v = match kind % 4 {
                    0 => r,
                    1 => (r & 1) * max,
                    2 => max,
                    _ => max / 2 + i as i32 / 8,
                };
                P::from_i32_clamped(v, bit_depth)
            })
            .collect()
    }

    /// The `top` and `left` samples of a block, with a common corner. The
    /// 16 values of `kind` pair every kind of `samples` with every other.
    fn sides<P: Pixel>(
        kind: usize,
        bit_depth: u8,
        rnd: &mut impl FnMut() -> u64,
    ) -> [RefSamples<P>; 2] {
        let mut sides = [[P::zero(); MAX_REF_LEN]; 2];
        for (side, kind) in sides.iter_mut().zip([kind, kind / 4]) {
            let values: Vec<P> = samples(MAX_REF_LEN, kind, bit_depth, rnd);
            side.copy_from_slice(&values);
        }
        sides[1][0] = sides[0][0];
        sides
    }

    fn ints<P: Pixel>(samples: &[P]) -> Vec<i32> {
        samples.iter().map(|p| p.to_i32()).collect()
    }

    fn check_reference_groups<P: Pixel>(bit_depth: u8) {
        // A 44x44 picture in a 64x64 plane: its edges cut the extensions of
        // the blocks near them, entirely or in part.
        let (pic, stride) = (44, 64);
        let mut rnd = random(0x9e37_79b9_7f4a_7c15);
        let plane: Vec<P> = samples(stride * stride, 0, bit_depth, &mut rnd);
        let table = crate::shared::SharedTable::from(plane.clone());
        let both = |(top, left): (RefSamples<P>, RefSamples<P>)| [ints(&top), ints(&left)];
        for log2_size in 2..=5u8 {
            let size = 1usize << log2_size;
            let blocks = stride / size;
            for i in 0..blocks * blocks * 32 {
                let (x0, y0) = (i / 32 % blocks * size, i / 32 / blocks * size);
                let avail = ReferenceAvailability {
                    up_left: i & 1 != 0,
                    up: i & 2 != 0,
                    up_right: i & 4 != 0,
                    left: i & 8 != 0,
                    bottom_left: i & 16 != 0,
                };
                let expected = both(reference_samples_per_sample(
                    &plane, stride, pic, pic, x0, y0, log2_size, bit_depth, avail, None,
                ));
                let slice = both(build_reference_samples(
                    &plane, stride, pic, pic, x0, y0, log2_size, bit_depth, avail, None,
                ));
                let shared = both(build_reference_samples(
                    &table, stride, pic, pic, x0, y0, log2_size, bit_depth, avail, None,
                ));
                assert_eq!(slice, expected, "size {size} at ({x0}, {y0}), {avail:?}");
                assert_eq!(shared, expected, "size {size} at ({x0}, {y0}), {avail:?}");
            }
        }
    }

    /// References built by groups match the per-sample substitution for
    /// every availability of the five groups, at every block position.
    #[test]
    fn sillage_v24_reference_groups_match_per_sample() {
        check_reference_groups::<u8>(8);
        check_reference_groups::<u16>(10);
    }

    fn check_predictions<P: Pixel>(bit_depth: u8) {
        let mut rnd = random(0x2545_f491_4f6c_dd1d);
        for log2_size in 2..=5u8 {
            let size = 1usize << log2_size;
            let stride = size + 5;
            for kind in 0..16 {
                let [top, left] = sides::<P>(kind, bit_depth, &mut rnd);
                let before: Vec<P> = samples(size * stride, 0, bit_depth, &mut rnd);
                // Compares whole buffers: the samples between the rows of
                // the block must stay as they were.
                let check = |what: &str, new: &dyn Fn(&mut [P]), old: &dyn Fn(&mut [P])| {
                    let (mut a, mut b) = (before.clone(), before.clone());
                    new(&mut a[..]);
                    old(&mut b[..]);
                    let case = format!("{what}, size {size}, {bit_depth} bits, samples {kind}");
                    assert_eq!(ints(&a), ints(&b), "{case}");
                };
                check(
                    "planar",
                    &|d| predict_planar(d, stride, &top, &left, log2_size, bit_depth),
                    &|d| planar_scalar(d, stride, &top, &left, log2_size, bit_depth),
                );
                for filter in [false, true] {
                    check(
                        &format!("DC, filter {filter}"),
                        &|d| predict_dc(d, stride, &top, &left, log2_size, filter, bit_depth),
                        &|d| dc_scalar(d, stride, &top, &left, log2_size, filter, bit_depth),
                    );
                }
                for (mode, c_idx) in (2..=34u8).flat_map(|m| [(m, 0), (m, 1)]) {
                    check(
                        &format!("mode {mode}, component {c_idx}"),
                        &|d| {
                            predict_angular(
                                d, stride, &top, &left, log2_size, mode, c_idx, bit_depth,
                            )
                        },
                        &|d| {
                            angular_scalar(
                                d, stride, &top, &left, log2_size, mode, c_idx, bit_depth,
                            )
                        },
                    );
                }
            }
        }
    }

    /// Planar, DC and all 33 angular predictions match their per-sample
    /// forms in every block size, for 8-bit and 16-bit storage.
    #[test]
    fn sillage_v24_predictions_match_scalar() {
        check_predictions::<u8>(8);
        for bit_depth in [8, 10, 12] {
            check_predictions::<u16>(bit_depth);
        }
    }

    fn check_reference_filter<P: Pixel>(bit_depth: u8) {
        let mut rnd = random(0x1234_5678_9abc_def1);
        for kind in 0..16 {
            let [top, left] = sides::<P>(kind, bit_depth, &mut rnd);
            // Two slow ramps: this case takes the strong filter.
            assert!(
                kind != 15 || nearly_linear(&top, bit_depth) && nearly_linear(&left, bit_depth)
            );
            for i in 0..4 * 35 * 2 * 3 {
                let (log2_size, mode) = (2 + (i % 4) as u8, (i / 4 % 35) as u8);
                let strong = i / 140 % 2 != 0;
                let (c_idx, format) = [(0, 1), (1, 1), (1, 3)][i / 280];
                let (mut top_a, mut left_a) = (top, left);
                filter_reference_samples(
                    &mut top_a,
                    &mut left_a,
                    log2_size,
                    mode,
                    strong,
                    c_idx,
                    format,
                    bit_depth,
                );
                let (mut top_b, mut left_b) = (top, left);
                filter_reference_scalar(
                    &mut top_b,
                    &mut left_b,
                    log2_size,
                    mode,
                    strong,
                    c_idx,
                    format,
                    bit_depth,
                );
                let case = format!(
                    "2^{log2_size}, mode {mode}, strong {strong}, component {c_idx} of format {format}"
                );
                assert_eq!(ints(&top_a), ints(&top_b), "top, {case}");
                assert_eq!(ints(&left_a), ints(&left_b), "left, {case}");
            }
        }
    }

    /// Reference smoothing matches its per-sample form for every size,
    /// mode, component and kind of filter.
    #[test]
    fn sillage_v24_reference_filter_matches_scalar() {
        check_reference_filter::<u8>(8);
        for bit_depth in [8, 10, 12] {
            check_reference_filter::<u16>(bit_depth);
        }
    }

    fn check_add_residual<P: Pixel>(bit_depth: u8) {
        let mut rnd = random(0xdead_beef_cafe_f00d);
        for (log2_size, kind) in (2..=5u8).flat_map(|s| (0..12).map(move |k| (s, k))) {
            let size = 1usize << log2_size;
            let (off, stride) = (9, size + 7);
            // Mostly small values, and the extremes of the type, whose sums
            // leave the range of 16-bit lanes.
            let residual: Vec<i16> = (0..size * size)
                .map(|_| {
                    let r = rnd();
                    match r % 8 {
                        0 => i16::MIN,
                        1 => i16::MAX,
                        2 | 3 => (r >> 8) as i16,
                        _ => (r >> 8) as i16 % 64,
                    }
                })
                .collect();
            let before: Vec<P> = samples(off + size * stride, kind, bit_depth, &mut rnd);
            let mut expected = before.clone();
            add_residual_scalar(
                &mut expected[off..],
                stride,
                &residual,
                log2_size,
                bit_depth,
            );
            let mut slice = before.clone();
            add_residual(&mut slice[off..], stride, &residual, log2_size, bit_depth);
            let mut table = crate::shared::SharedTable::from(before);
            add_residual_at(&mut table, off, stride, &residual, log2_size, bit_depth);
            assert_eq!(ints(&slice), ints(&expected), "slice, size {size}, {kind}");
            assert_eq!(
                ints(&table[..]),
                ints(&expected),
                "table, size {size}, {kind}"
            );
        }
    }

    /// Adding a residual by rows matches the per-sample form, on a slice
    /// and on a picture table, over the whole range of residuals.
    #[test]
    fn sillage_v24_add_residual_matches_scalar() {
        check_add_residual::<u8>(8);
        for bit_depth in [8, 10, 12] {
            check_add_residual::<u16>(bit_depth);
        }
    }
}
