//! Motion-compensated prediction of macroblock partitions (spec 8.4.2),
//! shared by the CAVLC and CABAC paths.

use crate::dpb::DecodedPicture;
use crate::inter_pred::chroma_weights;
use crate::pixel::Pixel;
use crate::residual::{add_residual, put_block};
use crate::simd::{chroma_planes, luma_mc_block};
use crate::slice_context::{SliceContext, SliceParams};

/// One list's motion for a partition: the reference picture, the ref_idx as
/// coded (field units in an MBAFF field MB, for weights and field choice)
/// and the motion vector.
pub(crate) type PartMotion<'r> = (&'r DecodedPicture, i8, [i16; 2]);

/// What the filters read of an 8-bit reference picture for a partition, all
/// of it published and inside the picture.
struct Source<'r> {
    planes: [&'r [u8]; 3],
    /// Row stride of luma, twice that of chroma.
    stride: usize,
    /// First luma sample of the block, moved by whole samples.
    luma: usize,
    /// The quarters of a sample left to interpolate.
    frac: (i32, i32),
    /// First sample of the block in both chroma planes.
    chroma: usize,
    /// Weights of the four samples around a chroma position.
    weights: [u8; 4],
}

impl<P: Pixel> SliceContext<'_, P> {
    /// Inter prediction of the partition at luma offset `(x, y)`, size `w` x
    /// `h`, of the current MB, written to the three planes: motion
    /// compensation from each list used, then weighted (explicit weights for
    /// one list, any weights or the average for two).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn predict_part(
        &mut self,
        mb_idx: usize,
        mb_x: usize,
        mb_y: usize,
        sp: &SliceParams,
        part: (usize, usize, usize, usize),
        l0: Option<PartMotion<'_>>,
        l1: Option<PartMotion<'_>>,
    ) {
        if P::BYTES != 1 || !self.predict_inside(mb_idx, mb_x, mb_y, sp, part, l0, l1) {
            self.predict_luma_part(mb_idx, mb_x, mb_y, sp, part, l0, l1);
            self.predict_chroma_part(mb_idx, mb_x, mb_y, sp, part, l0, l1);
        }
    }

    /// Finds what the partition of `size` at (`x`, `y`) of the current MB
    /// reads for one list, and waits for it. `None` if a filter reaches
    /// outside the picture.
    #[inline]
    fn source<'r>(
        &self,
        mb_idx: usize,
        (mb_x, mb_y): (usize, usize),
        (x, y, w, h): (usize, usize, usize, usize),
        (pic, ref_idx, [dx, dy]): PartMotion<'r>,
    ) -> Option<Source<'r>> {
        let (dx, dy) = (i32::from(dx), i32::from(dy));
        let width = pic.width as usize;
        // A field MB reads every other line of the frame
        let (mb_y, field, offset) = if self.mbaff && self.mb_field_decoding[mb_idx / 2] {
            let (mc_y, _, offset, _, _, _) = self.mc_params(mb_idx, mb_y, width, ref_idx);
            (mc_y as usize, 1, offset)
        } else {
            (mb_y, 0, 0)
        };
        let (stride, height) = (width << field, pic.height as usize >> field);
        // The luma filters reach 2 samples before the block and 3 after it.
        // The chroma filter reads the next sample only, which leaves it the
        // room for the offset between fields.
        let col = usize::try_from((mb_x + x) as i32 + (dx >> 2) - 2).ok()? + 2;
        let row = usize::try_from((mb_y + y) as i32 + (dy >> 2) - 2).ok()? + 2;
        if col + w + 3 > width || row + h + 3 > height {
            return None;
        }
        let planes = pic.wait_rows((row + h + 3) << field);
        let (chroma_row, chroma_dy, chroma_h) = if self.chroma_422() {
            (row, dy * 2, h)
        } else {
            let dy = dy + self.chroma_mv_offset(pic, offset / 2);
            let row = ((mb_y + y) / 2).wrapping_add_signed((dy >> 3) as isize);
            (row, dy, h / 2)
        };
        let luma = offset + row * stride + col;
        let chroma = (offset + chroma_row * stride + col) / 2;
        // Planes shorter than the picture they are said to hold
        if luma + (h + 2) * stride + w + 3 > planes[0].len()
            || chroma + chroma_h * (stride / 2) + w / 2 + 1 > planes[1].len()
        {
            return None;
        }
        Some(Source {
            planes,
            stride,
            luma,
            frac: (dx & 3, dy & 3),
            chroma,
            weights: chroma_weights(dx & 7, chroma_dy & 7),
        })
    }

    /// [`SliceContext::predict_part`] for 8-bit samples, when the filters
    /// stay inside the references. If they don't it returns false, and the
    /// partition is still to be predicted.
    #[allow(clippy::too_many_arguments)]
    fn predict_inside(
        &mut self,
        mb_idx: usize,
        mb_x: usize,
        mb_y: usize,
        sp: &SliceParams,
        part: (usize, usize, usize, usize),
        l0: Option<PartMotion<'_>>,
        l1: Option<PartMotion<'_>>,
    ) -> bool {
        #[cfg(feature = "profile")]
        let _profile_timer = crate::profile::PhaseTimer::start(crate::profile::Phase::MotionComp);

        let (x, y, w, h) = part;
        let sy = self.chroma_shift_y();
        let (cw, ch) = (w / 2, h >> sy);
        let (n, cn) = (w * h, cw * ch);
        if n == 0 || n > 256 {
            return false;
        }
        let at = (mb_x, mb_y);
        let weights = sp
            .wctx
            .mb(self.mbaff && self.mb_field_decoding[mb_idx / 2], mb_idx);
        let (first, pitch) = (
            self.ly_offset + y * self.ly_stride + mb_x + x,
            self.ly_stride,
        );
        let (c_first, c_pitch) = (
            self.lc_offset + (y >> sy) * self.lc_stride + (mb_x + x) / 2,
            self.lc_stride,
        );
        match (l0, l1) {
            (Some(m0), Some(m1)) => {
                let Some(a) = self.source(mb_idx, at, part, m0) else {
                    return false;
                };
                let Some(b) = self.source(mb_idx, at, part, m1) else {
                    return false;
                };
                let (r0, r1) = (m0.1 as usize, m1.1 as usize);
                let frame = &mut *self.frame;
                if weights.averages(r0, r1) {
                    a.luma::<false>((w, h), &mut frame.y, first, pitch);
                    b.luma::<true>((w, h), &mut frame.y, first, pitch);
                    let [u, v] = [&mut frame.u[..], &mut frame.v[..]];
                    a.chroma::<false>((cw, ch), [&mut *u, &mut *v], c_first, c_pitch);
                    b.chroma::<true>((cw, ch), [u, v], c_first, c_pitch);
                    return true;
                }
                let (mut p0, mut p1) = ([0; 256], [0; 256]);
                a.luma::<false>((w, h), &mut p0, 0, w);
                b.luma::<false>((w, h), &mut p1, 0, w);
                let dst = &mut frame.y;
                weights.apply_bi_strided_u8(
                    &p0[..n],
                    &p1[..n],
                    dst,
                    first,
                    pitch,
                    w,
                    h,
                    r0,
                    r1,
                    false,
                    0,
                );
                let [mut u0, mut v0, mut u1, mut v1] = [[0; 128]; 4];
                a.chroma::<false>((cw, ch), [&mut u0, &mut v0], 0, cw);
                b.chroma::<false>((cw, ch), [&mut u1, &mut v1], 0, cw);
                let planes = [(&mut frame.u, &u0, &u1), (&mut frame.v, &v0, &v1)];
                for (plane, (dst, p0, p1)) in planes.into_iter().enumerate() {
                    weights.apply_bi_strided_u8(
                        &p0[..cn],
                        &p1[..cn],
                        dst,
                        c_first,
                        c_pitch,
                        cw,
                        ch,
                        r0,
                        r1,
                        true,
                        plane,
                    );
                }
            }
            (Some(m), None) | (None, Some(m)) => {
                let Some(a) = self.source(mb_idx, at, part, m) else {
                    return false;
                };
                let (list, ref_idx) = (usize::from(l0.is_none()), m.1 as usize);
                let frame = &mut *self.frame;
                if weights.keeps(list, ref_idx, false) {
                    a.luma::<false>((w, h), &mut frame.y, first, pitch);
                } else {
                    let mut p = [0u8; 256];
                    a.luma::<false>((w, h), &mut p, 0, w);
                    weights.apply_uni(&mut p[..n], list, ref_idx, false, 0);
                    put_block(&mut frame.y, first, pitch, &p[..n], w, (w, h));
                }
                let planes = [&mut frame.u[..], &mut frame.v[..]];
                if weights.keeps(list, ref_idx, true) {
                    a.chroma::<false>((cw, ch), planes, c_first, c_pitch);
                } else {
                    let [mut u, mut v] = [[0u8; 128]; 2];
                    a.chroma::<false>((cw, ch), [&mut u, &mut v], 0, cw);
                    let blocks = [&mut u[..cn], &mut v[..cn]];
                    for (plane, (dst, p)) in planes.into_iter().zip(blocks).enumerate() {
                        weights.apply_uni(p, list, ref_idx, true, plane);
                        put_block(dst, c_first, c_pitch, p, cw, (cw, ch));
                    }
                }
            }
            (None, None) => return false,
        }
        true
    }

    /// The luma of [`SliceContext::predict_part`], for any sample size and
    /// any motion vector.
    #[allow(clippy::too_many_arguments)]
    fn predict_luma_part(
        &mut self,
        mb_idx: usize,
        mb_x: usize,
        mb_y: usize,
        sp: &SliceParams,
        (x, y, w, h): (usize, usize, usize, usize),
        l0: Option<PartMotion<'_>>,
        l1: Option<PartMotion<'_>>,
    ) {
        let n = w * h;
        if n == 0 || n > 256 {
            return;
        }
        let weights = sp
            .wctx
            .mb(self.mbaff && self.mb_field_decoding[mb_idx / 2], mb_idx);
        let mc = |(pic, ref_idx, mv): PartMotion<'_>, out: &mut [P]| {
            let (mc_y, stride, offset, _, _, _) =
                self.mc_params(mb_idx, mb_y, pic.width as usize, ref_idx);
            let [dx, dy] = mv.map(i32::from);
            let (x, y) = ((mb_x + x) as i32, mc_y + y as i32);
            P::luma_mc(pic, x, y, dx, dy, w, h, out, stride, offset);
        };
        let mut pred = [P::default(); 256];
        let pred = &mut pred[..n];
        match (l0, l1) {
            (Some(a), Some(b)) => {
                let (mut p0, mut p1) = ([P::default(); 256], [P::default(); 256]);
                mc(a, &mut p0[..n]);
                mc(b, &mut p1[..n]);
                let (r0, r1) = (a.1 as usize, b.1 as usize);
                weights.apply_bi(&p0[..n], &p1[..n], pred, r0, r1, false, 0);
            }
            (Some(a), None) | (None, Some(a)) => {
                mc(a, pred);
                let list = usize::from(l0.is_none());
                weights.apply_uni(pred, list, a.1 as usize, false, 0);
            }
            (None, None) => {}
        }
        let first = self.ly_offset + y * self.ly_stride + mb_x + x;
        put_block(&mut self.frame.y, first, self.ly_stride, pred, w, (w, h));
    }

    /// The chroma of [`SliceContext::predict_part`], as for
    /// [`SliceContext::predict_luma_part`].
    #[allow(clippy::too_many_arguments)]
    fn predict_chroma_part(
        &mut self,
        mb_idx: usize,
        mb_x: usize,
        mb_y: usize,
        sp: &SliceParams,
        (x, y, w, h): (usize, usize, usize, usize),
        l0: Option<PartMotion<'_>>,
        l1: Option<PartMotion<'_>>,
    ) {
        let sy = self.chroma_shift_y();
        let c422 = self.chroma_422();
        let (cw, ch) = (w / 2, h >> sy);
        let (cx, cy) = (mb_x / 2 + x / 2, y >> sy);
        let n = cw * ch;
        if n == 0 || n > 128 {
            return;
        }
        let weights = sp
            .wctx
            .mb(self.mbaff && self.mb_field_decoding[mb_idx / 2], mb_idx);
        // Per list: reference, chroma row stride and offset, MC origin row
        // and MV. Vertical chroma MVs are in 1/8 sample units for 4:2:0
        // (with the field parity offset), 1/4 for 4:2:2 (spec 8.4.1.4,
        // 8.4.2.2.2): doubled, they use the same filter.
        let setup = |(pic, ref_idx, mv): PartMotion<'_>| {
            let (_, _, _, mc_cy, c_stride, c_off) =
                self.mc_params(mb_idx, mb_y, pic.width as usize, ref_idx);
            let mv_y = if c422 {
                mv[1] as i32 * 2
            } else {
                mv[1] as i32 + self.chroma_mv_offset(pic, c_off)
            };
            (c_stride, c_off, mc_cy + cy, mv[0] as i32, mv_y)
        };
        let m0 = l0.map(|m| (m.0, setup(m)));
        let m1 = l1.map(|m| (m.0, setup(m)));
        let refs = [l0, l1].map(|l| l.map_or(0, |m| m.1) as usize);
        let ref_h = (self.height >> sy) as usize;
        let first = self.lc_offset + cy * self.lc_stride + cx;
        let dst_stride = self.lc_stride;
        type McSetup<'r> = (&'r DecodedPicture, (usize, usize, usize, i32, i32));
        let mc =
            |(pic, (c_stride, c_off, y0, mvx, mvy)): McSetup<'_>, plane: usize, out: &mut [P]| {
                P::chroma_mc(
                    pic.chroma_ref(plane, c_off),
                    c_stride,
                    ref_h,
                    cx as i32,
                    y0 as i32,
                    mvx,
                    mvy,
                    cw,
                    ch,
                    out,
                );
            };
        let mut pred = [P::default(); 128];
        for (plane, dst) in [&mut self.frame.u, &mut self.frame.v]
            .into_iter()
            .enumerate()
        {
            match (m0, m1) {
                (Some(a), Some(b)) => {
                    let mut p0 = [P::default(); 128];
                    let mut p1 = [P::default(); 128];
                    mc(a, plane, &mut p0[..n]);
                    mc(b, plane, &mut p1[..n]);
                    weights.apply_bi(
                        &p0[..n],
                        &p1[..n],
                        &mut pred[..n],
                        refs[0],
                        refs[1],
                        true,
                        plane,
                    );
                }
                (Some(a), None) | (None, Some(a)) => {
                    let list = usize::from(m0.is_none());
                    mc(a, plane, &mut pred[..n]);
                    weights.apply_uni(&mut pred[..n], list, refs[list], true, plane);
                }
                (None, None) => return,
            }
            put_block(dst, first, dst_stride, &pred[..n], cw, (cw, ch));
        }
    }

    /// Adds the luma residual of an inter MB to its prediction.
    pub(crate) fn add_luma_residual(&mut self, mb_x: usize, residual: &[i32; 256]) {
        if residual.iter().any(|&r| r != 0) {
            let first = self.ly_offset + mb_x;
            let stride = self.ly_stride;
            add_residual::<P>(&mut self.frame.y, first, stride, residual, 16, (16, 16));
        }
    }
}

impl Source<'_> {
    /// Interpolates the luma block into `dst`, from `to` on with rows
    /// `pitch` apart, or with `MEAN` averages it with what is there.
    #[inline]
    fn luma<const MEAN: bool>(
        &self,
        size: (usize, usize),
        dst: &mut [u8],
        to: usize,
        pitch: usize,
    ) {
        let (src, stride) = (self.planes[0], self.stride);
        luma_mc_block::<MEAN>(src, self.luma, stride, size, self.frac, dst, to, pitch);
    }

    /// The same for the blocks of Cb and Cr.
    #[inline]
    fn chroma<const MEAN: bool>(
        &self,
        size: (usize, usize),
        dst: [&mut [u8]; 2],
        to: usize,
        pitch: usize,
    ) {
        let ([_, u, v], stride) = (self.planes, self.stride / 2);
        chroma_planes::<MEAN>(
            [u, v],
            self.chroma,
            stride,
            size,
            self.weights,
            dst,
            to,
            pitch,
        );
    }
}
