//! Motion compensation of 8-bit blocks (spec 8.5.3.3.3 and 8.5.3.3.4.2).
//!
//! A block is filtered in strips of 16, 8, 4 and 2 columns, each from top to
//! bottom: a vertical filter then keeps in registers the rows that several
//! outputs share. What becomes of a row, stored, rounded, or averaged with
//! the other prediction, is up to the [`Out`] that receives it.
//!
//! Rows are loaded in whole registers, so up to `SLACK` samples past the
//! window that the filters need.

use core::arch::x86_64::*;

use crate::blocks::{Kept, Mean, Rounded, Window};

/// Columns read past those of the block at most: a strip of 2 columns loads
/// 16 bytes from the first tap on.
pub(crate) const SLACK: usize = 14;

/// Rows of samples or of 14-bit predictions, as words: 16 or 8 of them.
///
/// # Safety
///
/// AVX2 is available, and pointers are valid for the bytes accessed. `W` is
/// the number of words in use: 16 with 256 bits, 8, 4 or 2 with 128.
pub(crate) trait Words: Copy {
    /// Two rows with their words interleaved, for `pmaddwd`.
    type Zipped: Copy;
    unsafe fn widen<const W: usize>(p: *const u8) -> Self;
    /// Horizontal filter whose first tap is at `p`.
    unsafe fn across<const N: usize>(p: *const u8, taps: [i16; 4]) -> Self;
    /// Two rows with their bytes interleaved, for `pmaddubsw`.
    unsafe fn zip_bytes(a: __m128i, b: __m128i) -> Self;
    unsafe fn sum_bytes<const N: usize>(pairs: [Self; 4], taps: [i16; 4]) -> Self;
    unsafe fn zip(a: Self, b: Self) -> Self::Zipped;
    /// The second pass of a filter on both axes, shifted by 6.
    unsafe fn sum<const N: usize>(pairs: [Self::Zipped; 4], taps: [i32; 4]) -> Self;
    unsafe fn load<const W: usize>(p: *const i16) -> Self;
    unsafe fn store<const W: usize>(self, p: *mut i16);
    unsafe fn saturating_add(self, other: Self) -> Self;
    /// A sample with the 14 bits of a prediction.
    unsafe fn times_64(self) -> Self;
    /// `(self * k + (1 << 14)) >> 15`: with `k` at `1 << (15 - n)`, a
    /// rounded shift by `n`.
    unsafe fn scaled(self, k: i16) -> Self;
    /// The words clipped to bytes, in the low half when there are 8.
    unsafe fn clipped(self) -> __m128i;
}

/// The pairs of neighbours `k` and `k + 1` samples after each of 8 samples.
const fn neighbours(k: u8) -> [u8; 16] {
    let mut mask = [0; 16];
    let mut i = 0;
    while i < 16 {
        mask[i] = k + (i as u8).div_ceil(2);
        i += 1;
    }
    mask
}
static NEIGHBOURS: [[u8; 16]; 4] = [neighbours(0), neighbours(2), neighbours(4), neighbours(6)];

/// Pairs of taps for `pmaddubsw`. No sum of products leaves a word: see
/// `MAX_FILTER_ABS_SUM`.
fn byte_pairs<const N: usize>(f: &[i16; N]) -> [i16; 4] {
    let tap = |k: usize| f.get(k).map_or(0, |&t| t as u8);
    std::array::from_fn(|k| i16::from_le_bytes([tap(2 * k), tap(2 * k + 1)]))
}

/// Pairs of taps for `pmaddwd`.
fn word_pairs<const N: usize>(f: &[i16; N]) -> [i32; 4] {
    let tap = |k: usize| f.get(k).map_or(0, |&t| t as u16);
    std::array::from_fn(|k| (u32::from(tap(2 * k)) | u32::from(tap(2 * k + 1)) << 16) as i32)
}

impl Words for __m256i {
    type Zipped = [__m256i; 2];

    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn widen<const W: usize>(p: *const u8) -> Self {
        _mm256_cvtepu8_epi16(_mm_loadu_si128(p.cast()))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn across<const N: usize>(p: *const u8, taps: [i16; 4]) -> Self {
        // Outputs 0..8 come from the first lane, 8..16 from the second
        let low = _mm256_castsi128_si256(_mm_loadu_si128(p.cast()));
        let x = _mm256_inserti128_si256::<1>(low, _mm_loadu_si128(p.add(8).cast()));
        let pairs = std::array::from_fn(|k| {
            let mask = _mm_loadu_si128(NEIGHBOURS[k].as_ptr().cast());
            _mm256_shuffle_epi8(x, _mm256_broadcastsi128_si256(mask))
        });
        Self::sum_bytes::<N>(pairs, taps)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn zip_bytes(a: __m128i, b: __m128i) -> Self {
        let low = _mm256_castsi128_si256(_mm_unpacklo_epi8(a, b));
        _mm256_inserti128_si256::<1>(low, _mm_unpackhi_epi8(a, b))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn sum_bytes<const N: usize>(pairs: [Self; 4], taps: [i16; 4]) -> Self {
        let part = |k: usize| _mm256_maddubs_epi16(pairs[k], _mm256_set1_epi16(taps[k]));
        let mut sum = _mm256_add_epi16(part(0), part(1));
        if N == 8 {
            sum = _mm256_add_epi16(sum, _mm256_add_epi16(part(2), part(3)));
        }
        sum
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn zip(a: Self, b: Self) -> Self::Zipped {
        [_mm256_unpacklo_epi16(a, b), _mm256_unpackhi_epi16(a, b)]
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn sum<const N: usize>(pairs: [Self::Zipped; 4], taps: [i32; 4]) -> Self {
        let [low, high] = [0, 1].map(|i| sum_words::<N>(pairs.map(|p| p[i]), taps));
        _mm256_packs_epi32(low, high)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn load<const W: usize>(p: *const i16) -> Self {
        _mm256_loadu_si256(p.cast())
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn store<const W: usize>(self, p: *mut i16) {
        _mm256_storeu_si256(p.cast(), self)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn saturating_add(self, other: Self) -> Self {
        _mm256_adds_epi16(self, other)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn times_64(self) -> Self {
        _mm256_slli_epi16::<6>(self)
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
}

impl Words for __m128i {
    type Zipped = __m256i;

    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn widen<const W: usize>(p: *const u8) -> Self {
        _mm_cvtepu8_epi16(_mm_loadl_epi64(p.cast()))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn across<const N: usize>(p: *const u8, taps: [i16; 4]) -> Self {
        let x = _mm_loadu_si128(p.cast());
        let pairs = std::array::from_fn(|k| {
            _mm_shuffle_epi8(x, _mm_loadu_si128(NEIGHBOURS[k].as_ptr().cast()))
        });
        Self::sum_bytes::<N>(pairs, taps)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn zip_bytes(a: __m128i, b: __m128i) -> Self {
        _mm_unpacklo_epi8(a, b)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn sum_bytes<const N: usize>(pairs: [Self; 4], taps: [i16; 4]) -> Self {
        let part = |k: usize| _mm_maddubs_epi16(pairs[k], _mm_set1_epi16(taps[k]));
        let mut sum = _mm_add_epi16(part(0), part(1));
        if N == 8 {
            sum = _mm_add_epi16(sum, _mm_add_epi16(part(2), part(3)));
        }
        sum
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn zip(a: Self, b: Self) -> Self::Zipped {
        let low = _mm256_castsi128_si256(_mm_unpacklo_epi16(a, b));
        _mm256_inserti128_si256::<1>(low, _mm_unpackhi_epi16(a, b))
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn sum<const N: usize>(pairs: [Self::Zipped; 4], taps: [i32; 4]) -> Self {
        let sum = sum_words::<N>(pairs, taps);
        _mm_packs_epi32(
            _mm256_castsi256_si128(sum),
            _mm256_extracti128_si256::<1>(sum),
        )
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn load<const W: usize>(p: *const i16) -> Self {
        match W {
            8 => _mm_loadu_si128(p.cast()),
            4 => _mm_loadl_epi64(p.cast()),
            _ => _mm_cvtsi32_si128(p.cast::<i32>().read_unaligned()),
        }
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn store<const W: usize>(self, p: *mut i16) {
        match W {
            8 => _mm_storeu_si128(p.cast(), self),
            4 => _mm_storel_epi64(p.cast(), self),
            _ => p.cast::<i32>().write_unaligned(_mm_cvtsi128_si32(self)),
        }
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn saturating_add(self, other: Self) -> Self {
        _mm_adds_epi16(self, other)
    }
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn times_64(self) -> Self {
        _mm_slli_epi16::<6>(self)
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
}

/// Eight sums of `N` words times their taps, shifted by 6.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn sum_words<const N: usize>(pairs: [__m256i; 4], taps: [i32; 4]) -> __m256i {
    let part = |k: usize| _mm256_madd_epi16(pairs[k], _mm256_set1_epi32(taps[k]));
    let mut sum = _mm256_add_epi32(part(0), part(1));
    if N == 8 {
        sum = _mm256_add_epi32(sum, _mm256_add_epi32(part(2), part(3)));
    }
    _mm256_srai_epi32::<6>(sum)
}

/// `W` bytes, and up to 8 when there are less.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn load_bytes<const W: usize>(p: *const u8) -> __m128i {
    match W {
        16 => _mm_loadu_si128(p.cast()),
        _ => _mm_loadl_epi64(p.cast()),
    }
}

/// Store the first `W` bytes of `v`.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn store_bytes<const W: usize>(p: *mut u8, v: __m128i) {
    match W {
        16 => _mm_storeu_si128(p.cast(), v),
        8 => _mm_storel_epi64(p.cast(), v),
        4 => p.cast::<i32>().write_unaligned(_mm_cvtsi128_si32(v)),
        _ => p.cast::<i16>().write_unaligned(_mm_cvtsi128_si32(v) as i16),
    }
}

/// Where the rows of a prediction go.
///
/// # Safety
///
/// Implementations write the `W` samples from column `x` of row `r` on, and
/// nothing else: a value exists only for a block that has room for them.
pub(crate) trait Out: Copy {
    unsafe fn put<V: Words, const W: usize>(self, r: usize, x: usize, v: V);
}

impl Out for Kept {
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn put<V: Words, const W: usize>(self, r: usize, x: usize, v: V) {
        v.store::<W>(self.to.add(r * self.stride + x));
    }
}

impl Out for Rounded {
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn put<V: Words, const W: usize>(self, r: usize, x: usize, v: V) {
        store_bytes::<W>(self.to.add(r * self.stride + x), v.scaled(1 << 9).clipped());
    }
}

impl Out for Mean {
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn put<V: Words, const W: usize>(self, r: usize, x: usize, v: V) {
        // A sum that saturates is far past the largest or smallest sample
        let sum = v.saturating_add(V::load::<W>(self.kept.add(r * self.pitch + x)));
        store_bytes::<W>(
            self.to.add(r * self.stride + x),
            sum.scaled(1 << 8).clipped(),
        );
    }
}

/// Vertical filter of `h` rows, an even number, two at a time: the pairs of
/// rows of one output serve again two rows below.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn down<const N: usize, R: Copy, Z: Copy, V>(
    h: usize,
    row: impl Fn(usize) -> R,
    zip: impl Fn(R, R) -> Z,
    sum: impl Fn([Z; 4]) -> V,
    put: impl Fn(usize, V),
) {
    let mut above = row(0);
    let mut pair = |r: usize| {
        let below = row(r);
        let z = zip(above, below);
        above = below;
        z
    };
    // Pairs that start on the rows of even rank, and of odd rank
    let mut even = [pair(1); 4];
    let mut odd = [pair(2); 4];
    for k in 1..N / 2 - 1 {
        even[k] = pair(2 * k + 1);
        odd[k] = pair(2 * k + 2);
    }
    for r in (0..h).step_by(2) {
        even[N / 2 - 1] = pair(r + N - 1);
        odd[N / 2 - 1] = pair(r + N);
        put(r, sum(even));
        put(r + 1, sum(odd));
        even = [even[1], even[2], even[3], even[3]];
        odd = [odd[1], odd[2], odd[3], odd[3]];
    }
}

/// Columns `x` to `x + W` of a block.
///
/// # Safety
///
/// AVX2 is available. The window of the block can be read with its slack,
/// and `out` has room for the block.
#[target_feature(enable = "avx2")]
#[inline(never)]
unsafe fn strip<V: Words, const W: usize, const N: usize, O: Out>(
    window: &Window<'_, N>,
    x: usize,
    out: O,
) {
    let (stride, h) = (window.stride, window.size.1);
    let top = window.src.as_ptr().add(window.first + x);
    let row = |r: usize| top.add(r * stride);
    let put = |r: usize, v: V| out.put::<V, W>(r, x, v);
    match (window.across, window.down) {
        (None, None) => {
            for r in 0..h {
                put(r, V::widen::<W>(row(r)).times_64());
            }
        }
        (Some(f), None) => {
            let taps = byte_pairs(f);
            for r in 0..h {
                put(r, V::across::<N>(row(r), taps));
            }
        }
        (None, Some(f)) => {
            let taps = byte_pairs(f);
            down::<N, _, _, V>(
                h,
                |r| load_bytes::<W>(row(r)),
                |a, b| V::zip_bytes(a, b),
                |pairs| V::sum_bytes::<N>(pairs, taps),
                put,
            );
        }
        (Some(f), Some(g)) => {
            let (first, second) = (byte_pairs(f), word_pairs(g));
            down::<N, _, _, V>(
                h,
                |r| V::across::<N>(row(r), first),
                |a, b| V::zip(a, b),
                |pairs| V::sum::<N>(pairs, second),
                put,
            );
        }
    }
}

/// Interpolates a block. Returns false, with nothing written, for sizes that
/// no picture block has and for a window too close to the end of its samples.
///
/// # Safety
///
/// AVX2 is available, and `out` has room for the block.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn interpolate<const N: usize, O: Out>(window: &Window<'_, N>, out: O) -> bool {
    if !window.fits(SLACK) {
        return false;
    }
    let w = window.size.0;
    let mut x = 0;
    while x + 16 <= w {
        strip::<__m256i, 16, N, O>(window, x, out);
        x += 16;
    }
    if w & 8 != 0 {
        strip::<__m128i, 8, N, O>(window, x, out);
        x += 8;
    }
    if w & 4 != 0 {
        strip::<__m128i, 4, N, O>(window, x, out);
        x += 4;
    }
    if N == 4 && w & 2 != 0 {
        strip::<__m128i, 2, N, O>(window, x, out);
    }
    true
}

/// The rounded mean of two rows of samples.
#[inline]
pub(crate) fn mean(dst: &mut [u8], a: &[u8], b: &[u8]) {
    let n = dst.len().min(a.len()).min(b.len());
    let mut i = 0;
    // SAFETY: SSE2 is part of x86-64. The three slices have at least `n`
    // bytes, and every access ends at `n` at most.
    unsafe {
        let (d, a, b) = (dst.as_mut_ptr(), a.as_ptr(), b.as_ptr());
        while i + 16 <= n {
            let (x, y) = (
                _mm_loadu_si128(a.add(i).cast()),
                _mm_loadu_si128(b.add(i).cast()),
            );
            _mm_storeu_si128(d.add(i).cast(), _mm_avg_epu8(x, y));
            i += 16;
        }
        if i + 8 <= n {
            let (x, y) = (
                _mm_loadl_epi64(a.add(i).cast()),
                _mm_loadl_epi64(b.add(i).cast()),
            );
            _mm_storel_epi64(d.add(i).cast(), _mm_avg_epu8(x, y));
            i += 8;
        }
        if i + 4 <= n {
            let word = |p: *const u8| _mm_cvtsi32_si128(p.add(i).cast::<i32>().read_unaligned());
            let mean = _mm_cvtsi128_si32(_mm_avg_epu8(word(a), word(b)));
            d.add(i).cast::<i32>().write_unaligned(mean);
            i += 4;
        }
        while i < n {
            *d.add(i) = ((u16::from(*a.add(i)) + u16::from(*b.add(i)) + 1) >> 1) as u8;
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::random_bytes;

    #[test]
    fn mean_matches_the_formula_for_every_length() {
        let mut seed = 0x3114_0808_u64;
        for n in 0..=70 {
            let (a, b) = (random_bytes(&mut seed, n), random_bytes(&mut seed, n));
            let mut got = vec![0; n + 1];
            mean(&mut got[..n], &a, &b);
            for i in 0..n {
                let want = (u16::from(a[i]) + u16::from(b[i])).div_ceil(2);
                assert_eq!(u16::from(got[i]), want);
            }
            assert_eq!(got[n], 0);
        }
    }
}
