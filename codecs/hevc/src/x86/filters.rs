//! In-loop filters of 8-bit samples: deblocking (spec 8.7.2.5) and sample
//! adaptive offset (8.7.3). Also what comes just before them, the addition
//! of a residual to its prediction.

use core::arch::x86_64::*;

use super::end;

// ---- Deblocking ----

/// The words of 8 lines in order, those of a segment replaced by its first
/// (`[0]`) or its last one (`[1]`).
static ENDS: [[u8; 16]; 2] = [
    [0, 1, 0, 1, 0, 1, 0, 1, 8, 9, 8, 9, 8, 9, 8, 9],
    [6, 7, 6, 7, 6, 7, 6, 7, 14, 15, 14, 15, 14, 15, 14, 15],
];

/// Both ends of each segment of `v`.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn ends(v: __m128i) -> [__m128i; 2] {
    let pick = |mask: &[u8; 16]| _mm_shuffle_epi8(v, _mm_loadu_si128(mask.as_ptr().cast()));
    [pick(&ENDS[0]), pick(&ENDS[1])]
}

/// `|a - 2 * b + c|`, how much three samples bend.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn bend(a: __m128i, b: __m128i, c: __m128i) -> __m128i {
    _mm_abs_epi16(_mm_sub_epi16(_mm_add_epi16(a, c), _mm_add_epi16(b, b)))
}

#[target_feature(enable = "avx2")]
#[inline]
unsafe fn distance(a: __m128i, b: __m128i) -> __m128i {
    _mm_abs_epi16(_mm_sub_epi16(a, b))
}

/// `v` within `limit` of `center`.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn near(v: __m128i, center: __m128i, limit: __m128i) -> __m128i {
    let v = _mm_max_epi16(v, _mm_sub_epi16(center, limit));
    _mm_min_epi16(v, _mm_add_epi16(center, limit))
}

/// One value for each of the two segments.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn per_segment([a, b]: [i32; 2]) -> __m128i {
    _mm_unpacklo_epi64(_mm_set1_epi16(a as i16), _mm_set1_epi16(b as i16))
}

/// The samples of the low and high halves of `v`, as words.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn halves(v: __m128i) -> [__m128i; 2] {
    [
        _mm_cvtepu8_epi16(v),
        _mm_unpackhi_epi8(v, _mm_setzero_si128()),
    ]
}

/// Deblocks the 8 luma lines, in two segments of 4, across the middle of the
/// 8x8 samples that start at `plane[first]` (spec 8.7.2.5.3, .6 and .7).
/// `tc` is 0 for a segment that isn't filtered. Returns false, with nothing
/// done, when the plane doesn't hold all of them.
///
/// # Safety
///
/// AVX2 is available.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn luma_edge<const VERTICAL: bool>(
    plane: &mut [u8],
    first: usize,
    stride: usize,
    beta: i32,
    tc: [i32; 2],
) -> bool {
    if end(first, stride, (8, 8)).is_none_or(|n| n > plane.len()) {
        return false;
    }
    let at = plane.as_mut_ptr().add(first);
    let line = |i: usize| _mm_loadl_epi64(at.add(i * stride).cast());
    let [p3, p2, p1, p0, q0, q1, q2, q3] = if VERTICAL {
        let pair = |i: usize| _mm_unpacklo_epi8(line(i), line(i + 4));
        // Lines 0, 2, 4, 6 then 1, 3, 5, 7
        let (a, b) = (pair(0), pair(2));
        let even = [_mm_unpacklo_epi8(a, b), _mm_unpackhi_epi8(a, b)];
        let (a, b) = (pair(1), pair(3));
        let odd = [_mm_unpacklo_epi8(a, b), _mm_unpackhi_epi8(a, b)];
        let [p3, p2] = halves(_mm_unpacklo_epi8(even[0], odd[0]));
        let [p1, p0] = halves(_mm_unpackhi_epi8(even[0], odd[0]));
        let [q0, q1] = halves(_mm_unpacklo_epi8(even[1], odd[1]));
        let [q2, q3] = halves(_mm_unpackhi_epi8(even[1], odd[1]));
        [p3, p2, p1, p0, q0, q1, q2, q3]
    } else {
        let row = |i: usize| _mm_cvtepu8_epi16(line(i));
        [
            row(0),
            row(1),
            row(2),
            row(3),
            row(4),
            row(5),
            row(6),
            row(7),
        ]
    };
    let word = |v: i32| _mm_set1_epi16(v as i16);
    let tc = per_segment(tc);

    // Decisions, on the first and last lines of a segment
    let (dp, dq) = (bend(p2, p1, p0), bend(q2, q1, q0));
    let d = _mm_add_epi16(dp, dq);
    let sum = |v: __m128i| {
        let [a, b] = ends(v);
        _mm_add_epi16(a, b)
    };
    let on = _mm_and_si128(
        _mm_cmpgt_epi16(word(beta), sum(d)),
        _mm_cmpgt_epi16(tc, _mm_setzero_si128()),
    );
    let on_bits = _mm_movemask_epi8(on);
    if on_bits == 0 {
        return true;
    }
    let flat = _mm_add_epi16(distance(p3, p0), distance(q3, q0));
    let five_tc = _mm_add_epi16(_mm_slli_epi16::<2>(tc), tc);
    let line = _mm_and_si128(
        _mm_and_si128(
            _mm_cmpgt_epi16(word(beta >> 3), flat),
            _mm_cmpgt_epi16(word(beta >> 2), _mm_add_epi16(d, d)),
        ),
        // (5 * tc + 1) >> 1
        _mm_cmpgt_epi16(
            _mm_avg_epu16(five_tc, _mm_setzero_si128()),
            distance(p0, q0),
        ),
    );
    let [a, b] = ends(line);
    let strong = _mm_and_si128(_mm_and_si128(a, b), on);
    let strong_bits = _mm_movemask_epi8(strong);

    let (mut p, mut q) = ([p0, p1, p2], [q0, q1, q2]);
    if strong_bits != on_bits {
        let nine = _mm_mullo_epi16(_mm_sub_epi16(q0, p0), word(9));
        let three = _mm_mullo_epi16(_mm_sub_epi16(q1, p1), word(3));
        let delta = _mm_add_epi16(_mm_sub_epi16(nine, three), word(8));
        let delta = _mm_srai_epi16::<4>(delta);
        // Lines with a larger step are left as they are
        let small = _mm_cmpgt_epi16(_mm_add_epi16(five_tc, five_tc), _mm_abs_epi16(delta));
        let changed = _mm_and_si128(_mm_andnot_si128(strong, on), small);
        let zero = _mm_setzero_si128();
        let delta = _mm_and_si128(near(delta, zero, tc), changed);
        p[0] = _mm_add_epi16(p0, delta);
        q[0] = _mm_sub_epi16(q0, delta);
        // The second sample changes too on a smooth side
        let side = word((beta + (beta >> 1)) >> 3);
        let second = |x: [__m128i; 3], bent: __m128i, delta: __m128i| {
            let by = _mm_sub_epi16(_mm_avg_epu16(x[2], x[0]), x[1]);
            let by = _mm_srai_epi16::<1>(_mm_add_epi16(by, delta));
            let by = near(by, zero, _mm_srli_epi16::<1>(tc));
            let smooth = _mm_cmpgt_epi16(side, sum(bent));
            _mm_add_epi16(x[1], _mm_and_si128(by, _mm_and_si128(smooth, changed)))
        };
        p[1] = second([p0, p1, p2], dp, delta);
        q[1] = second([q0, q1, q2], dq, _mm_sub_epi16(zero, delta));
    }
    if strong_bits != 0 {
        let limit = _mm_add_epi16(tc, tc);
        let middle = _mm_add_epi16(p0, q0);
        let three = |x3: __m128i, [x0, x1, x2]: [__m128i; 3], y1: __m128i| {
            let inner = _mm_add_epi16(middle, x1);
            let four = _mm_add_epi16(inner, x2);
            // x2 + 2 * x1 + 2 * x0 + 2 * y0 + y1
            let a = _mm_add_epi16(_mm_add_epi16(four, inner), y1);
            let a = _mm_srli_epi16::<3>(_mm_add_epi16(a, word(4)));
            let b = _mm_srli_epi16::<2>(_mm_add_epi16(four, word(2)));
            // 2 * x3 + 3 * x2 + x1 + x0 + y0
            let outer = _mm_add_epi16(x3, x2);
            let c = _mm_add_epi16(_mm_add_epi16(outer, outer), four);
            let c = _mm_srli_epi16::<3>(_mm_add_epi16(c, word(4)));
            [near(a, x0, limit), near(b, x1, limit), near(c, x2, limit)]
        };
        let (new_p, new_q) = (three(p3, [p0, p1, p2], q1), three(q3, [q0, q1, q2], p1));
        for i in 0..3 {
            p[i] = _mm_blendv_epi8(p[i], new_p[i], strong);
            q[i] = _mm_blendv_epi8(q[i], new_q[i], strong);
        }
    }

    // Two rows of the block of samples, or two of its columns
    let bytes = |a: __m128i, b: __m128i| _mm_packus_epi16(a, b);
    let inner = [bytes(p[1], q[0]), bytes(p[0], q[1])];
    if !VERTICAL {
        let put = |i: usize, v: __m128i| {
            _mm_storel_epi64(at.add(i * stride).cast(), v);
            _mm_storeh_pd(at.add((i + 2) * stride).cast(), _mm_castsi128_pd(v));
        };
        put(2, inner[0]);
        put(3, inner[1]);
        if strong_bits != 0 {
            let outer = bytes(p[2], q[2]);
            _mm_storel_epi64(at.add(stride).cast(), outer);
            _mm_storeh_pd(at.add(6 * stride).cast(), _mm_castsi128_pd(outer));
        }
        return true;
    }
    let left = _mm_unpacklo_epi8(inner[0], inner[1]);
    let right = _mm_unpackhi_epi8(inner[0], inner[1]);
    if strong_bits == 0 {
        // Four samples of each line
        let lines = [
            _mm_unpacklo_epi16(left, right),
            _mm_unpackhi_epi16(left, right),
        ];
        for (i, v) in lines.into_iter().enumerate() {
            let to = |k: usize| at.add((4 * i + k) * stride + 2).cast::<i32>();
            to(0).write_unaligned(_mm_cvtsi128_si32(v));
            to(1).write_unaligned(_mm_extract_epi32::<1>(v));
            to(2).write_unaligned(_mm_extract_epi32::<2>(v));
            to(3).write_unaligned(_mm_extract_epi32::<3>(v));
        }
        return true;
    }
    let outer = [bytes(p3, q[2]), bytes(p[2], q3)];
    let far_left = _mm_unpacklo_epi8(outer[0], outer[1]);
    let far_right = _mm_unpackhi_epi8(outer[0], outer[1]);
    let (a, b) = (
        _mm_unpacklo_epi16(far_left, left),
        _mm_unpacklo_epi16(right, far_right),
    );
    let (c, d) = (
        _mm_unpackhi_epi16(far_left, left),
        _mm_unpackhi_epi16(right, far_right),
    );
    let lines = [
        _mm_unpacklo_epi32(a, b),
        _mm_unpackhi_epi32(a, b),
        _mm_unpacklo_epi32(c, d),
        _mm_unpackhi_epi32(c, d),
    ];
    for (i, v) in lines.into_iter().enumerate() {
        _mm_storel_epi64(at.add(2 * i * stride).cast(), v);
        _mm_storeh_pd(at.add((2 * i + 1) * stride).cast(), _mm_castsi128_pd(v));
    }
    true
}

/// Deblocks 8 chroma lines, in two segments of 4 (spec 8.7.2.5.8). The block
/// that starts at `plane[first]` has two samples of each side of the edge on
/// each line. `tc` is 0 for a segment that isn't filtered. Returns false,
/// with nothing done, when the plane doesn't hold all of them.
///
/// # Safety
///
/// AVX2 is available.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn chroma_edge<const VERTICAL: bool>(
    plane: &mut [u8],
    first: usize,
    stride: usize,
    tc: [i32; 2],
) -> bool {
    let size = if VERTICAL { (4, 8) } else { (8, 4) };
    if end(first, stride, size).is_none_or(|n| n > plane.len()) {
        return false;
    }
    let at = plane.as_mut_ptr().add(first);
    let [p1, p0, q0, q1] = if VERTICAL {
        // Four lines, as four columns
        let turned = |i: usize| {
            let line = |k: usize| at.add((i + k) * stride).cast::<i32>().read_unaligned();
            let v = _mm_setr_epi32(line(0), line(1), line(2), line(3));
            let columns = _mm_setr_epi8(0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, 3, 7, 11, 15);
            _mm_shuffle_epi8(v, columns)
        };
        let (a, b) = (turned(0), turned(4));
        let [p1, p0] = halves(_mm_unpacklo_epi32(a, b));
        let [q0, q1] = halves(_mm_unpackhi_epi32(a, b));
        [p1, p0, q0, q1]
    } else {
        let row = |i: usize| _mm_cvtepu8_epi16(_mm_loadl_epi64(at.add(i * stride).cast()));
        [row(0), row(1), row(2), row(3)]
    };
    let delta = _mm_slli_epi16::<2>(_mm_sub_epi16(q0, p0));
    let delta = _mm_add_epi16(delta, _mm_sub_epi16(p1, q1));
    let delta = _mm_srai_epi16::<3>(_mm_add_epi16(delta, _mm_set1_epi16(4)));
    let delta = near(delta, _mm_setzero_si128(), per_segment(tc));
    let new = _mm_packus_epi16(_mm_add_epi16(p0, delta), _mm_sub_epi16(q0, delta));
    if VERTICAL {
        let pairs = _mm_unpacklo_epi8(new, _mm_unpackhi_epi64(new, new));
        let mut lines = [0u16; 8];
        _mm_storeu_si128(lines.as_mut_ptr().cast(), pairs);
        for (i, pair) in lines.into_iter().enumerate() {
            at.add(i * stride + 1).cast::<u16>().write_unaligned(pair);
        }
    } else {
        _mm_storel_epi64(at.add(stride).cast(), new);
        _mm_storeh_pd(at.add(2 * stride).cast(), _mm_castsi128_pd(new));
    }
    true
}

// ---- Sample adaptive offset ----

/// Rows of samples to filter, each to the same place of another plane.
pub(crate) struct Block<'a> {
    pub src: &'a [u8],
    /// Where the first sample is read, and where it goes.
    pub from: usize,
    pub to: usize,
    /// From a row to the next one, in `src` then in the output.
    pub strides: (usize, usize),
    pub size: (usize, usize),
}

impl Block<'_> {
    /// Whether the kernels take this block: 16 columns at least, all its
    /// rows in `dst`, and in the source too with their neighbours, which are
    /// up to `reach` samples before or after them.
    fn fits(&self, dst: &[u8], reach: usize) -> bool {
        let after = end(self.from, self.strides.0, self.size).and_then(|n| n.checked_add(reach));
        self.size.0 >= 16
            && self.from >= reach
            && after.is_some_and(|n| n <= self.src.len())
            && end(self.to, self.strides.1, self.size).is_some_and(|n| n <= dst.len())
    }
}

/// 32 samples: in a row when `WIDE`, otherwise 16 then 16 others, `gap`
/// after the first ones.
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn load<const WIDE: bool>(p: *const u8, gap: usize) -> __m256i {
    if WIDE {
        return _mm256_loadu_si256(p.cast());
    }
    let low = _mm256_castsi128_si256(_mm_loadu_si128(p.cast()));
    _mm256_inserti128_si256::<1>(low, _mm_loadu_si128(p.add(gap).cast()))
}

#[target_feature(enable = "avx2")]
#[inline]
unsafe fn store<const WIDE: bool>(p: *mut u8, gap: usize, v: __m256i) {
    if WIDE {
        return _mm256_storeu_si256(p.cast(), v);
    }
    _mm_storeu_si128(p.cast(), _mm256_castsi256_si128(v));
    _mm_storeu_si128(p.add(gap).cast(), _mm256_extracti128_si256::<1>(v));
}

/// The offset of each of 32 samples.
///
/// # Safety
///
/// Implementations read the 32 samples, and those at the offsets that they
/// were given from them. AVX2 is available.
trait Offsets: Copy {
    unsafe fn at<const WIDE: bool>(self, p: *const u8, gap: usize, samples: __m256i) -> __m256i;
}

/// Edge offsets, by the sum of the signs of the differences with two other
/// samples.
#[derive(Clone, Copy)]
struct Edges {
    neighbours: [isize; 2],
    table: __m256i,
}

impl Offsets for Edges {
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn at<const WIDE: bool>(self, p: *const u8, gap: usize, samples: __m256i) -> __m256i {
        // Signed bytes, as the samples: a saturated difference has the sign
        // of the exact one
        let sign = |neighbour: isize| {
            let other = load::<WIDE>(p.offset(neighbour), gap);
            let other = _mm256_xor_si256(other, _mm256_set1_epi8(-128));
            _mm256_sign_epi8(_mm256_set1_epi8(1), _mm256_subs_epi8(samples, other))
        };
        let sum = _mm256_add_epi8(sign(self.neighbours[0]), sign(self.neighbours[1]));
        _mm256_shuffle_epi8(self.table, _mm256_add_epi8(sum, _mm256_set1_epi8(2)))
    }
}

/// Band offsets, for four bands of 8 values in a row from `first` on.
#[derive(Clone, Copy)]
struct Bands {
    first: __m256i,
    table: __m256i,
}

impl Offsets for Bands {
    #[target_feature(enable = "avx2")]
    #[inline]
    unsafe fn at<const WIDE: bool>(self, _: *const u8, _: usize, samples: __m256i) -> __m256i {
        let mask = _mm256_set1_epi8(31);
        // `samples` have their top bit flipped, and so does `first`
        let band = _mm256_and_si256(_mm256_srli_epi16::<3>(samples), mask);
        let band = _mm256_and_si256(_mm256_sub_epi8(band, self.first), mask);
        // From 16 on, their top bit set, `pshufb` gives 0
        let band = _mm256_adds_epu8(band, _mm256_set1_epi8(0x70));
        _mm256_shuffle_epi8(self.table, band)
    }
}

#[target_feature(enable = "avx2")]
#[inline]
unsafe fn table<const N: usize>(offsets: [i8; N]) -> __m256i {
    let mut table = [0; 16];
    table[..N].copy_from_slice(&offsets);
    _mm256_broadcastsi128_si256(_mm_loadu_si128(table.as_ptr().cast()))
}

/// Adds its offset to each sample of a block that [`Block::fits`].
#[target_feature(enable = "avx2")]
#[inline]
unsafe fn offset<O: Offsets>(block: &Block<'_>, dst: &mut [u8], offsets: O) {
    if block.size.0 >= 32 {
        offset_rows::<O, true>(block, dst, offsets);
    } else {
        offset_rows::<O, false>(block, dst, offsets);
    }
}

#[target_feature(enable = "avx2")]
#[inline]
unsafe fn offset_rows<O: Offsets, const WIDE: bool>(b: &Block<'_>, dst: &mut [u8], offsets: O) {
    let (w, h) = b.size;
    let (from, to) = (b.src.as_ptr().add(b.from), dst.as_mut_ptr().add(b.to));
    // The last 32 columns, or 16, overlap others when `w` isn't a multiple:
    // they come out the same, as nothing is read from the output
    let (last, gap) = if WIDE { (w - 32, 0) } else { (0, w - 16) };
    let top = _mm256_set1_epi8(-128);
    for r in 0..h {
        let (from, to) = (from.add(r * b.strides.0), to.add(r * b.strides.1));
        let mut x = 0;
        loop {
            let p = from.add(x);
            // With the top bit flipped, signed saturation clips to a sample
            let samples = _mm256_xor_si256(load::<WIDE>(p, gap), top);
            let sum = _mm256_adds_epi8(samples, offsets.at::<WIDE>(p, gap, samples));
            store::<WIDE>(to.add(x), gap, _mm256_xor_si256(sum, top));
            if x == last {
                break;
            }
            x = (x + 32).min(last);
        }
    }
}

/// Edge offset of a block (spec 8.7.3.2): each sample gets `offsets[2 + s]`,
/// where `s` sums the signs of its differences with the two samples that are
/// `neighbours` away. Returns false, with nothing written, for a block that
/// is too narrow or doesn't fit.
///
/// # Safety
///
/// AVX2 is available.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn edge_offsets(
    block: &Block<'_>,
    dst: &mut [u8],
    neighbours: [isize; 2],
    offsets: [i8; 5],
) -> bool {
    let reach = neighbours.map(isize::unsigned_abs);
    let fits = block.fits(dst, reach[0].max(reach[1]));
    if fits {
        let table = table(offsets);
        offset(block, dst, Edges { neighbours, table });
    }
    fits
}

/// Band offset of a block (spec 8.7.3.2): `offsets` go to four bands of 8
/// values, from the band `first` on, and after the last one come back to the
/// first. Returns false, with nothing written, for a block that is too
/// narrow or doesn't fit.
///
/// # Safety
///
/// AVX2 is available.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn band_offsets(
    block: &Block<'_>,
    dst: &mut [u8],
    first: u8,
    offsets: [i8; 4],
) -> bool {
    let fits = block.fits(dst, 0);
    if fits {
        let first = _mm256_set1_epi8((first ^ 16) as i8);
        let table = table(offsets);
        offset(block, dst, Bands { first, table });
    }
    fits
}

// ---- Residual ----

/// Adds an `n x n` residual, in rows of `n`, to the samples of a block.
///
/// # Safety
///
/// AVX2 is available, `n` is 4, 8, 16 or 32, and `to` is the first of `n`
/// rows of `n` samples, `stride` apart, that nothing else accesses.
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn add_residual(to: *mut u8, stride: usize, residual: &[i16], n: usize) {
    assert!(residual.len() >= n * n);
    let residual = residual.as_ptr();
    // Sums past the range of a word saturate: they would clip anyway
    let sum = |samples: __m128i, at: *const i16| {
        _mm256_adds_epi16(_mm256_cvtepu8_epi16(samples), _mm256_loadu_si256(at.cast()))
    };
    let row = |r: usize| to.add(r * stride);
    match n {
        32 => {
            for r in 0..32 {
                let (p, at) = (row(r), residual.add(32 * r));
                let a = sum(_mm_loadu_si128(p.cast()), at);
                let b = sum(_mm_loadu_si128(p.add(16).cast()), at.add(16));
                let v = _mm256_permute4x64_epi64::<0b11_01_10_00>(_mm256_packus_epi16(a, b));
                _mm256_storeu_si256(p.cast(), v);
            }
        }
        16 => {
            for r in 0..16 {
                let p = row(r);
                let v = sum(_mm_loadu_si128(p.cast()), residual.add(16 * r));
                let high = _mm256_extracti128_si256::<1>(v);
                let v = _mm_packus_epi16(_mm256_castsi256_si128(v), high);
                _mm_storeu_si128(p.cast(), v);
            }
        }
        8 => {
            for r in (0..8).step_by(2) {
                let (p, q) = (row(r), row(r + 1));
                let two = _mm_unpacklo_epi64(_mm_loadl_epi64(p.cast()), _mm_loadl_epi64(q.cast()));
                let v = sum(two, residual.add(8 * r));
                let high = _mm256_extracti128_si256::<1>(v);
                let v = _mm_packus_epi16(_mm256_castsi256_si128(v), high);
                _mm_storel_epi64(p.cast(), v);
                _mm_storeh_pd(q.cast(), _mm_castsi128_pd(v));
            }
        }
        _ => {
            let line = |r: usize| row(r).cast::<i32>();
            let four = _mm_setr_epi32(
                line(0).read_unaligned(),
                line(1).read_unaligned(),
                line(2).read_unaligned(),
                line(3).read_unaligned(),
            );
            let v = sum(four, residual);
            let high = _mm256_extracti128_si256::<1>(v);
            let v = _mm_packus_epi16(_mm256_castsi256_si128(v), high);
            line(0).write_unaligned(_mm_cvtsi128_si32(v));
            line(1).write_unaligned(_mm_extract_epi32::<1>(v));
            line(2).write_unaligned(_mm_extract_epi32::<2>(v));
            line(3).write_unaligned(_mm_extract_epi32::<3>(v));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// xorshift64.
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 >> 8
        }
        /// A number from `low` to `high`, both included.
        fn within(&mut self, low: i32, high: i32) -> i32 {
            low + (self.next() % (high - low + 1) as u64) as i32
        }
        fn bytes(&mut self, n: usize) -> Vec<u8> {
            (0..n).map(|_| self.next() as u8).collect()
        }
    }

    /// The luma samples of a line across an edge, p3 to q3, and whether it
    /// goes through the strong filter, for a segment of 4 (spec 8.7.2.5).
    fn luma_reference(lines: &mut [[i32; 8]; 4], beta: i32, tc: i32) -> &'static str {
        let bend = |l: &[i32; 8], at: [usize; 3]| (l[at[0]] - 2 * l[at[1]] + l[at[2]]).abs();
        let dp = |l: &[i32; 8]| bend(l, [1, 2, 3]);
        let dq = |l: &[i32; 8]| bend(l, [6, 5, 4]);
        let (first, last) = (lines[0], lines[3]);
        if tc == 0 || dp(&first) + dq(&first) + dp(&last) + dq(&last) >= beta {
            return "none";
        }
        let strong = [first, last].iter().all(|l| {
            2 * (dp(l) + dq(l)) < beta >> 2
                && (l[0] - l[3]).abs() + (l[7] - l[4]).abs() < beta >> 3
                && (l[3] - l[4]).abs() < (5 * tc + 1) >> 1
        });
        let side = (beta + (beta >> 1)) >> 3;
        let (more_p, more_q) = (dp(&first) + dp(&last) < side, dq(&first) + dq(&last) < side);
        for l in lines {
            let [p3, p2, p1, p0, q0, q1, q2, q3] = *l;
            if strong {
                let near = |new: i32, old: i32| new.clamp(old - 2 * tc, old + 2 * tc);
                l[1] = near((2 * p3 + 3 * p2 + p1 + p0 + q0 + 4) >> 3, p2);
                l[2] = near((p2 + p1 + p0 + q0 + 2) >> 2, p1);
                l[3] = near((p2 + 2 * p1 + 2 * p0 + 2 * q0 + q1 + 4) >> 3, p0);
                l[4] = near((p1 + 2 * p0 + 2 * q0 + 2 * q1 + q2 + 4) >> 3, q0);
                l[5] = near((p0 + q0 + q1 + q2 + 2) >> 2, q1);
                l[6] = near((p0 + q0 + q1 + 3 * q2 + 2 * q3 + 4) >> 3, q2);
                continue;
            }
            let delta = (9 * (q0 - p0) - 3 * (q1 - p1) + 8) >> 4;
            if delta.abs() < 10 * tc {
                let (delta, half) = (delta.clamp(-tc, tc), tc >> 1);
                let clip = |v: i32| v.clamp(0, 255);
                (l[3], l[4]) = (clip(p0 + delta), clip(q0 - delta));
                if more_p {
                    let by = (((p2 + p0 + 1) >> 1) - p1 + delta) >> 1;
                    l[2] = clip(p1 + by.clamp(-half, half));
                }
                if more_q {
                    let by = (((q2 + q0 + 1) >> 1) - q1 - delta) >> 1;
                    l[5] = clip(q1 + by.clamp(-half, half));
                }
            }
        }
        if strong { "strong" } else { "weak" }
    }

    /// Where sample `k` of line `l` of a block across an edge is.
    fn at(vertical: bool, first: usize, stride: usize, l: usize, k: usize) -> usize {
        let (r, c) = if vertical { (l, k) } else { (k, l) };
        first + r * stride + c
    }

    #[test]
    fn avx2_luma_deblocking_matches_the_specification() {
        if !super::super::available() {
            return;
        }
        let mut random = Random(0x3114_0101);
        let mut seen = std::collections::BTreeMap::new();
        for round in 0..60_000 {
            // From flat to noisy sides, with a step between them
            let vertical = round % 2 == 0;
            let (stride, first) = (random.within(8, 20) as usize, random.within(0, 9) as usize);
            let mut plane = random.bytes(first + 7 * stride + 8);
            let noise = [0, 1, 2, 4, 9, 40][round / 2 % 6];
            for half in 0..2 {
                let base = random.within(0, 255);
                let step = random.within(-1, 1) * random.within(0, [3, 12, 60][round % 3]);
                let slope = random.within(-2, 2);
                for (l, k) in (0..32).map(|i| (half * 4 + i / 8, i % 8)) {
                    let far = if k < 4 { 0 } else { step };
                    let v = base + far + slope * k as i32 + random.within(-noise, noise);
                    plane[at(vertical, first, stride, l, k)] = v.clamp(0, 255) as u8;
                }
            }
            let beta = random.within(1, 64);
            let tc = [(); 2].map(|()| random.within(0, 24) * random.within(0, 3).min(1));
            let mut want = plane.clone();
            let kinds = [0, 1].map(|half| {
                let place = |l: usize, k: usize| at(vertical, first, stride, 4 * half + l, k);
                let mut lines: [[i32; 8]; 4] =
                    std::array::from_fn(|l| std::array::from_fn(|k| i32::from(plane[place(l, k)])));
                let kind = luma_reference(&mut lines, beta, tc[half]);
                for (l, k) in (0..32).map(|i| (i / 8, i % 8)) {
                    want[place(l, k)] = lines[l][k] as u8;
                }
                kind
            });
            *seen.entry(kinds).or_insert(0) += 1;
            // SAFETY: AVX2 is available.
            let done = unsafe {
                if vertical {
                    luma_edge::<true>(&mut plane, first, stride, beta, tc)
                } else {
                    luma_edge::<false>(&mut plane, first, stride, beta, tc)
                }
            };
            assert!(done);
            assert_eq!(plane, want, "{kinds:?}, beta {beta}, tc {tc:?}, {vertical}");
        }
        assert_eq!(seen.len(), 9, "{seen:?}");
        assert!(seen.values().all(|&n| n > 100), "{seen:?}");
    }

    #[test]
    fn avx2_chroma_deblocking_matches_the_specification() {
        if !super::super::available() {
            return;
        }
        let mut random = Random(0x3114_0202);
        for round in 0..20_000 {
            let vertical = round % 2 == 0;
            let (stride, first) = (random.within(8, 20) as usize, random.within(0, 9) as usize);
            let (cols, rows) = if vertical { (4, 8) } else { (8, 4) };
            let mut plane = random.bytes(first + (rows - 1) * stride + cols);
            if round % 4 < 2 {
                plane.iter_mut().for_each(|v| *v = 100 + *v % 24);
            }
            let tc = [(); 2].map(|()| random.within(0, 24) * random.within(0, 3).min(1));
            let mut want = plane.clone();
            for l in 0..8 {
                let place = |k: usize| at(vertical, first, stride, l, k);
                let [p1, p0, q0, q1] = [0, 1, 2, 3].map(|k| i32::from(plane[place(k)]));
                let tc = tc[l / 4];
                let delta = (((q0 - p0) * 4 + p1 - q1 + 4) >> 3).clamp(-tc, tc);
                want[place(1)] = (p0 + delta).clamp(0, 255) as u8;
                want[place(2)] = (q0 - delta).clamp(0, 255) as u8;
            }
            // SAFETY: AVX2 is available.
            let done = unsafe {
                if vertical {
                    chroma_edge::<true>(&mut plane, first, stride, tc)
                } else {
                    chroma_edge::<false>(&mut plane, first, stride, tc)
                }
            };
            assert!(done);
            assert_eq!(plane, want, "tc {tc:?}, {vertical}");
        }
    }

    #[test]
    fn avx2_deblocking_refuses_a_block_past_the_plane() {
        if !super::super::available() {
            return;
        }
        let mut plane = [7; 100];
        // SAFETY: AVX2 is available.
        unsafe {
            for (first, stride) in [(23, 10), (0, 14), (usize::MAX, 10), (0, usize::MAX / 7 + 1)] {
                assert!(!luma_edge::<true>(&mut plane, first, stride, 64, [24; 2]));
                assert!(!luma_edge::<false>(&mut plane, first, stride, 64, [24; 2]));
            }
            assert!(luma_edge::<true>(&mut plane, 22, 10, 64, [24; 2]));
            assert!(luma_edge::<false>(&mut plane, 22, 10, 64, [24; 2]));
            assert!(!chroma_edge::<true>(&mut plane, 27, 10, [24; 2]));
            assert!(chroma_edge::<true>(&mut plane, 26, 10, [24; 2]));
            assert!(!chroma_edge::<false>(&mut plane, 63, 10, [24; 2]));
            assert!(chroma_edge::<false>(&mut plane, 62, 10, [24; 2]));
        }
        assert_eq!(plane, [7; 100]);
    }

    /// Runs `kernel` on blocks of every width, and compares what it adds to
    /// each sample with `offset`.
    fn check_offsets(
        random: &mut Random,
        reach: usize,
        offset: &dyn Fn(&[u8], usize) -> i32,
        kernel: &dyn Fn(&Block<'_>, &mut [u8]) -> bool,
    ) {
        for w in 1..=80 {
            let h = random.within(1, 4) as usize;
            let strides = (
                w + random.within(0, 9) as usize,
                w + random.within(0, 9) as usize,
            );
            let (from, to) = (
                reach + random.within(0, 9) as usize,
                random.within(0, 9) as usize,
            );
            let mut src = random.bytes(from + (h - 1) * strides.0 + w + reach);
            // Often equal neighbours, and both ends of the range
            for v in &mut src {
                *v = [*v, *v % 3, 253 + *v % 3, 128 + *v % 2][usize::from(*v / 64)];
            }
            let mut dst = random.bytes(to + (h - 1) * strides.1 + w);
            let mut want = dst.clone();
            for (r, c) in (0..h).flat_map(|r| (0..w).map(move |c| (r, c))) {
                let i = from + r * strides.0 + c;
                let v = i32::from(src[i]) + offset(&src, i);
                want[to + r * strides.1 + c] = v.clamp(0, 255) as u8;
            }
            let block = |src| Block {
                src,
                from,
                to,
                strides,
                size: (w, h),
            };
            // One sample short of what the block needs, on either side
            let before = dst.clone();
            assert!(!kernel(&block(&src[..src.len() - 1]), &mut dst));
            let room = dst.len() - 1;
            assert!(!kernel(&block(&src), &mut dst[..room]));
            if reach > 0 {
                let early = Block {
                    from: reach - 1,
                    ..block(&src)
                };
                assert!(!kernel(&early, &mut dst));
            }
            assert_eq!(dst, before);
            assert_eq!(kernel(&block(&src), &mut dst), w >= 16);
            assert_eq!(dst, if w >= 16 { want } else { before }, "{w}x{h}");
        }
    }

    #[test]
    fn avx2_edge_offsets_match_the_specification() {
        if !super::super::available() {
            return;
        }
        let mut random = Random(0x3114_0303);
        for round in 0..200 {
            // Neighbours in the row, or up to a few rows away
            let [a, b] = [[-1, 1], [-90, 90], [-91, 91], [-89, 89], [3, 3]][round % 5];
            let extreme = i32::from(round % 3 == 0) * 120 + 7;
            let offsets = [(); 5].map(|()| random.within(-extreme - 1, extreme) as i8);
            let offset = |src: &[u8], i: usize| {
                let sign = |by: isize| src[i].cmp(&src[i.wrapping_add_signed(by)]) as i32;
                i32::from(offsets[(2 + sign(a) + sign(b)) as usize])
            };
            let reach = a.unsigned_abs().max(b.unsigned_abs());
            check_offsets(&mut random, reach, &offset, &|block, dst| {
                // SAFETY: AVX2 is available.
                unsafe { edge_offsets(block, dst, [a, b], offsets) }
            });
        }
    }

    #[test]
    fn avx2_band_offsets_match_the_specification() {
        if !super::super::available() {
            return;
        }
        let mut random = Random(0x3114_0404);
        for round in 0..192 {
            let first = round % 32;
            let extreme = i32::from(round % 3 == 0) * 120 + 7;
            let offsets = [(); 4].map(|()| random.within(-extreme - 1, extreme) as i8);
            let offset = |src: &[u8], i: usize| {
                let band = (src[i] / 8).wrapping_sub(first) % 32;
                offsets.get(usize::from(band)).map_or(0, |&o| i32::from(o))
            };
            check_offsets(&mut random, 0, &offset, &|block, dst| {
                // SAFETY: AVX2 is available.
                unsafe { band_offsets(block, dst, first, offsets) }
            });
        }
    }

    #[test]
    fn avx2_residuals_are_added_and_clipped() {
        if !super::super::available() {
            return;
        }
        let mut random = Random(0x3114_0505);
        for round in 0..400 {
            let n = 4 << (round % 4);
            let stride = n + random.within(0, 5) as usize;
            let mut plane = random.bytes((n - 1) * stride + n);
            let range = [3, 300, 32767][round % 3];
            let residual: Vec<i16> = (0..n * n)
                .map(|_| match random.next() % 16 {
                    0 => i16::MIN,
                    1 => i16::MAX,
                    _ => random.within(-range, range) as i16,
                })
                .collect();
            let mut want = plane.clone();
            for (i, &v) in residual.iter().enumerate() {
                let p = &mut want[i / n * stride + i % n];
                *p = (i32::from(*p) + i32::from(v)).clamp(0, 255) as u8;
            }
            // SAFETY: AVX2 is available, and the block ends with the plane.
            unsafe { add_residual(plane.as_mut_ptr(), stride, &residual, n) };
            assert_eq!(plane, want, "{n}x{n}");
        }
    }
}
