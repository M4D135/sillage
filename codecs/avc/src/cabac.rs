//! CABAC (Context-Adaptive Binary Arithmetic Coding) decoder.
//!
//! Implements the binary arithmetic decoder and context state management
//! per H.264 spec 9.3. Used as an alternative to CAVLC for entropy decoding
//! in Main and High profiles.

use crate::reconstruct::Level;
use core::hint::select_unpredictable;

/// Number of bits used for buffer operations (16-bit double-byte mode).
const CABAC_BITS: u32 = 16;
/// Mask for buffer alignment checks.
const CABAC_MASK: u32 = (1 << CABAC_BITS) - 1;

/// Look-ahead bits a refill brings to the 64-bit registers of
/// [`WideEngine`]: three of the 16-bit words above.
const WIDE_BITS: u32 = 48;
/// Look-ahead bits added when the reader is widened, below the (up to 16) it
/// still holds: two words. Most blocks then need no refill at all.
const WIDEN_BITS: u32 = 32;
/// Position of bit 0 of the range in the wide registers. Its 9 bits end at
/// the top of the register, so that the leading zeros of an MPS or LPS range
/// are the renormalisation shift itself.
const WIDE_SCALE: u32 = 55;
/// Position of the marker of the wide `low` once no look-ahead bit is left.
const WIDE_END: u32 = WIDE_SCALE - 1;
/// Look-ahead bits and marker of the wide `low`.
const WIDE_MASK: u64 = (1 << WIDE_END) - 1;
/// How far up the wide `low` is from that of [`CabacReader`].
const WIDE_SHIFT: u32 = WIDE_SCALE - (CABAC_BITS + 1);
/// Low byte of the wide range, where [`STATE_ROW`] delivers an LPS range.
const WIDE_LOW_BYTE: u64 = 0xFF << WIDE_SCALE;
/// Positions of the state after an MPS and after an LPS in [`STATE_ROW`].
const ROW_AFTER_MPS: u32 = 0;
const ROW_AFTER_LPS: u32 = 8;

#[cfg(test)]
#[rustfmt::skip]
static NORM_SHIFT: [u8; 512] = [
    9,8,7,7,6,6,6,6,5,5,5,5,5,5,5,5,
    4,4,4,4,4,4,4,4,4,4,4,4,4,4,4,4,
    3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,
    3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,3,
    2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,
    2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,
    2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,
    2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,2,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,
];

#[rustfmt::skip]
static LPS_RANGE: [u8; 512] = [
    // Range group 0
    128, 128, 128, 128, 128, 128, 123, 123,
    116, 116, 111, 111, 105, 105, 100, 100,
     95,  95,  90,  90,  85,  85,  81,  81,
     77,  77,  73,  73,  69,  69,  66,  66,
     62,  62,  59,  59,  56,  56,  53,  53,
     51,  51,  48,  48,  46,  46,  43,  43,
     41,  41,  39,  39,  37,  37,  35,  35,
     33,  33,  32,  32,  30,  30,  29,  29,
     27,  27,  26,  26,  24,  24,  23,  23,
     22,  22,  21,  21,  20,  20,  19,  19,
     18,  18,  17,  17,  16,  16,  15,  15,
     14,  14,  14,  14,  13,  13,  12,  12,
     12,  12,  11,  11,  11,  11,  10,  10,
     10,  10,   9,   9,   9,   9,   8,   8,
      8,   8,   7,   7,   7,   7,   7,   7,
      6,   6,   6,   6,   6,   6,   2,   2,
    // Range group 1
    176, 176, 167, 167, 158, 158, 150, 150,
    142, 142, 135, 135, 128, 128, 122, 122,
    116, 116, 110, 110, 104, 104,  99,  99,
     94,  94,  89,  89,  85,  85,  80,  80,
     76,  76,  72,  72,  69,  69,  65,  65,
     62,  62,  59,  59,  56,  56,  53,  53,
     50,  50,  48,  48,  45,  45,  43,  43,
     41,  41,  39,  39,  37,  37,  35,  35,
     33,  33,  31,  31,  30,  30,  28,  28,
     27,  27,  26,  26,  24,  24,  23,  23,
     22,  22,  21,  21,  20,  20,  19,  19,
     18,  18,  17,  17,  16,  16,  15,  15,
     14,  14,  14,  14,  13,  13,  12,  12,
     12,  12,  11,  11,  11,  11,  10,  10,
      9,   9,   9,   9,   9,   9,   8,   8,
      8,   8,   7,   7,   7,   7,   2,   2,
    // Range group 2
    208, 208, 197, 197, 187, 187, 178, 178,
    169, 169, 160, 160, 152, 152, 144, 144,
    137, 137, 130, 130, 123, 123, 117, 117,
    111, 111, 105, 105, 100, 100,  95,  95,
     90,  90,  86,  86,  81,  81,  77,  77,
     73,  73,  69,  69,  66,  66,  63,  63,
     59,  59,  56,  56,  54,  54,  51,  51,
     48,  48,  46,  46,  43,  43,  41,  41,
     39,  39,  37,  37,  35,  35,  33,  33,
     32,  32,  30,  30,  29,  29,  27,  27,
     26,  26,  25,  25,  23,  23,  22,  22,
     21,  21,  20,  20,  19,  19,  18,  18,
     17,  17,  16,  16,  15,  15,  15,  15,
     14,  14,  13,  13,  12,  12,  12,  12,
     11,  11,  11,  11,  10,  10,  10,  10,
      9,   9,   9,   9,   8,   8,   2,   2,
    // Range group 3
    240, 240, 227, 227, 216, 216, 205, 205,
    195, 195, 185, 185, 175, 175, 166, 166,
    158, 158, 150, 150, 142, 142, 135, 135,
    128, 128, 122, 122, 116, 116, 110, 110,
    104, 104,  99,  99,  94,  94,  89,  89,
     85,  85,  80,  80,  76,  76,  72,  72,
     69,  69,  65,  65,  62,  62,  59,  59,
     56,  56,  53,  53,  50,  50,  48,  48,
     45,  45,  43,  43,  41,  41,  39,  39,
     37,  37,  35,  35,  33,  33,  31,  31,
     30,  30,  28,  28,  27,  27,  25,  25,
     24,  24,  23,  23,  22,  22,  21,  21,
     20,  20,  19,  19,  18,  18,  17,  17,
     16,  16,  15,  15,  14,  14,  14,  14,
     13,  13,  12,  12,  12,  12,  11,  11,
     11,  11,  10,  10,   9,   9,   2,   2,
];

#[rustfmt::skip]
static MLPS_STATE: [u8; 256] = [
    // MPS transitions
    127, 126,  77,  76,  77,  76,  75,  74,
     75,  74,  75,  74,  73,  72,  73,  72,
     73,  72,  71,  70,  71,  70,  71,  70,
     69,  68,  69,  68,  67,  66,  67,  66,
     67,  66,  65,  64,  65,  64,  63,  62,
     61,  60,  61,  60,  61,  60,  59,  58,
     59,  58,  57,  56,  55,  54,  55,  54,
     53,  52,  53,  52,  51,  50,  49,  48,
     49,  48,  47,  46,  45,  44,  45,  44,
     43,  42,  43,  42,  39,  38,  39,  38,
     37,  36,  37,  36,  33,  32,  33,  32,
     31,  30,  31,  30,  27,  26,  27,  26,
     25,  24,  23,  22,  23,  22,  19,  18,
     19,  18,  17,  16,  15,  14,  13,  12,
     11,  10,   9,   8,   9,   8,   5,   4,
      5,   4,   3,   2,   1,   0,   0,   1,
    // LPS transitions
      2,   3,   4,   5,   6,   7,   8,   9,
     10,  11,  12,  13,  14,  15,  16,  17,
     18,  19,  20,  21,  22,  23,  24,  25,
     26,  27,  28,  29,  30,  31,  32,  33,
     34,  35,  36,  37,  38,  39,  40,  41,
     42,  43,  44,  45,  46,  47,  48,  49,
     50,  51,  52,  53,  54,  55,  56,  57,
     58,  59,  60,  61,  62,  63,  64,  65,
     66,  67,  68,  69,  70,  71,  72,  73,
     74,  75,  76,  77,  78,  79,  80,  81,
     82,  83,  84,  85,  86,  87,  88,  89,
     90,  91,  92,  93,  94,  95,  96,  97,
     98,  99, 100, 101, 102, 103, 104, 105,
    106, 107, 108, 109, 110, 111, 112, 113,
    114, 115, 116, 117, 118, 119, 120, 121,
    122, 123, 124, 125, 124, 125, 126, 127,
];

#[cfg(test)]
#[inline]
fn norm_shift(range: u32) -> u32 {
    // Shifts that bring range (1..=511) back to 256..=511: NORM_SHIFT as
    // one count-leading-zeros, with no table load or bounds check
    debug_assert_eq!(
        range.leading_zeros().saturating_sub(23),
        NORM_SHIFT[range as usize & 511] as u32
    );
    range.leading_zeros().saturating_sub(23)
}

#[cfg(test)]
#[inline]
fn lps_range_lookup(range: u32, state: u8) -> u32 {
    // States are 0..=127, so the index is below 512 (the mask lets the
    // compiler drop the bounds check)
    LPS_RANGE[2 * (range & 0xC0) as usize + (state & 0x7F) as usize] as u32
}

/// CABAC binary arithmetic decoder context.
pub struct CabacReader<'a> {
    low: u32,
    range: u32,
    data: &'a [u8],
    pos: usize,
    /// Coefficients of the last residual block decoded, `(scan_pos,
    /// level)` in scan order: reused so decoding a block neither clears nor
    /// returns a buffer
    residual: [Level; MAX_RESIDUAL_COEFFS],
}

impl<'a> CabacReader<'a> {
    /// Initialize the CABAC decoder from RBSP data at a given byte position.
    /// Matches the standard CABAC initialization with 16-bit buffering.
    /// If `byte_offset` is too close to the end of `data`, the missing bytes
    /// are treated as zero (graceful degradation for truncated bitstreams).
    pub fn new(data: &'a [u8], byte_offset: usize) -> Self {
        let b0 = data.get(byte_offset).copied().unwrap_or(0) as u32;
        let b1 = data.get(byte_offset + 1).copied().unwrap_or(0) as u32;
        let mut low: u32 = b0 << 18;
        low = low.wrapping_add(b1 << 10);
        let pos = byte_offset + 2;
        // Use the 2-byte aligned initialization: add fixed offset (1 << 9)
        // instead of reading a third byte. The first refill fetches actual
        // data, producing correct decoded results.
        low = low.wrapping_add(1 << 9);
        CabacReader {
            low,
            range: 0x1FE,
            data,
            pos,
            residual: [(0, 0); MAX_RESIDUAL_COEFFS],
        }
    }

    /// True once decoding has read more than 2 bytes past the end of the
    /// data, so the slice is truncated or corrupt. Past the end the reader
    /// supplies zeros, which would otherwise keep decoding macroblocks to
    /// the end of the picture (FFmpeg stops the slice at the same point).
    pub fn overread(&self) -> bool {
        self.pos > self.data.len() + 2
    }

    /// Get the current byte position in the RBSP, accounting for buffered bits.
    /// Used for I_PCM: raw bytes start at this position.
    pub fn pcm_byte_position(&self) -> usize {
        let mut ptr = self.pos;
        if self.low & 0x1 != 0 {
            ptr -= 1;
        }
        // CABAC_BITS == 16: check for second buffered byte
        if self.low & 0x1FF != 0 {
            ptr -= 1;
        }
        ptr
    }

    /// Reinitialize the CABAC engine at a new byte position.
    /// Used after I_PCM raw data to resume CABAC decoding.
    pub fn reinit(&mut self, byte_offset: usize) {
        let b0 = if byte_offset < self.data.len() {
            self.data[byte_offset]
        } else {
            0
        };
        let b1 = if byte_offset + 1 < self.data.len() {
            self.data[byte_offset + 1]
        } else {
            0
        };
        self.low = (b0 as u32) << 18;
        self.low = self.low.wrapping_add((b1 as u32) << 10);
        self.low = self.low.wrapping_add(1 << 9);
        self.range = 0x1FE;
        self.pos = byte_offset + 2;
    }

    /// Read a big-endian pair, padding the last word with zeroes as before.
    /// Even a short word consumes two bytes for the overread counter.
    #[inline]
    fn refill_word(&mut self) -> u32 {
        let start = self.pos;
        self.pos += 2;
        let word = if let Some(pair) = self.data.get(start..self.pos) {
            u16::from_be_bytes([pair[0], pair[1]])
        } else {
            u16::from(self.data.get(start).copied().unwrap_or(0)) << 8
        };
        (u32::from(word) << 1).wrapping_sub(CABAC_MASK)
    }

    #[inline]
    fn refill(&mut self) {
        self.low = self.low.wrapping_add(self.refill_word());
    }

    /// Refill variant used after renormalization in get_cabac.
    #[inline]
    fn refill2(&mut self) {
        let shift = self.low.trailing_zeros().wrapping_sub(CABAC_BITS);
        self.low = self.low.wrapping_add(self.refill_word() << shift);
    }

    /// Decode a single binary decision using the given context state.
    /// Returns the decoded bit (0 or 1) and updates the context state.
    #[inline]
    pub fn get_cabac(&mut self, state: &mut u8) -> u32 {
        let s = *state;
        let row = STATE_ROW[s as usize];
        let lps = (row << ((self.range >> 3) & 24) >> WIDE_SCALE) as u32 & 255;
        let mps = self.range - lps;
        let bound = mps << (CABAC_BITS + 1);
        let hit = (bound.wrapping_sub(self.low) as i32) < 0;
        let next = if hit { ROW_AFTER_LPS } else { ROW_AFTER_MPS };
        *state = (row >> next) as u8;
        // The four normalised range quartiles have minima 256, 320,
        // 384 and 448. Subtracting their largest LPS leaves at least
        // 128, so MPS renormalisation needs either zero or one bit: one
        // when the low byte of the range does not cover the LPS range.
        let m = u32::from((self.range & 255) < lps);
        let l = lps.leading_zeros() - 23;
        self.range = if hit { lps << l } else { mps << m };
        let lo = if hit {
            self.low.wrapping_sub(bound)
        } else {
            self.low
        };
        self.low = lo << if hit { l } else { m };
        if self.low & CABAC_MASK == 0 {
            self.refill2();
        }
        ((s as u32) & 1) ^ hit as u32
    }

    #[cfg(test)]
    fn reference_bin(&mut self, state: &mut u8) -> u32 {
        let s = *state;
        let range_lps = lps_range_lookup(self.range, s);

        self.range -= range_lps;
        // Check if we're decoding the LPS (signed shift for sign extension)
        let lps_mask =
            (((self.range << (CABAC_BITS + 1)).wrapping_sub(self.low)) as i32 >> 31) as u32;

        self.low = self
            .low
            .wrapping_sub((self.range << (CABAC_BITS + 1)) & lps_mask);
        self.range = self
            .range
            .wrapping_add(range_lps.wrapping_sub(self.range) & lps_mask);

        let s = (s as i32) ^ (lps_mask as i32);
        *state = MLPS_STATE[(128 + s) as usize & 0xFF];
        let bit = (s & 1) as u32;

        // Renormalization
        let shift = norm_shift(self.range);
        self.range <<= shift;
        self.low = self.low.wrapping_shl(shift);
        if self.low & CABAC_MASK == 0 {
            self.refill2();
        }
        bit
    }

    #[inline(always)]
    fn bypass_shift(&mut self) {
        self.low = self.low.wrapping_add(self.low);
        if self.low & CABAC_MASK == 0 {
            self.refill();
        }
    }

    /// Decode a bypass (equiprobable) bit — no context adaptation.
    #[inline]
    pub fn get_cabac_bypass(&mut self) -> u32 {
        self.bypass_shift();
        let range = self.range << (CABAC_BITS + 1);
        if self.low < range {
            0
        } else {
            self.low = self.low.wrapping_sub(range);
            1
        }
    }

    /// Decode `n` bypass (equiprobable) bits in one division when `n` is in `3..=16`.
    #[inline]
    pub fn get_cabac_bypass_bits(&mut self, n: u8) -> u32 {
        if n == 0 {
            return 0;
        }
        if (3..=16).contains(&n) && self.low < self.range << 17 && self.low & CABAC_MASK != 0 {
            let bound = self.range << 17;
            let mut scaled = u64::from(self.low) << n;
            let end = self.low.trailing_zeros() + u32::from(n);
            if end >= CABAC_BITS {
                let hi = self.data.get(self.pos).copied().unwrap_or(0);
                let lo = self.data.get(self.pos + 1).copied().unwrap_or(0);
                self.pos += 2;
                let shift = end - CABAC_BITS;
                scaled -= u64::from(CABAC_MASK) << shift;
                scaled += u64::from(u16::from_be_bytes([hi, lo])) << (shift + 1);
            }
            let bins = (scaled >> (CABAC_BITS + 1)) as u32 / self.range;
            self.low = (scaled - u64::from(bins) * u64::from(bound)) as u32;
            return bins;
        }
        let mut val = 0u32;
        for _ in 0..n {
            val = (val << 1) | self.get_cabac_bypass();
        }
        val
    }

    /// Decode a bypass bit and apply sign to the given value.
    /// Returns +val or -val.
    #[inline]
    pub fn get_cabac_bypass_sign(&mut self, val: i32) -> i32 {
        self.bypass_shift();
        let range = self.range << (CABAC_BITS + 1);
        self.low = self.low.wrapping_sub(range);
        let mask = (self.low as i32) >> 31; // -1 on underflow, 0 otherwise
        self.low = self.low.wrapping_add(range & mask as u32);
        (val ^ mask) - mask
    }

    /// Decode the end-of-slice flag.
    /// Returns 0 if more data, non-zero (bytes consumed) at end of slice.
    pub fn get_cabac_terminate(&mut self) -> u32 {
        self.range -= 2;
        if self.low < self.range << (CABAC_BITS + 1) {
            // Renormalize once
            let shift = (self.range.wrapping_sub(0x100)) >> 31;
            self.range <<= shift;
            self.low = self.low.wrapping_shl(shift);
            if self.low & CABAC_MASK == 0 {
                self.refill();
            }
            0
        } else {
            self.pos as u32
        }
    }

    /// Whether [`WideEngine`] can take over from this reader: the value is
    /// below the range and the marker is in place. Every operation keeps
    /// both true. Only a slice whose first 9 bits are 510 or 511 starts
    /// otherwise: it is illegal (spec 9.3.1.2) but still decodes to
    /// something, from a value above the range, and the 16-bit engine keeps
    /// doing that.
    #[inline(always)]
    fn can_widen(&self) -> bool {
        self.low < self.range << (CABAC_BITS + 1) && self.low & CABAC_MASK != 0
    }

    /// The reader's state in 64-bit registers, two words further in the
    /// data. Only for a reader that [can take it](Self::can_widen).
    #[inline(always)]
    fn widen(&self) -> WideEngine<'a> {
        let low = u64::from(self.low) << WIDE_SHIFT;
        let range = u64::from(self.range) << WIDE_SCALE;
        let bytes = self.data.get(self.pos..).and_then(|d| d.first_chunk::<4>());
        let word = match bytes {
            Some(&bytes) => u64::from(u32::from_be_bytes(bytes)),
            None => wide_tail(self.data, self.pos) >> (WIDE_BITS - WIDEN_BITS),
        };
        // The marker is at bit 38 to 53
        let shift = low.trailing_zeros() - WIDEN_BITS;
        let low = low.wrapping_add(look_ahead(word, WIDEN_BITS) << shift);
        WideEngine {
            rest: range - low,
            range,
            data: self.data,
            pos: self.pos + 4,
        }
    }

    /// Take the state back from the 64-bit registers, exactly as 16-bit
    /// refills would have left it: words read ahead of those are returned.
    #[inline(always)]
    fn narrow(&mut self, eng: WideEngine<'a>) {
        // The marker is the lowest set bit, at bit 6 to 53. Seen from this
        // reader's scale, 48 bits higher to stay positive, the 16-bit engine
        // would hold it at the same place modulo 16, with nothing below
        let ahead = eng.rest.trailing_zeros() + 3 * CABAC_BITS - WIDE_SHIFT;
        let marker = 1u32 << (ahead % CABAC_BITS);
        let low = ((eng.range - eng.rest) >> WIDE_SHIFT) as u32;
        self.low = (low & marker.wrapping_neg()) | marker;
        self.range = (eng.range >> WIDE_SCALE) as u32;
        self.pos = eng.pos - 2 * (3 - ahead / CABAC_BITS) as usize;
    }
}

/// Initialize CABAC context states for a slice (spec 9.3.1.1).
/// Returns array of 1024 context state values initialized from QP and slice type.
/// `cabac_init_idc` is clamped to the valid range [0, 2] per spec 7.4.3.
pub fn init_cabac_states(slice_qp: i32, is_i_slice: bool, cabac_init_idc: u32) -> [u8; 1024] {
    let qp = slice_qp.clamp(0, 51);
    let idc = (cabac_init_idc as usize).min(2);
    let tab: &[[i8; 2]; 1024] = if is_i_slice {
        &CABAC_CONTEXT_INIT_I
    } else {
        &CABAC_CONTEXT_INIT_PB[idc]
    };

    let mut states = [0u8; 1024];
    for i in 0..1024 {
        let m = tab[i][0] as i32;
        let n = tab[i][1] as i32;
        let mut pre = 2 * (((m * qp) >> 4) + n) - 127;
        // Map to state: pre ^= pre >> 31 (not abs — gives abs(x)-1 for negative x)
        pre ^= pre >> 31;
        if pre > 124 {
            pre = 124 + (pre & 1);
        }
        // pre is now 1..126; state = pre (odd = MPS=1, even = MPS=0)
        states[i] = pre as u8;
    }
    states
}

use crate::cabac_tables::{CABAC_CONTEXT_INIT_I, CABAC_CONTEXT_INIT_PB};

// ---- CABAC residual coefficient decoding (spec 9.3.3.1.3) ----

/// Context base indices for significant_coeff_flag by block category (frame mode).
#[rustfmt::skip]
const SIGNIFICANT_COEFF_FLAG_OFFSET: [usize; 6] = [
    105,    // cat 0: luma DC (I16x16)
    105+15, // cat 1: luma AC (I16x16)
    105+29, // cat 2: luma 4x4
    105+44, // cat 3: chroma DC
    105+47, // cat 4: chroma AC
    402,    // cat 5: luma 8x8
];

/// Context base indices for significant_coeff_flag (field mode, spec Table 9-34).
#[rustfmt::skip]
const SIGNIFICANT_COEFF_FLAG_FIELD_OFFSET: [usize; 6] = [
    277,    // cat 0: luma DC (I16x16)
    277+15, // cat 1: luma AC (I16x16)
    277+29, // cat 2: luma 4x4
    277+44, // cat 3: chroma DC
    277+47, // cat 4: chroma AC
    436,    // cat 5: luma 8x8
];

/// Context base indices for last_significant_coeff_flag by block category (frame mode).
#[rustfmt::skip]
const LAST_COEFF_FLAG_OFFSET: [usize; 6] = [
    166,    // cat 0
    166+15, // cat 1
    166+29, // cat 2
    166+44, // cat 3
    166+47, // cat 4
    417,    // cat 5: luma 8x8
];

/// Context base indices for last_significant_coeff_flag (field mode, spec Table 9-34).
#[rustfmt::skip]
const LAST_COEFF_FLAG_FIELD_OFFSET: [usize; 6] = [
    338,    // cat 0
    338+15, // cat 1
    338+29, // cat 2
    338+44, // cat 3
    338+47, // cat 4
    451,    // cat 5: luma 8x8
];

/// Context base indices for coeff_abs_level_minus1 by block category.
#[rustfmt::skip]
const COEFF_ABS_LEVEL_M1_OFFSET: [usize; 6] = [
    227,    // cat 0
    227+10, // cat 1
    227+20, // cat 2
    227+30, // cat 3
    227+39, // cat 4
    426,    // cat 5: luma 8x8
];

/// Per-position context offset for significant_coeff_flag in 8x8 blocks (frame mode).
#[rustfmt::skip]
const SIGNIFICANT_COEFF_FLAG_OFFSET_8X8: [u8; 64] = [
    0, 1, 2, 3, 4, 5, 5, 4, 4, 3, 3, 4, 4, 4, 5, 5,
    4, 4, 4, 4, 3, 3, 6, 7, 7, 7, 8, 9,10, 9, 8, 7,
    7, 6,11,12,13,11, 6, 7, 8, 9,14,10, 9, 8, 6,11,
   12,13,11, 6, 9,14,10, 9,11,12,13,11,14,10,12, 0,
];

/// Per-position context offset for significant_coeff_flag in 8x8 blocks of
/// field-coded macroblocks (spec Table 9-43, field column).
#[rustfmt::skip]
const SIGNIFICANT_COEFF_FLAG_OFFSET_8X8_FIELD: [u8; 64] = [
    0, 1, 1, 2, 2, 3, 3, 4, 5, 6, 7, 7, 7, 8, 4, 5,
    6, 9,10,10, 8,11,12,11, 9, 9,10,10, 8,11,12,11,
    9, 9,10,10, 8,11,12,11, 9, 9,10,10, 8,13,13, 9,
    9,10,10, 8,13,13, 9, 9,10,10,14,14,14,14,14, 0,
];

/// Per-position context offset for last_significant_coeff_flag in 8x8 blocks.
#[rustfmt::skip]
const LAST_COEFF_FLAG_OFFSET_8X8: [u8; 64] = [
    0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4,
    5, 5, 5, 5, 6, 6, 6, 6, 7, 7, 7, 7, 8, 8, 8, 0,
];

/// ctxIdxInc of significant/last_significant_coeff_flag by scan position
/// for 4x4 blocks: the position itself.
const CTX_INC_POS: [u8; 64] = {
    let mut t = [0u8; 64];
    let mut i = 0;
    while i < 64 {
        t[i] = i as u8;
        i += 1;
    }
    t
};

/// ctxIdxInc for 4:2:0 chroma DC: Min(i, 2).
const CTX_INC_DC_420: [u8; 64] = {
    let mut t = [2u8; 64];
    t[0] = 0;
    t[1] = 1;
    t
};

/// ctxIdxInc for 4:2:2 chroma DC: Min(i / 2, 2).
const CTX_INC_DC_422: [u8; 64] = {
    let mut t = [2u8; 64];
    t[0] = 0;
    t[1] = 0;
    t[2] = 1;
    t[3] = 1;
    t
};

/// Node context to CABAC context mapping for coeff_abs_level == 1.
const COEFF_ABS_LEVEL1_CTX: [u8; 8] = [1, 2, 3, 4, 0, 0, 0, 0];

/// Node context to CABAC context mapping for coeff_abs_level > 1.
const COEFF_ABS_LEVELGT1_CTX: [u8; 8] = [5, 5, 5, 5, 6, 7, 8, 9];
const GT1_CHROMA_DC: [u8; 8] = [5, 5, 5, 5, 6, 7, 8, 8];

#[test]
fn sillage_gt1_chroma_dc() {
    assert_eq!(GT1_CHROMA_DC, COEFF_ABS_LEVELGT1_CTX.map(|v| v.min(8)));
}

/// Node context transition after decoding level == 1.
const LEVEL_TRANSITION_1: [u8; 8] = [1, 2, 3, 3, 4, 5, 6, 7];

/// Node context transition after decoding level > 1.
const LEVEL_TRANSITION_GT1: [u8; 8] = [4, 4, 4, 4, 5, 6, 7, 7];

/// Context offsets of one residual block (spec 9.3.3.1.3).
#[derive(Clone, Copy)]
struct ResidualContexts {
    sig_base: usize,
    last_base: usize,
    abs_base: usize,
    gt1: &'static [u8; 8],
    sig_inc: &'static [u8; 64],
    last_inc: &'static [u8; 64],
    /// Both `inc` tables give the scan position itself
    linear: bool,
}

impl ResidualContexts {
    /// For field-coded MBs, the significance and last_coeff contexts use
    /// different base offsets per spec Table 9-34.
    #[inline(always)]
    fn new(cat: usize, max_coeff: usize, field_coded: bool) -> Self {
        let sig_base = if field_coded {
            SIGNIFICANT_COEFF_FLAG_FIELD_OFFSET[cat]
        } else {
            SIGNIFICANT_COEFF_FLAG_OFFSET[cat]
        };
        let last_base = if field_coded {
            LAST_COEFF_FLAG_FIELD_OFFSET[cat]
        } else {
            LAST_COEFF_FLAG_OFFSET[cat]
        };
        let abs_base = COEFF_ABS_LEVEL_M1_OFFSET[cat];
        let gt1 = if cat == 3 {
            &GT1_CHROMA_DC
        } else {
            &COEFF_ABS_LEVELGT1_CTX
        };
        // ctxIdxInc of the significance map by scan position: per-position
        // tables for 8x8 (cat 5); for chroma DC (cat 3) Min(i / NumC8x8, 2),
        // NumC8x8 = 1 for 4:2:0 (4 coefficients) and 2 for 4:2:2 (8), whose
        // greater-than-1 context also stops at 5 + 3 (spec 9.3.3.1.3); else
        // the position
        let (sig_inc, last_inc) = match (cat, max_coeff) {
            (5, _) if field_coded => (
                &SIGNIFICANT_COEFF_FLAG_OFFSET_8X8_FIELD,
                &LAST_COEFF_FLAG_OFFSET_8X8,
            ),
            (5, _) => (
                &SIGNIFICANT_COEFF_FLAG_OFFSET_8X8,
                &LAST_COEFF_FLAG_OFFSET_8X8,
            ),
            (3, 8) => (&CTX_INC_DC_422, &CTX_INC_DC_422),
            (3, _) => (&CTX_INC_DC_420, &CTX_INC_DC_420),
            _ => (&CTX_INC_POS, &CTX_INC_POS),
        };
        ResidualContexts {
            sig_base,
            last_base,
            abs_base,
            gt1,
            sig_inc,
            last_inc,
            // The 4x4 significance contexts advance with scan position. Chroma
            // DC 4:2:0 also stops at position 2 (position 3 is implicit).
            // Keep 8x8 and 4:2:2 DC on their prescribed lookup tables.
            linear: cat != 5 && (cat != 3 || max_coeff <= 4),
        }
    }
}

/// Whether there are registers enough to hold the states of the bins that may
/// follow, or they would only go back to memory.
const EARLY: bool = !cfg!(target_arch = "x86_64");

/// Contexts that [`WideEngine::map`] sees, from the first of the map on: all
/// those a byte can tell apart.
const MAP_CONTEXTS: usize = 256;
/// From the contexts of `significant_coeff_flag` to those of
/// `last_significant_coeff_flag`: 4x4 and DC blocks, 8x8 blocks.
const LAST_AFTER_4X4: usize = 166 - 105;
const LAST_AFTER_8X8: usize = 417 - 402;

/// Contexts of a kind of residual block, as [`WideEngine`] uses them.
#[derive(Clone, Copy)]
struct BlockContexts {
    /// First one of the significance map
    map: usize,
    /// First one of the levels
    levels: usize,
    /// ctxIdxInc of the other bins of the levels once enough were above 1
    most: usize,
    /// Those of a scan position in the map, counted from the first: of the
    /// significance, of the last flag. When there are none, the position
    /// itself, and [`LAST_AFTER_4X4`] further
    places: Option<&'static [[u8; 2]; 64]>,
}

/// Of the frame, then of the field macroblocks, by block category. The
/// seventh kind is the chroma DC of 4:2:2.
static BLOCK_CONTEXTS: [[BlockContexts; 7]; 2] = {
    const fn places(sig: &[u8; 64], last: &[u8; 64], apart: usize) -> [[u8; 2]; 64] {
        let mut places = [[0; 2]; 64];
        let mut pos = 0;
        while pos < 64 {
            places[pos] = [sig[pos], last[pos] + apart as u8];
            pos += 1;
        }
        places
    }
    const LAST: &[u8; 64] = &LAST_COEFF_FLAG_OFFSET_8X8;
    static FRAME: [[u8; 2]; 64] = places(&SIGNIFICANT_COEFF_FLAG_OFFSET_8X8, LAST, LAST_AFTER_8X8);
    static FIELD: [[u8; 2]; 64] = places(
        &SIGNIFICANT_COEFF_FLAG_OFFSET_8X8_FIELD,
        LAST,
        LAST_AFTER_8X8,
    );
    static DC_422: [[u8; 2]; 64] = places(&CTX_INC_DC_422, &CTX_INC_DC_422, LAST_AFTER_4X4);

    const fn kinds(
        sig: &[usize; 6],
        last: &[usize; 6],
        eight: &'static [[u8; 2]; 64],
    ) -> [BlockContexts; 7] {
        let none = BlockContexts {
            map: 0,
            levels: 0,
            most: 9,
            places: None,
        };
        let mut kinds = [none; 7];
        let mut kind = 0;
        while kind < 7 {
            let cat = if kind == 6 { 3 } else { kind };
            kinds[kind].map = sig[cat];
            kinds[kind].levels = COEFF_ABS_LEVEL_M1_OFFSET[cat];
            let apart = if cat == 5 {
                LAST_AFTER_8X8
            } else {
                LAST_AFTER_4X4
            };
            assert!(last[cat] - sig[cat] == apart);
            kind += 1;
        }
        kinds[3].most = 8;
        kinds[6].most = 8;
        kinds[5].places = Some(eight);
        kinds[6].places = Some(&DC_422);
        kinds
    }
    [
        kinds(
            &SIGNIFICANT_COEFF_FLAG_OFFSET,
            &LAST_COEFF_FLAG_OFFSET,
            &FRAME,
        ),
        kinds(
            &SIGNIFICANT_COEFF_FLAG_FIELD_OFFSET,
            &LAST_COEFF_FLAG_FIELD_OFFSET,
            &FIELD,
        ),
    ]
};

/// The arithmetic decoder in 64-bit registers, for the bins of one residual
/// block. The range has its 9 bits at the top. In
/// place of `low`, `rest` is what the range leaves above the value, `range -
/// low`: an MPS takes the LPS range off both, an LPS leaves `rest` as it is,
/// and `rest` against the LPS range is the decision. The look-ahead bits and
/// the marker are those of `low` negated, the marker still being the lowest
/// bit set.
/// Only inlined code borrows it, and it goes by value everywhere else: its
/// fields have no address, hence no store and reload between two bins.
#[derive(Clone, Copy)]
struct WideEngine<'a> {
    rest: u64,
    range: u64,
    data: &'a [u8],
    pos: usize,
}

impl WideEngine<'_> {
    /// Append the next 48 bits, zeroes past the end of the data. The marker
    /// is at bit 54, or up to 6 bits higher after a renormalisation.
    #[inline(always)]
    fn refill(&mut self) {
        let shift = self.rest.trailing_zeros() - WIDE_BITS;
        let bytes = self.data.get(self.pos..).and_then(|d| d.first_chunk::<8>());
        let word = match bytes {
            Some(&bytes) => u64::from_be_bytes(bytes) >> 16,
            None => wide_tail(self.data, self.pos),
        };
        self.pos += 6;
        self.rest = self.rest.wrapping_sub(look_ahead(word, WIDE_BITS) << shift);
    }

    /// Refill once no look-ahead bit is left.
    #[inline(always)]
    fn feed(&mut self) {
        if self.rest & WIDE_MASK == 0 {
            seldom();
            self.refill();
        }
    }

    /// Go on in a part of the range, given as the range itself, `rest` being
    /// what it leaves above the value: renormalise, and refill if needed.
    #[inline(always)]
    fn enter(&mut self, range: u64, rest: u64) {
        let shift = range.leading_zeros();
        self.range = range << shift;
        self.rest = rest << shift;
        self.feed();
    }

    /// The LPS range of a state, from its row and the range's quartile.
    #[inline(always)]
    fn lps_range(&self, row: u64) -> u64 {
        let quartile = (self.range >> (WIDE_SCALE + 3)) as u32 & 24;
        (row << quartile) & WIDE_LOW_BYTE
    }

    /// One context-coded bin in state `s`: the bin and the successor state,
    /// as [`CabacReader::get_cabac`] gives them.
    #[inline(always)]
    fn step(&mut self, s: u8) -> (bool, u8) {
        let row = STATE_ROW[s as usize];
        let lps = self.lps_range(row);
        // Never equal: the marker is below every bit of the range
        if self.rest > lps {
            let (range, rest) = (self.range - lps, self.rest - lps);
            if cfg!(target_arch = "x86_64") {
                // At least half of the range is left, see `get_cabac`: one bit
                // to shift at most, found sooner than by counting zeroes
                let whole = range >> 63 != 0;
                self.range = select_unpredictable(whole, range, range << 1);
                self.rest = select_unpredictable(whole, rest, rest << 1);
                self.feed();
            } else {
                self.enter(range, rest);
            }
            (s & 1 != 0, (row >> ROW_AFTER_MPS) as u8)
        } else {
            self.enter(lps, self.rest);
            (s & 1 == 0, (row >> ROW_AFTER_LPS) as u8)
        }
    }

    /// [`Self::step`] for a state in its table.
    #[inline(always)]
    fn bin(&mut self, state: &mut u8) -> bool {
        let (bin, after) = self.step(*state);
        *state = after;
        bin
    }

    /// One equiprobable bin. The value is compared with half the range, then
    /// doubled: the range has no room above it for the opposite.
    #[inline(always)]
    fn bypass(&mut self) -> bool {
        let half = self.range >> 1;
        let one = self.rest < half;
        if !one {
            self.rest -= half;
        }
        self.rest <<= 1;
        self.feed();
        one
    }

    /// The bypass sign of a level: `abs` for a zero, `-abs` for a one.
    #[inline(always)]
    fn signed(&mut self, abs: i32) -> i32 {
        let half = self.range >> 1;
        let above = self.rest.wrapping_sub(half);
        let one = (above as i64 >> 63) as u64; // all ones when rest < half
        self.rest = above.wrapping_add(half & one) << 1;
        self.feed();
        let mask = one as i32;
        (abs ^ mask) - mask
    }

    /// The significance map: the scan positions of the coefficients go to
    /// the first `slots`, in order, and their number is returned. `sig` and
    /// `last` give the contexts of a position, for its significance and for
    /// the last flag, among the `states` of the map. The last position, `end`,
    /// has none.
    #[inline(always)]
    fn map(
        &mut self,
        states: &mut [u8; MAP_CONTEXTS],
        sig: impl Fn(usize) -> usize,
        last: impl Fn(usize) -> usize,
        end: usize,
        slots: &mut [Level; MAX_RESIDUAL_COEFFS],
    ) -> usize {
        let mut count = 0;
        let mut here = sig(0);
        let mut state = states[here];
        for pos in 0..end {
            // With EARLY, the states of both bins that can follow are read
            // before the decision between them: when it is mispredicted, the
            // bin that does follow waits for no context
            let early = |at: usize| if EARLY { states[at] } else { 0 };
            let next = sig(pos + 1);
            let (next_state, last_state) = (early(next), early(last(pos)));
            if !EARLY {
                here = sig(pos);
                state = states[here];
            }
            let (significant, after) = self.step(state);
            states[here] = after;
            if EARLY {
                // Neighbouring positions of an 8x8 block often share a
                // context, whose state then was read too early
                state = if next == here { after } else { next_state };
                here = next;
            }
            if significant {
                slots[count % MAX_RESIDUAL_COEFFS].0 = pos as u32;
                count += 1;
                let at = last(pos);
                let (end, after) = self.step(if EARLY { last_state } else { states[at] });
                states[at] = after;
                if end {
                    return count;
                }
            }
        }
        // Not ended by a last flag: the last position is significant
        slots[count % MAX_RESIDUAL_COEFFS].0 = end as u32;
        count + 1
    }

    /// One residual block (spec 9.3.3.1.3): its coefficients go to the first
    /// `slots`, in scan order, and their number is returned.
    #[inline(always)]
    fn block(
        &mut self,
        state: &mut [u8; 1024],
        ctx: &BlockContexts,
        max_coeff: usize,
        slots: &mut [Level; MAX_RESIDUAL_COEFFS],
    ) -> usize {
        // Phase 1: the significance map gives the positions
        let states = window(state, ctx.map);
        let count = match ctx.places {
            Some(places) => {
                let sig = |pos: usize| usize::from(places[pos][0]);
                let last = |pos: usize| usize::from(places[pos][1]);
                self.map(states, sig, last, (max_coeff - 1).min(63), slots)
            }
            None => {
                let sig = |pos| pos;
                let last = |pos| pos + LAST_AFTER_4X4;
                self.map(states, sig, last, (max_coeff - 1).min(15), slots)
            }
        };

        // Phase 2: the levels, in reverse order (high frequency first), each
        // into the slot of its position. ctxIdxInc of the first bin of a
        // level is 0 once a level was above 1, before that 1 plus the number
        // of levels so far, up to 4; that of its other bins is 5 plus the
        // number of levels above 1 so far, up to 9 (8 for chroma DC).
        let states: &mut [u8; 10] = window(state, ctx.levels);
        let mut slots = slots[..count].iter_mut().rev();
        let mut first = 1;
        let mut large = loop {
            let Some(slot) = slots.next() else {
                return count;
            };
            if self.bin(&mut states[first]) {
                break slot;
            }
            slot.1 = self.signed(1);
            first = (first + 1).min(4);
        };
        let mut more = 5;
        loop {
            // |level| > 1: unary coding, all of it in one context whose state
            // is committed once
            let mut unary = states[more];
            let mut abs = 2;
            while abs < 15 && self.bin(&mut unary) {
                abs += 1;
            }
            states[more] = unary;
            if abs >= 15 {
                let (eng, extra) = wide_escape(*self);
                *self = eng;
                abs += extra as i32;
            }
            large.1 = self.signed(abs);
            more = (more + 1).min(ctx.most).min(9);
            large = loop {
                let Some(slot) = slots.next() else {
                    return count;
                };
                if self.bin(&mut states[0]) {
                    break slot;
                }
                slot.1 = self.signed(1);
            };
        }
    }
}

/// Called where the code seldom goes, so that the compiler knows.
#[cold]
fn seldom() {}

/// `N` context states from `first` on.
#[inline(always)]
fn window<const N: usize>(state: &mut [u8; 1024], first: usize) -> &mut [u8; N] {
    let states = state[first..].first_chunk_mut();
    states.expect("the contexts of a residual block")
}

/// What `bits` more look-ahead bits add to `low`, its marker being at bit
/// `bits`: the word takes the place of the marker and of the bits below, and
/// the new marker follows, at bit 0.
#[inline(always)]
fn look_ahead(word: u64, bits: u32) -> u64 {
    (word << 1).wrapping_sub((1 << bits) - 1)
}

/// The 6 bytes at `pos` near the end of the data, zeroes past it.
#[cold]
#[inline(never)]
fn wide_tail(data: &[u8], pos: usize) -> u64 {
    (pos..pos + 6).fold(0, |word, i| {
        (word << 8) | u64::from(data.get(i).copied().unwrap_or(0))
    })
}

/// Exponential-Golomb suffix of a level of 15 or more.
#[cold]
#[inline(never)]
fn wide_escape(mut eng: WideEngine<'_>) -> (WideEngine<'_>, u32) {
    let mut k = 0;
    while eng.bypass() && k < 23 {
        k += 1;
    }
    let mut val = 1u32;
    for _ in 0..k {
        val = (val << 1) | u32::from(eng.bypass());
    }
    (eng, val - 1)
}

impl CabacReader<'_> {
    /// Decode a CABAC residual block (spec 9.3.3.1.3).
    ///
    /// * `state`: mutable CABAC context state array (1024 entries)
    /// * `cat`: block category (0-4 for 4x4 blocks, 5 for 8x8 luma)
    /// * `max_coeff`: maximum number of coefficients (16 for 4x4, 15 for AC, 4 for chroma DC, 64 for 8x8)
    ///
    /// Returns coefficients in scan order and the non-zero count.
    pub fn decode_residual_cabac_field(
        &mut self,
        state: &mut [u8; 1024],
        cat: usize,
        max_coeff: usize,
        field_coded: bool,
    ) -> (&[Level], u8) {
        debug_assert!(max_coeff <= MAX_RESIDUAL_COEFFS);
        if !self.can_widen() {
            let ctx = ResidualContexts::new(cat, max_coeff, field_coded);
            return self.decode_residual_compact(state, ctx, max_coeff);
        }
        // Chroma DC of 4:2:2 has contexts of its own
        let kind = if max_coeff == 8 { 6 } else { cat };
        let ctx = &BLOCK_CONTEXTS[usize::from(field_coded)][kind];
        let mut eng = self.widen();
        let count = eng.block(state, ctx, max_coeff, &mut self.residual);
        self.narrow(eng);
        (&self.residual[..count], count as u8)
    }

    /// The same block on the reader's own 16-bit engine: what
    /// `decode_residual_cabac_field` must reproduce, and does the work when
    /// the reader is in a state the wide engine excludes.
    #[cold]
    #[inline(never)]
    fn decode_residual_compact(
        &mut self,
        state: &mut [u8; 1024],
        ctx: ResidualContexts,
        max_coeff: usize,
    ) -> (&[Level], u8) {
        let ResidualContexts {
            sig_base,
            last_base,
            abs_base,
            gt1,
            sig_inc,
            last_inc,
            linear,
        } = ctx;

        // Phase 1: Decode significance map. Positions are bounded by
        // max_coeff (<= 64), so they live on the stack.
        let mut sig_positions = [0u8; MAX_RESIDUAL_COEFFS];
        let mut scan = || {
            let mut count = 0usize;
            for pos in 0..max_coeff - 1 {
                let inc = |table: &[u8; 64]| {
                    if linear {
                        pos
                    } else {
                        table[pos & 63] as usize
                    }
                };
                if self.get_cabac(&mut state[(sig_base + inc(sig_inc)) & 1023]) != 0 {
                    sig_positions[count] = pos as u8;
                    count += 1;
                    if self.get_cabac(&mut state[(last_base + inc(last_inc)) & 1023]) != 0 {
                        return count;
                    }
                }
            }
            sig_positions[count] = (max_coeff - 1) as u8;
            count + 1
        };
        let sig_count = scan();
        let coeff_count = sig_count as u8;

        // Phase 2: Decode coefficient levels in reverse order (high frequency
        // first), writing each straight into its scan-order slot so no
        // reversal pass is needed.
        let mut node_ctx = 0usize;

        for i in (0..sig_count).rev() {
            let pos = u32::from(sig_positions[i]);
            // Decode |level| - 1
            let level1_ctx = abs_base + COEFF_ABS_LEVEL1_CTX[node_ctx] as usize;

            let abs_level = if self.get_cabac(&mut state[level1_ctx & 1023]) == 0 {
                // |level| == 1
                node_ctx = LEVEL_TRANSITION_1[node_ctx] as usize;
                1i32
            } else {
                // |level| > 1: unary coding
                let gt1_ctx = (abs_base + gt1[node_ctx] as usize) & 1023;
                node_ctx = LEVEL_TRANSITION_GT1[node_ctx] as usize;
                // The whole unary code uses one context. Commit the final
                // state once, including the terminating bin when present.
                let mut ctx = state[gt1_ctx];
                let mut abs_val = 2u32;
                while abs_val < 15 && self.get_cabac(&mut ctx) != 0 {
                    abs_val += 1;
                }
                state[gt1_ctx] = ctx;

                if abs_val >= 15 {
                    // Exponential-Golomb bypass for large values
                    let mut k = 0u32;
                    while self.get_cabac_bypass() != 0 && k < 23 {
                        k += 1;
                    }
                    let val = (1u32 << k) | self.get_cabac_bypass_bits(k as u8);
                    abs_val += val - 1;
                }

                abs_val as i32
            };

            // Sign via bypass
            let level = self.get_cabac_bypass_sign(-(abs_level));
            self.residual[i] = (pos, level);
        }

        (&self.residual[..sig_count], coeff_count)
    }
}

/// Upper bound on coefficients in one residual block (8x8 luma).
pub const MAX_RESIDUAL_COEFFS: usize = 64;

// ---- CABAC syntax element decoders (spec 9.3.3) ----

impl CabacReader<'_> {
    /// Decode mb_skip_flag (spec 9.3.3.1.1).
    /// `left_skip`, `top_skip`: whether left/top MB was skipped.
    /// `is_b_slice`: true for B-slices (uses different context base).
    pub fn decode_mb_skip(
        &mut self,
        state: &mut [u8; 1024],
        left_skip: bool,
        top_skip: bool,
        is_b_slice: bool,
    ) -> bool {
        let mut ctx = 0u32;
        if !left_skip {
            ctx += 1;
        }
        if !top_skip {
            ctx += 1;
        }
        let base = if is_b_slice { 24 } else { 11 };
        self.get_cabac(&mut state[(base + ctx) as usize]) != 0
    }

    /// Decode intra mb_type (spec 9.3.3.1.1.1).
    /// Returns mb_type for I-slice: 0=I4x4, 1-24=I16x16 variants, 25=I_PCM.
    /// `intra_slice`: true for I-slices, false for intra MBs in P/B-slices.
    /// Context offsets differ per spec 9.3.3.1.1.3 Table 9-36: I-slices use ctxIdxInc
    /// offset +2 after the first bin, while intra MBs in P/B-slices do not.
    pub fn decode_intra_mb_type(
        &mut self,
        state: &mut [u8; 1024],
        ctx_base: usize,
        left_is_intra16: bool,
        top_is_intra16: bool,
        intra_slice: bool,
    ) -> u32 {
        let mut ctx = 0usize;
        if left_is_intra16 {
            ctx += 1;
        }
        if top_is_intra16 {
            ctx += 1;
        }

        // First bit: I4x4 (0) vs I16x16/PCM
        if self.get_cabac(&mut state[ctx_base + ctx]) == 0 {
            return 0; // I4x4
        }

        // Check for PCM (terminate)
        if self.get_cabac_terminate() != 0 {
            return 25; // I_PCM
        }

        // Spec 9.3.3.1.1.3 Table 9-36: for I-slices, base advances by +2 after
        // the first bin (ctx_base used for I4x4/I16x16 decision includes neighbor
        // context 0-2). For P/B-slices, base stays at ctx_base. The cbp_chroma
        // and pred_mode bins share contexts when intra_slice=false.
        let is = if intra_slice { 1usize } else { 0 };
        let base = if intra_slice { ctx_base + 2 } else { ctx_base };

        let cbp_luma_nz = self.get_cabac(&mut state[base + 1]);
        let cbp_chroma_bit0 = self.get_cabac(&mut state[base + 2]);
        let cbp_chroma = if cbp_chroma_bit0 != 0 {
            1 + self.get_cabac(&mut state[base + 2 + is])
        } else {
            0
        };
        let pred_mode_bit0 = self.get_cabac(&mut state[base + 3 + is]);
        let pred_mode = (pred_mode_bit0 << 1) | self.get_cabac(&mut state[base + 3 + 2 * is]);

        1 + 12 * cbp_luma_nz + 4 * cbp_chroma + pred_mode
    }

    /// Decode P-slice mb_type.
    /// Returns: 0=P_L0_16x16, 1=P_L0_L0_16x8, 2=P_L0_L0_8x16, 3=P_8x8, 4=P_8x8ref0,
    ///          5+=intra (subtract 5 and interpret as I-slice mb_type).
    pub fn decode_p_mb_type(&mut self, state: &mut [u8; 1024]) -> u32 {
        if self.get_cabac(&mut state[14]) == 0 {
            // P-type
            if self.get_cabac(&mut state[15]) == 0 {
                3 * self.get_cabac(&mut state[16]) // 0 (P_L0_16x16) or 3 (P_8x8)
            } else {
                2 - self.get_cabac(&mut state[17]) // 1 (P_L0_L0_16x8) or 2 (P_L0_L0_8x16)
            }
        } else {
            // Intra in P-slice
            5 + self.decode_intra_mb_type(state, 17, false, false, false)
        }
    }

    /// Decode B-slice mb_type.
    /// Returns: 0=B_Direct_16x16, 1-22=B inter types, 23+=intra.
    pub fn decode_b_mb_type(
        &mut self,
        state: &mut [u8; 1024],
        left_not_direct: bool,
        top_not_direct: bool,
    ) -> u32 {
        let mut ctx = 27usize;
        if left_not_direct {
            ctx += 1;
        }
        if top_not_direct {
            ctx += 1;
        }

        if self.get_cabac(&mut state[ctx]) == 0 {
            return 0; // B_Direct_16x16
        }

        if self.get_cabac(&mut state[30]) == 0 {
            // B_L0_16x16 or B_L1_16x16
            return 1 + self.get_cabac(&mut state[32]);
        }

        let mut bits = self.get_cabac(&mut state[31]) << 3;
        bits |= self.get_cabac(&mut state[32]) << 2;
        bits |= self.get_cabac(&mut state[32]) << 1;
        bits |= self.get_cabac(&mut state[32]);

        if bits < 8 {
            bits + 3
        } else if bits == 13 {
            // Intra in B-slice
            23 + self.decode_intra_mb_type(state, 32, false, false, false)
        } else if bits == 14 {
            11 // B_L1_L0_8x16
        } else if bits == 15 {
            22 // B_8x8
        } else {
            let extra = self.get_cabac(&mut state[32]);
            (bits << 1 | extra) - 4
        }
    }

    /// Decode P-slice sub_mb_type.
    /// Returns: 0=P_L0_8x8, 1=P_L0_8x4, 2=P_L0_4x8, 3=P_L0_4x4.
    pub fn decode_p_sub_mb_type(&mut self, state: &mut [u8; 1024]) -> u32 {
        if self.get_cabac(&mut state[21]) != 0 {
            0 // P_L0_8x8
        } else if self.get_cabac(&mut state[22]) == 0 {
            1 // P_L0_8x4
        } else if self.get_cabac(&mut state[23]) != 0 {
            2 // P_L0_4x8
        } else {
            3 // P_L0_4x4
        }
    }

    /// Decode B-slice sub_mb_type.
    /// Returns: 0=B_Direct_8x8, 1-12=B sub types.
    pub fn decode_b_sub_mb_type(&mut self, state: &mut [u8; 1024]) -> u32 {
        if self.get_cabac(&mut state[36]) == 0 {
            return 0; // B_Direct_8x8
        }
        if self.get_cabac(&mut state[37]) == 0 {
            return 1 + self.get_cabac(&mut state[39]); // B_L0_8x8(1) or B_L1_8x8(2)
        }
        let mut t = 3u32;
        if self.get_cabac(&mut state[38]) != 0 {
            if self.get_cabac(&mut state[39]) != 0 {
                return 11 + self.get_cabac(&mut state[39]); // B_L0_4x4(11) or B_Bi_4x4(12)
            }
            t += 4; // 7
        }
        // t is 3 or 7
        t += 2 * self.get_cabac(&mut state[39]);
        t += self.get_cabac(&mut state[39]);
        t // 3-6 or 7-10
    }

    /// Decode intra4x4 prediction mode (spec 9.3.3.1.1.3).
    /// `pred_mode`: the predicted (most probable) mode.
    pub fn decode_intra4x4_pred_mode(&mut self, state: &mut [u8; 1024], pred_mode: u8) -> u8 {
        if self.get_cabac(&mut state[68]) != 0 {
            return pred_mode;
        }
        let mut mode = self.get_cabac(&mut state[69]) as u8;
        mode |= (self.get_cabac(&mut state[69]) as u8) << 1;
        mode |= (self.get_cabac(&mut state[69]) as u8) << 2;
        if mode >= pred_mode {
            mode + 1
        } else {
            mode
        }
    }

    /// Decode chroma intra prediction mode (spec 9.3.3.1.1.4).
    /// `left_mode`, `top_mode`: neighbor chroma prediction modes (0 = DC).
    pub fn decode_chroma_pred_mode(
        &mut self,
        state: &mut [u8; 1024],
        left_mode: u8,
        top_mode: u8,
    ) -> u8 {
        let mut ctx = 64usize;
        if left_mode != 0 {
            ctx += 1;
        }
        if top_mode != 0 {
            ctx += 1;
        }
        // Note: ctx is computed from neighbor modes, not the state index offset
        let ctx_offset = ctx - 64;

        if self.get_cabac(&mut state[64 + ctx_offset]) == 0 {
            return 0; // DC
        }
        if self.get_cabac(&mut state[67]) == 0 {
            return 1; // Horizontal
        }
        if self.get_cabac(&mut state[67]) == 0 {
            return 2; // Vertical
        }
        3 // Plane
    }

    /// Decode CBP luma (4 bits for 4 8x8 blocks) (spec 9.3.3.1.1.5).
    /// `left_cbp`, `top_cbp`: neighbor CBP values.
    pub fn decode_cbp_luma(&mut self, state: &mut [u8; 1024], left_cbp: u8, top_cbp: u8) -> u8 {
        let mut cbp = 0u8;
        // Block 0: left=bit1 of left_cbp, top=bit2 of top_cbp
        let ctx0 = (((left_cbp >> 1) & 1) == 0) as usize + 2 * (((top_cbp >> 2) & 1) == 0) as usize;
        cbp |= self.get_cabac(&mut state[73 + ctx0]) as u8;
        // Block 1: left=bit0 of cbp, top=bit3 of top_cbp
        let ctx1 = ((cbp & 1) == 0) as usize + 2 * (((top_cbp >> 3) & 1) == 0) as usize;
        cbp |= (self.get_cabac(&mut state[73 + ctx1]) as u8) << 1;
        // Block 2: left=bit3 of left_cbp, top=bit0 of cbp
        let ctx2 = (((left_cbp >> 3) & 1) == 0) as usize + 2 * ((cbp & 1) == 0) as usize;
        cbp |= (self.get_cabac(&mut state[73 + ctx2]) as u8) << 2;
        // Block 3: left=bit2 of cbp, top=bit1 of cbp
        let ctx3 = (((cbp >> 2) & 1) == 0) as usize + 2 * (((cbp >> 1) & 1) == 0) as usize;
        cbp |= (self.get_cabac(&mut state[73 + ctx3]) as u8) << 3;
        cbp
    }

    /// Decode CBP chroma (0, 1, or 2) (spec 9.3.3.1.1.5).
    /// `left_cbp_chroma`, `top_cbp_chroma`: neighbor chroma CBP (0-2).
    pub fn decode_cbp_chroma(
        &mut self,
        state: &mut [u8; 1024],
        left_cbp_chroma: u8,
        top_cbp_chroma: u8,
    ) -> u8 {
        let ctx0 = (left_cbp_chroma > 0) as usize + 2 * (top_cbp_chroma > 0) as usize;
        if self.get_cabac(&mut state[77 + ctx0]) == 0 {
            return 0;
        }
        let ctx1 = 4 + (left_cbp_chroma == 2) as usize + 2 * (top_cbp_chroma == 2) as usize;
        1 + self.get_cabac(&mut state[77 + ctx1]) as u8
    }

    /// Decode reference index (unary with context switching) (spec 9.3.3.1.1.6).
    /// `left_ref`, `top_ref`: neighbor ref indices (-1 if unavailable).
    pub fn decode_ref_idx(&mut self, state: &mut [u8; 1024], left_ref: i8, top_ref: i8) -> i8 {
        let mut ctx = 54usize;
        if left_ref > 0 {
            ctx += 1;
        }
        if top_ref > 0 {
            ctx += 2;
        }

        if self.get_cabac(&mut state[ctx]) == 0 {
            return 0;
        }
        let mut ref_idx = 1i8;
        ctx = 58; // context 4+ (54 + 4)
        while self.get_cabac(&mut state[ctx]) != 0 {
            ref_idx += 1;
            ctx = 59; // stay at context 5 (54 + 5) for subsequent
            if ref_idx >= 32 {
                break;
            }
        }
        ref_idx
    }

    /// Decode motion vector difference component (spec 9.3.3.1.1.7).
    /// `ctx_base`: 40 for X, 47 for Y.
    /// `amvd`: sum of absolute MVD values from left and top neighbors.
    #[inline]
    pub fn decode_mvd_comp(&mut self, state: &mut [u8; 1024], ctx_base: usize, amvd: u32) -> i32 {
        // Context selection based on sum of neighbor MVDs
        let ctx_offset = if amvd < 3 {
            0
        } else if amvd <= 32 {
            1
        } else {
            2
        };
        let ctx = ctx_base + ctx_offset;

        if self.get_cabac(&mut state[ctx]) == 0 {
            return 0;
        }

        // Three advancing contexts followed by at most five bins
        // in a single context. Publish its final state only once.
        let mut magnitude = 1u32;
        for delta in 3..6 {
            if self.get_cabac(&mut state[ctx_base + delta]) == 0 {
                return self.get_cabac_bypass_sign(-(magnitude as i32));
            }
            magnitude += 1;
        }
        let mut repeated = state[ctx_base + 6];
        while magnitude < 9 && self.get_cabac(&mut repeated) != 0 {
            magnitude += 1;
        }
        state[ctx_base + 6] = repeated;
        if magnitude == 9 {
            magnitude += self.mvd_suffix();
        }
        self.get_cabac_bypass_sign(-(magnitude as i32))
    }

    #[inline(never)]
    fn mvd_suffix(&mut self) -> u32 {
        let mut extra = 0u32;
        let mut k = 3u32;
        while self.get_cabac_bypass() != 0 {
            extra = extra.wrapping_add(1u32.wrapping_shl(k));
            k += 1;
        }
        if k <= 16 {
            extra.wrapping_add(self.get_cabac_bypass_bits(k as u8))
        } else {
            while k > 0 {
                k -= 1;
                extra = extra.wrapping_add(self.get_cabac_bypass().wrapping_shl(k));
            }
            extra
        }
    }

    /// Decode QP delta (spec 9.3.3.1.1.5).
    /// `last_qp_delta_nonzero`: whether previous MB had non-zero QP delta.
    pub fn decode_mb_qp_delta(
        &mut self,
        state: &mut [u8; 1024],
        last_qp_delta_nonzero: bool,
    ) -> i32 {
        let ctx = 60 + last_qp_delta_nonzero as usize;
        if self.get_cabac(&mut state[ctx]) == 0 {
            return 0;
        }

        let mut val = 1u32;
        let mut uctx = 62usize;
        while self.get_cabac(&mut state[uctx]) != 0 {
            uctx = 63;
            val += 1;
            // |mb_qp_delta| <= 26 + QpBdOffset / 2: 64 bins at 10 bits.
            // The cap only stops a corrupt stream from looping forever.
            if val > 128 {
                break;
            }
        }

        // Convert unary to signed: 1->1, 2->-1, 3->2, 4->-2, ...
        if val & 1 != 0 {
            ((val + 1) >> 1) as i32
        } else {
            -(((val + 1) >> 1) as i32)
        }
    }

    /// Decode coded_block_flag for a block (spec 9.3.3.1.1.9).
    /// `cat`: block category (0-4 for 4:2:0).
    /// `left_nz`: whether left neighbor has non-zero coefficients.
    /// `top_nz`: whether top neighbor has non-zero coefficients.
    pub fn decode_coded_block_flag(
        &mut self,
        state: &mut [u8; 1024],
        cat: usize,
        left_nz: bool,
        top_nz: bool,
    ) -> bool {
        const CBF_BASE: [usize; 6] = [85, 89, 93, 97, 101, 1012];
        let ctx = CBF_BASE[cat] + left_nz as usize + 2 * top_nz as usize;
        self.get_cabac(&mut state[ctx]) != 0
    }
}

// Sillage: all a bin needs from its context state, in one word: the LPS
// ranges of the four range quartiles and both successor states. The state
// alone finds the word, so its load can start before the previous bin is
// known. The range then only picks a byte, with a shift: no memory access is
// left on the path from one range to the next, which paces the decoder.
// Quartile q has its LPS range at bit WIDE_SCALE - 8q.
// Include all byte values to preserve the upstream out-of-range behaviour.
static STATE_ROW: [u64; 256] = {
    let mut t = [0; 256];
    let mut s = 0;
    while s < 256 {
        let m = MLPS_STATE[(128 + s) & 255] as u64;
        let a = MLPS_STATE[(383 - s) & 255] as u64;
        let mut row = (m << ROW_AFTER_MPS) | (a << ROW_AFTER_LPS);
        let mut q = 0;
        while q < 4 {
            let l = LPS_RANGE[q * 128 + (s & 127)] as u64;
            row |= l << (WIDE_SCALE - 8 * q as u32);
            q += 1;
        }
        t[s] = row;
        s += 1;
    }
    t
};

#[test]
fn mvd_matches_bin_by_bin_decoding() {
    let mut seed = 42u32;
    let mut rnd = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 24) as u8
    };
    for i in 0..1024 {
        let data = [0; 256].map(|_| rnd());
        let bytes = &data[..i % 257];
        let mut a = CabacReader::new(bytes, 0);
        let mut b = CabacReader::new(bytes, 0);
        let mut s: [u8; 1024] = core::array::from_fn(|_| rnd() & 127);
        let mut t = s;
        for j in 0..32 {
            let base = 40 + 7 * (j % 2);
            let sum = [0, 2, 3, 32, 33, 510][(i + j) % 6];
            let ctx = base + usize::from(sum >= 3) + usize::from(sum > 32);
            let mut mag = 0i32;
            while mag < 9 {
                let idx = if mag == 0 {
                    ctx
                } else {
                    base + 2 + (mag as usize).min(4)
                };
                if a.get_cabac(&mut s[idx]) == 0 {
                    break;
                }
                mag += 1;
            }
            if mag == 9 {
                let mut k = 3;
                while a.get_cabac_bypass() != 0 {
                    mag = mag.wrapping_add(1i32.wrapping_shl(k));
                    k += 1;
                }
                for n in (0..k).rev() {
                    mag = mag.wrapping_add((a.get_cabac_bypass() as i32).wrapping_shl(n));
                }
            }
            if mag != 0 {
                // Initial offsets 510 and 511 are forbidden (9.3.1.2).
                // For these damaged slices compare the original signed
                // primitive as well. Its wrapping sign bit can differ from
                // the unsigned comparison in get_cabac_bypass.
                if bytes
                    .first_chunk::<2>()
                    .is_some_and(|v| u16::from_be_bytes(*v) >> 7 >= 510)
                {
                    mag = a.get_cabac_bypass_sign(mag.wrapping_neg());
                } else if a.get_cabac_bypass() != 0 {
                    mag = mag.wrapping_neg();
                }
            }
            assert_eq!(b.decode_mvd_comp(&mut t, base, sum), mag);
            assert_eq!(t, s);
            assert_eq!((a.low, a.range, a.pos), (b.low, b.range, b.pos));
        }
    }
}

#[test]
fn residual_wide_matches_compact_with_lookahead_and_truncation() {
    let mut seed = 12u32;
    let mut next = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 24) as u8
    };
    let kinds = [(0, 16), (1, 15), (2, 16), (3, 4), (3, 8), (4, 15), (5, 64)];
    for i in 0..1024 {
        let mut data = [0; 1024].map(|_| next());
        match i % 17 {
            0 => data.fill(0),
            1 => data.fill(255),
            2 => data[..2].fill(255),
            _ => {}
        }
        let bytes = if i % 3 == 0 {
            &data[..i % 100]
        } else {
            &data[..]
        };
        let mut wide = CabacReader::new(bytes, i % 6);
        let mut compact = CabacReader::new(bytes, i % 6);
        let mut a = init_cabac_states((i % 52) as i32, i % 3 == 1, (i % 3) as u32);
        let mut b = a;
        for j in 0..64 {
            let (cat, n) = kinds[(i + j) % kinds.len()];
            let field = next() & 1 == 0;
            let ctx = ResidualContexts::new(cat, n, field);
            assert_eq!(
                wide.decode_residual_cabac_field(&mut a, cat, n, field),
                compact.decode_residual_compact(&mut b, ctx, n),
                "case {i}, block {j}"
            );
            assert_eq!(
                (wide.low, wide.range, wide.pos),
                (compact.low, compact.range, compact.pos)
            );
            assert_eq!(a, b);
            assert_eq!(wide.get_cabac_bypass(), compact.get_cabac_bypass());
        }
    }
}

#[test]
fn sillage_all_bin_transitions() {
    let mut a = CabacReader::new(&[5, 7, 9, 11], 0);
    let mut b = CabacReader::new(&[5, 7, 9, 11], 0);
    for range in 256..=511 {
        for s in 0..=255 {
            let k = (range - lps_range_lookup(range, s)) << (CABAC_BITS + 1);
            for low in [1, 512, k - 1, k, k + 1, k + 128, u32::MAX, 0x80000000] {
                a.range = range;
                b.range = range;
                a.low = low;
                b.low = low;
                a.pos = 2;
                b.pos = 2;
                let (mut sa, mut sb) = (s, s);
                let x = a.reference_bin(&mut sa);
                let y = b.get_cabac(&mut sb);
                assert_eq!(
                    (x, sa, a.range, a.low, a.pos),
                    (y, sb, b.range, b.low, b.pos)
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refill_consumes_pairs_and_pads_the_tail() {
        let data = [1, 2, 0x89, 0xab, 0xf0];
        for len in 2..=data.len() {
            let mut reader = CabacReader::new(&data[..len], 0);
            for start in [2, 4, 6] {
                let byte = |i| u32::from(data[..len].get(i).copied().unwrap_or(0));
                let bits = (byte(start) << 9) | (byte(start + 1) << 1);
                assert_eq!(reader.refill_word(), bits.wrapping_sub(CABAC_MASK));
                assert_eq!(reader.pos, start + 2);
            }
        }
    }

    #[test]
    fn test_table_sizes() {
        assert_eq!(NORM_SHIFT.len(), 512);
        assert_eq!(LPS_RANGE.len(), 512);
        assert_eq!(MLPS_STATE.len(), 256);
    }

    #[test]
    fn test_norm_shift() {
        assert_eq!(norm_shift(0), 9);
        assert_eq!(norm_shift(1), 8);
        assert_eq!(norm_shift(128), 1);
        assert_eq!(norm_shift(255), 1);
        assert_eq!(norm_shift(256), 0);
    }

    #[test]
    fn test_lps_range_bounds() {
        // State 0 should give largest LPS range
        assert_eq!(lps_range_lookup(0x00, 0), 128);
        assert_eq!(lps_range_lookup(0x40, 0), 176);
        assert_eq!(lps_range_lookup(0x80, 0), 208);
        assert_eq!(lps_range_lookup(0xC0, 0), 240);
        // State 126 should give smallest LPS range (2)
        assert_eq!(lps_range_lookup(0x00, 126), 2);
        assert_eq!(lps_range_lookup(0xC0, 126), 2);
    }

    #[test]
    fn test_mlps_state_transitions() {
        // LPS transition from state 0 should go to state 2
        assert_eq!(MLPS_STATE[128], 2);
        // MPS transition from state 126 should go to state 126
        assert_eq!(MLPS_STATE[128 + 126], 126);
        assert_eq!(MLPS_STATE[128 + 127], 127);
    }

    #[test]
    fn test_init_path_equivalence() {
        // Test that both CABAC init paths produce the same decoded bits.
        // Use actual stream data from the test file.
        let h264_data = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/b_skip_test.h264"
        ));
        if h264_data.is_err() {
            return;
        } // Skip if test file not found
        let h264_data = h264_data.unwrap();
        let nals = crate::nal::parse_annex_b(&h264_data);
        // Find first slice NAL with enough data
        for nal in &nals {
            if nal.rbsp.len() < 20 {
                continue;
            }
            // Try both init paths starting at byte 3
            let offset = 3.min(nal.rbsp.len() - 10);

            let mut low1: u32 = (nal.rbsp[offset] as u32) << 18;
            low1 = low1.wrapping_add((nal.rbsp[offset + 1] as u32) << 10);
            low1 = low1.wrapping_add(1 << 9);
            let mut r1 = CabacReader {
                low: low1,
                range: 0x1FE,
                data: &nal.rbsp,
                pos: offset + 2,
                residual: [(0, 0); MAX_RESIDUAL_COEFFS],
            };

            let mut low2: u32 = (nal.rbsp[offset] as u32) << 18;
            low2 = low2.wrapping_add((nal.rbsp[offset + 1] as u32) << 10);
            low2 = low2.wrapping_add((nal.rbsp[offset + 2] as u32) << 2);
            low2 = low2.wrapping_add(2);
            let mut r2 = CabacReader {
                low: low2,
                range: 0x1FE,
                data: &nal.rbsp,
                pos: offset + 3,
                residual: [(0, 0); MAX_RESIDUAL_COEFFS],
            };

            let states = super::init_cabac_states(20, true, 0);
            let mut s1 = states;
            let mut s2 = states;

            let mut match_count = 0;
            for i in 0..100 {
                let ctx = 3 + (i % 10); // Use various context indices
                let b1 = r1.get_cabac(&mut s1[ctx]);
                let b2 = r2.get_cabac(&mut s2[ctx]);
                if b1 == b2 {
                    match_count += 1;
                }
            }
            // Both paths should produce identical bits
            assert_eq!(
                match_count, 100,
                "Init paths diverged: {}/100 bits matched",
                match_count
            );
            return;
        }
    }

    #[test]
    fn test_init_cabac_states() {
        // Just verify it doesn't panic and produces valid ranges
        let states = init_cabac_states(26, true, 0);
        for &s in &states {
            assert!(s <= 126);
        }
    }

    #[test]
    fn avc_bypass_bits_matches_loop() {
        let mut seed = 41u32;
        for range in 256..=510u32 {
            let bound = range << 17;
            for _ in 0..8 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let data = seed.to_be_bytes();
                let bit = 1u32 << (seed & 15);
                let sample = ((seed % bound) & !(bit - 1)) | bit;
                for low in [bit, bound - bit, sample, bound + bit, 0] {
                    for n in 0..=24u8 {
                        let reader = || CabacReader {
                            low,
                            range,
                            data: &data[..(n % 5) as usize],
                            pos: 0,
                            residual: [(0, 0); MAX_RESIDUAL_COEFFS],
                        };
                        let (mut a, mut b) = (reader(), reader());
                        let expected = (0..n).fold(0u32, |v, _| (v << 1) | a.get_cabac_bypass());
                        assert_eq!(b.get_cabac_bypass_bits(n), expected);
                        assert_eq!((b.low, b.range, b.pos), (a.low, a.range, a.pos));
                    }
                }
            }
        }
    }
    #[test]
    fn bypass_at_half_range_survives_refills_and_truncated_tails() {
        let data = [0xff, 0x80, 0, 0x55, 0xaa, 7, 9, 0, 0xff, 0xf0, 0x44, 1];
        for len in 0..=data.len() {
            for range in [256, 257, 383, 510, 511] {
                let half = range << CABAC_BITS;
                for low in [1, half - 1, half + 1, 2 * half - 1] {
                    let mut reference = CabacReader::new(&data[..len], 0);
                    (reference.range, reference.low, reference.pos) = (range, low, 0);
                    let mut wide = reference.widen();
                    let mut checkpoint = CabacReader::new(&[], 0);
                    for i in 1..=128 {
                        let bit = reference.get_cabac_bypass() != 0;
                        if i % 2 == 0 {
                            assert_eq!(wide.bypass(), bit);
                        } else {
                            assert_eq!(wide.signed(i), if bit { -i } else { i });
                        }
                        checkpoint.narrow(wide);
                        assert_eq!(
                            (checkpoint.low, checkpoint.range, checkpoint.pos),
                            (reference.low, reference.range, reference.pos),
                            "tail {len}, range {range}, low {low}, bin {i}"
                        );
                    }
                }
            }
        }
    }

    /// A bin decoded in the 64-bit registers leaves the reader exactly as
    /// the reference does: every range and state, on both sides of the
    /// decision and up to both ends of the legal values.
    #[test]
    fn sillage_wide_bins_match_the_reference() {
        let data = [90, 195, 145, 15, 231, 56, 100, 253, 2, 185, 126, 17];
        let mut a = CabacReader::new(&data, 0);
        let mut b = CabacReader::new(&data, 0);
        for range in 256..=511 {
            let top = range << (CABAC_BITS + 1);
            for s in 0..=255 {
                let k = (range - lps_range_lookup(range, s)) << (CABAC_BITS + 1);
                for low in [
                    1,
                    0x8000,
                    k - 0x8000,
                    k - 1,
                    k + 1,
                    k + 0x8000,
                    top - 0x8000,
                    top - 1,
                ] {
                    (a.low, a.range, a.pos) = (low, range, 2);
                    (b.low, b.range, b.pos) = (low, range, 2);
                    let (mut sa, mut sb) = (s, s);
                    let want = a.reference_bin(&mut sa) != 0;
                    let mut eng = b.widen();
                    let got = eng.bin(&mut sb);
                    b.narrow(eng);
                    assert_eq!(
                        (got, sb, b.low, b.range, b.pos),
                        (want, sa, a.low, a.range, a.pos),
                        "range {range} state {s} low {low:#x}"
                    );
                }
            }
        }
    }

    /// Escape suffixes of every length and both signs, on the 64-bit
    /// registers and with the 16-bit loops.
    #[test]
    fn sillage_wide_escape_matches_the_loop() {
        let mut longest = 0u8;
        for range in 256..=510u32 {
            let top = range << (CABAC_BITS + 1);
            for fill in [0x00, 0x5A, 0xFF] {
                let bytes = [fill; 12];
                for low in [1, 0x8000, top / 2 + 1, top - 0x8000, top - 1] {
                    for len in [0, 3, 12] {
                        let reader = || CabacReader {
                            low,
                            range,
                            data: &bytes[..len],
                            pos: 0,
                            residual: [(0, 0); MAX_RESIDUAL_COEFFS],
                        };
                        let (mut a, mut b) = (reader(), reader());
                        let mut k = 0u8;
                        while a.get_cabac_bypass() != 0 && k < 23 {
                            k += 1;
                        }
                        let want = ((1u32 << k) | a.get_cabac_bypass_bits(k)) - 1;
                        let (mut eng, got) = wide_escape(b.widen());
                        assert_eq!(got, want, "range {range} low {low:#x}");
                        for abs in [1, 15, 1 << 24] {
                            assert_eq!(eng.signed(abs), a.get_cabac_bypass_sign(-abs));
                        }
                        b.narrow(eng);
                        assert_eq!((b.low, b.range, b.pos), (a.low, a.range, a.pos));
                        longest = longest.max(k);
                    }
                }
            }
        }
        assert_eq!(longest, 23);
    }
}
