//! Slices whose data are random bits.
//!
//! An arithmetic decoder reads them as syntax elements drawn with the
//! probabilities that its contexts start from. So they use all that the
//! syntax offers, even what encoders leave out: every partition and direct
//! mode, with 8x8 inference or not, any weights and references, field MBs next
//! to frame MBs, slices that overlap.

use alloc::vec::Vec;
use core::ops::Range;

use crate::bitstream::{add_nal, BitWriter};
use crate::decoder::{Decoder, Frame};
use crate::error::DecodeError;
use crate::nal::{parse_annex_b, NalUnitType};
use crate::sha256::sha256_hex;

/// Generator xorshift64*.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// One of `0..n`.
    fn below(&mut self, n: u32) -> u32 {
        (((self.next() >> 32) * u64::from(n)) >> 32) as u32
    }

    fn within(&mut self, limit: i32) -> i32 {
        self.below(2 * limit as u32 + 1) as i32 - limit
    }

    /// 1 once in `n` times, else 0.
    fn once_in(&mut self, n: u32) -> u32 {
        u32::from(self.below(n) == 0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scan {
    Progressive,
    /// Frames of MB pairs, each pair coded as frame or as field MBs
    Mbaff,
    /// Frames of either kind and pairs of fields
    Paff,
}

#[derive(Clone, Copy, Debug)]
struct Format {
    scan: Scan,
    chroma_format_idc: u32,
    bit_depth: u32,
}

/// Size of the frames in MBs.
const WIDTH: u32 = 5;
const HEIGHT: u32 = 4;
const MAX_REFS: u32 = 4;

/// slice_type
const P: u32 = 0;
const B: u32 = 1;
const I: u32 = 2;

/// The pictures of a stream in coding order: type, place in display order,
/// and whether others refer to it.
const PICTURES: [(u32, u32, bool); 9] = [
    (I, 0, true),
    (P, 2, true),
    (P, 6, true),
    (B, 4, true),
    (B, 3, false),
    (B, 5, false),
    (P, 10, true),
    (B, 8, true),
    (B, 7, false),
];

struct Stream {
    random: Random,
    format: Format,
    /// Whether the frames that aren't field pairs are made of MB pairs
    mbaff: bool,
    weighted_pred: u32,
    weighted_bipred: u32,
    bytes: Vec<u8>,
}

/// A frame or a field.
struct Picture {
    slice_type: u32,
    nal_unit_type: u32,
    reference: bool,
    frame_num: u32,
    /// The picture becomes a long-term reference
    long_term: bool,
    /// Parity of a field
    bottom: Option<u32>,
    poc: u32,
}

impl Stream {
    fn new(seed: u64, format: Format) -> Self {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mbaff = match format.scan {
            Scan::Progressive => false,
            Scan::Mbaff => true,
            Scan::Paff => random.below(2) != 0,
        };
        let (weighted_pred, weighted_bipred) = (random.below(2), random.below(3));
        let mut stream = Self {
            random,
            format,
            mbaff,
            weighted_pred,
            weighted_bipred,
            bytes: Vec::new(),
        };
        stream.parameter_sets();
        let mut frame_num = 0;
        for (slice_type, place, reference) in PICTURES {
            let first = Picture {
                slice_type,
                nal_unit_type: if place == 0 { 5 } else { 1 },
                reference,
                frame_num,
                long_term: stream.random.once_in(3) != 0,
                bottom: None,
                poc: 2 * place,
            };
            if format.scan == Scan::Paff && stream.random.below(3) != 0 {
                let second = Picture {
                    slice_type: slice_type % 2,
                    nal_unit_type: 1,
                    bottom: Some(1),
                    poc: first.poc + 1,
                    ..first
                };
                let bottom = Some(0);
                stream.picture(&Picture { bottom, ..first });
                stream.picture(&second);
            } else {
                stream.picture(&first);
            }
            frame_num += u32::from(reference);
        }
        stream
    }

    fn parameter_sets(&mut self) {
        let Format {
            scan,
            chroma_format_idc,
            bit_depth,
        } = self.format;
        let progressive = scan == Scan::Progressive;
        let random = &mut self.random;
        let mut w = BitWriter::default();
        // High 4:2:2 profile
        w.u(8, 122).u(8, 0).u(8, 40).ue(0).ue(chroma_format_idc);
        w.ue(bit_depth - 8).ue(bit_depth - 8).u(2, 0);
        // 4 bits of frame_num, 8 bits of the picture order count
        w.ue(0).ue(0).ue(4).ue(MAX_REFS).u(1, 0).ue(WIDTH - 1);
        if progressive {
            w.ue(HEIGHT - 1).u(1, 1).u(1, random.below(2));
        } else {
            w.ue(HEIGHT / 2 - 1).u(1, 0).u(1, u32::from(self.mbaff));
            w.u(1, 1);
        }
        w.u(2, 0);
        add_nal(&mut self.bytes, 0x67, w.finish());

        // CABAC, deblocking parameters in the slices
        w.ue(0).ue(0).u(2, 0b10).ue(0).ue(0).ue(0);
        w.u(1, self.weighted_pred).u(2, self.weighted_bipred);
        w.se(0).se(0).se(random.within(12)).u(1, 1);
        w.u(1, random.once_in(4)).u(1, 0);
        // transform_8x8_mode_flag
        w.u(1, random.below(2)).u(1, 0).se(random.within(12));
        add_nal(&mut self.bytes, 0x68, w.finish());
    }

    fn picture(&mut self, picture: &Picture) {
        let pairs = picture.bottom.is_some() || self.mbaff;
        let units = WIDTH * HEIGHT / if pairs { 2 } else { 1 };
        self.slice(picture, 0);
        // The previous slice rarely ends before the last MB
        for _ in 0..self.random.below(3) {
            let first = 1 + self.random.below(units - 1);
            self.slice(picture, first);
        }
    }

    fn slice(&mut self, picture: &Picture, first_mb: u32) {
        let random = &mut self.random;
        let mut slice_type = picture.slice_type;
        if slice_type == B && random.once_in(5) != 0 {
            slice_type = P;
        }
        let (p, b) = (slice_type == P, slice_type == B);
        let mut w = BitWriter::default();
        w.ue(first_mb).ue(slice_type).ue(0).u(4, picture.frame_num);
        if self.format.scan != Scan::Progressive {
            w.u(1, u32::from(picture.bottom.is_some()));
            if let Some(bottom) = picture.bottom {
                w.u(1, bottom);
            }
        }
        if picture.nal_unit_type == 5 {
            w.ue(0);
        }
        w.u(8, picture.poc);
        if b {
            // direct_spatial_mv_pred_flag
            w.u(1, u32::from(random.below(3) != 0));
        }
        let refs = [(); 2].map(|()| 1 + random.below(MAX_REFS));
        let lists = &refs[..usize::from(p || b) + usize::from(b)];
        if p || b {
            w.u(1, 1);
            for refs in lists {
                w.ue(refs - 1);
            }
            for _ in lists {
                // Sometimes a long-term reference first
                match random.once_in(4) {
                    0 => w.u(1, 0),
                    _ => w.u(1, 1).ue(2).ue(random.below(2)).ue(3),
                };
            }
        }
        if (p && self.weighted_pred == 1) || (b && self.weighted_bipred == 1) {
            let chroma = self.format.chroma_format_idc != 0;
            let denoms = [random.below(8), random.below(8)];
            w.ue(denoms[0]);
            if chroma {
                w.ue(denoms[1]);
            }
            for _ in 0..lists.iter().sum() {
                for (denom, planes) in [(denoms[0], 1), (denoms[1], 2)] {
                    if planes == 2 && !chroma {
                        continue;
                    }
                    let weighted = random.below(2);
                    w.u(1, weighted);
                    for _ in 0..weighted * planes {
                        let weight = (1 << denom) + random.within(1 << denom >> 1);
                        w.se(weight.min(127)).se(random.within(20));
                    }
                }
            }
        }
        if picture.nal_unit_type == 5 {
            w.u(2, 0);
        } else if picture.reference {
            match picture.long_term {
                false => w.u(1, 0),
                true => w.u(1, 1).ue(4).ue(1).ue(6).ue(0).ue(0),
            };
        }
        if p || b {
            w.ue(random.below(3));
        }
        w.se(random.within(14) + 6);
        let deblocking = random.below(3);
        w.ue(deblocking);
        if deblocking != 1 {
            w.se(random.within(6)).se(random.within(6));
        }
        while !w.is_aligned() {
            w.u(1, 1);
        }
        for _ in 0..WIDTH * HEIGHT * 100 {
            w.u(32, random.next() as u32);
        }
        let ref_idc = 2 * u32::from(picture.reference);
        let header = ref_idc << 5 | picture.nal_unit_type;
        add_nal(&mut self.bytes, header as u8, w.finish());
    }
}

const fn format(scan: Scan, chroma_format_idc: u32, bit_depth: u32) -> Format {
    Format {
        scan,
        chroma_format_idc,
        bit_depth,
    }
}

/// Formats, the seeds of their streams and the digest of what these decode to.
const STREAMS: [(Format, Range<u64>, &str); 7] = [
    (
        format(Scan::Progressive, 1, 8),
        0..40,
        "d9c25c70438c535cf9a4c21901412a7fe578f7bd379eaa2f1cd1041e2f9e5edf",
    ),
    (
        format(Scan::Mbaff, 1, 8),
        100..120,
        "9df08c0d1d6900f9013a806ca71ad402ce3b334f4c9983e75d2bd040e69f4b64",
    ),
    (
        format(Scan::Paff, 1, 8),
        200..220,
        "469cf091977723ee580385d20e00e2d39ebc3b7258eb9c81983da5a5b90b7cff",
    ),
    (
        format(Scan::Progressive, 0, 8),
        300..308,
        "0833c852a082c855ea2de2a0489b31038d6f520af934f4b1af6914d4bb86e85e",
    ),
    (
        format(Scan::Progressive, 2, 8),
        400..408,
        "b1555ebcea15e798f8ab5d8cd034752468656e50863ce27b67d5335502f8ea65",
    ),
    (
        format(Scan::Progressive, 1, 10),
        500..508,
        "56e270a4c5c74fb0599829e677c5fe8965d8e68491a953acfa6c2c280e0171f7",
    ),
    (
        format(Scan::Mbaff, 2, 10),
        600..608,
        "5742ef15e38afdb0f6783fefc63650566595accd364747b7d5bc95ea5c43cda7",
    ),
];

/// All the streams.
pub(crate) fn streams() -> impl Iterator<Item = Vec<u8>> {
    STREAMS
        .into_iter()
        .flat_map(|(format, seeds, _)| seeds.map(move |seed| Stream::new(seed, format).bytes))
}

/// The digests come from commit cb3b083, before motion compensation,
/// residuals and deblocking were rewritten, where MBs that a slice decodes
/// again were only made to start afresh.
#[test]
fn random_slices_decode_as_before() {
    for (format, seeds, digest) in STREAMS {
        let mut pictures = Vec::new();
        let mut take = |frame: Frame| {
            pictures.extend_from_slice(&frame.pic_order_cnt.to_be_bytes());
            for plane in [&frame.y, &frame.u, &frame.v] {
                pictures.extend_from_slice(plane);
            }
        };
        for seed in seeds {
            let mut decoder = Decoder::new();
            for nal in parse_annex_b(&Stream::new(seed, format).bytes) {
                let picture = decoder.decode_nal(&nal).unwrap();
                picture.into_iter().for_each(&mut take);
            }
            decoder.flush().into_iter().for_each(&mut take);
        }
        assert_eq!(sha256_hex(&pictures), digest, "{format:?}");
    }
}

/// Without the IDR picture, the next one has nothing to be predicted from.
#[test]
fn random_slices_need_references() {
    let stream = Stream::new(0, STREAMS[0].0).bytes;
    let mut nals = parse_annex_b(&stream);
    nals.retain(|nal| nal.nal_unit_type != NalUnitType::SliceIdr);
    let mut decoder = Decoder::new();
    for parameter_set in &nals[..2] {
        decoder.decode_nal(parameter_set).unwrap();
    }
    let error = decoder.decode_nal(&nals[2]).unwrap_err();
    assert!(matches!(
        error,
        DecodeError::InvalidSyntax("empty ref list")
    ));
}
