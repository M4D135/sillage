//! Motion compensation of whole blocks with AVX2 (spec 8.4.2.2).
//!
//! The row kernels of `x86.rs` give the same samples. Here a block is one
//! loop: its bounds are checked once, a row of 16 samples fits a register,
//! and each vertical filter keeps the rows it shares with the next one.
//!
//! Rows are loaded in whole registers, so up to 7 samples past the last one
//! that a filter needs. A block too close to the end of the plane for that
//! is left to the row kernels.

use core::arch::x86_64::*;

/// A row of samples, or of filter sums, as signed words: 16 of them with
/// 256 bits, 8 with 128. A six-tap sum is in -2550..=10710.
///
/// # Safety
///
/// AVX2 is available, and pointers are valid for the bytes read.
trait Words: Copy {
    /// Bytes read by `six_tap`.
    const SPAN: usize;
    /// Samples, widened.
    unsafe fn load(p: *const u8) -> Self;
    /// Horizontal sums, unrounded, of samples whose first tap is at `p`.
    unsafe fn six_tap(p: *const u8) -> Self;
    unsafe fn add(self, other: Self) -> Self;
    unsafe fn sub(self, other: Self) -> Self;
    unsafe fn saturating_add(self, other: Self) -> Self;
    unsafe fn quarter(self) -> Self;
    unsafe fn times(self, k: i16) -> Self;
    /// `(self * k + (1 << 14)) >> 15`: with `k` at `1 << (15 - n)`, a
    /// rounded shift by `n`.
    unsafe fn scaled(self, k: i16) -> Self;
    /// The samples clipped to bytes, in the low half for 8 of them.
    unsafe fn clipped(self) -> __m128i;
    /// The rounded mean of two rows clipped to bytes.
    unsafe fn clipped_mean(self, other: Self) -> __m128i;

    /// Six-tap sums of samples across six rows.
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn vertical(s: [Self; 6]) -> Self {
        // a - 5b + 20c = a + 5 * (4c - b)
        let [a, b, c] = [s[0].add(s[5]), s[1].add(s[4]), s[2].add(s[3])];
        a.add(c.times(4).sub(b).times(5))
    }

    /// The second pass over six rows of sums, rounded and shifted by 10. All
    /// in words, as x264 does: (a - 5b + 20c) / 16 is ((a - b) / 4 - b + c)
    /// / 4 + c, and nested divisions that round down are one division.
    /// Only the addition of c can overflow, by so little that a saturated
    /// sum still leads to a sample out of 0..=255, on the same side.
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn diagonal(s: [Self; 6]) -> Self {
        let [a, b, c] = [s[0].add(s[5]), s[1].add(s[4]), s[2].add(s[3])];
        let inner = a.sub(b).quarter().sub(b).saturating_add(c);
        inner.quarter().add(c).scaled(1 << 9)
    }

    /// A sum of one pass as a sample, not yet clipped.
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn half(self) -> Self {
        self.scaled(1 << 10)
    }
}

/// Pairs of neighbouring samples from the `k`th on, for `pmaddubsw`.
const fn pairs(k: u8) -> [u8; 16] {
    let mut mask = [0; 16];
    let mut i = 0;
    while i < 16 {
        mask[i] = k + (i as u8).div_ceil(2);
        i += 1;
    }
    mask
}

/// The three pairs of taps, and where their samples are.
const TAPS: [i16; 3] = [
    i16::from_le_bytes([1, -5i8 as u8]),
    i16::from_le_bytes([20, 20]),
    i16::from_le_bytes([-5i8 as u8, 1]),
];
static PAIRS: [[u8; 16]; 3] = [pairs(0), pairs(2), pairs(4)];

impl Words for __m256i {
    const SPAN: usize = 24;

    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn load(p: *const u8) -> Self {
        _mm256_cvtepu8_epi16(_mm_loadu_si128(p.cast()))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn six_tap(p: *const u8) -> Self {
        // Samples 0..8 come from the first lane, 8..16 from the second
        let low = _mm256_castsi128_si256(_mm_loadu_si128(p.cast()));
        let x = _mm256_inserti128_si256::<1>(low, _mm_loadu_si128(p.add(8).cast()));
        let sum = |i: usize| {
            let pairs = _mm256_broadcastsi128_si256(_mm_loadu_si128(PAIRS[i].as_ptr().cast()));
            _mm256_maddubs_epi16(_mm256_shuffle_epi8(x, pairs), _mm256_set1_epi16(TAPS[i]))
        };
        _mm256_add_epi16(sum(1), _mm256_add_epi16(sum(0), sum(2)))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn add(self, other: Self) -> Self {
        _mm256_add_epi16(self, other)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn sub(self, other: Self) -> Self {
        _mm256_sub_epi16(self, other)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn saturating_add(self, other: Self) -> Self {
        _mm256_adds_epi16(self, other)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn quarter(self) -> Self {
        _mm256_srai_epi16::<2>(self)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn times(self, k: i16) -> Self {
        _mm256_mullo_epi16(self, _mm256_set1_epi16(k))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn scaled(self, k: i16) -> Self {
        _mm256_mulhrs_epi16(self, _mm256_set1_epi16(k))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn clipped(self) -> __m128i {
        _mm_packus_epi16(
            _mm256_castsi256_si128(self),
            _mm256_extracti128_si256::<1>(self),
        )
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn clipped_mean(self, other: Self) -> __m128i {
        // Per lane, 8 samples of `self` then the same 8 of `other`
        let both = _mm256_packus_epi16(self, other);
        let mean = _mm256_avg_epu8(both, _mm256_srli_si256::<8>(both));
        _mm256_castsi256_si128(_mm256_permute4x64_epi64::<0b1000>(mean))
    }
}

impl Words for __m128i {
    const SPAN: usize = 16;

    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn load(p: *const u8) -> Self {
        _mm_cvtepu8_epi16(_mm_loadl_epi64(p.cast()))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn six_tap(p: *const u8) -> Self {
        let x = _mm_loadu_si128(p.cast());
        let sum = |i: usize| {
            let pairs = _mm_loadu_si128(PAIRS[i].as_ptr().cast());
            _mm_maddubs_epi16(_mm_shuffle_epi8(x, pairs), _mm_set1_epi16(TAPS[i]))
        };
        _mm_add_epi16(sum(1), _mm_add_epi16(sum(0), sum(2)))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn add(self, other: Self) -> Self {
        _mm_add_epi16(self, other)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn sub(self, other: Self) -> Self {
        _mm_sub_epi16(self, other)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn saturating_add(self, other: Self) -> Self {
        _mm_adds_epi16(self, other)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn quarter(self) -> Self {
        _mm_srai_epi16::<2>(self)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn times(self, k: i16) -> Self {
        _mm_mullo_epi16(self, _mm_set1_epi16(k))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn scaled(self, k: i16) -> Self {
        _mm_mulhrs_epi16(self, _mm_set1_epi16(k))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn clipped(self) -> __m128i {
        _mm_packus_epi16(self, self)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn clipped_mean(self, other: Self) -> __m128i {
        let both = _mm_packus_epi16(self, other);
        _mm_avg_epu8(both, _mm_srli_si128::<8>(both))
    }
}

/// `W` samples, and up to 8 when there are less.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn bytes<const W: usize>(p: *const u8) -> __m128i {
    match W {
        16 => _mm_loadu_si128(p.cast()),
        _ => _mm_loadl_epi64(p.cast()),
    }
}

/// Store the first `W` bytes of `v`.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn store<const W: usize>(p: *mut u8, v: __m128i) {
    match W {
        16 => _mm_storeu_si128(p.cast(), v),
        8 => _mm_storel_epi64(p.cast(), v),
        _ => p.cast::<i32>().write_unaligned(_mm_cvtsi128_si32(v)),
    }
}

/// Filter `h` rows of `W` samples. `row` filters one row from the six it
/// sees; five of them serve again for the next one.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn rows<V: Words, const W: usize>(
    h: usize,
    out: impl Fn(usize) -> *mut u8,
    input: impl Fn(usize) -> V,
    row: impl Fn(usize, [V; 6]) -> __m128i,
) {
    let mut s = [input(0), input(1), input(2), input(3), input(4)];
    for r in 0..h {
        let last = input(r + 5);
        store::<W>(out(r), row(r, [s[0], s[1], s[2], s[3], s[4], last]));
        s = [s[1], s[2], s[3], s[4], last];
    }
}

/// The block of `W` x `h` samples at `src`, moved by (`fx`, `fy`) quarters.
///
/// # Safety
///
/// AVX2 is available. `src` can be read from 2 rows above when `fy` isn't 0
/// to 3 rows below the block, each row from 2 samples before when `fx` isn't
/// 0 to `V::SPAN - 2` from the first one. `dst` can be written for `h` rows.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn interpolate<V: Words, const W: usize>(
    src: *const u8,
    stride: usize,
    dst: *mut u8,
    pitch: usize,
    h: usize,
    (fx, fy): (i32, i32),
) {
    let out = |r: usize| dst.add(r * pitch);
    // Quarter positions past the half take the next sample or the next row
    let (next, below) = (usize::from(fx == 3), usize::from(fy == 3));
    match (fx, fy) {
        (0, 0) => {
            for r in 0..h {
                store::<W>(out(r), bytes::<W>(src.add(r * stride)));
            }
        }
        (_, 0) => {
            for r in 0..h {
                let p = src.add(r * stride);
                let half = V::six_tap(p.sub(2)).half().clipped();
                let v = match fx {
                    2 => half,
                    _ => _mm_avg_epu8(half, bytes::<W>(p.add(next))),
                };
                store::<W>(out(r), v);
            }
        }
        (0, _) => {
            let top = src.sub(2 * stride);
            let input = |r: usize| V::load(top.add(r * stride));
            rows::<V, W>(h, out, input, |r, s| {
                let half = V::vertical(s).half().clipped();
                match fy {
                    2 => half,
                    _ => _mm_avg_epu8(half, bytes::<W>(src.add((r + below) * stride))),
                }
            });
        }
        (2, _) => {
            let top = src.sub(2 * stride + 2);
            let input = |r: usize| V::six_tap(top.add(r * stride));
            rows::<V, W>(h, out, input, |_, s| {
                let center = V::diagonal(s);
                match fy {
                    2 => center.clipped(),
                    _ => center.clipped_mean(s[2 + below].half()),
                }
            });
        }
        (_, 2) => {
            let top = src.sub(2 * stride);
            let sums = |r: usize| V::six_tap(top.add(r * stride).sub(2));
            let column = |r: usize| V::load(top.add(r * stride + next));
            let mut v = [column(0), column(1), column(2), column(3), column(4)];
            let mut s = [sums(0), sums(1), sums(2), sums(3), sums(4)];
            for r in 0..h {
                let (sum, sample) = (sums(r + 5), column(r + 5));
                let center = V::diagonal([s[0], s[1], s[2], s[3], s[4], sum]);
                let side = V::vertical([v[0], v[1], v[2], v[3], v[4], sample]).half();
                store::<W>(out(r), center.clipped_mean(side));
                s = [s[1], s[2], s[3], s[4], sum];
                v = [v[1], v[2], v[3], v[4], sample];
            }
        }
        _ => {
            let top = src.sub(2 * stride);
            let input = |r: usize| V::load(top.add(r * stride + next));
            rows::<V, W>(h, out, input, |r, s| {
                let across = V::six_tap(src.add((r + below) * stride).sub(2));
                across.half().clipped_mean(V::vertical(s).half())
            });
        }
    }
}

/// [`super::luma_mc_block`] for blocks 4, 8 or 16 samples wide. Returns
/// false, without writing, for the others and for those too close to the end
/// of `ref_y`.
#[allow(clippy::too_many_arguments)]
#[target_feature(enable = "avx2")]
#[inline(never)]
pub(super) fn luma_mc_block(
    ref_y: &[u8],
    src_stride: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    frac_x: i32,
    frac_y: i32,
    dst: &mut [u8],
    dst_off: usize,
    dst_stride: usize,
) -> bool {
    let span = match w {
        16 => <__m256i as Words>::SPAN,
        4 | 8 => <__m128i as Words>::SPAN,
        _ => return false,
    };
    if h == 0 || !(0..=3).contains(&frac_x) || !(0..=3).contains(&frac_y) {
        return false;
    }
    let before = if frac_x == 0 { 0 } else { 2 };
    let (above, below) = if frac_y == 0 { (0, 0) } else { (2, 3) };
    // The first byte past the `cols` read or written from `first` on
    let end = |rows: usize, stride: usize, first: usize, cols: usize| {
        rows.checked_mul(stride)?
            .checked_add(first)?
            .checked_add(cols)
    };
    let last_row = y.saturating_add(h - 1).saturating_add(below);
    if x < before
        || y < above
        || end(last_row, src_stride, x, span - 2).is_none_or(|n| n > ref_y.len())
        || end(h - 1, dst_stride, dst_off, w).is_none_or(|n| n > dst.len())
    {
        return false;
    }
    // SAFETY: the function requires AVX2. The last row read ends inside
    // `ref_y`, so all do. The first one starts in it, as y >= above and x >=
    // before, and so does every row between the two. Likewise for `dst`.
    unsafe {
        let src = ref_y.as_ptr().add(y * src_stride + x);
        let dst = dst.as_mut_ptr().add(dst_off);
        let frac = (frac_x, frac_y);
        match w {
            16 => interpolate::<__m256i, 16>(src, src_stride, dst, dst_stride, h, frac),
            8 => interpolate::<__m128i, 8>(src, src_stride, dst, dst_stride, h, frac),
            _ => interpolate::<__m128i, 4>(src, src_stride, dst, dst_stride, h, frac),
        }
    }
    true
}

/// Two rows of a chroma block, each as pairs of neighbouring samples.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn pair_rows(p: *const u8, stride: usize) -> __m256i {
    let row = |r: usize| _mm_loadu_si128(p.add(r * stride).cast());
    let rows = _mm256_inserti128_si256::<1>(_mm256_castsi128_si256(row(0)), row(1));
    let pairs = _mm_loadu_si128(PAIRS[0].as_ptr().cast());
    _mm256_shuffle_epi8(rows, _mm256_broadcastsi128_si256(pairs))
}

/// `chroma_bilinear_block` for blocks 4 or 8 samples wide with an even
/// number of rows, two rows at a time. Returns false, without writing, for
/// the others and for those too close to the end of `plane`.
#[allow(clippy::too_many_arguments)]
#[target_feature(enable = "avx2")]
#[inline(never)]
pub(super) fn chroma_block(
    plane: &[u8],
    first: usize,
    stride: usize,
    w: usize,
    h: usize,
    out: &mut [u8],
    out_off: usize,
    out_stride: usize,
    [c00, c01, c10, c11]: [u8; 4],
) -> bool {
    // The first byte past the `cols` read or written from `first` on
    let end = |rows: usize, stride: usize, first: usize, cols: usize| {
        rows.checked_mul(stride)?
            .checked_add(first)?
            .checked_add(cols)
    };
    if !matches!(w, 4 | 8)
        || h == 0
        || !h.is_multiple_of(2)
        || end(h, stride, first, 16).is_none_or(|n| n > plane.len())
        || end(h - 1, out_stride, out_off, w).is_none_or(|n| n > out.len())
    {
        return false;
    }
    let above_weights = _mm256_set1_epi16(i16::from_le_bytes([c00, c01]));
    let below_weights = _mm256_set1_epi16(i16::from_le_bytes([c10, c11]));
    // SAFETY: the function requires AVX2. Rows 0 to h of the block are read,
    // 16 bytes each, the last of them inside `plane`. Rows 0 to h - 1 are
    // written, `w` bytes each, the last of them inside `out`.
    unsafe {
        let src = plane.as_ptr().add(first);
        let out = out.as_mut_ptr().add(out_off);
        // The row above the first two, in the high half
        let mut last = pair_rows(src, 0);
        for r in (0..h).step_by(2) {
            let below = pair_rows(src.add((r + 1) * stride), stride);
            let above = _mm256_permute2x128_si256::<0x21>(last, below);
            last = below;
            // The weights add up to 64, so a sum fits a word
            let sum = _mm256_add_epi16(
                _mm256_maddubs_epi16(above, above_weights),
                _mm256_maddubs_epi16(below, below_weights),
            );
            let words = _mm256_mulhrs_epi16(sum, _mm256_set1_epi16(1 << 9));
            let bytes = _mm256_packus_epi16(words, words);
            for (i, row) in [
                _mm256_castsi256_si128(bytes),
                _mm256_extracti128_si256::<1>(bytes),
            ]
            .into_iter()
            .enumerate()
            {
                let to = out.add((r + i) * out_stride);
                if w == 8 {
                    store::<8>(to, row);
                } else {
                    store::<4>(to, row);
                }
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::scalar;
    use super::*;
    use alloc::vec::Vec;

    /// xorshift64 bytes, one in four at an end of the range.
    fn random_bytes(seed: &mut u64, n: usize) -> Vec<u8> {
        let mut byte = || {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            match *seed >> 61 {
                0 => 0,
                1 => 255,
                _ => (*seed >> 24) as u8,
            }
        };
        (0..n).map(|_| byte()).collect()
    }

    /// A block of a plane, moved by `frac`, and where it goes.
    #[derive(Clone, Copy, Debug)]
    struct Luma {
        at: (usize, usize),
        stride: usize,
        size: (usize, usize),
        frac: (i32, i32),
        to: (usize, usize),
    }

    impl Luma {
        /// The kernel on `plane`: `None` if it refused, having left `dst`.
        fn run(&self, plane: &[u8], dst: &mut [u8]) -> Option<()> {
            let before = dst.to_vec();
            let ((x, y), (w, h), (fx, fy), (off, pitch)) = (self.at, self.size, self.frac, self.to);
            // SAFETY: the tests return early without AVX2.
            let done =
                unsafe { luma_mc_block(plane, self.stride, x, y, w, h, fx, fy, dst, off, pitch) };
            assert!(done || before == dst, "{self:?} refused but written");
            done.then_some(())
        }

        fn check(&self, plane: &[u8], room: usize) {
            let ((x, y), (w, h), (fx, fy), (off, pitch)) = (self.at, self.size, self.frac, self.to);
            let (mut a, mut b) = (vec![0xa5; room], vec![0xa5; room]);
            self.run(plane, &mut a).expect("a block for the kernel");
            let s = self.stride;
            scalar::luma_mc_block(plane, s, x, y, w, h, fx, fy, &mut b, off, pitch);
            assert_eq!(a, b, "{self:?}");
        }

        /// The plane ends with the last byte that the kernel may read.
        fn reach(&self) -> usize {
            let below = if self.frac.1 == 0 { 0 } else { 3 };
            let span = if self.size.0 == 16 { 22 } else { 14 };
            (self.at.1 + self.size.1 - 1 + below) * self.stride + self.at.0 + span
        }
    }

    fn every_position() -> impl Iterator<Item = ((usize, usize), (i32, i32))> {
        let sizes = [4, 8, 16].into_iter();
        let sizes = sizes.flat_map(|w| [1, 2, 3, 4, 8, 16].map(|h| (w, h)));
        sizes.flat_map(|size| (0..16).map(move |f| (size, (f % 4, f / 4))))
    }

    #[test]
    fn avx2_luma_blocks_match_scalar_up_to_the_end_of_the_plane() {
        if !std::is_x86_feature_detected!("avx2") {
            return;
        }
        let mut seed = 0x3114_2512_u64;
        for (size, frac) in every_position() {
            for round in 0..12 {
                let block = Luma {
                    at: (2 + round % 5, 2 + round % 3),
                    stride: size.0 + 7 + round * 3,
                    size,
                    frac,
                    to: (round, size.0 + round % 4),
                };
                let plane = random_bytes(&mut seed, block.reach());
                let room = round + size.1 * block.to.1;
                block.check(&plane, room);
                // One byte less, on either side
                let short = &plane[..plane.len() - 1];
                assert_eq!(block.run(short, &mut vec![7; room]), None);
                let end = round + (size.1 - 1) * block.to.1 + size.0;
                assert_eq!(block.run(&plane, &mut vec![7; end - 1]), None);
            }
        }
    }

    #[test]
    fn avx2_luma_matches_scalar_at_the_ends_of_every_sum() {
        if !std::is_x86_feature_detected!("avx2") {
            return;
        }
        // The largest sum of six samples, or the smallest, on each row
        let stride = 40;
        for rows in 0..64usize {
            let sample = |i: usize| {
                let (r, c) = (i / stride, i % stride);
                let outer = matches!(c % 6, 0 | 2 | 3 | 5);
                255 * u8::from(outer == (rows >> (r % 6) & 1 == 1))
            };
            let plane: Vec<u8> = (0..stride * 24).map(sample).collect();
            for (size, frac) in every_position().filter(|(size, _)| size.1 >= 8) {
                let to = (0, size.0);
                let at = (2, 2);
                Luma {
                    at,
                    stride,
                    size,
                    frac,
                    to,
                }
                .check(&plane, size.0 * size.1);
            }
        }
    }

    #[test]
    fn avx2_luma_refuses_what_it_cannot_read_or_write() {
        if !std::is_x86_feature_detected!("avx2") {
            return;
        }
        let plane = vec![9; 64 * 64];
        let block = Luma {
            at: (8, 8),
            stride: 64,
            size: (16, 16),
            frac: (1, 1),
            to: (0, 16),
        };
        let run = |b: Luma| b.run(&plane, &mut [0; 256]);
        assert_eq!(run(block), Some(()));
        let widths = [0, 1, 2, 3, 5, 6, 7, 9, 12, 15, 17, 32, usize::MAX];
        let refused = widths
            .map(|w| Luma {
                size: (w, 4),
                ..block
            })
            .into_iter()
            .chain([0, usize::MAX - 2, usize::MAX].map(|h| Luma {
                size: (4, h),
                ..block
            }))
            // Nothing in the strides says how many rows there are
            .chain([usize::MAX - 2, usize::MAX].map(|h| Luma {
                size: (4, h),
                to: (0, 0),
                ..block
            }))
            .chain([(-1, 0), (4, 0), (0, -1), (0, 4)].map(|frac| Luma { frac, ..block }))
            .chain(
                [(1, 8), (8, 1), (0, 0), (usize::MAX, 8), (8, usize::MAX)]
                    .map(|at| Luma { at, ..block }),
            )
            .chain([usize::MAX, usize::MAX / 20 + 1].map(|stride| Luma { stride, ..block }))
            .chain(
                [(1, 16), (usize::MAX, 16), (0, 17), (0, usize::MAX / 15 + 1)]
                    .map(|to| Luma { to, ..block }),
            );
        for b in refused {
            assert_eq!(run(b), None, "{b:?}");
        }
    }

    /// `chroma_block` against the reference, `None` if it refused.
    fn chroma(
        plane: &[u8],
        (first, stride): (usize, usize),
        (w, h): (usize, usize),
        (off, pitch, room): (usize, usize, usize),
        weights: [u8; 4],
    ) -> Option<()> {
        let (mut a, mut b) = (vec![0x5a; room], vec![0x5a; room]);
        // SAFETY: the tests return early without AVX2.
        let done = unsafe { chroma_block(plane, first, stride, w, h, &mut a, off, pitch, weights) };
        if done {
            scalar::chroma_bilinear_block(plane, first, stride, w, h, &mut b, off, pitch, weights);
        }
        assert_eq!(a, b, "{w}x{h} {weights:?} written: {done}");
        done.then_some(())
    }

    #[test]
    fn avx2_chroma_blocks_match_scalar_up_to_the_end_of_the_plane() {
        if !std::is_x86_feature_detected!("avx2") {
            return;
        }
        let mut seed = 0x3114_5678_u64;
        for f in 0..64u8 {
            let (fx, fy) = (f % 8, f / 8);
            let weights = [(8 - fx) * (8 - fy), fx * (8 - fy), (8 - fx) * fy, fx * fy];
            for (i, h) in [2, 4, 6, 8, 16].into_iter().enumerate() {
                for w in [4, 8] {
                    let (first, stride) = (i, w + 1 + 5 * i);
                    let mut plane = random_bytes(&mut seed, h * stride + first + 16);
                    let to = (i, w + i, i + (h - 1) * (w + i) + w);
                    let at = (first, stride);
                    assert_eq!(chroma(&plane, at, (w, h), to, weights), Some(()));
                    let cramped = (to.0, to.1, to.2 - 1);
                    assert_eq!(chroma(&plane, at, (w, h), cramped, weights), None);
                    plane.pop();
                    assert_eq!(chroma(&plane, at, (w, h), to, weights), None);
                    // White everywhere is the largest sum
                    let white = vec![255; plane.len() + 1];
                    assert_eq!(chroma(&white, at, (w, h), to, weights), Some(()));
                }
            }
        }
    }

    #[test]
    fn avx2_chroma_refuses_what_it_cannot_read_or_write() {
        if !std::is_x86_feature_detected!("avx2") {
            return;
        }
        let plane = vec![3; 32 * 32];
        let run = |at, size, (off, pitch)| chroma(&plane, at, size, (off, pitch, 64), [16; 4]);
        assert_eq!(run((0, 32), (8, 8), (0, 8)), Some(()));
        for w in [0, 1, 2, 3, 5, 7, 9, 16, usize::MAX] {
            assert_eq!(run((0, 32), (w, 2), (0, 8)), None);
        }
        for h in [0, 1, 3, 5, 7, 34, usize::MAX - 1, usize::MAX] {
            assert_eq!(run((0, 32), (4, h), (0, 4)), None);
        }
        for at in [(usize::MAX, 32), (0, usize::MAX), (0, usize::MAX / 8 + 1)] {
            assert_eq!(run(at, (8, 8), (0, 8)), None);
        }
        for to in [(1, 8), (usize::MAX, 8), (0, 9), (0, usize::MAX / 7 + 1)] {
            assert_eq!(run((0, 32), (8, 8), to), None);
        }
    }
}
