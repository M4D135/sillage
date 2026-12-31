//! CABAC macroblock decode — skip detection, mb_type dispatch, residual decode.
#![allow(clippy::needless_range_loop)]

use crate::cabac::CabacReader;
use crate::deblock::MbType;
use crate::error::DecodeError;
use crate::inter_mb::CurrentMb;
use crate::neighbor::{cabac_neighbor_nz_luma, predict_i4x4_mode};
use crate::pixel::Pixel;
use crate::reconstruct::{add_4x4, add_8x8, Level, Quad};
use crate::slice_context::{SliceContext, SliceParams};

/// Result of decoding a single CABAC macroblock.
pub(crate) enum CabacMbResult {
    /// MB decoded successfully; caller should increment mb_idx and continue.
    Decoded,
    /// End-of-slice detected via CABAC terminate; caller should break out of MB loop.
    EndOfSlice,
}

impl<P: Pixel> SliceContext<'_, P> {
    // The remaining per-block arrays are written by finalize_mb_info_range.
    #[inline]
    fn mark_coded(&mut self, index: usize, kind: MbType, qp: i32) {
        let m = &mut self.mb_info[index];
        m.mb_type = kind;
        m.qp_y = qp as i8;
    }

    /// Decode MBAFF mb_field_decoding_flag using CABAC contexts 70-72.
    fn decode_mbaff_field_flag(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        mb_idx: usize,
    ) {
        let pair_addr = mb_idx / 2;
        let pair_col = pair_addr % self.mb_width as usize;
        let pair_row = pair_addr / self.mb_width as usize;
        // A neighbouring pair counts when it is in this slice and field coded
        let cond = |pair: usize| {
            (self.mb_slice_id[pair * 2] == self.this_slice_id && self.mb_field_decoding[pair])
                as u16
        };
        let cond_a = if pair_col > 0 { cond(pair_addr - 1) } else { 0 };
        let cond_b = if pair_row > 0 {
            cond(pair_addr - self.mb_width as usize)
        } else {
            0
        };
        let ctx_idx = 70 + cond_a + cond_b;
        self.mb_field_decoding[pair_addr] = cr.get_cabac(&mut st[ctx_idx as usize]) != 0;
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    pub(crate) fn decode_cabac_mb(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        rbsp: &[u8],
        mb_idx: usize,
        mb_x: usize,
        mb_y: usize,
        sp: &SliceParams,
    ) -> Result<CabacMbResult, DecodeError> {
        // End-of-slice terminate: for non-MBAFF, decoded for every non-first MB.
        // For MBAFF, terminate is ONLY decoded at the END of bottom MBs (by the caller loop).
        // The START terminate here is skipped entirely for MBAFF.
        let first_mb_addr = if self.mbaff {
            (sp.first_mb_in_slice as usize) * 2
        } else {
            sp.first_mb_in_slice as usize
        };
        let should_check_terminate = if self.mbaff {
            false // MBAFF terminate handled by caller (END of bottom MBs)
        } else {
            mb_idx > first_mb_addr
        };
        if should_check_terminate && cr.get_cabac_terminate() != 0 {
            return Ok(CabacMbResult::EndOfSlice);
        }

        // MBAFF: decode mb_field_decoding_flag (spec 7.3.4, contexts 70-72)
        // For I-slices: decoded for all top MBs.
        // For P/B-slices: the ordering is skip-first, then field_flag if NOT skipped.
        //   - Top MB: decode skip first. If skipped, immediately decode bottom skip.
        //     Field_flag is decoded only when a non-skipped MB is found.
        //   - Bottom MB (when top was skipped): skip first, then field_flag if not skipped.
        // This matches FFmpeg/x264's CABAC encoding order.
        if self.mbaff && !(sp.is_p_slice || sp.is_b_slice) {
            // I-slice: field_flag for all top MBs (no skip flags exist)
            if mb_idx.is_multiple_of(2) {
                self.decode_mbaff_field_flag(cr, st, mb_idx);
            }
        }
        // Set layout now, unless the field flag is still to be read: for
        // MBAFF P/B, it is set after skip/field_flag handling below.
        let coded_field = self.mbaff && (sp.is_p_slice || sp.is_b_slice);
        if !coded_field {
            self.set_mb_layout(mb_idx, mb_x, mb_y);
        }

        // P/B-slice CABAC path
        if sp.is_p_slice || sp.is_b_slice {
            // Skip flag context: unavailable neighbours count as skipped
            // (ctx not incremented).
            let skip_ctx = |ctx: &Self, idx: usize| {
                let left = ctx.left_mb(idx).is_none_or(|l| ctx.mb_skip[l]);
                let top = ctx.above_mb(idx).is_none_or(|a| ctx.mb_skip[a]);
                (left, top)
            };
            let is_top = mb_idx.is_multiple_of(2);
            // A bottom MB whose skip flag was decoded ahead with its top MB
            let lookahead = if self.mbaff && !is_top {
                self.mbaff_skip_lookahead.take()
            } else {
                None
            };
            let is_skip = match lookahead {
                Some(skip) => skip,
                None => {
                    let (left_skip, top_skip) = skip_ctx(self, mb_idx);
                    cr.decode_mb_skip(st, left_skip, top_skip, sp.is_b_slice)
                }
            };

            // MBAFF field flag (spec 7.3.4): coded before the first non-skipped
            // MB of the pair. For a skipped top MB the bottom MB's skip flag
            // and, if it is coded, the field flag follow immediately; that flag
            // applies to the top MB too, so decode both now (as FFmpeg does)
            // before reconstructing the top MB. A fully skipped pair keeps the
            // inferred flag.
            if self.mbaff && is_top {
                if is_skip {
                    self.mb_skip[mb_idx] = true;
                    let (left_skip, top_skip) = skip_ctx(self, mb_idx + 1);
                    let bottom_skip = cr.decode_mb_skip(st, left_skip, top_skip, sp.is_b_slice);
                    *self.mbaff_skip_lookahead = Some(bottom_skip);
                    if !bottom_skip {
                        self.decode_mbaff_field_flag(cr, st, mb_idx);
                    }
                } else {
                    self.decode_mbaff_field_flag(cr, st, mb_idx);
                }
            }
            if coded_field {
                self.set_mb_layout(mb_idx, mb_x, mb_y);
            }
            if is_skip {
                self.mb_skip[mb_idx] = true;
                let mb = CurrentMb {
                    index: mb_idx,
                    x: mb_x,
                    y: mb_y,
                };
                self.decode_skip_mb(mb, sp);
                self.mark_coded(mb_idx, MbType::Inter, self.prev_mb_qp);
                self.last_qp_delta_nonzero = false;
                return Ok(CabacMbResult::Decoded);
            }
        }
        self.decode_coded_mb(cr, st, rbsp, mb_idx, mb_x, mb_y, sp)
    }

    /// The coded levels of the 4x4 luma block `blk`, of category `cat` and
    /// with room for `room` of them, `None` if its coded_block_flag is 0.
    #[allow(clippy::too_many_arguments)]
    #[inline(always)]
    fn luma_levels<'c>(
        &mut self,
        cr: &'c mut CabacReader,
        st: &mut [u8; 1024],
        mb_idx: usize,
        blk: usize,
        (cat, room): (usize, usize),
        intra: bool,
        field: bool,
    ) -> Option<&'c [Level]> {
        let [left, above] = [true, false].map(|is_left| {
            cabac_neighbor_nz_luma(
                self.nc_luma,
                mb_idx,
                self.mb_width as usize,
                blk,
                is_left,
                intra,
                self.mb_slice_id,
                self.this_slice_id,
                self.mbaff,
                self.mb_field_decoding,
            )
        });
        if !cr.decode_coded_block_flag(st, cat, left, above) {
            return None;
        }
        let (levels, count) = cr.decode_residual_cabac_field(st, cat, room, field);
        self.nc_luma[mb_idx * 16 + blk] = count;
        Some(levels)
    }

    /// The coded levels of the 8x8 luma block `i8x8`, whose CBP bit is 1:
    /// category 5 has no coded_block_flag.
    #[inline(always)]
    fn luma_levels_8x8<'c>(
        &mut self,
        cr: &'c mut CabacReader,
        st: &mut [u8; 1024],
        mb_idx: usize,
        i8x8: usize,
        field: bool,
    ) -> &'c [Level] {
        let (levels, count) = cr.decode_residual_cabac_field(st, 5, 64, field);
        self.nc_luma[mb_idx * 16 + i8x8 * 4..][..4].fill(count.div_ceil(4));
        levels
    }

    /// Decode the luma residual of a P or B inter macroblock and add it to
    /// the prediction, already in the frame. The 8x8 blocks whose CBP bit
    /// is 0 have none: their samples are not touched.
    #[allow(clippy::too_many_arguments)]
    fn add_inter_luma_residual(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        mb_idx: usize,
        mb_x: usize,
        cbp_luma: u8,
        use_8x8: bool,
        qp_y: i32,
        sp: &SliceParams,
    ) {
        if cbp_luma == 0 {
            return;
        }
        let field = self.is_field_coded(mb_idx);
        let qp = qp_y + P::QP_BD_OFFSET;
        let stride = self.ly_stride;
        for i8x8 in (0..4).filter(|i8x8| cbp_luma & (1 << i8x8) != 0) {
            let first = self.luma_block(mb_x, i8x8 * 4);
            if use_8x8 {
                let scaling = sp.scales.eight(1, qp, field);
                let levels = self.luma_levels_8x8(cr, st, mb_idx, i8x8, field);
                add_8x8::<P>(&mut self.frame.y, first, stride, levels, &scaling);
                continue;
            }
            let scaling = sp.scales.four(3, qp, field);
            let mut quad = Quad::new();
            for blk in i8x8 * 4..i8x8 * 4 + 4 {
                let levels = self.luma_levels(cr, st, mb_idx, blk, (2, 16), false, field);
                if let Some(levels) = levels {
                    quad.block::<P>(
                        blk,
                        None,
                        levels,
                        &scaling,
                        &mut self.frame.y,
                        first,
                        stride,
                    );
                }
            }
            quad.add_to(&mut self.frame.y, first, stride);
        }
    }

    // Kept off the skip path.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn decode_coded_mb(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        rbsp: &[u8],
        mb_idx: usize,
        mb_x: usize,
        mb_y: usize,
        sp: &SliceParams,
    ) -> Result<CabacMbResult, DecodeError> {
        let (left, above) = (self.left_mb(mb_idx), self.above_mb(mb_idx));
        if !(sp.is_p_slice || sp.is_b_slice) {
            // Context depends on whether neighbors are I16x16 (not I4x4)
            let [left, above] = [left, above].map(|mb| mb.is_some_and(|mb| self.is_i16x16[mb]));
            let mb_type = cr.decode_intra_mb_type(st, 3, left, above, true);
            return self.decode_intra_mb(cr, st, rbsp, mb_idx, mb_x, mb_type, sp);
        }
        let (mb_type, first_intra) = if sp.is_p_slice {
            (cr.decode_p_mb_type(st), 5)
        } else {
            let [left, above] = [left, above].map(|mb| mb.is_some_and(|mb| !self.mb_is_direct[mb]));
            (cr.decode_b_mb_type(st, left, above), 23)
        };
        if mb_type >= first_intra {
            let mb_type = mb_type - first_intra;
            return self.decode_intra_mb(cr, st, rbsp, mb_idx, mb_x, mb_type, sp);
        }
        let mb = CurrentMb {
            index: mb_idx,
            x: mb_x,
            y: mb_y,
        };
        let eights = self.decode_inter_motion(cr, st, mb, mb_type, sp)?;
        self.add_inter_residual(cr, st, mb, eights, sp);
        Ok(CabacMbResult::Decoded)
    }

    /// Decode what follows the motion of an inter MB, and add its residual to
    /// the prediction, already in the frame. `eights` is whether it can have
    /// 8x8 transforms.
    fn add_inter_residual(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        mb: CurrentMb,
        eights: bool,
        sp: &SliceParams,
    ) {
        let mb_idx = mb.index;
        let (left_cbp, top_cbp, left_cbp_c, top_cbp_c) = self.cabac_cbp_context(mb_idx, false);
        let cbp_luma = cr.decode_cbp_luma(st, left_cbp, top_cbp);
        let cbp_chroma = if sp.monochrome {
            0
        } else {
            cr.decode_cbp_chroma(st, left_cbp_c, top_cbp_c)
        };
        self.mb_cbp[mb_idx] = u16::from(cbp_luma) | u16::from(cbp_chroma) << 4;
        // transform_size_8x8_flag (spec 7.3.5)
        let use_8x8 = eights && sp.transform_8x8_mode_flag && cbp_luma != 0 && {
            let near = [self.left_mb(mb_idx), self.above_mb(mb_idx)];
            let count = near.map(|mb| mb.is_some_and(|mb| self.mb_is_8x8dct[mb]) as usize);
            cr.get_cabac(&mut st[399 + count[0] + count[1]]) != 0
        };
        self.mb_is_8x8dct[mb_idx] = use_8x8;

        let mut delta = 0;
        if cbp_luma != 0 || cbp_chroma != 0 {
            delta = cr.decode_mb_qp_delta(st, self.last_qp_delta_nonzero);
            self.prev_mb_qp = self.next_qp(delta);
        }
        self.last_qp_delta_nonzero = delta != 0;
        let qp_y = self.prev_mb_qp;
        self.add_inter_luma_residual(cr, st, mb_idx, mb.x, cbp_luma, use_8x8, qp_y, sp);
        self.decode_chroma_residual_cabac(cr, st, mb_idx, mb.x, cbp_chroma, qp_y, false, sp);
        self.mark_coded(mb_idx, MbType::Inter, qp_y);
    }

    /// Decode an intra macroblock, in a slice of any type. `mb_type` is the
    /// one it has in an I slice (spec Table 7-11).
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn decode_intra_mb(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        rbsp: &[u8],
        mb_idx: usize,
        mb_x: usize,
        mb_type: u32,
        sp: &SliceParams,
    ) -> Result<CabacMbResult, DecodeError> {
        if mb_type > 24 {
            return self.decode_pcm_mb(cr, rbsp, mb_idx, mb_x, sp);
        }
        let field = self.is_field_coded(mb_idx);
        let (left_mb, above_mb) = (self.left_mb(mb_idx), self.above_mb(mb_idx));

        // I_NxN: transform size and prediction modes
        let is_16x16 = mb_type != 0;
        let mut use_8x8 = false;
        let mut pred_modes = [2u8; 16];
        if is_16x16 {
            self.is_i16x16[mb_idx] = true;
        } else {
            let nts = [left_mb, above_mb]
                .map(|mb| mb.map_or(0, |mb| usize::from(self.mb_is_8x8dct[mb])))
                .iter()
                .sum::<usize>();
            use_8x8 = sp.transform_8x8_mode_flag && cr.get_cabac(&mut st[399 + nts]) != 0;
            self.mb_is_8x8dct[mb_idx] = use_8x8;
            let blocks = if use_8x8 { 4 } else { 1 };
            for blk in (0..16).step_by(blocks) {
                let predicted = predict_i4x4_mode(
                    self.i4x4_modes,
                    mb_idx,
                    self.mb_width as usize,
                    blk,
                    self.mb_slice_id,
                    self.this_slice_id,
                    self.intra_avail(sp),
                    self.mbaff,
                    self.mb_field_decoding,
                );
                let mode = cr.decode_intra4x4_pred_mode(st, predicted);
                pred_modes[blk..blk + blocks].fill(mode);
                self.i4x4_modes[mb_idx * 16 + blk..][..blocks].fill(mode);
            }
        }

        let [left_mode, above_mode] =
            [left_mb, above_mb].map(|mb| mb.map_or(0, |mb| self.mb_chroma_pred[mb]));
        let chroma_mode = if sp.monochrome {
            0
        } else {
            cr.decode_chroma_pred_mode(st, left_mode, above_mode)
        };
        self.mb_chroma_pred[mb_idx] = chroma_mode;

        // The type of an I16x16 MB tells its CBP
        let (cbp_luma, cbp_chroma) = if is_16x16 {
            let class = (mb_type - 1) / 4;
            (if class >= 3 { 15 } else { 0 }, (class % 3) as u8)
        } else {
            let (left_cbp, top_cbp, left_cbp_c, top_cbp_c) = self.cabac_cbp_context(mb_idx, true);
            let cbp_luma = cr.decode_cbp_luma(st, left_cbp, top_cbp);
            let cbp_chroma = if sp.monochrome {
                0
            } else {
                cr.decode_cbp_chroma(st, left_cbp_c, top_cbp_c)
            };
            (cbp_luma, cbp_chroma)
        };
        // Bits 6 to 8, the coded DCs, follow with the residual
        self.mb_cbp[mb_idx] = u16::from(cbp_luma) | u16::from(cbp_chroma) << 4;
        let qp_y = if is_16x16 || cbp_luma != 0 || cbp_chroma != 0 {
            let delta = cr.decode_mb_qp_delta(st, self.last_qp_delta_nonzero);
            self.last_qp_delta_nonzero = delta != 0;
            self.next_qp(delta)
        } else {
            self.last_qp_delta_nonzero = false;
            self.prev_mb_qp
        };
        self.prev_mb_qp = qp_y;

        // Neighbours of another slice are not available (spec 6.4.1), nor
        // are inter ones with constrained_intra_pred_flag
        let above_avail = above_mb.is_some_and(|above| self.is_intra_neighbor_avail(above, sp));
        let left_halves = self.left_intra_avail(mb_idx, sp);
        let above_left_avail = self.intra_corner_avail(mb_idx, -1, -1, sp);
        let qp = qp_y + P::QP_BD_OFFSET;
        let stride = self.ly_stride;
        if is_16x16 {
            // An unavailable neighbour counts as coded, as this MB is intra
            let [left_dc, above_dc] =
                [left_mb, above_mb].map(|mb| mb.is_none_or(|mb| (self.mb_cbp[mb] >> 8) & 1 != 0));
            let dcs = if cr.decode_coded_block_flag(st, 0, left_dc, above_dc) {
                self.mb_cbp[mb_idx] |= 0x100;
                let (levels, _) = cr.decode_residual_cabac_field(st, 0, 16, field);
                Self::luma_dcs(levels, qp, field, sp)
            } else {
                [0; 16]
            };
            self.predict_luma_16x16(
                mb_x,
                ((mb_type - 1) % 4) as u8,
                above_avail,
                left_halves[0] && left_halves[1],
                above_left_avail,
            );
            let scaling = sp.scales.four(0, qp, field);
            for (i8x8, dcs) in dcs.as_chunks::<4>().0.iter().enumerate() {
                let first = self.luma_block(mb_x, i8x8 * 4);
                let mut quad = Quad::new();
                for (blk, &dc) in (i8x8 * 4..).zip(dcs) {
                    let levels = if cbp_luma != 0 {
                        self.luma_levels(cr, st, mb_idx, blk, (1, 15), true, field)
                    } else {
                        None
                    };
                    let levels = levels.unwrap_or(&[]);
                    let plane = &mut self.frame.y;
                    quad.block::<P>(blk, Some(dc), levels, &scaling, plane, first, stride);
                }
                quad.add_to(&mut self.frame.y, first, stride);
            }
        } else {
            // Each block is predicted from the previous ones, reconstructed
            let above_right_avail = self.intra_corner_avail(mb_idx, 16, -1, sp);
            for i8x8 in 0..4 {
                let coded = cbp_luma & (1 << i8x8) != 0;
                if use_8x8 {
                    self.predict_luma_8x8(
                        i8x8,
                        mb_x,
                        pred_modes[i8x8 * 4],
                        above_avail,
                        left_halves,
                        above_left_avail,
                        above_right_avail,
                    );
                    if coded {
                        let scaling = sp.scales.eight(0, qp, field);
                        let first = self.luma_block(mb_x, i8x8 * 4);
                        let levels = self.luma_levels_8x8(cr, st, mb_idx, i8x8, field);
                        add_8x8::<P>(&mut self.frame.y, first, stride, levels, &scaling);
                    }
                    continue;
                }
                let scaling = sp.scales.four(0, qp, field);
                for blk in i8x8 * 4..i8x8 * 4 + 4 {
                    self.predict_luma_4x4(
                        blk,
                        mb_x,
                        pred_modes[blk],
                        above_avail,
                        left_halves,
                        above_left_avail,
                        above_right_avail,
                    );
                    if !coded {
                        continue;
                    }
                    let levels = self.luma_levels(cr, st, mb_idx, blk, (2, 16), true, field);
                    if let Some(levels) = levels {
                        let first = self.luma_block(mb_x, blk);
                        add_4x4::<P>(&mut self.frame.y, first, stride, levels, &scaling);
                    }
                }
            }
        }

        self.write_chroma_intra_pred(
            mb_x,
            chroma_mode,
            above_avail,
            left_halves,
            above_left_avail,
        );
        self.decode_chroma_residual_cabac(cr, st, mb_idx, mb_x, cbp_chroma, qp_y, true, sp);
        self.mark_coded(mb_idx, MbType::Intra, qp_y);
        Ok(CabacMbResult::Decoded)
    }

    /// Decode an I_PCM macroblock: its samples follow, not entropy coded.
    #[cold]
    #[inline(never)]
    fn decode_pcm_mb(
        &mut self,
        cr: &mut CabacReader,
        rbsp: &[u8],
        mb_idx: usize,
        mb_x: usize,
        sp: &SliceParams,
    ) -> Result<CabacMbResult, DecodeError> {
        let pcm_pos = cr.pcm_byte_position();
        // Samples of BitDepth bits, MSB first, from the byte position
        let pcm_bytes = rbsp.get(pcm_pos..).unwrap_or(&[]);
        let mut bit = 0usize;
        self.write_pcm_samples(
            || {
                let bd = P::BIT_DEPTH as usize;
                if (bit + bd).div_ceil(8) > pcm_bytes.len() {
                    return None;
                }
                let mut v = 0i32;
                for _ in 0..bd {
                    v = (v << 1) | ((pcm_bytes[bit / 8] >> (7 - bit % 8)) & 1) as i32;
                    bit += 1;
                }
                Some(v)
            },
            mb_x,
            sp.monochrome,
        )?;
        self.nc_luma[mb_idx * 16..][..16].fill(16);
        self.nc_cb[mb_idx * 8..][..8].fill(16);
        self.nc_cr[mb_idx * 8..][..8].fill(16);
        cr.reinit(pcm_pos + bit / 8);
        // mb_qp_delta is absent: QP_Y (and the next MB's prediction) is
        // unchanged; deblocking uses QP 0 for I_PCM (mb_info.qp_y)
        self.last_qp_delta_nonzero = false;
        self.is_i16x16[mb_idx] = true; // I_PCM treated as I16x16 for CABAC context
        self.mb_cbp[mb_idx] = 0x7EF; // all blocks coded, chroma 2 (CABAC contexts)
        self.mark_coded(mb_idx, MbType::Ipcm, 0);
        Ok(CabacMbResult::Decoded)
    }
}
