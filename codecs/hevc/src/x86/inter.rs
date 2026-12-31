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

use super::end;

/// Bytes read past the window of a block at most: a strip of 2 columns loads
/// 16 bytes from the first tap on.
const SLACK: usize = 14;

/// The samples that a block is made from, and how.
#[derive(Clone, Copy)]
pub(crate) struct Window<'a, const N: usize> {
    pub src: &'a [u8],
    /// The first sample: that of the block, less `N / 2 - 1` columns with a
    /// horizontal filter, and as many rows with a vertical one.
    pub first: usize,
    pub stride: usize,
    /// Width and height of the block.
    pub size: (usize, usize),
    pub across: Option<&'a [i16; N]>,
    pub down: Option<&'a [i16; N]>,
}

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

/// 14-bit predictions, kept for a weighted or a second prediction.
#[derive(Clone, Copy)]
pub(crate) struct Kept {
    to: *mut i16,
    stride: usize,
}

impl Kept {
    pub fn new(to: &mut [i16], stride: usize, size: (usize, usize)) -> Option<Self> {
        let fits = end(0, stride, size).is_some_and(|n| n <= to.len());
        fits.then_some(Self {
            to: to.as_mut_ptr(),
            stride,
        })
    }
}

impl Out for Kept {
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn put<V: Words, const W: usize>(self, r: usize, x: usize, v: V) {
        v.store::<W>(self.to.add(r * self.stride + x));
    }
}

/// Samples of a prediction from one picture.
#[derive(Clone, Copy)]
pub(crate) struct Rounded {
    to: *mut u8,
    stride: usize,
}

impl Rounded {
    pub fn new(to: &mut [u8], stride: usize, size: (usize, usize)) -> Option<Self> {
        let fits = end(0, stride, size).is_some_and(|n| n <= to.len());
        fits.then_some(Self {
            to: to.as_mut_ptr(),
            stride,
        })
    }
}

impl Out for Rounded {
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn put<V: Words, const W: usize>(self, r: usize, x: usize, v: V) {
        store_bytes::<W>(self.to.add(r * self.stride + x), v.scaled(1 << 9).clipped());
    }
}

/// Samples of the mean with a prediction already [`Kept`].
#[derive(Clone, Copy)]
pub(crate) struct Mean {
    kept: *const i16,
    pitch: usize,
    to: *mut u8,
    stride: usize,
}

impl Mean {
    /// # Safety
    ///
    /// The `size.1` rows of `size.0` bytes, `stride` apart from `to` on, can
    /// be written, and nothing else accesses them.
    pub unsafe fn new(
        kept: &[i16],
        pitch: usize,
        to: *mut u8,
        stride: usize,
        size: (usize, usize),
    ) -> Option<Self> {
        let fits = end(0, pitch, size).is_some_and(|n| n <= kept.len());
        fits.then_some(Self {
            kept: kept.as_ptr(),
            pitch,
            to,
            stride,
        })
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
    let (w, h) = window.size;
    let rows = h + if window.down.is_some() { N - 1 } else { 0 };
    if !matches!(N, 4 | 8)
        || !(2..=64).contains(&w)
        || !(2..=64).contains(&h)
        || (w | h) & 1 != 0
        || end(window.first, window.stride, (w + SLACK, rows)).is_none_or(|n| n > window.src.len())
    {
        return false;
    }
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
    if w & 2 != 0 {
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

    const LUMA: [[i16; 8]; 3] = [
        [-1, 4, -10, 58, 17, -5, 1, 0],
        [-1, 4, -11, 40, 40, -11, 4, -1],
        [0, 1, -5, 17, 58, -10, 4, -1],
    ];
    const CHROMA: [[i16; 4]; 7] = [
        [-2, 58, 10, -2],
        [-4, 54, 16, -2],
        [-6, 46, 28, -4],
        [-4, 36, 36, -4],
        [-4, 28, 46, -6],
        [-2, 16, 54, -4],
        [-2, 10, 58, -2],
    ];
    /// Every size of a prediction block, luma or chroma of any format.
    const SIDES: [usize; 12] = [2, 4, 6, 8, 12, 16, 24, 32, 48, 64, 10, 30];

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

    /// The 14-bit predictions of a block, as the specification has them but
    /// for the saturation, one sample at a time.
    fn reference<const N: usize>(b: &Window<'_, N>) -> Vec<i32> {
        let at = |c: usize, r: usize| i32::from(b.src[b.first + r * b.stride + c]);
        let across = |c: usize, r: usize| match b.across {
            Some(f) => (0..N).map(|k| i32::from(f[k]) * at(c + k, r)).sum(),
            None => at(c, r),
        };
        let (w, h) = b.size;
        let sample = |i: usize| {
            let (c, r) = (i % w, i / w);
            let column =
                |f: &[i16; N]| -> i32 { (0..N).map(|k| i32::from(f[k]) * across(c, r + k)).sum() };
            match (b.across, b.down) {
                (None, None) => at(c, r) << 6,
                (_, None) => across(c, r),
                (None, Some(f)) => column(f),
                (Some(_), Some(f)) => (column(f) >> 6).clamp(-32768, 32767),
            }
        };
        (0..w * h).map(sample).collect()
    }

    /// Runs a block through the three outputs.
    fn check<const N: usize>(b: &Window<'_, N>, seed: &mut u64) {
        let ((w, h), want) = (b.size, reference(b));
        let (stride, room) = (w + 5, (h - 1) * (w + 5) + w);
        let name = format!("{w}x{h}, {:?}, {:?}", b.across, b.down);
        // Rows of a block that has just room enough, and what is between
        let compare = |got: Vec<i32>, want: &dyn Fn(usize) -> i32, unused: i32| {
            for (i, v) in got.into_iter().enumerate() {
                let (r, c) = (i / stride, i % stride);
                let want = if c < w { want(r * w + c) } else { unused };
                assert_eq!(v, want, "{name}: ({c}, {r})");
            }
        };
        let mut kept = vec![0x1234; room];
        let mut rounded = vec![0x77; room];
        let mut mean = vec![0x77; room];
        let first: Vec<i16> = random_bytes(seed, 2 * w * h)
            .as_chunks()
            .0
            .iter()
            .map(|&v| i16::from_le_bytes(v))
            .collect();
        // SAFETY: the tests return early without AVX2, and `mean` has room.
        unsafe {
            let out = Kept::new(&mut kept, stride, b.size).unwrap();
            assert!(interpolate(b, out), "{name} refused");
            let out = Rounded::new(&mut rounded, stride, b.size).unwrap();
            assert!(interpolate(b, out));
            let out = Mean::new(&first, w, mean.as_mut_ptr(), stride, b.size).unwrap();
            assert!(interpolate(b, out));
        }
        compare(
            kept.into_iter().map(i32::from).collect(),
            &|i| want[i],
            0x1234,
        );
        let sample = |i: usize| ((want[i] + 32) >> 6).clamp(0, 255);
        compare(rounded.into_iter().map(i32::from).collect(), &sample, 0x77);
        let sample = |i: usize| ((want[i] + i32::from(first[i]) + 64) >> 7).clamp(0, 255);
        compare(mean.into_iter().map(i32::from).collect(), &sample, 0x77);
    }

    /// Calls `f` with each pair of filters, of which either can be missing.
    fn each_pair<const N: usize>(
        filters: &'static [[i16; N]],
        mut f: impl FnMut(Option<&'static [i16; N]>, Option<&'static [i16; N]>),
    ) {
        let axis = || std::iter::once(None).chain(filters.iter().map(Some));
        for across in axis() {
            for down in axis() {
                f(across, down);
            }
        }
    }

    fn sizes_and_filters<const N: usize>(filters: &'static [[i16; N]], seed: &mut u64) {
        let mut turn = 0;
        for w in SIDES {
            each_pair(filters, |across, down| {
                turn += 1;
                // Every height with each width in turn, small ones always
                for h in [SIDES[turn % 3], SIDES[turn % SIDES.len()]] {
                    let (stride, first) = (w + N + turn % 9, turn % 5);
                    let rows = h + if down.is_some() { N - 1 } else { 0 };
                    let end = first + (rows - 1) * stride + w + SLACK;
                    let src = random_bytes(seed, end);
                    let mut b = Window {
                        src: &src,
                        first,
                        stride,
                        size: (w, h),
                        across,
                        down,
                    };
                    check(&b, seed);
                    // One byte less, and the last row could be read past it
                    b.src = &src[..end - 1];
                    let mut kept = vec![9; w * h];
                    let out = Kept::new(&mut kept, w, b.size).unwrap();
                    // SAFETY: the tests return early without AVX2.
                    assert!(!unsafe { interpolate(&b, out) });
                    assert!(kept.iter().all(|&v| v == 9));
                }
            });
        }
    }

    #[test]
    fn avx2_predictions_match_the_filters_up_to_the_end_of_the_plane() {
        if super::super::available() {
            let mut seed = 0x3114_2305_u64;
            sizes_and_filters(&LUMA, &mut seed);
            sizes_and_filters(&CHROMA, &mut seed);
        }
    }

    /// Black and white samples that match the signs of both filters give the
    /// largest and the smallest sums, one of which doesn't fit a word.
    #[test]
    fn avx2_predictions_saturate_like_the_portable_code() {
        fn extremes<const N: usize>(filters: &'static [[i16; N]], seed: &mut u64) -> i32 {
            let mut largest = 0;
            each_pair(filters, |across, down| {
                let sign = |f: Option<&[i16; N]>, k: usize| f.is_some_and(|f| f[k % N] < 0);
                for flip in [false, true] {
                    let (w, h, stride) = (24, 16, 40);
                    let white = |i: usize| {
                        let (r, c) = (i / stride, i % stride);
                        sign(across, c) ^ sign(down, r) ^ flip
                    };
                    let src: Vec<u8> = (0..stride * 26)
                        .map(|i| if white(i) { 0 } else { 255 })
                        .collect();
                    let b = Window {
                        src: &src,
                        first: 0,
                        stride,
                        size: (w, h),
                        across,
                        down,
                    };
                    largest = largest.max(reference(&b).into_iter().max().unwrap());
                    check(&b, seed);
                }
            });
            largest
        }
        if super::super::available() {
            let mut seed = 0x3114_7777_u64;
            assert_eq!(extremes(&LUMA, &mut seed), 32767);
            assert!(extremes(&CHROMA, &mut seed) < 32767);
        }
    }

    #[test]
    fn avx2_predictions_refuse_what_no_block_has() {
        if !super::super::available() {
            return;
        }
        let src = vec![1; 100 * 100];
        let b = Window {
            src: &src,
            first: 0,
            stride: 100,
            size: (8, 8),
            across: Some(&LUMA[1]),
            down: Some(&LUMA[1]),
        };
        let mut room = vec![0; 100 * 100];
        let out = Kept::new(&mut room, 100, (100, 100)).unwrap();
        // SAFETY: AVX2 is available, and the output has room for them all.
        let mut run = |b: Window<'_, 8>| unsafe { interpolate(&b, out) };
        assert!(run(b));
        for side in [0, 1, 3, 7, 65, 66, usize::MAX] {
            assert!(
                !run(Window {
                    size: (side, 8),
                    ..b
                }),
                "{side} wide"
            );
            assert!(
                !run(Window {
                    size: (8, side),
                    ..b
                }),
                "{side} high"
            );
        }
        for (first, stride) in [(usize::MAX, 100), (0, usize::MAX), (0, usize::MAX / 14 + 1)] {
            assert!(!run(Window { first, stride, ..b }));
        }
        // Outputs without room
        assert!(Kept::new(&mut [0; 63], 8, (8, 8)).is_none());
        assert!(Rounded::new(&mut [0; 63], 8, (8, 8)).is_none());
        assert!(Rounded::new(&mut [0; 63], usize::MAX, (8, 8)).is_none());
        assert!(Rounded::new(&mut [0; 63], 8, (8, 0)).is_none());
        // SAFETY: nothing is written.
        let mean = |n| unsafe { Mean::new(&vec![0; n], 8, std::ptr::dangling_mut(), 8, (8, 8)) };
        assert!(mean(64).is_some() && mean(63).is_none());
    }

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
