//! What the kernels for whole blocks have in common on each architecture:
//! the samples that they read, and where predictions go.

use crate::pixel::Pixel;

/// The first element past `cols` ones on the last of `rows` rows, `stride`
/// apart from `first` on. `None` without rows, or past the address space.
#[inline]
pub(crate) fn end(first: usize, stride: usize, (cols, rows): (usize, usize)) -> Option<usize> {
    let last = rows.checked_sub(1)?.checked_mul(stride)?;
    last.checked_add(first)?.checked_add(cols)
}

/// The samples as bytes, when that is what they are.
#[inline(always)]
pub(crate) fn bytes<P: Pixel>(samples: &[P]) -> Option<&[u8]> {
    let bytes = std::any::TypeId::of::<P>() == std::any::TypeId::of::<u8>();
    // SAFETY: `P` is `u8`.
    bytes.then(|| unsafe { std::slice::from_raw_parts(samples.as_ptr().cast(), samples.len()) })
}

/// [`bytes`] for writing.
#[inline(always)]
pub(crate) fn bytes_mut<P: Pixel>(samples: &mut [P]) -> Option<&mut [u8]> {
    let bytes = std::any::TypeId::of::<P>() == std::any::TypeId::of::<u8>();
    // SAFETY: `P` is `u8`.
    bytes.then(|| unsafe {
        std::slice::from_raw_parts_mut(samples.as_mut_ptr().cast(), samples.len())
    })
}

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

impl<const N: usize> Window<'_, N> {
    /// Whether the block has a size that pictures use, and samples for a
    /// kernel that reads up to `slack` columns past those of the block.
    #[inline]
    pub fn fits(&self, slack: usize) -> bool {
        let (w, h) = self.size;
        let above = if self.down.is_some() { N - 1 } else { 0 };
        matches!(N, 4 | 8)
            && (2..=64).contains(&w)
            && (2..=64).contains(&h)
            // Sides are multiples of 4 for luma, of 2 for chroma
            && (w | h) & (N / 2 - 1) == 0
            && end(self.first, self.stride, (w + slack, h + above))
                .is_some_and(|n| n <= self.src.len())
    }
}

/// 14-bit predictions, kept for a weighted or a second prediction.
#[derive(Clone, Copy)]
pub(crate) struct Kept {
    pub to: *mut i16,
    pub stride: usize,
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

/// Samples of a prediction from one picture.
#[derive(Clone, Copy)]
pub(crate) struct Rounded {
    pub to: *mut u8,
    pub stride: usize,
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

/// Samples of the mean with a prediction already [`Kept`].
#[derive(Clone, Copy)]
pub(crate) struct Mean {
    pub kept: *const i16,
    pub pitch: usize,
    pub to: *mut u8,
    pub stride: usize,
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::simd::{SLACK, available, interpolate};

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
    pub(crate) fn random_bytes(seed: &mut u64, n: usize) -> Vec<u8> {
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
        // SAFETY: the tests return early without the kernels, and `mean` has
        // room.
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
        let sides: Vec<_> = SIDES.into_iter().filter(|s| s % (N / 2) == 0).collect();
        for &w in &sides {
            each_pair(filters, |across, down| {
                turn += 1;
                // Every height with each width in turn, small ones always
                for h in [sides[turn % 3], sides[turn % sides.len()]] {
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
                    // SAFETY: the tests return early without the kernels.
                    assert!(!unsafe { interpolate(&b, out) });
                    assert!(kept.iter().all(|&v| v == 9));
                }
            });
        }
    }

    #[test]
    fn predictions_match_the_filters_up_to_the_end_of_the_plane() {
        if available() {
            let mut seed = 0x3114_2305_u64;
            sizes_and_filters(&LUMA, &mut seed);
            sizes_and_filters(&CHROMA, &mut seed);
        }
    }

    /// Black and white samples that match the signs of both filters give the
    /// largest and the smallest sums, one of which doesn't fit a word.
    #[test]
    fn predictions_saturate_like_the_portable_code() {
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
        if available() {
            let mut seed = 0x3114_7777_u64;
            assert_eq!(extremes(&LUMA, &mut seed), 32767);
            assert!(extremes(&CHROMA, &mut seed) < 32767);
        }
    }

    #[test]
    fn predictions_refuse_what_no_block_has() {
        if !available() {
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
        // SAFETY: the kernels are available, and the output has room for them
        // all.
        let run = |b: Window<'_, 8>| unsafe { interpolate(&b, out) };
        assert!(run(b));
        for side in [0, 1, 2, 3, 6, 7, 65, 66, 68, usize::MAX] {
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
}
