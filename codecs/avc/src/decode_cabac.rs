//! CABAC macroblock decode — skip detection, mb_type dispatch, residual decode.
#![allow(clippy::needless_range_loop)]

use crate::cabac::CabacReader;
use crate::deblock::MbType;
use crate::error::DecodeError;
use crate::mv_pred::{predict_mv, predict_mv_sub, ref_pic_safe, MbaffCtx};
use crate::neighbor::{
    cabac_amvd, cabac_neighbor_nz_luma, cabac_neighbor_ref, context_mvd, predict_i4x4_mode,
};
use crate::pixel::Pixel;
use crate::reconstruct::{add_4x4, add_8x8, Level, Quad};
use crate::residual::{BLOCK_INDEX_TO_OFFSET, OFFSET_TO_BLOCK};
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
        // For non-P/B, set layout now (field_flag already read).
        // For P/B, layout is set after skip/field_flag handling below.
        if !(sp.is_p_slice || sp.is_b_slice) {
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
            self.set_mb_layout(mb_idx, mb_x, mb_y);
            if is_skip {
                self.mb_skip[mb_idx] = true;
                if sp.is_p_slice {
                    // P_Skip: median MV, ref=0, no residual
                    self.decode_p_skip_mb(mb_idx, mb_x, mb_y, sp);
                } else {
                    // B_Skip: spatial/temporal direct MV + MC, no residual
                    self.decode_b_skip_mb(mb_idx, mb_x, mb_y, sp);
                }
                // A new picture starts with zero MVD and the slice visits
                // each MB once. A continuation can overlap a previous slice.
                let blocks = mb_idx * 16..mb_idx * 16 + 16;
                if !self.fresh_motion {
                    self.mvd_store[blocks.clone()].fill([0, 0]);
                    self.mvd_store_l1[blocks.clone()].fill([0, 0]);
                }
                #[cfg(test)]
                {
                    assert_eq!(self.mvd_store[blocks.clone()], [[0, 0]; 16]);
                    assert_eq!(self.mvd_store_l1[blocks], [[0, 0]; 16]);
                }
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
        if sp.is_p_slice || sp.is_b_slice {
            // Non-skip: decode mb_type
            let raw_mb_type = if sp.is_p_slice {
                cr.decode_p_mb_type(st)
            } else {
                let left_not_direct = if let Some(left) = self.left_mb(mb_idx) {
                    !self.mb_is_direct[left]
                } else {
                    false
                };
                let top_not_direct = if let Some(above) = self.above_mb(mb_idx) {
                    !self.mb_is_direct[above]
                } else {
                    false
                };
                cr.decode_b_mb_type(st, left_not_direct, top_not_direct)
            };

            // Check if it's intra-in-P/B
            let intra_limit = if sp.is_p_slice { 5 } else { 23 };
            if raw_mb_type >= intra_limit {
                // Set ref_idx to -1 for all blocks (intra MB)
                for blk in 0..16 {
                    self.ref_idx_store_l0[mb_idx * 16 + blk] = -1;
                    self.ref_idx_store_l1[mb_idx * 16 + blk] = -1;
                }
                let mb_type = raw_mb_type - intra_limit;
                return self.decode_intra_mb(cr, st, rbsp, mb_idx, mb_x, mb_type, sp);
            }

            // Inter MB: decode using CABAC syntax elements
            if sp.is_p_slice {
                // P-slice inter: types 0-4
                let is_p8x8 = raw_mb_type == 3 || raw_mb_type == 4;
                let (part_w, part_h, num_parts) = match raw_mb_type {
                    0 => (16usize, 16usize, 1usize), // P_L0_16x16
                    1 => (16, 8, 2),                 // P_L0_L0_16x8
                    2 => (8, 16, 2),                 // P_L0_L0_8x16
                    3 | 4 => (8, 8, 4),              // P_8x8 / P_8x8ref0
                    _ => unreachable!(),
                };

                let sub_mb_origins = [(0usize, 0usize), (0, 8), (8, 0), (8, 8)];
                let mut sub_mb_types = [0u32; 4];
                if is_p8x8 {
                    // Sub-MB types
                    for smt in &mut sub_mb_types {
                        *smt = cr.decode_p_sub_mb_type(st);
                    }
                    // Parse ref_idx
                    let mut sub_ref = [0i8; 4];
                    if raw_mb_type == 3 {
                        for (smb, sr) in sub_ref.iter_mut().enumerate() {
                            if self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active) > 1 {
                                let (sy, sx) = sub_mb_origins[smb];
                                let (left_ref, top_ref) = cabac_neighbor_ref(
                                    self.ref_idx_store_l0,
                                    mb_idx,
                                    self.mb_width as usize,
                                    sy,
                                    sx,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mb_is_direct,
                                    self.blk_is_direct,
                                    sp.is_b_slice,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                *sr = cr.decode_ref_idx(st, left_ref, top_ref);
                            }
                            // Write ref_idx immediately for neighbor context
                            let (sy, sx) = sub_mb_origins[smb];
                            for r in (0..8).step_by(4) {
                                for c in (0..8).step_by(4) {
                                    let lr = (sy + r) / 4;
                                    let lc = (sx + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.ref_idx_store_l0[mb_idx * 16 + blk] = *sr;
                                }
                            }
                        }
                    }
                    // Parse MVDs and reconstruct
                    for smb in 0..4 {
                        let (sy, sx) = sub_mb_origins[smb];
                        let ref_idx = sub_ref[smb];
                        let sub_parts_layout: &[(usize, usize, usize, usize)] =
                            match sub_mb_types[smb] {
                                0 => &[(0, 0, 8, 8)],
                                1 => &[(0, 0, 8, 4), (0, 4, 8, 4)],
                                2 => &[(0, 0, 4, 8), (4, 0, 4, 8)],
                                3 => &[(0, 0, 4, 4), (4, 0, 4, 4), (0, 4, 4, 4), (4, 4, 4, 4)],
                                _ => return Err(DecodeError::from("invalid sub_mb_type")),
                            };
                        for &(dx, dy, spw, sph) in sub_parts_layout {
                            let px = sx + dx;
                            let py = sy + dy;
                            let [amvd_x, amvd_y] = cabac_amvd(
                                self.mvd_store,
                                mb_idx,
                                self.mb_width as usize,
                                py,
                                px,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                            let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
                            let (mvp_x, mvp_y) = predict_mv_sub(
                                self.mv_store_l0,
                                self.ref_idx_store_l0,
                                mb_idx,
                                self.mb_width as usize,
                                px,
                                py,
                                spw,
                                sph,
                                ref_idx,
                                self.mb_slice_id,
                                self.this_slice_id,
                                MbaffCtx {
                                    mbaff: self.mbaff,
                                    mb_field_decoding: self.mb_field_decoding,
                                },
                            );
                            let mv = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                            for r in (0..sph).step_by(4) {
                                for c in (0..spw).step_by(4) {
                                    let lr = (py + r) / 4;
                                    let lc = (px + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l0[mb_idx * 16 + blk] = mv;
                                    self.ref_idx_store_l0[mb_idx * 16 + blk] = ref_idx;
                                    self.mvd_store[mb_idx * 16 + blk] = context_mvd(mvd_x, mvd_y);
                                }
                            }
                            // MC
                            let ref_pic = sp
                                .ref_pic_list
                                .get(self.frame_ref_idx(mb_idx, ref_idx) as usize)
                                .or_else(|| sp.ref_pic_list.last())
                                .ok_or(DecodeError::InvalidSyntax(
                                    "P-slice references empty ref_pic_list",
                                ))?;
                            self.predict_part(
                                mb_idx,
                                mb_x,
                                mb_y,
                                sp,
                                (px, py, spw, sph),
                                Some((&**ref_pic, ref_idx, mv)),
                                None,
                            );
                        }
                    }
                } else {
                    // P_L0_16x16, P16x8, P8x16
                    let mut part_ref = [0i8; 2];
                    for (p, ref_entry) in part_ref.iter_mut().enumerate().take(num_parts) {
                        if self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active) > 1 {
                            let (py_off, px_off) = match raw_mb_type {
                                1 => (p * 8, 0),
                                2 => (0, p * 8),
                                _ => (0, 0),
                            };
                            let (left_ref, top_ref) = cabac_neighbor_ref(
                                self.ref_idx_store_l0,
                                mb_idx,
                                self.mb_width as usize,
                                py_off,
                                px_off,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mb_is_direct,
                                self.blk_is_direct,
                                sp.is_b_slice,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            *ref_entry = cr.decode_ref_idx(st, left_ref, top_ref);
                        }
                        // Write ref_idx to store immediately so the next
                        // partition can see it as a neighbor.
                        let (py_off, px_off) = match raw_mb_type {
                            1 => (p * 8, 0),
                            2 => (0, p * 8),
                            _ => (0, 0),
                        };
                        for r in (0..part_h).step_by(4) {
                            for c in (0..part_w).step_by(4) {
                                let lr = (py_off + r) / 4;
                                let lc = (px_off + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l0[mb_idx * 16 + blk] = *ref_entry;
                            }
                        }
                    }
                    for p in 0..num_parts {
                        let (py_off, px_off) = match raw_mb_type {
                            1 => (p * 8, 0),
                            2 => (0, p * 8),
                            _ => (0, 0),
                        };
                        let [amvd_x, amvd_y] = cabac_amvd(
                            self.mvd_store,
                            mb_idx,
                            self.mb_width as usize,
                            py_off,
                            px_off,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                        let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
                        let (mvp_x, mvp_y) = predict_mv(
                            self.mv_store_l0,
                            self.ref_idx_store_l0,
                            mb_idx,
                            self.mb_width as usize,
                            p,
                            part_w,
                            part_h,
                            part_ref[p],
                            self.mb_slice_id,
                            self.this_slice_id,
                            MbaffCtx {
                                mbaff: self.mbaff,
                                mb_field_decoding: self.mb_field_decoding,
                            },
                        );
                        let mv = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                        // Store MV, ref, and MVD
                        for r in (0..part_h).step_by(4) {
                            for c in (0..part_w).step_by(4) {
                                let lr = (py_off + r) / 4;
                                let lc = (px_off + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.mv_store_l0[mb_idx * 16 + blk] = mv;
                                self.ref_idx_store_l0[mb_idx * 16 + blk] = part_ref[p];
                                self.mvd_store[mb_idx * 16 + blk] = context_mvd(mvd_x, mvd_y);
                            }
                        }

                        // MC
                        let ref_pic = sp
                            .ref_pic_list
                            .get(self.frame_ref_idx(mb_idx, part_ref[p]) as usize)
                            .or_else(|| sp.ref_pic_list.last())
                            .ok_or(DecodeError::InvalidSyntax(
                                "P 16x8/8x16 references empty ref_pic_list",
                            ))?;
                        self.predict_part(
                            mb_idx,
                            mb_x,
                            mb_y,
                            sp,
                            (px_off, py_off, part_w, part_h),
                            Some((&**ref_pic, part_ref[p], mv)),
                            None,
                        );
                    }
                }

                // Residual (inter uses CBP_INTER_TABLE equivalent from CABAC)
                let (left_cbp, top_cbp, left_cbp_c, top_cbp_c) =
                    self.cabac_cbp_context(mb_idx, false);
                let cbp_luma = cr.decode_cbp_luma(st, left_cbp, top_cbp);
                let cbp_chroma = if sp.monochrome {
                    0
                } else {
                    cr.decode_cbp_chroma(st, left_cbp_c, top_cbp_c)
                };
                self.mb_cbp[mb_idx] = (cbp_luma as u16) | ((cbp_chroma as u16) << 4);
                // 8x8 transform flag for inter MBs (spec 7.3.5).
                // Only present when noSubMbPartSizeLessThan8x8Flag is true.
                // For P_8x8, this requires all sub_mb_types to be 0 (8x8 sub-partitions).
                let no_sub_less_than_8x8 = if is_p8x8 {
                    sub_mb_types.iter().all(|&smt| smt == 0)
                } else {
                    true // P_16x16, P_16x8, P_8x16 always have partitions >= 8x8
                };
                let use_8x8_inter =
                    if sp.transform_8x8_mode_flag && cbp_luma != 0 && no_sub_less_than_8x8 {
                        let nts = {
                            let left = if let Some(left) = self.left_mb(mb_idx) {
                                self.mb_is_8x8dct[left] as usize
                            } else {
                                0
                            };
                            let top = if let Some(above) = self.above_mb(mb_idx) {
                                self.mb_is_8x8dct[above] as usize
                            } else {
                                0
                            };
                            left + top
                        };
                        cr.get_cabac(&mut st[399 + nts]) != 0
                    } else {
                        false
                    };
                self.mb_is_8x8dct[mb_idx] = use_8x8_inter;

                let qp_y = if cbp_luma != 0 || cbp_chroma != 0 {
                    let delta = cr.decode_mb_qp_delta(st, self.last_qp_delta_nonzero);
                    self.last_qp_delta_nonzero = delta != 0;
                    self.next_qp(delta)
                } else {
                    self.last_qp_delta_nonzero = false;
                    self.prev_mb_qp
                };
                self.prev_mb_qp = qp_y;
                // Decode and add luma residual
                self.add_inter_luma_residual(
                    cr,
                    st,
                    mb_idx,
                    mb_x,
                    cbp_luma,
                    use_8x8_inter,
                    qp_y,
                    sp,
                );

                // Chroma residual
                self.decode_chroma_residual_cabac(
                    cr, st, mb_idx, mb_x, cbp_chroma, qp_y, false, sp,
                );

                self.mark_coded(mb_idx, MbType::Inter, qp_y);
                return Ok(CabacMbResult::Decoded);
            } else {
                // B-slice inter with CABAC
                // raw_mb_type mapping (from decode_b_mb_type):
                // 0: B_Direct_16x16
                // 1: B_L0_16x16, 2: B_L1_16x16, 3: B_Bi_16x16
                // 4-21: B 16x8/8x16 partition variants
                // 22: B_8x8
                // Track whether all sub-partitions are >= 8x8 (for transform_size_8x8_flag)
                let mut no_sub_less_than_8x8_b = true;

                #[rustfmt::skip]
                #[allow(clippy::type_complexity)]
                const B_PART_TABLE: [(usize, usize, [(bool, bool); 2]); 18] = [
                    (16, 8, [(true,false),(true,false)]),  // 4: B_L0_L0_16x8
                    (8, 16, [(true,false),(true,false)]),  // 5: B_L0_L0_8x16
                    (16, 8, [(false,true),(false,true)]),  // 6: B_L1_L1_16x8
                    (8, 16, [(false,true),(false,true)]),  // 7: B_L1_L1_8x16
                    (16, 8, [(true,false),(false,true)]),  // 8: B_L0_L1_16x8
                    (8, 16, [(true,false),(false,true)]),  // 9: B_L0_L1_8x16
                    (16, 8, [(false,true),(true,false)]),  // 10: B_L1_L0_16x8
                    (8, 16, [(false,true),(true,false)]),  // 11: B_L1_L0_8x16
                    (16, 8, [(true,false),(true,true)]),   // 12: B_L0_Bi_16x8
                    (8, 16, [(true,false),(true,true)]),   // 13: B_L0_Bi_8x16
                    (16, 8, [(false,true),(true,true)]),   // 14: B_L1_Bi_16x8
                    (8, 16, [(false,true),(true,true)]),   // 15: B_L1_Bi_8x16
                    (16, 8, [(true,true),(true,false)]),   // 16: B_Bi_L0_16x8
                    (8, 16, [(true,true),(true,false)]),   // 17: B_Bi_L0_8x16
                    (16, 8, [(true,true),(false,true)]),   // 18: B_Bi_L1_16x8
                    (8, 16, [(true,true),(false,true)]),   // 19: B_Bi_L1_8x16
                    (16, 8, [(true,true),(true,true)]),    // 20: B_Bi_Bi_16x8
                    (8, 16, [(true,true),(true,true)]),    // 21: B_Bi_Bi_8x16
                ];

                #[rustfmt::skip]
                const B_SUB_TABLE: [(usize, usize, bool, bool); 13] = [
                    (8, 8, false, false), // 0: B_Direct_8x8
                    (8, 8, true, false),  // 1: B_L0_8x8
                    (8, 8, false, true),  // 2: B_L1_8x8
                    (8, 8, true, true),   // 3: B_Bi_8x8
                    (8, 4, true, false),  // 4: B_L0_8x4
                    (4, 8, true, false),  // 5: B_L0_4x8
                    (8, 4, false, true),  // 6: B_L1_8x4
                    (4, 8, false, true),  // 7: B_L1_4x8
                    (8, 4, true, true),   // 8: B_Bi_8x4
                    (4, 8, true, true),   // 9: B_Bi_4x8
                    (4, 4, true, false),  // 10: B_L0_4x4
                    (4, 4, false, true),  // 11: B_L1_4x4
                    (4, 4, true, true),   // 12: B_Bi_4x4
                ];

                #[derive(Clone, Copy, Default)]
                struct BSubPart {
                    x: usize,
                    y: usize,
                    w: usize,
                    h: usize,
                    ref_idx_l0: i8,
                    ref_idx_l1: i8,
                    mv_l0: [i16; 2],
                    mv_l1: [i16; 2],
                    pred_l0: bool,
                    pred_l1: bool,
                }
                let mut b_sub_parts = [BSubPart::default(); 16];
                let mut b_sub_count = 0usize;

                if raw_mb_type == 0 {
                    // B_Direct_16x16: derive MVs per 4x4 block
                    self.mb_is_direct[mb_idx] = true;
                    for blk in 0..16 {
                        self.blk_is_direct[mb_idx * 16 + blk] = true;
                    }
                    if !sp.direct_8x8_inference_flag {
                        no_sub_less_than_8x8_b = false;
                    }
                    self.derive_direct_mvs(mb_idx, 0, 16, sp);
                    // B_Direct has zero MVD
                    for blk in 0..16 {
                        self.mvd_store[mb_idx * 16 + blk] = [0, 0];
                        self.mvd_store_l1[mb_idx * 16 + blk] = [0, 0];
                    }
                    // Build sub_parts, coalescing per-8x8 when MVs are uniform
                    let base = mb_idx * 16;
                    for i8x8 in 0..4 {
                        let blk0 = i8x8 * 4;
                        let mv0 = self.mv_store_l0[base + blk0];
                        let mv1 = self.mv_store_l1[base + blk0];
                        let r0 = self.ref_idx_store_l0[base + blk0];
                        let r1 = self.ref_idx_store_l1[base + blk0];
                        let uniform = (1..4).all(|sub| {
                            let b = blk0 + sub;
                            self.mv_store_l0[base + b] == mv0
                                && self.mv_store_l1[base + b] == mv1
                                && self.ref_idx_store_l0[base + b] == r0
                                && self.ref_idx_store_l1[base + b] == r1
                        });
                        let (blk_row, blk_col) = BLOCK_INDEX_TO_OFFSET[blk0];
                        if uniform {
                            b_sub_parts[b_sub_count] = BSubPart {
                                x: blk_col,
                                y: blk_row,
                                w: 8,
                                h: 8,
                                ref_idx_l0: r0,
                                ref_idx_l1: r1,
                                mv_l0: mv0,
                                mv_l1: mv1,
                                pred_l0: r0 >= 0,
                                pred_l1: r1 >= 0,
                            };
                            b_sub_count += 1;
                        } else {
                            for sub in 0..4 {
                                let b = blk0 + sub;
                                let (br, bc) = BLOCK_INDEX_TO_OFFSET[b];
                                let rl0 = self.ref_idx_store_l0[base + b];
                                let rl1 = self.ref_idx_store_l1[base + b];
                                b_sub_parts[b_sub_count] = BSubPart {
                                    x: bc,
                                    y: br,
                                    w: 4,
                                    h: 4,
                                    ref_idx_l0: rl0,
                                    ref_idx_l1: rl1,
                                    mv_l0: self.mv_store_l0[base + b],
                                    mv_l1: self.mv_store_l1[base + b],
                                    pred_l0: rl0 >= 0,
                                    pred_l1: rl1 >= 0,
                                };
                                b_sub_count += 1;
                            }
                        }
                    }
                } else if raw_mb_type <= 3 {
                    // B_L0_16x16 (1), B_L1_16x16 (2), B_Bi_16x16 (3)
                    let pred_l0 = raw_mb_type == 1 || raw_mb_type == 3;
                    let pred_l1 = raw_mb_type == 2 || raw_mb_type == 3;

                    let mut ref_l0 = 0i8;
                    let mut ref_l1 = 0i8;

                    if pred_l0 && self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active) > 1 {
                        let (left_ref, top_ref) = cabac_neighbor_ref(
                            self.ref_idx_store_l0,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            0,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mb_is_direct,
                            self.blk_is_direct,
                            sp.is_b_slice,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        ref_l0 = cr.decode_ref_idx(st, left_ref, top_ref);
                    }
                    if pred_l1 && self.effective_num_ref(mb_idx, sp.num_ref_idx_l1_active) > 1 {
                        let (left_ref, top_ref) = cabac_neighbor_ref(
                            self.ref_idx_store_l1,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            0,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mb_is_direct,
                            self.blk_is_direct,
                            sp.is_b_slice,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        ref_l1 = cr.decode_ref_idx(st, left_ref, top_ref);
                    }

                    let mut mv_l0 = [0i16; 2];
                    let mut mv_l1 = [0i16; 2];

                    if pred_l0 {
                        let [amvd_x, amvd_y] = cabac_amvd(
                            self.mvd_store,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            0,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                        let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
                        let (mvp_x, mvp_y) = predict_mv(
                            self.mv_store_l0,
                            self.ref_idx_store_l0,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            16,
                            16,
                            ref_l0,
                            self.mb_slice_id,
                            self.this_slice_id,
                            MbaffCtx {
                                mbaff: self.mbaff,
                                mb_field_decoding: self.mb_field_decoding,
                            },
                        );
                        mv_l0 = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                        for blk in 0..16 {
                            self.mv_store_l0[mb_idx * 16 + blk] = mv_l0;
                            self.ref_idx_store_l0[mb_idx * 16 + blk] = ref_l0;
                            self.mvd_store[mb_idx * 16 + blk] = context_mvd(mvd_x, mvd_y);
                        }
                    }
                    if pred_l1 {
                        let [amvd_x, amvd_y] = cabac_amvd(
                            self.mvd_store_l1,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            0,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                        let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
                        let (mvp_x, mvp_y) = predict_mv(
                            self.mv_store_l1,
                            self.ref_idx_store_l1,
                            mb_idx,
                            self.mb_width as usize,
                            0,
                            16,
                            16,
                            ref_l1,
                            self.mb_slice_id,
                            self.this_slice_id,
                            MbaffCtx {
                                mbaff: self.mbaff,
                                mb_field_decoding: self.mb_field_decoding,
                            },
                        );
                        mv_l1 = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                        for blk in 0..16 {
                            self.mv_store_l1[mb_idx * 16 + blk] = mv_l1;
                            self.ref_idx_store_l1[mb_idx * 16 + blk] = ref_l1;
                            self.mvd_store_l1[mb_idx * 16 + blk] = context_mvd(mvd_x, mvd_y);
                        }
                    }

                    // Set default ref_idx for inactive list
                    if !pred_l0 {
                        for blk in 0..16 {
                            self.ref_idx_store_l0[mb_idx * 16 + blk] = -1;
                            self.mv_store_l0[mb_idx * 16 + blk] = [0, 0];
                            self.mvd_store[mb_idx * 16 + blk] = [0, 0];
                        }
                    }
                    if !pred_l1 {
                        for blk in 0..16 {
                            self.ref_idx_store_l1[mb_idx * 16 + blk] = -1;
                            self.mv_store_l1[mb_idx * 16 + blk] = [0, 0];
                            self.mvd_store_l1[mb_idx * 16 + blk] = [0, 0];
                        }
                    }

                    b_sub_parts[b_sub_count] = BSubPart {
                        x: 0,
                        y: 0,
                        w: 16,
                        h: 16,
                        ref_idx_l0: if pred_l0 { ref_l0 } else { -1 },
                        ref_idx_l1: if pred_l1 { ref_l1 } else { -1 },
                        mv_l0,
                        mv_l1,
                        pred_l0,
                        pred_l1,
                    };
                    b_sub_count += 1;
                } else if raw_mb_type <= 21 {
                    // B 16x8/8x16 partition variants (mb_type 4-21)
                    let entry = B_PART_TABLE[(raw_mb_type - 4) as usize];
                    let (part_w, part_h) = (entry.0, entry.1);
                    let pred_flags = entry.2;

                    // Parse ref_idx: L0 for all partitions, then L1 for all
                    let mut part_ref_l0 = [-1i8; 2];
                    let mut part_ref_l1 = [-1i8; 2];
                    for p in 0..2 {
                        if pred_flags[p].0 {
                            if self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active) > 1 {
                                let (py_off, px_off) =
                                    if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                                let (left_ref, top_ref) = cabac_neighbor_ref(
                                    self.ref_idx_store_l0,
                                    mb_idx,
                                    self.mb_width as usize,
                                    py_off,
                                    px_off,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mb_is_direct,
                                    self.blk_is_direct,
                                    sp.is_b_slice,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                part_ref_l0[p] = cr.decode_ref_idx(st, left_ref, top_ref);
                            } else {
                                part_ref_l0[p] = 0;
                            }
                        }
                        // Write L0 ref_idx immediately for neighbor context
                        let (py_off, px_off) = if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                        for r in (0..part_h).step_by(4) {
                            for c in (0..part_w).step_by(4) {
                                let lr = (py_off + r) / 4;
                                let lc = (px_off + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l0[mb_idx * 16 + blk] = part_ref_l0[p];
                            }
                        }
                    }
                    for p in 0..2 {
                        if pred_flags[p].1 {
                            if self.effective_num_ref(mb_idx, sp.num_ref_idx_l1_active) > 1 {
                                let (py_off, px_off) =
                                    if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                                let (left_ref, top_ref) = cabac_neighbor_ref(
                                    self.ref_idx_store_l1,
                                    mb_idx,
                                    self.mb_width as usize,
                                    py_off,
                                    px_off,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    self.mb_is_direct,
                                    self.blk_is_direct,
                                    sp.is_b_slice,
                                    self.mbaff,
                                    self.mb_field_decoding,
                                );
                                part_ref_l1[p] = cr.decode_ref_idx(st, left_ref, top_ref);
                            } else {
                                part_ref_l1[p] = 0;
                            }
                        }
                        // Write L1 ref_idx immediately for neighbor context
                        let (py_off, px_off) = if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                        for r in (0..part_h).step_by(4) {
                            for c in (0..part_w).step_by(4) {
                                let lr = (py_off + r) / 4;
                                let lc = (px_off + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l1[mb_idx * 16 + blk] = part_ref_l1[p];
                            }
                        }
                    }

                    // Parse MVDs: L0 for all partitions, then L1 for all
                    let mut mv_l0_parts = [[0i16; 2]; 2];
                    let mut mv_l1_parts = [[0i16; 2]; 2];

                    for p in 0..2 {
                        if pred_flags[p].0 {
                            let (py_off, px_off) =
                                if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                            // Store ref_idx before MV prediction
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.ref_idx_store_l0[mb_idx * 16 + blk] = part_ref_l0[p];
                                }
                            }
                            let [amvd_x, amvd_y] = cabac_amvd(
                                self.mvd_store,
                                mb_idx,
                                self.mb_width as usize,
                                py_off,
                                px_off,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                            let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
                            let (mvp_x, mvp_y) = predict_mv(
                                self.mv_store_l0,
                                self.ref_idx_store_l0,
                                mb_idx,
                                self.mb_width as usize,
                                p,
                                part_w,
                                part_h,
                                part_ref_l0[p],
                                self.mb_slice_id,
                                self.this_slice_id,
                                MbaffCtx {
                                    mbaff: self.mbaff,
                                    mb_field_decoding: self.mb_field_decoding,
                                },
                            );
                            mv_l0_parts[p] = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                            // Store MV and MVD immediately for partition 1 prediction
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l0[mb_idx * 16 + blk] = mv_l0_parts[p];
                                    self.mvd_store[mb_idx * 16 + blk] = context_mvd(mvd_x, mvd_y);
                                }
                            }
                        } else {
                            // Inactive L0: set ref_idx = -1, zero MV and MVD
                            let (py_off, px_off) =
                                if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.ref_idx_store_l0[mb_idx * 16 + blk] = -1;
                                    self.mv_store_l0[mb_idx * 16 + blk] = [0, 0];
                                    self.mvd_store[mb_idx * 16 + blk] = [0, 0];
                                }
                            }
                        }
                    }

                    for p in 0..2 {
                        if pred_flags[p].1 {
                            let (py_off, px_off) =
                                if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                            // Store ref_idx before MV prediction
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.ref_idx_store_l1[mb_idx * 16 + blk] = part_ref_l1[p];
                                }
                            }
                            let [amvd_x, amvd_y] = cabac_amvd(
                                self.mvd_store_l1,
                                mb_idx,
                                self.mb_width as usize,
                                py_off,
                                px_off,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                            let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
                            let (mvp_x, mvp_y) = predict_mv(
                                self.mv_store_l1,
                                self.ref_idx_store_l1,
                                mb_idx,
                                self.mb_width as usize,
                                p,
                                part_w,
                                part_h,
                                part_ref_l1[p],
                                self.mb_slice_id,
                                self.this_slice_id,
                                MbaffCtx {
                                    mbaff: self.mbaff,
                                    mb_field_decoding: self.mb_field_decoding,
                                },
                            );
                            mv_l1_parts[p] = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l1[mb_idx * 16 + blk] = mv_l1_parts[p];
                                    self.mvd_store_l1[mb_idx * 16 + blk] =
                                        context_mvd(mvd_x, mvd_y);
                                }
                            }
                        } else {
                            // Inactive L1: set ref_idx = -1, zero MV and MVD
                            let (py_off, px_off) =
                                if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                            for r in (0..part_h).step_by(4) {
                                for c in (0..part_w).step_by(4) {
                                    let lr = (py_off + r) / 4;
                                    let lc = (px_off + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.ref_idx_store_l1[mb_idx * 16 + blk] = -1;
                                    self.mv_store_l1[mb_idx * 16 + blk] = [0, 0];
                                    self.mvd_store_l1[mb_idx * 16 + blk] = [0, 0];
                                }
                            }
                        }
                    }

                    // Build sub_parts for MC
                    for p in 0..2 {
                        let (py_off, px_off) = if part_h == 8 { (p * 8, 0) } else { (0, p * 8) };
                        b_sub_parts[b_sub_count] = BSubPart {
                            x: px_off,
                            y: py_off,
                            w: part_w,
                            h: part_h,
                            ref_idx_l0: part_ref_l0[p],
                            ref_idx_l1: part_ref_l1[p],
                            mv_l0: mv_l0_parts[p],
                            mv_l1: mv_l1_parts[p],
                            pred_l0: pred_flags[p].0,
                            pred_l1: pred_flags[p].1,
                        };
                        b_sub_count += 1;
                    }
                } else if raw_mb_type == 22 {
                    // B_8x8
                    let sub_mb_origins = [(0usize, 0usize), (0, 8), (8, 0), (8, 8)];
                    let mut sub_mb_types = [0u32; 4];
                    for smt in &mut sub_mb_types {
                        *smt = cr.decode_b_sub_mb_type(st);
                    }
                    // Check if any sub-partition is smaller than 8x8
                    // (sub_mb_types 0-3 are 8x8; 4+ are sub-8x8)
                    // B_Direct_8x8 (smt==0) uses 4x4 when direct_8x8_inference_flag=0
                    if sub_mb_types
                        .iter()
                        .any(|&smt| smt > 3 || (smt == 0 && !sp.direct_8x8_inference_flag))
                    {
                        no_sub_less_than_8x8_b = false;
                    }

                    // Parse ref_idx: L0 for all sub-MBs, then L1
                    let mut sub_ref_l0 = [-1i8; 4];
                    let mut sub_ref_l1 = [-1i8; 4];
                    for smb in 0..4 {
                        if sub_mb_types[smb] == 0 {
                            // B_Direct_8x8: don't decode ref, keep -1
                        } else {
                            let (_, _, pl0, _) = B_SUB_TABLE[sub_mb_types[smb] as usize];
                            if pl0 {
                                if self.effective_num_ref(mb_idx, sp.num_ref_idx_l0_active) > 1 {
                                    let (sy, sx) = sub_mb_origins[smb];
                                    let (left_ref, top_ref) = cabac_neighbor_ref(
                                        self.ref_idx_store_l0,
                                        mb_idx,
                                        self.mb_width as usize,
                                        sy,
                                        sx,
                                        self.mb_slice_id,
                                        self.this_slice_id,
                                        self.mb_is_direct,
                                        self.blk_is_direct,
                                        sp.is_b_slice,
                                        self.mbaff,
                                        self.mb_field_decoding,
                                    );
                                    sub_ref_l0[smb] = cr.decode_ref_idx(st, left_ref, top_ref);
                                } else {
                                    sub_ref_l0[smb] = 0;
                                }
                            }
                        }
                        // Write L0 ref_idx immediately for neighbor context
                        let (sy, sx) = sub_mb_origins[smb];
                        for r in (0..8).step_by(4) {
                            for c in (0..8).step_by(4) {
                                let lr = (sy + r) / 4;
                                let lc = (sx + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l0[mb_idx * 16 + blk] = sub_ref_l0[smb];
                            }
                        }
                    }
                    for smb in 0..4 {
                        if sub_mb_types[smb] == 0 {
                            // B_Direct_8x8: don't decode ref
                        } else {
                            let (_, _, _, pl1) = B_SUB_TABLE[sub_mb_types[smb] as usize];
                            if pl1 {
                                if self.effective_num_ref(mb_idx, sp.num_ref_idx_l1_active) > 1 {
                                    let (sy, sx) = sub_mb_origins[smb];
                                    let (left_ref, top_ref) = cabac_neighbor_ref(
                                        self.ref_idx_store_l1,
                                        mb_idx,
                                        self.mb_width as usize,
                                        sy,
                                        sx,
                                        self.mb_slice_id,
                                        self.this_slice_id,
                                        self.mb_is_direct,
                                        self.blk_is_direct,
                                        sp.is_b_slice,
                                        self.mbaff,
                                        self.mb_field_decoding,
                                    );
                                    sub_ref_l1[smb] = cr.decode_ref_idx(st, left_ref, top_ref);
                                } else {
                                    sub_ref_l1[smb] = 0;
                                }
                            }
                        }
                        // Write L1 ref_idx immediately for neighbor context
                        let (sy, sx) = sub_mb_origins[smb];
                        for r in (0..8).step_by(4) {
                            for c in (0..8).step_by(4) {
                                let lr = (sy + r) / 4;
                                let lc = (sx + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l1[mb_idx * 16 + blk] = sub_ref_l1[smb];
                            }
                        }
                    }

                    // Store ref_idx into cache for MV prediction
                    for smb in 0..4 {
                        let (sy, sx) = sub_mb_origins[smb];
                        for r in (0..8).step_by(4) {
                            for c in (0..8).step_by(4) {
                                let lr = (sy + r) / 4;
                                let lc = (sx + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.ref_idx_store_l0[mb_idx * 16 + blk] = sub_ref_l0[smb];
                                self.ref_idx_store_l1[mb_idx * 16 + blk] = sub_ref_l1[smb];
                            }
                        }
                    }

                    // Derive B_Direct_8x8 MVs per 4x4 block BEFORE MVD parsing
                    for (smb, &smt) in sub_mb_types.iter().enumerate() {
                        if smt != 0 {
                            continue;
                        }
                        self.derive_direct_mvs(mb_idx, smb * 4, 4, sp);
                        // B_Direct_8x8 has zero MVD
                        let (sy, sx) = sub_mb_origins[smb];
                        for r in (0..8).step_by(4) {
                            for c in (0..8).step_by(4) {
                                let lr = (sy + r) / 4;
                                let lc = (sx + c) / 4;
                                let blk = OFFSET_TO_BLOCK[lr][lc];
                                self.mvd_store[mb_idx * 16 + blk] = [0, 0];
                                self.mvd_store_l1[mb_idx * 16 + blk] = [0, 0];
                                self.blk_is_direct[mb_idx * 16 + blk] = true;
                            }
                        }
                    }

                    // Collect sub-partition layouts
                    #[derive(Clone, Copy)]
                    struct BSubLayout {
                        smb: usize,
                        sub_w: usize,
                        sub_h: usize,
                        pl0: bool,
                        pl1: bool,
                        offsets: [(usize, usize); 4],
                        num_offsets: usize,
                    }
                    let mut layouts = [BSubLayout {
                        smb: 0,
                        sub_w: 0,
                        sub_h: 0,
                        pl0: false,
                        pl1: false,
                        offsets: [(0, 0); 4],
                        num_offsets: 0,
                    }; 4];
                    let mut layout_count = 0usize;
                    for (smb, &smt_val) in sub_mb_types.iter().enumerate() {
                        let smt = smt_val as usize;
                        if smt == 0 {
                            layouts[layout_count] = BSubLayout {
                                smb,
                                sub_w: 8,
                                sub_h: 8,
                                pl0: false,
                                pl1: false,
                                offsets: [(0, 0), (0, 0), (0, 0), (0, 0)],
                                num_offsets: 1,
                            };
                            layout_count += 1;
                            continue;
                        }
                        let (sub_w, sub_h, pl0, pl1) = B_SUB_TABLE[smt];
                        let (offsets, num_offsets) = match (sub_w, sub_h) {
                            (8, 8) => ([(0, 0), (0, 0), (0, 0), (0, 0)], 1),
                            (8, 4) => ([(0, 0), (0, 4), (0, 0), (0, 0)], 2),
                            (4, 8) => ([(0, 0), (4, 0), (0, 0), (0, 0)], 2),
                            (4, 4) => ([(0, 0), (4, 0), (0, 4), (4, 4)], 4),
                            _ => unreachable!(),
                        };
                        layouts[layout_count] = BSubLayout {
                            smb,
                            sub_w,
                            sub_h,
                            pl0,
                            pl1,
                            offsets,
                            num_offsets,
                        };
                        layout_count += 1;
                    }

                    // Parse L0 MVDs
                    for li in 0..layout_count {
                        let layout = &layouts[li];
                        if sub_mb_types[layout.smb] == 0 {
                            continue;
                        }
                        if !layout.pl0 {
                            // Zero MV/MVD for inactive L0
                            let (sy, sx) = sub_mb_origins[layout.smb];
                            for r in (0..8).step_by(4) {
                                for c in (0..8).step_by(4) {
                                    let lr = (sy + r) / 4;
                                    let lc = (sx + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l0[mb_idx * 16 + blk] = [0, 0];
                                    self.mvd_store[mb_idx * 16 + blk] = [0, 0];
                                }
                            }
                            continue;
                        }
                        let (sy, sx) = sub_mb_origins[layout.smb];
                        for oi in 0..layout.num_offsets {
                            let (dx, dy) = layout.offsets[oi];
                            let px = sx + dx;
                            let py = sy + dy;
                            let [amvd_x, amvd_y] = cabac_amvd(
                                self.mvd_store,
                                mb_idx,
                                self.mb_width as usize,
                                py,
                                px,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                            let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
                            let (mvp_x, mvp_y) = predict_mv_sub(
                                self.mv_store_l0,
                                self.ref_idx_store_l0,
                                mb_idx,
                                self.mb_width as usize,
                                px,
                                py,
                                layout.sub_w,
                                layout.sub_h,
                                sub_ref_l0[layout.smb],
                                self.mb_slice_id,
                                self.this_slice_id,
                                MbaffCtx {
                                    mbaff: self.mbaff,
                                    mb_field_decoding: self.mb_field_decoding,
                                },
                            );
                            let mv = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                            for r in (0..layout.sub_h).step_by(4) {
                                for c in (0..layout.sub_w).step_by(4) {
                                    let lr = (py + r) / 4;
                                    let lc = (px + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l0[mb_idx * 16 + blk] = mv;
                                    self.mvd_store[mb_idx * 16 + blk] = context_mvd(mvd_x, mvd_y);
                                }
                            }
                        }
                    }

                    // Parse L1 MVDs
                    for li in 0..layout_count {
                        let layout = &layouts[li];
                        if sub_mb_types[layout.smb] == 0 {
                            continue;
                        }
                        if !layout.pl1 {
                            // Zero MV/MVD for inactive L1
                            let (sy, sx) = sub_mb_origins[layout.smb];
                            for r in (0..8).step_by(4) {
                                for c in (0..8).step_by(4) {
                                    let lr = (sy + r) / 4;
                                    let lc = (sx + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l1[mb_idx * 16 + blk] = [0, 0];
                                    self.mvd_store_l1[mb_idx * 16 + blk] = [0, 0];
                                }
                            }
                            continue;
                        }
                        let (sy, sx) = sub_mb_origins[layout.smb];
                        for oi in 0..layout.num_offsets {
                            let (dx, dy) = layout.offsets[oi];
                            let px = sx + dx;
                            let py = sy + dy;
                            let [amvd_x, amvd_y] = cabac_amvd(
                                self.mvd_store_l1,
                                mb_idx,
                                self.mb_width as usize,
                                py,
                                px,
                                self.mb_slice_id,
                                self.this_slice_id,
                                self.mbaff,
                                self.mb_field_decoding,
                            );
                            let mvd_x = cr.decode_mvd_comp(st, 40, amvd_x) as i16;
                            let mvd_y = cr.decode_mvd_comp(st, 47, amvd_y) as i16;
                            let (mvp_x, mvp_y) = predict_mv_sub(
                                self.mv_store_l1,
                                self.ref_idx_store_l1,
                                mb_idx,
                                self.mb_width as usize,
                                px,
                                py,
                                layout.sub_w,
                                layout.sub_h,
                                sub_ref_l1[layout.smb],
                                self.mb_slice_id,
                                self.this_slice_id,
                                MbaffCtx {
                                    mbaff: self.mbaff,
                                    mb_field_decoding: self.mb_field_decoding,
                                },
                            );
                            let mv = [mvp_x.wrapping_add(mvd_x), mvp_y.wrapping_add(mvd_y)];
                            for r in (0..layout.sub_h).step_by(4) {
                                for c in (0..layout.sub_w).step_by(4) {
                                    let lr = (py + r) / 4;
                                    let lc = (px + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    self.mv_store_l1[mb_idx * 16 + blk] = mv;
                                    self.mvd_store_l1[mb_idx * 16 + blk] =
                                        context_mvd(mvd_x, mvd_y);
                                }
                            }
                        }
                    }

                    // Build sub_parts from stored MVs
                    for li in 0..layout_count {
                        let layout = &layouts[li];
                        let (sy, sx) = sub_mb_origins[layout.smb];
                        if sub_mb_types[layout.smb] == 0 {
                            // B_Direct_8x8: per-4x4-block sub_parts
                            let base = mb_idx * 16;
                            for r in (0..8).step_by(4) {
                                for c in (0..8).step_by(4) {
                                    let lr = (sy + r) / 4;
                                    let lc = (sx + c) / 4;
                                    let blk = OFFSET_TO_BLOCK[lr][lc];
                                    let ri_l0 = self.ref_idx_store_l0[base + blk];
                                    let ri_l1 = self.ref_idx_store_l1[base + blk];
                                    b_sub_parts[b_sub_count] = BSubPart {
                                        x: sx + c,
                                        y: sy + r,
                                        w: 4,
                                        h: 4,
                                        ref_idx_l0: ri_l0,
                                        ref_idx_l1: ri_l1,
                                        mv_l0: self.mv_store_l0[base + blk],
                                        mv_l1: self.mv_store_l1[base + blk],
                                        pred_l0: ri_l0 >= 0,
                                        pred_l1: ri_l1 >= 0,
                                    };
                                    b_sub_count += 1;
                                }
                            }
                        } else {
                            let smt = sub_mb_types[layout.smb] as usize;
                            let (_, _, pl0, pl1) = B_SUB_TABLE[smt];
                            for oi in 0..layout.num_offsets {
                                let (dx, dy) = layout.offsets[oi];
                                let px = sx + dx;
                                let py = sy + dy;
                                let blk0 = OFFSET_TO_BLOCK[py / 4][px / 4];
                                let base = mb_idx * 16;
                                b_sub_parts[b_sub_count] = BSubPart {
                                    x: px,
                                    y: py,
                                    w: layout.sub_w,
                                    h: layout.sub_h,
                                    ref_idx_l0: sub_ref_l0[layout.smb],
                                    ref_idx_l1: sub_ref_l1[layout.smb],
                                    mv_l0: self.mv_store_l0[base + blk0],
                                    mv_l1: self.mv_store_l1[base + blk0],
                                    pred_l0: pl0,
                                    pred_l1: pl1,
                                };
                                b_sub_count += 1;
                            }
                        }
                    }
                } else {
                    return Err(DecodeError::InvalidSyntax("invalid CABAC B-slice mb_type"));
                }

                // Motion compensation for all sub-parts
                for sub_part in &b_sub_parts[..b_sub_count] {
                    let m0 = if sub_part.pred_l0 {
                        let pic = ref_pic_safe(
                            sp.ref_pic_list_l0,
                            self.frame_ref_idx(mb_idx, sub_part.ref_idx_l0),
                        )
                        .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                        Some((&**pic, sub_part.ref_idx_l0, sub_part.mv_l0))
                    } else {
                        None
                    };
                    let m1 = if sub_part.pred_l1 {
                        let pic = ref_pic_safe(
                            sp.ref_pic_list_l1,
                            self.frame_ref_idx(mb_idx, sub_part.ref_idx_l1),
                        )
                        .ok_or(DecodeError::InvalidSyntax("empty ref list"))?;
                        Some((&**pic, sub_part.ref_idx_l1, sub_part.mv_l1))
                    } else {
                        None
                    };
                    self.predict_part(
                        mb_idx,
                        mb_x,
                        mb_y,
                        sp,
                        (sub_part.x, sub_part.y, sub_part.w, sub_part.h),
                        m0,
                        m1,
                    );
                }

                // Residual: CABAC CBP + coefficients
                let (left_cbp, top_cbp, left_cbp_c, top_cbp_c) =
                    self.cabac_cbp_context(mb_idx, false);
                let cbp_luma = cr.decode_cbp_luma(st, left_cbp, top_cbp);
                let cbp_chroma = if sp.monochrome {
                    0
                } else {
                    cr.decode_cbp_chroma(st, left_cbp_c, top_cbp_c)
                };
                self.mb_cbp[mb_idx] = (cbp_luma as u16) | ((cbp_chroma as u16) << 4);

                // 8x8 transform flag for B inter MBs (spec 7.3.5).
                // Only present when noSubMbPartSizeLessThan8x8Flag is true.
                let use_8x8_b_inter =
                    if sp.transform_8x8_mode_flag && cbp_luma != 0 && no_sub_less_than_8x8_b {
                        let nts = {
                            let left = if let Some(left) = self.left_mb(mb_idx) {
                                self.mb_is_8x8dct[left] as usize
                            } else {
                                0
                            };
                            let top = if let Some(above) = self.above_mb(mb_idx) {
                                self.mb_is_8x8dct[above] as usize
                            } else {
                                0
                            };
                            left + top
                        };
                        cr.get_cabac(&mut st[399 + nts]) != 0
                    } else {
                        false
                    };
                self.mb_is_8x8dct[mb_idx] = use_8x8_b_inter;

                let qp_y = if cbp_luma != 0 || cbp_chroma != 0 {
                    let delta = cr.decode_mb_qp_delta(st, self.last_qp_delta_nonzero);
                    self.last_qp_delta_nonzero = delta != 0;
                    self.next_qp(delta)
                } else {
                    self.last_qp_delta_nonzero = false;
                    self.prev_mb_qp
                };
                self.prev_mb_qp = qp_y;

                // Luma residual
                self.add_inter_luma_residual(
                    cr,
                    st,
                    mb_idx,
                    mb_x,
                    cbp_luma,
                    use_8x8_b_inter,
                    qp_y,
                    sp,
                );

                // Chroma residual
                self.decode_chroma_residual_cabac(
                    cr, st, mb_idx, mb_x, cbp_chroma, qp_y, false, sp,
                );

                self.mark_coded(mb_idx, MbType::Inter, qp_y);
                return Ok(CabacMbResult::Decoded);
            }
        }

        // I-slice CABAC: decode mb_type
        // Context depends on whether neighbors are I16x16 (not I4x4)
        let left_is_i16 = if let Some(left) = self.left_mb(mb_idx) {
            self.is_i16x16[left]
        } else {
            false
        };
        let top_is_i16 = if let Some(above) = self.above_mb(mb_idx) {
            self.is_i16x16[above]
        } else {
            false
        };
        let mb_type = cr.decode_intra_mb_type(st, 3, left_is_i16, top_is_i16, true);

        self.decode_intra_mb(cr, st, rbsp, mb_idx, mb_x, mb_type, sp)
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
