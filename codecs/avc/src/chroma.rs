//! Chroma macroblock decoding shared by the CAVLC and CABAC paths: residual
//! parsing and reconstruction.

use crate::bitstream::BitstreamReader;
use crate::cabac::CabacReader;
use crate::cavlc::parse_residual_block_cavlc;
use crate::error::DecodeError;
use crate::neighbor::{cabac_neighbor_nz_chroma, compute_nc_chroma};
use crate::pixel::Pixel;
use crate::reconstruct::{Level, Quad};
use crate::residual::{chroma_dc_422, chroma_qp_bd, dequant_chroma_dc, inverse_hadamard_2x2};
use crate::slice_context::{SliceContext, SliceParams};

impl<P: Pixel> SliceContext<'_, P> {
    /// Chroma QP, bit depth offset included, and scaling list of `plane` for
    /// the residual of the current MB: lists 1/2 (intra) or 4/5 (inter); Cr
    /// takes the second chroma QP offset.
    fn chroma_params(plane: usize, qp_y: i32, intra: bool, sp: &SliceParams) -> (i32, usize) {
        let offset = if plane == 0 {
            sp.chroma_qp_index_offset
        } else {
            sp.second_chroma_qp_index_offset
        };
        // QP'C = QP_C + QpBdOffsetC
        let qp_c = chroma_qp_bd(qp_y, offset, P::QP_BD_OFFSET) + P::QP_BD_OFFSET;
        (qp_c, if intra { 1 } else { 4 } + plane)
    }

    /// Inverse transform and scaling of a plane's chroma DC (spec 8.5.11):
    /// `dc` in parse order becomes the DC of each 4x4 block, raster order.
    fn scale_chroma_dc(&self, dc: &mut [i32; 8], qp_c: i32, scale_dc: u8) {
        if self.chroma_422() {
            chroma_dc_422(dc, qp_c, scale_dc);
        } else {
            let mut dc4 = [dc[0], dc[1], dc[2], dc[3]];
            inverse_hadamard_2x2(&mut dc4);
            dequant_chroma_dc(&mut dc4, qp_c, scale_dc);
            dc[..4].copy_from_slice(&dc4);
        }
    }

    /// Chroma plane 0 (Cb) or 1 (Cr) of the frame.
    #[inline(always)]
    fn chroma_plane(&mut self, plane: usize) -> &mut [u8] {
        if plane == 0 {
            &mut self.frame.u
        } else {
            &mut self.frame.v
        }
    }

    /// Parse the chroma residual of a CAVLC macroblock (spec 7.3.5.3) and
    /// add it to the prediction already in the frame.
    /// Records each AC block's total_coeff for later nC derivation.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn decode_chroma_residual_cavlc(
        &mut self,
        reader: &mut BitstreamReader,
        mb_idx: usize,
        mb_x: usize,
        cbp_chroma: u8,
        qp_y: i32,
        intra: bool,
        sp: &SliceParams,
    ) -> Result<(), DecodeError> {
        if cbp_chroma == 0 {
            return Ok(());
        }
        // 4 chroma blocks per plane for 4:2:0 (DC nC -1), 8 for 4:2:2 (-2)
        let (blocks, rows, dc_nc) = if self.chroma_422() {
            (8, 4, -2)
        } else {
            (4, 2, -1)
        };
        let mut dc = [[0i32; 8]; 2];
        let mut levels = [(0, 0); 16];
        for dc in &mut dc {
            let count = parse_residual_block_cavlc(reader, &mut levels, blocks, dc_nc)?;
            for &(pos, level) in &levels[..count] {
                dc[pos as usize] = level;
            }
        }
        let field = self.is_field_scan(mb_idx);
        let stride = self.lc_stride;
        for (plane, dc) in dc.iter_mut().enumerate() {
            let (qp_c, list) = Self::chroma_params(plane, qp_y, intra, sp);
            self.scale_chroma_dc(dc, qp_c, sp.scaling_list_4x4[list][0]);
            let scaling = sp.scales.four(list, qp_c, field);
            for four in (0..blocks).step_by(4) {
                let first = self.lc_offset + four * 2 * stride + mb_x / 2;
                let mut quad = Quad::new();
                for blk in four..four + 4 {
                    let mut count = 0;
                    if cbp_chroma >= 2 {
                        let nc_arr: &[u8] = if plane == 0 { self.nc_cb } else { self.nc_cr };
                        let nc = compute_nc_chroma(
                            nc_arr,
                            mb_idx,
                            self.mb_width as usize,
                            blk,
                            rows,
                            self.mb_slice_id,
                            self.this_slice_id,
                            self.mbaff,
                            self.mb_field_decoding,
                        );
                        count = parse_residual_block_cavlc(reader, &mut levels, 15, nc)?;
                        let nc_arr = if plane == 0 {
                            &mut *self.nc_cb
                        } else {
                            &mut *self.nc_cr
                        };
                        nc_arr[mb_idx * 8 + blk] = count as u8;
                    }
                    let (dc, levels) = (Some(dc[blk]), &levels[..count]);
                    let samples = self.chroma_plane(plane);
                    quad.block::<P>(blk, dc, levels, &scaling, samples, first, stride);
                }
                quad.add_to(self.chroma_plane(plane), first, stride);
            }
        }
        Ok(())
    }

    /// Parse the chroma residual of a CABAC macroblock (spec 7.3.5.3), with
    /// coded_block_flag contexts from the neighbours (an unavailable
    /// neighbour counts as coded for an intra macroblock), and add it to
    /// the prediction already in the frame.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn decode_chroma_residual_cabac(
        &mut self,
        cr: &mut CabacReader,
        st: &mut [u8; 1024],
        mb_idx: usize,
        mb_x: usize,
        cbp_chroma: u8,
        qp_y: i32,
        intra: bool,
        sp: &SliceParams,
    ) {
        if cbp_chroma == 0 {
            return;
        }
        let field = self.is_field_coded(mb_idx);
        let (blocks, rows) = if self.chroma_422() { (8, 4) } else { (4, 2) };
        let mut dc = [[0i32; 8]; 2];
        let left_mb = self.left_mb(mb_idx);
        let above_mb = self.above_mb(mb_idx);
        for (plane, d) in dc.iter_mut().enumerate() {
            let bit = 6 + plane;
            let left = left_mb.map_or(intra, |m| (self.mb_cbp[m] >> bit) & 1 != 0);
            let top = above_mb.map_or(intra, |m| (self.mb_cbp[m] >> bit) & 1 != 0);
            if cr.decode_coded_block_flag(st, 3, left, top) {
                let (coeffs, _) = cr.decode_residual_cabac_field(st, 3, blocks, field);
                for &(pos, level) in coeffs {
                    d[pos as usize % 8] = level;
                }
                self.mb_cbp[mb_idx] |= 1 << bit;
            }
        }
        let stride = self.lc_stride;
        for (plane, dc) in dc.iter_mut().enumerate() {
            let (qp_c, list) = Self::chroma_params(plane, qp_y, intra, sp);
            self.scale_chroma_dc(dc, qp_c, sp.scaling_list_4x4[list][0]);
            let scaling = sp.scales.four(list, qp_c, field);
            for four in (0..blocks).step_by(4) {
                let first = self.lc_offset + four * 2 * stride + mb_x / 2;
                let mut quad = Quad::new();
                for blk in four..four + 4 {
                    let mut levels: &[Level] = &[];
                    if cbp_chroma >= 2 {
                        let nc_arr: &[u8] = if plane == 0 { self.nc_cb } else { self.nc_cr };
                        // For a non-MBAFF picture the same neighbouring MBs
                        // serve both planes. Inside the MB, use raster order.
                        let (left, top) = if !self.mbaff {
                            let base = mb_idx * 8;
                            let left = if blk % 2 == 1 {
                                nc_arr[base + blk - 1] != 0
                            } else {
                                left_mb.map_or(intra, |m| nc_arr[m * 8 + blk + 1] != 0)
                            };
                            let top = if blk >= 2 {
                                nc_arr[base + blk - 2] != 0
                            } else {
                                above_mb.map_or(intra, |m| nc_arr[m * 8 + blocks - 2 + blk] != 0)
                            };
                            (left, top)
                        } else {
                            let nz = |is_left| {
                                cabac_neighbor_nz_chroma(
                                    nc_arr,
                                    mb_idx,
                                    self.mb_width as usize,
                                    blk,
                                    is_left,
                                    intra,
                                    rows,
                                    self.mb_slice_id,
                                    self.this_slice_id,
                                    true,
                                    self.mb_field_decoding,
                                )
                            };
                            (nz(true), nz(false))
                        };
                        if cr.decode_coded_block_flag(st, 4, left, top) {
                            let (coeffs, count) = cr.decode_residual_cabac_field(st, 4, 15, field);
                            let nc_arr = if plane == 0 {
                                &mut *self.nc_cb
                            } else {
                                &mut *self.nc_cr
                            };
                            nc_arr[mb_idx * 8 + blk] = count;
                            levels = coeffs;
                        }
                    }
                    let dc = Some(dc[blk]);
                    let samples = self.chroma_plane(plane);
                    quad.block::<P>(blk, dc, levels, &scaling, samples, first, stride);
                }
                quad.add_to(self.chroma_plane(plane), first, stride);
            }
        }
    }
}
