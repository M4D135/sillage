//! H.264 inter prediction / motion compensation (spec 8.4.2).
//!
//! Generates predicted blocks for P/B slices by interpolating pixels from
//! reference frames at quarter-pel (luma) or eighth-pel (chroma) precision.

use crate::dpb::{ChromaRef, DecodedPicture};
use crate::pixel::Pixel;

/// Luma samples available to the clamped (per-pixel) interpolation paths:
/// the published rows of a reference picture, or a temporary field copy.
struct LumaView<'a> {
    y: &'a [u8],
    width: u32,
    height: u32,
}

/// Fetch a luma sample from the reference picture with boundary clipping.
/// Out-of-bounds coordinates are clamped to the picture edge (spec 8.4.2.2.1).
#[inline]
fn ref_luma(pic: &LumaView<'_>, x: i32, y: i32) -> i32 {
    let cx = x.clamp(0, pic.width as i32 - 1) as usize;
    let cy = y.clamp(0, pic.height as i32 - 1) as usize;
    pic.y[cy * pic.width as usize + cx] as i32
}

/// Fetch a chroma sample with boundary clipping.
#[inline]
fn ref_chroma(plane: &[u8], stride: usize, width: usize, height: usize, x: i32, y: i32) -> i32 {
    if width == 0 || height == 0 {
        return 0;
    }
    let cx = x.clamp(0, width as i32 - 1) as usize;
    let cy = y.clamp(0, height as i32 - 1) as usize;
    let idx = cy * stride + cx;
    if idx >= plane.len() {
        return 0;
    }
    plane[idx] as i32
}

/// Copy a short row (a block row of 2 to 16 samples). Block widths are a
/// few fixed sizes; copying them as fixed-size arrays avoids a `memmove`
/// call per row.
#[inline(always)]
pub(crate) fn copy_row(dst: &mut [u8], src: &[u8]) {
    match src.len() {
        16 => dst[..16].copy_from_slice(&src[..16]),
        8 => dst[..8].copy_from_slice(&src[..8]),
        4 => dst[..4].copy_from_slice(&src[..4]),
        2 => dst[..2].copy_from_slice(&src[..2]),
        n => dst[..n].copy_from_slice(src),
    }
}

#[inline]
pub(crate) fn clip_u8(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

#[inline]
pub(crate) fn avg(a: u8, b: u8) -> u8 {
    ((a as u16 + b as u16 + 1) >> 1) as u8
}

/// 6-tap FIR filter coefficient application on 6 consecutive samples.
#[inline(always)]
pub(crate) fn fir6(s: &[u8], i: usize) -> i32 {
    s[i] as i32 - 5 * s[i + 1] as i32 + 20 * s[i + 2] as i32 + 20 * s[i + 3] as i32
        - 5 * s[i + 4] as i32
        + s[i + 5] as i32
}

/// 6-tap FIR on i32 intermediates (for hv second pass).
#[inline(always)]
pub(crate) fn fir6_i32(s0: i32, s1: i32, s2: i32, s3: i32, s4: i32, s5: i32) -> i32 {
    s0 - 5 * s1 + 20 * s2 + 20 * s3 - 5 * s4 + s5
}

/// 6-tap horizontal half-pel filter at integer position (x, y).
/// Returns clipped u8 result. Used only for boundary blocks.
fn half_pel_h(pic: &LumaView<'_>, x: i32, y: i32) -> u8 {
    let s = |dx: i32| ref_luma(pic, x + dx, y);
    clip_u8((s(-2) - 5 * s(-1) + 20 * s(0) + 20 * s(1) - 5 * s(2) + s(3) + 16) >> 5)
}

/// 6-tap vertical half-pel filter at integer position (x, y).
/// Used only for boundary blocks.
fn half_pel_v(pic: &LumaView<'_>, x: i32, y: i32) -> u8 {
    let s = |dy: i32| ref_luma(pic, x, y + dy);
    clip_u8((s(-2) - 5 * s(-1) + 20 * s(0) + 20 * s(1) - 5 * s(2) + s(3) + 16) >> 5)
}

/// Diagonal half-pel. Used only for boundary blocks.
fn half_pel_hv(pic: &LumaView<'_>, x: i32, y: i32) -> u8 {
    let mut h = [0i32; 6];
    for (i, dy) in (-2..=3).enumerate() {
        let s = |dx: i32| ref_luma(pic, x + dx, y + dy);
        h[i] = s(-2) - 5 * s(-1) + 20 * s(0) + 20 * s(1) - 5 * s(2) + s(3);
    }
    let val = h[0] - 5 * h[1] + 20 * h[2] + 20 * h[3] - 5 * h[4] + h[5];
    clip_u8((val + 512) >> 10)
}

/// Per-pixel interpolation fallback for boundary blocks.
fn luma_interp(pic: &LumaView<'_>, x: i32, y: i32, frac_x: i32, frac_y: i32) -> u8 {
    match (frac_x, frac_y) {
        (0, 0) => ref_luma(pic, x, y) as u8,
        (2, 0) => half_pel_h(pic, x, y),
        (0, 2) => half_pel_v(pic, x, y),
        (2, 2) => half_pel_hv(pic, x, y),
        (1, 0) => avg(ref_luma(pic, x, y) as u8, half_pel_h(pic, x, y)),
        (3, 0) => avg(half_pel_h(pic, x, y), ref_luma(pic, x + 1, y) as u8),
        (0, 1) => avg(ref_luma(pic, x, y) as u8, half_pel_v(pic, x, y)),
        (0, 3) => avg(half_pel_v(pic, x, y), ref_luma(pic, x, y + 1) as u8),
        (2, 1) => avg(half_pel_h(pic, x, y), half_pel_hv(pic, x, y)),
        (2, 3) => avg(half_pel_hv(pic, x, y), half_pel_h(pic, x, y + 1)),
        (1, 2) => avg(half_pel_v(pic, x, y), half_pel_hv(pic, x, y)),
        (3, 2) => avg(half_pel_hv(pic, x, y), half_pel_v(pic, x + 1, y)),
        (1, 1) => avg(half_pel_h(pic, x, y), half_pel_v(pic, x, y)),
        (3, 1) => avg(half_pel_h(pic, x, y), half_pel_v(pic, x + 1, y)),
        (1, 3) => avg(half_pel_v(pic, x, y), half_pel_h(pic, x, y + 1)),
        (3, 3) => avg(half_pel_v(pic, x + 1, y), half_pel_h(pic, x, y + 1)),
        _ => unreachable!(),
    }
}

/// Check if a block with the given filter margins is fully within bounds.
/// For half-pel filters, margin is 3 (needs x-2..x+w+2, y-2..y+h+2).
/// For full-pel, margin_left/top=0, margin_right/bottom=0.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn block_in_bounds(
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    pic_w: i32,
    pic_h: i32,
    margin_left: i32,
    margin_top: i32,
    margin_right: i32,
    margin_bottom: i32,
) -> bool {
    x - margin_left >= 0
        && y - margin_top >= 0
        && x + w + margin_right <= pic_w
        && y + h + margin_bottom <= pic_h
}

/// Picture columns copied into each row of an [`EdgeWindow`]. A luma block
/// and the samples its filters reach are at most 16 + 5 wide.
const EDGE_SPAN: usize = 32;
/// Row stride of an [`EdgeWindow`]: the copied columns, between as many
/// repeats of the first one and of the last one.
const EDGE_STRIDE: usize = 3 * EDGE_SPAN;
/// Rows of an [`EdgeWindow`]: 16 block rows and the 5 more the filters reach.
const EDGE_ROWS: usize = 16 + 5;

/// The reference samples around a block that reaches outside the picture,
/// with the picture's edges repeated: the in-bounds kernels can run on it.
type EdgeWindow = [[u8; EDGE_STRIDE]; EDGE_ROWS];

/// Fill the first `h` rows of `win` with picture rows `y..y + h` and return
/// the window column where picture columns `x..x + w` start. Each of these
/// samples is the one that clamped coordinates give (spec 8.4.2.2.1).
///
/// `None` if the picture is narrower than the copied columns, the block does
/// not fit or `plane` lacks a row; callers then fetch sample by sample.
fn edge_window(
    win: &mut EdgeWindow,
    plane: &[u8],
    stride: usize,
    (pic_w, pic_h): (i32, i32),
    (x, y): (i32, i32),
    (w, h): (usize, usize),
) -> Option<usize> {
    const SPAN: i32 = EDGE_SPAN as i32;
    if pic_w < SPAN || pic_h < 1 || w > EDGE_SPAN || h > EDGE_ROWS {
        return None;
    }
    // The copied columns include all those of the block that are in the
    // picture. When it crosses a side they stop at that side, so the sample
    // repeated there is the picture's edge.
    let left = x.clamp(0, pic_w - SPAN);
    for (r, out) in win.iter_mut().enumerate().take(h) {
        let row = y.saturating_add(r as i32).clamp(0, pic_h - 1) as usize;
        let start = row.checked_mul(stride)?.checked_add(left as usize)?;
        let span: &[u8; EDGE_SPAN] = plane.get(start..)?.first_chunk()?;
        out[..EDGE_SPAN].fill(span[0]);
        out[EDGE_SPAN..2 * EDGE_SPAN].copy_from_slice(span);
        out[2 * EDGE_SPAN..].fill(span[EDGE_SPAN - 1]);
    }
    // Farther out than the repeats go, every column is still the edge
    Some((SPAN + (x - left).clamp(-SPAN, SPAN)) as usize)
}

/// Luma interpolation of a block whose filters reach outside the picture: the
/// in-bounds kernel on an [`EdgeWindow`]. Returns false, with nothing
/// written, when there is no window for the block.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn luma_mc_edge(
    ref_y: &[u8],
    stride: usize,
    pic_size: (i32, i32),
    (x, y): (i32, i32),
    (frac_x, frac_y): (i32, i32),
    (block_w, block_h): (usize, usize),
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
) -> bool {
    let mut win: EdgeWindow = [[0; EDGE_STRIDE]; EDGE_ROWS];
    // The filters reach 2 samples before the block and 3 after it
    let size = (block_w + 5, block_h + 5);
    let Some(col) = edge_window(
        &mut win,
        ref_y,
        stride,
        pic_size,
        (x.saturating_sub(2), y.saturating_sub(2)),
        size,
    ) else {
        return false;
    };
    crate::simd::luma_mc_block(
        win.as_flattened(),
        EDGE_STRIDE,
        col + 2,
        2,
        block_w,
        block_h,
        frac_x,
        frac_y,
        dst,
        dst_off,
        dst_stride,
    );
    true
}

/// Chroma counterpart of [`luma_mc_edge`], full samples included (their
/// weights are 64, 0, 0 and 0).
#[inline(never)]
fn chroma_mc_edge(
    ref_plane: &[u8],
    stride: usize,
    pic_size: (i32, i32),
    origin: (i32, i32),
    (frac_x, frac_y): (i32, i32),
    (block_w, block_h): (usize, usize),
    output: &mut [u8],
) -> bool {
    let mut win: EdgeWindow = [[0; EDGE_STRIDE]; EDGE_ROWS];
    // Each sample also reads the next column and the row below
    let size = (block_w + 1, block_h + 1);
    let Some(col) = edge_window(&mut win, ref_plane, stride, pic_size, origin, size) else {
        return false;
    };
    crate::simd::chroma_bilinear_block(
        win.as_flattened(),
        col,
        EDGE_STRIDE,
        block_w,
        block_h,
        output,
        0,
        block_w,
        chroma_weights(frac_x, frac_y),
    );
    true
}

/// Luma motion compensation with explicit reference stride and buffer offset.
/// For field-coded MBAFF MBs, pass `ref_stride = ref_pic.width * 2`,
/// `ref_y_offset = ref_pic.width` (for bottom field) or `0` (for top field),
/// and `y` in field-line units.
#[allow(clippy::too_many_arguments)]
pub fn luma_mc_stride(
    ref_pic: &DecodedPicture,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
    ref_stride: usize,
    ref_y_offset: usize,
) {
    luma_mc_strided_dst(
        ref_pic,
        x,
        y,
        dx,
        dy,
        block_w,
        block_h,
        output,
        0,
        block_w,
        ref_stride,
        ref_y_offset,
    );
}

/// Luma motion compensation writing directly into a strided destination buffer
/// (`dst` starting at `dst_off` with row stride `dst_stride`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn luma_mc_strided_dst(
    ref_pic: &DecodedPicture,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
    ref_stride: usize,
    ref_y_offset: usize,
) {
    #[cfg(feature = "profile")]
    let _profile_timer = crate::profile::PhaseTimer::start(crate::profile::Phase::MotionComp);

    // Guard against malformed block sizes that would overrun the output buffer
    if block_w == 0 || block_h == 0 {
        return;
    }
    let Some(dst_end) = (block_h - 1)
        .checked_mul(dst_stride)
        .and_then(|off| dst_off.checked_add(off))
        .and_then(|off| off.checked_add(block_w))
    else {
        return;
    };
    if dst_end > dst.len() {
        return;
    }
    let frac_x = dx.rem_euclid(4);
    let frac_y = dy.rem_euclid(4);
    // Integer part: arithmetic right shift gives floor division for negative values
    let x_int = x + (dx >> 2);
    let y_int = y + (dy >> 2);

    let pic_w = ref_pic.width as i32;
    let pic_h = if ref_stride == ref_pic.width as usize {
        ref_pic.height as i32
    } else {
        // Field-coded: effective height is half the frame
        (ref_pic.height / 2) as i32
    };
    let stride = ref_stride;
    let bw = block_w as i32;
    let bh = block_h as i32;
    // Wait until every reference row this call can read is final (the
    // filters reach 2 rows above and 3 below, plus one for quarter-pel
    // offsets; one more row of margin). Complete pictures return at once.
    let last_row = (y_int + bh + 4).clamp(0, (pic_h - 1).max(0)) as usize;
    ref_pic.wait_luma(ref_y_offset + (last_row + 1) * ref_stride);
    let view = LumaView {
        y: ref_pic.luma(),
        width: ref_pic.width,
        height: ref_pic.height,
    };
    let ref_y = &view.y[ref_y_offset..];

    // Determine margins needed for the filter type
    // Half-pel filters need 2 pixels before and 3 after the block
    let needs_h = frac_x != 0; // horizontal filter needed
    let needs_v = frac_y != 0; // vertical filter needed
    let margin_l = if needs_h { 2 } else { 0 };
    let margin_r = if needs_h { 3 } else { 0 };
    let margin_t = if needs_v { 2 } else { 0 };
    let margin_b = if needs_v { 3 } else { 0 };

    // Quarter-pel positions that average with an offset integer/half-pel sample
    // may need +1 in a direction
    let extra_r: i32 = match frac_x {
        3 => 1,
        _ => 0,
    };
    let extra_b: i32 = match frac_y {
        3 => 1,
        _ => 0,
    };

    if block_in_bounds(
        x_int,
        y_int,
        bw + extra_r,
        bh + extra_b,
        pic_w,
        pic_h,
        margin_l,
        margin_t,
        margin_r,
        margin_b,
    ) {
        // Fast path: entire block + filter margins are in bounds.
        // Dispatch to block-level SIMD kernel directly into destination.
        crate::simd::luma_mc_block(
            ref_y,
            stride,
            x_int as usize,
            y_int as usize,
            block_w,
            block_h,
            frac_x,
            frac_y,
            dst,
            dst_off,
            dst_stride,
        );
    } else if luma_mc_edge(
        ref_y,
        stride,
        (pic_w, pic_h),
        (x_int, y_int),
        (frac_x, frac_y),
        (block_w, block_h),
        dst,
        dst_off,
        dst_stride,
    ) {
        // Edge path: the same kernel ran on a window of the rows waited for
        // above. The per-sample fallbacks below are left with the pictures
        // too narrow for a window.
    } else if ref_y_offset > 0 || stride != ref_pic.width as usize {
        // Field-coded boundary fallback: extract field lines into a temporary
        // DecodedPicture and use the standard interpolation on it.
        // This copies the whole field, so it needs the whole picture.
        ref_pic.wait_complete();
        let full = ref_pic.luma();
        let field_h = pic_h as usize;
        let field_w = pic_w as usize;
        let mut field_buf = vec![0u8; field_w * field_h];
        for r in 0..field_h {
            let src_off = ref_y_offset + r * stride;
            let dst_line = r * field_w;
            for c in 0..field_w {
                if src_off + c < full.len() {
                    field_buf[dst_line + c] = full[src_off + c];
                }
            }
        }
        let field_pic = LumaView {
            y: &field_buf,
            width: field_w as u32,
            height: field_h as u32,
        };
        for row in 0..block_h {
            for col in 0..block_w {
                dst[dst_off + row * dst_stride + col] = luma_interp(
                    &field_pic,
                    x_int + col as i32,
                    y_int + row as i32,
                    frac_x,
                    frac_y,
                );
            }
        }
    } else {
        // Boundary fallback: per-pixel with clamping
        for row in 0..block_h {
            for col in 0..block_w {
                dst[dst_off + row * dst_stride + col] = luma_interp(
                    &view,
                    x_int + col as i32,
                    y_int + row as i32,
                    frac_x,
                    frac_y,
                );
            }
        }
    }
}

/// Perform chroma motion compensation for one plane (U or V).
///
/// Chroma MVs use the same quarter-pel values as luma, but since chroma is
/// half spatial resolution (4:2:0), these become eighth-pel for chroma.
/// Uses bilinear interpolation (spec 8.4.2.2.2).
///
/// `x`, `y`: chroma block top-left in full chroma-pel coordinates.
/// `dx`, `dy`: motion vector in eighth-pel units (= luma quarter-pel MV).
#[allow(clippy::too_many_arguments)]
pub(crate) fn chroma_mc(
    ref_plane: ChromaRef<'_>,
    ref_width: usize,
    ref_height: usize,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
) {
    let ChromaRef { pic, plane, offset } = ref_plane;
    // Wait until every row this call can read is final: rows y_int ..=
    // y_int + block_h (bilinear reads one row below), clamped to the
    // plane, plus margin so the published-length checks in
    // `chroma_mc_slice` make the same decisions as on a complete plane.
    if ref_width > 0 && block_w > 0 && block_h > 0 {
        let pic_width = (pic.width / 2) as usize;
        let avail_rows = (pic.chroma_len().saturating_sub(offset)
            + ref_width.saturating_sub(pic_width))
            / ref_width;
        let eff_h = ref_height.min(avail_rows).max(1) as i32;
        let y_int = y + (dy >> 3);
        let last_row = (y_int + block_h as i32 + 2).clamp(0, eff_h - 1) as usize;
        pic.wait_chroma(offset + (last_row + 1) * ref_width);
    }
    let data = pic.chroma(plane);
    let data = data.get(offset..).unwrap_or(&[]);
    // `ref_width` is the row stride, doubled for an MBAFF field MB; samples
    // are clamped at the picture's real chroma width.
    let pic_width = (pic.width / 2) as usize;
    chroma_mc_strided(
        data, ref_width, pic_width, ref_height, x, y, dx, dy, block_w, block_h, output,
    );
}

/// Weights of the samples around a chroma position in eighths (spec
/// 8.4.2.2.2): top left, top right, bottom left and bottom right.
#[inline(always)]
fn chroma_weights(fx: i32, fy: i32) -> [u8; 4] {
    [(8 - fx) * (8 - fy), fx * (8 - fy), (8 - fx) * fy, fx * fy].map(|w| w as u8)
}

/// A block of both chroma planes of an 8-bit reference picture. All it
/// reads is published and inside the picture, the next column and the row
/// below included, so that its bounds are checked once for the two planes.
#[derive(Clone, Copy)]
pub(crate) struct ChromaBlock<'a> {
    planes: [&'a [u8]; 2],
    first: usize,
    stride: usize,
    size: (usize, usize),
    weights: [u8; 4],
}

impl<'a> ChromaBlock<'a> {
    /// The `w` x `h` block at column `x`, once its rows are published. The
    /// planes start at `offset`, with rows `stride` apart, `height` of them
    /// at most; `y`, `dx` and `dy` are as for [`chroma_mc`]. `None` if the
    /// block reaches outside the picture: `chroma_mc` repeats the edges.
    pub(crate) fn locate(
        pic: &'a DecodedPicture,
        height: usize,
        x: i32,
        (w, h): (usize, usize),
        (stride, offset, y, dx, dy): (usize, usize, usize, i32, i32),
    ) -> Option<Self> {
        let x = usize::try_from(x + (dx >> 3)).ok()?;
        let y = y.checked_add_signed((dy >> 3) as isize)?;
        let width = (pic.width / 2) as usize;
        if x + w >= width || y + h >= height {
            return None;
        }
        let first = y.checked_mul(stride)?.checked_add(offset + x)?;
        let last = h.checked_mul(stride)?.checked_add(first + w)?;
        // A field has half the rows: what is missing is past the plane
        if last >= pic.chroma_len() {
            return None;
        }
        let mut planes = [pic.chroma(0), pic.chroma(1)];
        if planes.iter().any(|p| p.len() <= last) {
            pic.wait_chroma(last + 1);
            planes = [pic.chroma(0), pic.chroma(1)];
            if planes.iter().any(|p| p.len() <= last) {
                return None;
            }
        }
        Some(Self {
            planes,
            first,
            stride,
            size: (w, h),
            weights: chroma_weights(dx & 7, dy & 7),
        })
    }

    /// Interpolates plane 0 (Cb) or 1 (Cr) into `dst`, from `dst_off` on.
    #[inline]
    pub(crate) fn predict(&self, plane: usize, dst: &mut [u8], dst_off: usize, dst_stride: usize) {
        let (src, (w, h)) = (self.planes[plane], self.size);
        if self.weights[0] == 64 {
            for r in 0..h {
                let (from, to) = (self.first + r * self.stride, dst_off + r * dst_stride);
                copy_row(&mut dst[to..to + w], &src[from..from + w]);
            }
        } else {
            crate::simd::chroma_bilinear_block(
                src,
                self.first,
                self.stride,
                w,
                h,
                dst,
                dst_off,
                dst_stride,
                self.weights,
            );
        }
    }
}

/// [`chroma_mc`] on a plain slice (complete data) whose row stride equals
/// its width.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn chroma_mc_slice(
    ref_plane: &[u8],
    ref_width: usize,
    ref_height: usize,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
) {
    chroma_mc_strided(
        ref_plane, ref_width, ref_width, ref_height, x, y, dx, dy, block_w, block_h, output,
    );
}

/// Chroma MC on a plane with row stride `ref_width` whose samples are
/// clamped at `pic_width` columns (they differ for an MBAFF field MB, which
/// reads every other line of the frame).
#[allow(clippy::too_many_arguments)]
fn chroma_mc_strided(
    ref_plane: &[u8],
    ref_width: usize,
    pic_width: usize,
    ref_height: usize,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    output: &mut [u8],
) {
    #[cfg(feature = "profile")]
    let _profile_timer = crate::profile::PhaseTimer::start(crate::profile::Phase::MotionComp);

    // Guard against malformed block sizes that would overrun the output buffer
    if block_w == 0 || block_h == 0 || block_w.saturating_mul(block_h) > output.len() {
        return;
    }
    // For field-coded MBAFF, the effective height is derived from the available
    // plane data, which may be smaller than the frame chroma height. A row
    // counts once its `pic_width` samples are there: the bottom field's last
    // row ends `ref_width - pic_width` short of a full stride.
    let ref_height =
        match (ref_plane.len() + ref_width.saturating_sub(pic_width)).checked_div(ref_width) {
            Some(rows) => ref_height.min(rows),
            None => ref_height,
        };
    let frac_x = dx.rem_euclid(8);
    let frac_y = dy.rem_euclid(8);
    let x_int = x + (dx >> 3);
    let y_int = y + (dy >> 3);

    // Full-pel fast path: direct copy when no interpolation needed
    if frac_x == 0 && frac_y == 0 {
        let w = pic_width as i32;
        let h = ref_height as i32;
        if x_int >= 0
            && y_int >= 0
            && x_int + block_w as i32 <= w
            && y_int + block_h as i32 <= h
            && (y_int as usize + block_h) * ref_width <= ref_plane.len()
        {
            let mut src_off = y_int as usize * ref_width + x_int as usize;
            for row in 0..block_h {
                if src_off + block_w > ref_plane.len() {
                    return;
                }
                copy_row(
                    &mut output[row * block_w..(row + 1) * block_w],
                    &ref_plane[src_off..src_off + block_w],
                );
                src_off += ref_width;
            }
        } else if !chroma_mc_edge(
            ref_plane,
            ref_width,
            (w, h),
            (x_int, y_int),
            (0, 0),
            (block_w, block_h),
            output,
        ) {
            for row in 0..block_h {
                for col in 0..block_w {
                    output[row * block_w + col] = ref_chroma(
                        ref_plane,
                        ref_width,
                        pic_width,
                        ref_height,
                        x_int + col as i32,
                        y_int + row as i32,
                    ) as u8;
                }
            }
        }
        return;
    }

    // In-bounds fast path: needs x_int..x_int+w+1 and y_int..y_int+h+1
    let w_i32 = pic_width as i32;
    let h_i32 = ref_height as i32;
    let in_bounds = x_int >= 0
        && y_int >= 0
        && (x_int + block_w as i32) < w_i32
        && (y_int + block_h as i32) < h_i32;

    if in_bounds {
        let x_u = x_int as usize;
        let y_u = y_int as usize;
        let top_off = y_u * ref_width + x_u;

        // Guard against ref_plane size mismatch (e.g. SPS change in malformed stream)
        let last_idx = top_off + block_h * ref_width + block_w;
        if last_idx >= ref_plane.len() {
            return; // ref plane too small, skip MC
        }

        crate::simd::chroma_bilinear_block(
            ref_plane,
            top_off,
            ref_width,
            block_w,
            block_h,
            output,
            0,
            block_w,
            chroma_weights(frac_x, frac_y),
        );
        return;
    }

    // Edge path: the same kernel on a window with the picture's edges repeated
    if chroma_mc_edge(
        ref_plane,
        ref_width,
        (w_i32, h_i32),
        (x_int, y_int),
        (frac_x, frac_y),
        (block_w, block_h),
        output,
    ) {
        return;
    }

    // Boundary fallback: per-pixel with clamping
    for row in 0..block_h {
        for col in 0..block_w {
            let xf = x_int + col as i32;
            let yf = y_int + row as i32;
            let a = ref_chroma(ref_plane, ref_width, pic_width, ref_height, xf, yf);
            let b = ref_chroma(ref_plane, ref_width, pic_width, ref_height, xf + 1, yf);
            let c = ref_chroma(ref_plane, ref_width, pic_width, ref_height, xf, yf + 1);
            let d = ref_chroma(ref_plane, ref_width, pic_width, ref_height, xf + 1, yf + 1);

            let val = (8 - frac_x) * (8 - frac_y) * a
                + frac_x * (8 - frac_y) * b
                + (8 - frac_x) * frac_y * c
                + frac_x * frac_y * d;
            output[row * block_w + col] = ((val + 32) >> 6) as u8;
        }
    }
}

/// Bi-prediction averaging (spec 8.4.2.3.2).
/// `output[i] = (pred_l0[i] + pred_l1[i] + 1) >> 1` for each pixel.
pub fn bi_pred_avg(pred_l0: &[u8], pred_l1: &[u8], output: &mut [u8]) {
    crate::simd::bi_pred_avg(pred_l0, pred_l1, output);
}

/// Apply explicit weighted prediction to uni-directional MC output (spec 8.4.2.3.1).
/// `output[i] = clip((pred[i] * weight + (1 << (log2_denom - 1))) >> log2_denom + offset)`
/// When log2_denom == 0, the rounding term is 0.
pub fn weighted_uni(pred: &mut [u8], log2_denom: u32, weight: i32, offset: i32) {
    crate::simd::weighted_uni(pred, log2_denom, weight, offset);
}

/// Apply explicit weighted bi-prediction (spec 8.4.2.3.2).
/// Formula: `clip((p0*w0 + p1*w1 + round) >> (denom+1) + (o0+o1+1)>>1)`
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
    crate::simd::weighted_bi(pred_l0, pred_l1, output, log2_denom, w0, o0, w1, o1);
}

/// Apply implicit weighted bi-prediction for B-slices (spec 8.4.2.3.2).
/// Uses POC-distance-derived weights with fixed log2_denom=5.
pub fn weighted_bi_implicit(pred_l0: &[u8], pred_l1: &[u8], output: &mut [u8], w0: i32, w1: i32) {
    crate::simd::weighted_bi_implicit(pred_l0, pred_l1, output, w0, w1);
}

/// Luma motion compensation for any sample type (spec 8.4.2.2.1): the
/// scalar path for high bit depths (8-bit uses [`luma_mc_stride`]). The
/// (w + 5) x (h + 5) reference window is read once, with coordinates clamped
/// to the picture, and the half-sample planes are filtered from it.
/// Arguments as for [`luma_mc_stride`], in samples.
#[allow(clippy::too_many_arguments)]
pub(crate) fn luma_mc_px<P: Pixel>(
    ref_pic: &DecodedPicture,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    output: &mut [P],
    ref_stride: usize,
    ref_y_offset: usize,
) {
    // Window stride: up to 16 + 5 samples
    const WN: usize = 21;
    if block_w == 0 || block_h == 0 || block_w > 16 || block_h > 16 {
        return;
    }
    if block_w * block_h > output.len() {
        return;
    }
    let (fx, fy) = (dx & 3, dy & 3);
    let (xi, yi) = (x + (dx >> 2), y + (dy >> 2));
    let pic_w = ref_pic.width as i32;
    let pic_h = if ref_stride == ref_pic.width as usize {
        ref_pic.height as i32
    } else {
        (ref_pic.height / 2) as i32
    };
    let last_row = (yi + block_h as i32 + 3).clamp(0, (pic_h - 1).max(0)) as usize;
    ref_pic.wait_luma((ref_y_offset + (last_row + 1) * ref_stride) * P::BYTES);
    let plane = ref_pic.luma();
    let (ww, wh) = (block_w + 5, block_h + 5);
    // win[r * WN + c] = sample (xi - 2 + c, yi - 2 + r)
    let mut win = [0i32; WN * WN];
    let (x0, y0) = (xi - 2, yi - 2);
    let inside = x0 >= 0 && y0 >= 0 && x0 + ww as i32 <= pic_w && y0 + wh as i32 <= pic_h;
    let end = ref_y_offset
        + (y0 + wh as i32 - 1).max(0) as usize * ref_stride
        + (x0 + ww as i32).max(0) as usize;
    if inside && end * P::BYTES <= plane.len() {
        let mut row = [P::default(); WN];
        for r in 0..wh {
            let o = ref_y_offset + (y0 as usize + r) * ref_stride + x0 as usize;
            P::load_row(plane, o, &mut row[..ww]);
            for c in 0..ww {
                win[r * WN + c] = row[c].to_i32();
            }
        }
    } else {
        for r in 0..wh {
            let yy = (y0 + r as i32).clamp(0, pic_h - 1) as usize;
            for c in 0..ww {
                let xx = (x0 + c as i32).clamp(0, pic_w - 1) as usize;
                let i = ref_y_offset + yy * ref_stride + xx;
                win[r * WN + c] = if (i + 1) * P::BYTES <= plane.len() {
                    P::load(plane, i).to_i32()
                } else {
                    0
                };
            }
        }
    }
    let tap =
        |a: i32, b: i32, c: i32, d: i32, e: i32, f: i32| a - 5 * b + 20 * c + 20 * d - 5 * e + f;
    let clip = |v: i32| v.clamp(0, P::MAX);
    let avg = |a: i32, b: i32| (a + b + 1) >> 1;
    // Full sample at block position (c, r), c and r may be one past the block
    let g = |c: usize, r: usize| win[(r + 2) * WN + c + 2];
    // Unrounded horizontal half-sample sums, for every window row
    let mut h1 = [0i32; WN * 16];
    if fx != 0 {
        for r in 0..wh {
            let w = &win[r * WN..];
            for c in 0..block_w {
                h1[r * 16 + c] = tap(w[c], w[c + 1], w[c + 2], w[c + 3], w[c + 4], w[c + 5]);
            }
        }
    }
    // Rounded vertical half samples h, one column past the block
    let mut hv = [0i32; 16 * 17];
    if fy != 0 && fx != 2 {
        for r in 0..block_h {
            for c in 0..=block_w {
                let k = |rr: usize| win[(r + rr) * WN + c + 2];
                hv[r * 17 + c] = clip((tap(k(0), k(1), k(2), k(3), k(4), k(5)) + 16) >> 5);
            }
        }
    }
    // b (rounded) at (c, r), r up to block_h
    let b = |c: usize, r: usize| clip((h1[(r + 2) * 16 + c] + 16) >> 5);
    let h = |c: usize, r: usize| hv[r * 17 + c];
    let j = |c: usize, r: usize| {
        let k = |rr: usize| h1[(r + rr) * 16 + c];
        clip((tap(k(0), k(1), k(2), k(3), k(4), k(5)) + 512) >> 10)
    };
    for r in 0..block_h {
        let out = &mut output[r * block_w..(r + 1) * block_w];
        for (c, o) in out.iter_mut().enumerate() {
            // Table 8-12: G, a b c / d e f g / h i j k / n p q r
            let v = match (fx, fy) {
                (0, 0) => g(c, r),
                (1, 0) => avg(g(c, r), b(c, r)),
                (2, 0) => b(c, r),
                (3, 0) => avg(g(c + 1, r), b(c, r)),
                (0, 1) => avg(g(c, r), h(c, r)),
                (0, 2) => h(c, r),
                (0, 3) => avg(g(c, r + 1), h(c, r)),
                (1, 1) => avg(b(c, r), h(c, r)),
                (3, 1) => avg(b(c, r), h(c + 1, r)),
                (1, 3) => avg(h(c, r), b(c, r + 1)),
                (3, 3) => avg(h(c + 1, r), b(c, r + 1)),
                (2, 1) => avg(b(c, r), j(c, r)),
                (2, 3) => avg(j(c, r), b(c, r + 1)),
                (1, 2) => avg(h(c, r), j(c, r)),
                (3, 2) => avg(j(c, r), h(c + 1, r)),
                _ => j(c, r),
            };
            *o = P::from_i32(v);
        }
    }
}

/// Chroma motion compensation for any sample type (spec 8.4.2.2.2), sample
/// by sample with clamped coordinates: the scalar path for high bit
/// depths. Arguments as for [`chroma_mc`], in samples.
#[allow(clippy::too_many_arguments)]
pub(crate) fn chroma_mc_px<P: Pixel>(
    ref_plane: ChromaRef<'_>,
    ref_width: usize,
    ref_height: usize,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
    block_w: usize,
    block_h: usize,
    output: &mut [P],
) {
    let ChromaRef { pic, plane, offset } = ref_plane;
    if ref_width == 0 || block_w == 0 || block_h == 0 || block_w * block_h > output.len() {
        return;
    }
    let pic_width = (pic.width / 2) as usize;
    // Rows present from `offset` (an MBAFF bottom field's last row ends
    // short of a full stride), as chroma_mc
    let len = pic.chroma_len() / P::BYTES;
    let avail_rows = (len.saturating_sub(offset) + ref_width.saturating_sub(pic_width)) / ref_width;
    let eff_h = ref_height.min(avail_rows).max(1) as i32;
    let (fx, fy) = (dx & 7, dy & 7);
    let (xi, yi) = (x + (dx >> 3), y + (dy >> 3));
    let last_row = (yi + block_h as i32 + 2).clamp(0, eff_h - 1) as usize;
    pic.wait_chroma((offset + (last_row + 1) * ref_width) * P::BYTES);
    let data = pic.chroma(plane);
    let g = |xx: i32, yy: i32| -> i32 {
        let xx = xx.clamp(0, pic_width as i32 - 1) as usize;
        let yy = yy.clamp(0, eff_h - 1) as usize;
        let i = offset + yy * ref_width + xx;
        if (i + 1) * P::BYTES <= data.len() {
            P::load(data, i).to_i32()
        } else {
            0
        }
    };
    let (w00, w01, w10, w11) = ((8 - fx) * (8 - fy), fx * (8 - fy), (8 - fx) * fy, fx * fy);
    for r in 0..block_h {
        for c in 0..block_w {
            let (x, y) = (xi + c as i32, yi + r as i32);
            let v = w00 * g(x, y) + w01 * g(x + 1, y) + w10 * g(x, y + 1) + w11 * g(x + 1, y + 1);
            output[r * block_w + c] = P::from_i32((v + 32) >> 6);
        }
    }
}

/// Weighted prediction for any sample type (spec 8.4.2.3): `o` offsets are
/// as coded and scaled by 1 << (BitDepth - 8) here.
pub(crate) fn weighted_uni_px<P: Pixel>(pred: &mut [P], log2_denom: u32, weight: i32, offset: i32) {
    let o = offset << (P::BIT_DEPTH - 8);
    for p in pred.iter_mut() {
        let v = p.to_i32() * weight;
        let v = if log2_denom >= 1 {
            ((v + (1 << (log2_denom - 1))) >> log2_denom) + o
        } else {
            v + o
        };
        *p = P::clip(v);
    }
}

/// Explicit weighted bi-prediction for any sample type (spec 8.4.2.3).
#[allow(clippy::too_many_arguments)]
pub(crate) fn weighted_bi_px<P: Pixel>(
    a: &[P],
    b: &[P],
    out: &mut [P],
    log2_denom: u32,
    w0: i32,
    o0: i32,
    w1: i32,
    o1: i32,
) {
    let shift = P::BIT_DEPTH - 8;
    let o = ((o0 << shift) + (o1 << shift) + 1) >> 1;
    for (r, (&p, &q)) in out.iter_mut().zip(a.iter().zip(b)) {
        let v = (p.to_i32() * w0 + q.to_i32() * w1 + (1 << log2_denom)) >> (log2_denom + 1);
        *r = P::clip(v + o);
    }
}

/// Implicit weighted bi-prediction for any sample type (logWD 5, no
/// offsets).
pub(crate) fn weighted_bi_implicit_px<P: Pixel>(a: &[P], b: &[P], out: &mut [P], w0: i32, w1: i32) {
    for (r, (&p, &q)) in out.iter_mut().zip(a.iter().zip(b)) {
        *r = P::clip((p.to_i32() * w0 + q.to_i32() * w1 + 32) >> 6);
    }
}

/// Bi-prediction average for any sample type.
pub(crate) fn bi_pred_avg_px<P: Pixel>(a: &[P], b: &[P], out: &mut [P]) {
    for (r, (&p, &q)) in out.iter_mut().zip(a.iter().zip(b)) {
        *r = P::from_i32((p.to_i32() + q.to_i32() + 1) >> 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::sync::Arc;
    use alloc::vec::Vec;

    fn make_ref_pic(width: u32, height: u32, y_data: Vec<u8>) -> Arc<DecodedPicture> {
        let uv_size = (width / 2 * height / 2) as usize;
        Arc::new(DecodedPicture::new_complete(
            crate::dpb::PictureMeta {
                width,
                height,
                frame_num: 0,
                pic_order_cnt: 0,
                field_poc: [0, 0],
                mb_width: width / 16,
                is_intra: false,
                structure: crate::dpb::PictureStructure::Frame,
                chroma_422: false,
                sample_bytes: 1,
            },
            y_data,
            vec![128; uv_size],
            vec![128; uv_size],
            crate::dpb::Motion::default(),
        ))
    }

    #[test]
    fn test_integer_pel_copy() {
        // 8x8 reference with gradient
        let mut y = vec![0u8; 64];
        for r in 0..8 {
            for c in 0..8 {
                y[r * 8 + c] = (r * 16 + c * 4) as u8;
            }
        }
        let pic = make_ref_pic(8, 8, y.clone());

        // Integer-pel MC (dx=0, dy=0) should be a direct copy
        let mut out = vec![0u8; 16]; // 4x4 block at (2,1)
        luma_mc_stride(&pic, 1, 2, 0, 0, 4, 4, &mut out, pic.width as usize, 0);
        for r in 0..4 {
            for c in 0..4 {
                assert_eq!(out[r * 4 + c], y[(r + 2) * 8 + (c + 1)]);
            }
        }
    }

    #[test]
    fn test_integer_pel_with_mv() {
        // 8x8 uniform reference
        let y = vec![42u8; 64];
        let pic = make_ref_pic(8, 8, y);

        // MV = (4, 8) in quarter-pel = (1, 2) full-pel offset
        let mut out = vec![0u8; 16];
        luma_mc_stride(&pic, 0, 0, 4, 8, 4, 4, &mut out, pic.width as usize, 0);
        // With uniform reference, all outputs should be 42
        assert!(out.iter().all(|&v| v == 42));
    }

    #[test]
    fn test_half_pel_horizontal() {
        // 16x1 reference: known values for 6-tap filter
        let mut y = vec![128u8; 16];
        // Set a step edge: left half = 0, right half = 255
        y[..8].fill(0);
        y[8..].fill(255);
        let pic = make_ref_pic(16, 1, y);

        // Half-pel horizontal at x=7 (the edge): MV dx=2 (half-pel), dy=0
        let mut out = [0u8; 1];
        luma_mc_stride(&pic, 7, 0, 2, 0, 1, 1, &mut out, pic.width as usize, 0);
        // 6-tap at x=7: samples at x=5..10 = [0, 0, 0, 255, 255, 255]
        // (0 - 0 + 0 + 20*255 - 5*255 + 255 + 16) >> 5 = (0 + 5100 - 1275 + 255 + 16) >> 5
        // = 4096 >> 5 = 128
        assert_eq!(out[0], 128);
    }

    #[test]
    fn test_half_pel_vertical() {
        // 1x16 reference with step edge at row 8
        let mut y = vec![0u8; 16];
        y[8..].fill(255);
        let pic = make_ref_pic(1, 16, y);

        let mut out = [0u8; 1];
        luma_mc_stride(&pic, 0, 7, 0, 2, 1, 1, &mut out, pic.width as usize, 0);
        // Same as horizontal but vertical: should also give 128
        assert_eq!(out[0], 128);
    }

    #[test]
    fn test_uniform_ref_all_frac_positions() {
        // Uniform reference: all fractional positions should give the same value
        let y = vec![100u8; 256];
        let pic = make_ref_pic(16, 16, y);

        for frac_x in 0..4 {
            for frac_y in 0..4 {
                let mut out = [0u8; 1];
                luma_mc_stride(
                    &pic,
                    4,
                    4,
                    frac_x,
                    frac_y,
                    1,
                    1,
                    &mut out,
                    pic.width as usize,
                    0,
                );
                assert_eq!(
                    out[0], 100,
                    "frac ({},{}) should give 100 for uniform ref",
                    frac_x, frac_y
                );
            }
        }
    }

    #[test]
    fn sillage_chroma_all_fractions_fields_and_edges() {
        for stride in [15, 30] {
            let data: Vec<u8> = (0..stride * 12 + 15)
                .map(|i| (47 * i + i * i) as u8)
                .collect();
            for w in [2, 4, 8] {
                for (x, y) in [(0, 0), (3, 3), (14, 12), (-1, -2), (7, 5)] {
                    for dy in -4i32..4 {
                        for dx in -4i32..4 {
                            let mut got = [171u8; 65];
                            chroma_mc_strided(&data, stride, 15, 13, x, y, dx, dy, w, 8, &mut got);
                            for j in 0..8 {
                                for i in 0..w {
                                    let xx = x + i as i32 + dx.div_euclid(8);
                                    let yy = y + j as i32 + dy.div_euclid(8);
                                    let (u, v) = (dx.rem_euclid(8), dy.rem_euclid(8));
                                    let at = |a, b| ref_chroma(&data, stride, 15, 13, a, b);
                                    let line = |b| at(xx, b) * (8 - u) + at(xx + 1, b) * u;
                                    let exact =
                                        ((line(yy) * (8 - v) + line(yy + 1) * v + 32) >> 6) as u8;
                                    assert_eq!(got[j * w + i], exact);
                                }
                            }
                            assert_eq!(got[w * 8], 171);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn test_chroma_mc_integer() {
        let plane = vec![200u8; 64]; // 8x8 chroma
        let mut out = vec![0u8; 16]; // 4x4 block
        chroma_mc_slice(&plane, 8, 8, 0, 0, 0, 0, 4, 4, &mut out);
        assert!(out.iter().all(|&v| v == 200));
    }

    #[test]
    fn test_chroma_mc_half_pel() {
        // 4x1 chroma: [0, 255, 0, 255]
        let plane = vec![0, 255, 0, 255];
        let mut out = [0u8; 1];
        // dx=4 = half-pel (4/8 = 0.5), dy=0
        chroma_mc_slice(&plane, 4, 1, 0, 0, 4, 0, 1, 1, &mut out);
        // Bilinear: (8-4)*8*0 + 4*8*255 + 0 + 0 = 8160. (8160+32)>>6 = 128 (approx)
        assert_eq!(out[0], 128);
    }

    #[test]
    fn test_boundary_clipping() {
        // 4x4 reference, MV pointing outside
        let y: Vec<u8> = (0..16).collect();
        let pic = make_ref_pic(4, 4, y);

        // MC at (0,0) with MV=(-4, -4) in quarter-pel = (-1, -1) full-pel
        // Should clamp to (0,0) and read the top-left corner value
        let mut out = [0u8; 1];
        luma_mc_stride(&pic, 0, 0, -4, -4, 1, 1, &mut out, pic.width as usize, 0);
        assert_eq!(out[0], 0); // clamped to (0,0)
    }

    #[test]
    fn test_negative_mv_fractional() {
        // Verify negative MV fractional extraction
        let y = vec![128u8; 256];
        let pic = make_ref_pic(16, 16, y);

        // MV = (-1, -1) quarter-pel: frac should be (3, 3), int offset = (-1, -1)
        let mut out = [0u8; 1];
        luma_mc_stride(&pic, 8, 8, -1, -1, 1, 1, &mut out, pic.width as usize, 0);
        // Uniform ref, so result should be 128 regardless
        assert_eq!(out[0], 128);
    }

    /// xorshift64 samples, biased to the extremes so clipping is exercised.
    fn random_samples(seed: &mut u64, n: usize) -> Vec<u8> {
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

    /// Samples checked around the picture: enough for blocks farther out
    /// than the repeats of an `EdgeWindow` go.
    const PAD: usize = 40;

    /// `sample(x, y)` over a `w` x `h` picture and the `PAD` samples around
    /// it, in rows of `w + 2 * PAD`.
    fn padded_reference(w: usize, h: usize, sample: impl Fn(i32, i32) -> u8) -> Vec<u8> {
        let pad = PAD as i32;
        let mut out = Vec::new();
        for y in -pad..h as i32 + pad {
            for x in -pad..w as i32 + pad {
                out.push(sample(x, y));
            }
        }
        out
    }

    /// Compare `predict(x, y, out)` with the same `bw` x `bh` block of a
    /// padded reference, for blocks starting at each of its columns and at
    /// each of its rows (one in `every`). The block goes to `out` from `off`
    /// on, in rows of `step`; the other bytes must keep their value.
    fn check_edge_blocks(
        reference: &[u8],
        (w, h): (usize, usize),
        (bw, bh): (usize, usize),
        (off, step): (usize, usize),
        every: usize,
        frac: (i32, i32),
        predict: impl Fn(i32, i32, &mut [u8]),
    ) {
        let row_len = w + 2 * PAD;
        let (nx, ny) = (row_len - bw + 1, h + 2 * PAD - bh + 1);
        let columns = (0..nx).map(|c| (c, c * 31 % ny));
        let rows = (0..ny).map(|r| (r * 29 % nx, r));
        for (c, r) in columns.chain(rows).step_by(every) {
            let mut expected = vec![0xA5u8; off + bh * step + 3];
            for i in 0..bh {
                let src = &reference[(r + i) * row_len + c..][..bw];
                expected[off + i * step..][..bw].copy_from_slice(src);
            }
            let mut got = vec![0xA5u8; expected.len()];
            let (x, y) = (c as i32 - PAD as i32, r as i32 - PAD as i32);
            predict(x, y, &mut got);
            assert_eq!(
                got, expected,
                "{bw}x{bh} at ({x}, {y}) of {w}x{h}, frac {frac:?}"
            );
        }
    }

    /// Luma blocks in, across and outside every side of the picture give the
    /// samples of the per-sample interpolation, for all partition sizes and
    /// fractions, on frame and on field lines.
    #[test]
    fn sillage_v25_luma_edge_blocks_match_per_sample() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        // The first picture is too narrow for a window
        for (w, h, every) in [(30usize, 20usize, 11), (32, 24, 1), (45, 28, 1)] {
            let luma = random_samples(&mut seed, w * h);
            let pic = make_ref_pic(w as u32, h as u32, luma.clone());
            // Frame lines, then those of the top and of the bottom field
            for (stride, offset) in [(w, 0), (2 * w, 0), (2 * w, w)] {
                let lines: Vec<u8> = luma[offset..]
                    .chunks(stride)
                    .flat_map(|line| &line[..w])
                    .copied()
                    .collect();
                let rows = lines.len() / w;
                let view = LumaView {
                    y: &lines,
                    width: w as u32,
                    height: rows as u32,
                };
                let mut out = [0; 256];
                let served = luma_mc_edge(
                    &luma[offset..],
                    stride,
                    (w as i32, rows as i32),
                    (-3, 5),
                    (1, 2),
                    (16, 16),
                    &mut out,
                    0,
                    16,
                );
                assert_eq!(served, w >= EDGE_SPAN);
                for frac in 0..16 {
                    let (fx, fy) = (frac % 4, frac / 4);
                    let reference =
                        padded_reference(w, rows, |x, y| luma_interp(&view, x, y, fx, fy));
                    for (bw, bh) in [(16, 16), (16, 8), (8, 16), (8, 8), (8, 4), (4, 8), (4, 4)] {
                        let step = bw + 5;
                        check_edge_blocks(
                            &reference,
                            (w, rows),
                            (bw, bh),
                            (3, step),
                            every,
                            (fx, fy),
                            |x, y, out| {
                                // Vectors of both signs from a fixed position
                                let (dx, dy) = (4 * (x - 16) + fx, 4 * (y - 8) + fy);
                                luma_mc_strided_dst(
                                    &pic, 16, 8, dx, dy, bw, bh, out, 3, step, stride, offset,
                                );
                            },
                        );
                    }
                }
            }
        }
    }

    /// Chroma counterpart, for the 4:2:0 and 4:2:2 partition sizes.
    #[test]
    fn sillage_v25_chroma_edge_blocks_match_per_sample() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        // The first plane is too narrow for a window
        for (w, h, every) in [(30usize, 14usize, 11), (32, 18, 1), (45, 28, 1)] {
            let chroma = random_samples(&mut seed, w * h);
            // Frame lines, then those of the top and of the bottom field
            for (stride, offset) in [(w, 0), (2 * w, 0), (2 * w, w)] {
                let plane = &chroma[offset..];
                let rows = plane.len().div_ceil(stride);
                let size = (w as i32, rows as i32);
                let mut out = [0; 64];
                let served = chroma_mc_edge(plane, stride, size, (-3, 5), (1, 2), (8, 8), &mut out);
                assert_eq!(served, w >= EDGE_SPAN);
                // Full samples, half samples and others on each axis
                for frac in 0..16 {
                    let (fx, fy) = ([0, 3, 4, 6][frac % 4], [0, 1, 4, 7][frac / 4]);
                    let reference = padded_reference(w, rows, |x, y| {
                        let at = |x, y| ref_chroma(plane, stride, w, rows, x, y);
                        let line = |y| (8 - fx) * at(x, y) + fx * at(x + 1, y);
                        (((8 - fy) * line(y) + fy * line(y + 1) + 32) >> 6) as u8
                    });
                    for (bw, bh) in [(8, 16), (8, 8), (8, 4), (4, 8), (4, 4), (2, 4), (2, 2)] {
                        check_edge_blocks(
                            &reference,
                            (w, rows),
                            (bw, bh),
                            (0, bw),
                            every,
                            (fx, fy),
                            |x, y, out| {
                                // `h` rows are announced, as for a field of a frame
                                let (dx, dy) = (8 * (x - 8) + fx, 8 * (y - 4) + fy);
                                chroma_mc_strided(plane, stride, w, h, 8, 4, dx, dy, bw, bh, out);
                            },
                        );
                    }
                }
            }
        }
    }

    /// The longest vectors only reach repeats of a corner sample.
    #[test]
    fn sillage_v25_longest_vectors_repeat_the_corners() {
        let mut seed = 0x51A6_E025_C0DE_CAFEu64;
        let (w, h) = (40, 36);
        let plane = random_samples(&mut seed, w * h);
        let pic = make_ref_pic(w as u32, h as u32, plane.clone());
        for (dx, col) in [(i16::MIN, 0), (i16::MAX, w - 1)] {
            for (dy, row) in [(i16::MIN, 0), (i16::MAX, h - 1)] {
                let corner = plane[row * w + col];
                let mut out = [!corner; 256];
                luma_mc_stride(&pic, 16, 16, dx.into(), dy.into(), 16, 16, &mut out, w, 0);
                assert_eq!(out, [corner; 256]);
                let mut out = [!corner; 64];
                chroma_mc_slice(&plane, w, h, 8, 8, dx.into(), dy.into(), 8, 8, &mut out);
                assert_eq!(out, [corner; 64]);
            }
        }
    }
}
