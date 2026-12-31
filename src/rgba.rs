//! Remplissage d’une texture, deux lignes à la fois pour partager la
//! chrominance. Mêmes entiers et mêmes arrondis que [`crate::video`].

/// Chrominance d’une paire de lignes.
#[derive(Clone, Copy)]
pub(crate) enum Chroma<'a> {
    Planes(&'a [u8], &'a [u8]),
    /// Les deux valeurs de chaque point se suivent.
    #[cfg_attr(not(all(feature = "materiel", target_os = "macos")), allow(dead_code))]
    Mixed(&'a [u8]),
}

impl Chroma<'_> {
    fn at(&self, i: usize) -> (i32, i32) {
        let (u, v) = match self {
            Self::Planes(u, v) => (u[i], v[i]),
            Self::Mixed(uv) => (uv[2 * i], uv[2 * i + 1]),
        };
        (i32::from(u) - 128, i32::from(v) - 128)
    }
}

/// Octets R, V, B et 255 dans l’ordre de la mémoire.
fn texel(luma: u8, (d, e): (i32, i32), full: bool) -> u32 {
    let y = i32::from(luma);
    let (c, [r, g, b]) = if full {
        (y << 8, [359 * e, -88 * d - 183 * e, 454 * d])
    } else {
        (298 * (y - 16), [409 * e, -100 * d - 208 * e, 516 * d])
    };
    let channel = |part: i32| ((c + part + 128) >> 8).clamp(0, 255) as u8;
    u32::from_ne_bytes([channel(r), channel(g), channel(b), 255])
}

/// Convertit deux lignes. La seconde peut être vide, en bas d’une image de
/// hauteur impaire.
pub(crate) fn pair(luma: [&[u8]; 2], chroma: Chroma<'_>, out: [&mut [u32]; 2], full: bool) {
    let [top, bottom] = out;
    #[cfg(target_arch = "aarch64")]
    let done = neon::pair(luma, chroma, [&mut *top, &mut *bottom], full);
    #[cfg(not(target_arch = "aarch64"))]
    let done = blocks(luma, chroma, [&mut *top, &mut *bottom], full);
    for (line, out) in luma.into_iter().zip([top, bottom]) {
        for (x, (dst, &y)) in out.iter_mut().zip(line).enumerate().skip(done) {
            *dst = texel(y, chroma.at(x / 2), full);
        }
    }
}

/// Groupes de seize points, par les noyaux du lecteur.
#[cfg(not(target_arch = "aarch64"))]
fn blocks(
    [above, below]: [&[u8]; 2],
    chroma: Chroma<'_>,
    [top, bottom]: [&mut [u32]; 2],
    full: bool,
) -> usize {
    if full || bottom.len() < top.len() {
        return 0;
    }
    let lines = above.as_chunks::<16>().0.iter().zip(below.as_chunks().0);
    let texels = (top.as_chunks_mut::<16>().0.iter_mut()).zip(bottom.as_chunks_mut::<16>().0);
    let mut done = 0;
    for ((&a, &b), (top, bottom)) in lines.zip(texels) {
        let at = done / 2;
        let (u, v) = match chroma {
            Chroma::Planes(u, v) => (
                std::array::from_fn(|i| u[at + i]),
                std::array::from_fn(|i| v[at + i]),
            ),
            Chroma::Mixed(uv) => (
                std::array::from_fn(|i| uv[2 * (at + i)]),
                std::array::from_fn(|i| uv[2 * (at + i) + 1]),
            ),
        };
        let swap = |p: u32| (p & 0xff00 | p >> 16 | p << 16 | 0xff00_0000).to_le();
        let [a, b] = crate::video::two_lines([a, b], u, v);
        (*top, *bottom) = (a.map(swap), b.map(swap));
        done += 16;
    }
    done
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use super::Chroma;
    use core::arch::aarch64::*;

    /// Rend le nombre de points convertis par ligne.
    pub fn pair(luma: [&[u8]; 2], chroma: Chroma<'_>, out: [&mut [u32]; 2], full: bool) -> usize {
        // SAFETY: NEON fait partie du jeu de base des cibles AArch64 de Rust.
        #[allow(unsafe_code)]
        unsafe {
            match (full, out[1].len() == out[0].len()) {
                (false, true) => lines::<false>(luma, chroma, out),
                (true, true) => lines::<true>(luma, chroma, out),
                (_, false) => 0,
            }
        }
    }

    #[target_feature(enable = "neon")]
    fn lines<const FULL: bool>(
        [above, below]: [&[u8]; 2],
        chroma: Chroma<'_>,
        [top, bottom]: [&mut [u32]; 2],
    ) -> usize {
        let above = above.as_chunks::<16>().0;
        let below = below.as_chunks::<16>().0;
        let top = top.as_chunks_mut::<16>().0;
        let bottom = bottom.as_chunks_mut::<16>().0;
        let count = above
            .len()
            .min(below.len())
            .min(top.len())
            .min(bottom.len());
        match chroma {
            Chroma::Planes(u, v) => {
                let u = &u.as_chunks::<8>().0[..count];
                let v = &v.as_chunks::<8>().0[..count];
                for i in 0..count {
                    let terms = terms::<FULL>(bytemuck::cast(u[i]), bytemuck::cast(v[i]));
                    line::<FULL>(&above[i], &terms, &mut top[i]);
                    line::<FULL>(&below[i], &terms, &mut bottom[i]);
                }
            }
            Chroma::Mixed(uv) => {
                let uv = &uv.as_chunks::<16>().0[..count];
                for i in 0..count {
                    let both: uint8x16_t = bytemuck::cast(uv[i]);
                    let (low, high) = (vget_low_u8(both), vget_high_u8(both));
                    let terms = terms::<FULL>(vuzp1_u8(low, high), vuzp2_u8(low, high));
                    line::<FULL>(&above[i], &terms, &mut top[i]);
                    line::<FULL>(&below[i], &terms, &mut bottom[i]);
                }
            }
        }
        16 * count
    }

    /// Part de la chrominance dans chaque couleur, en moitiés de 1/128.
    struct Terms {
        red: int16x8_t,
        green: int16x8_t,
        blue: int16x8_t,
        /// Le bleu réduit dépasse seize bits. Il s’ajoute en deux fois.
        rest: int16x8_t,
    }

    /// Décale la luminance réduite pour que chaque somme tienne en seize bits.
    const BIAS: i16 = 5504;

    #[target_feature(enable = "neon")]
    #[inline]
    fn terms<const FULL: bool>(u: uint8x8_t, v: uint8x8_t) -> Terms {
        let center = |p| vreinterpretq_s16_u16(vsubl_u8(p, vdup_n_u8(128)));
        let (u, v) = (center(u), center(v));
        // Arrondi vers le bas d’un demi-coefficient, y compris si V est négatif.
        let half = vshrq_n_s16::<1>(v);
        let round = vdupq_n_s16(if FULL { 64 } else { BIAS + 64 - 149 * 16 });
        if FULL {
            Terms {
                red: vmlaq_n_s16(vaddq_s16(round, half), v, 179),
                green: vmlaq_n_s16(vmlaq_n_s16(vaddq_s16(round, half), u, -44), v, -92),
                blue: vmlaq_n_s16(round, u, 227),
                rest: vdupq_n_s16(0),
            }
        } else {
            Terms {
                red: vmlaq_n_s16(vaddq_s16(round, half), v, 204),
                green: vmlaq_n_s16(vmlaq_n_s16(round, u, -50), v, -104),
                blue: vshlq_n_s16::<8>(u),
                rest: vmlaq_n_s16(round, u, 2),
            }
        }
    }

    #[target_feature(enable = "neon")]
    #[inline]
    fn line<const FULL: bool>(luma: &[u8; 16], terms: &Terms, out: &mut [u32; 16]) {
        let luma: uint16x8_t = bytemuck::cast(*luma);
        // Points pairs puis impairs, qui ont la même chrominance.
        let columns = [vandq_u16(luma, vdupq_n_u16(255)), vshrq_n_u16::<8>(luma)].map(|y| {
            let y = vreinterpretq_s16_u16(y);
            if FULL {
                // Centrée sur zéro, 128 est rendu après la saturation.
                vsubq_s16(vshlq_n_s16::<7>(y), vdupq_n_s16(1 << 14))
            } else {
                vmlaq_n_s16(vdupq_n_s16(-BIAS), y, 149)
            }
        });
        let narrow = |sum: int16x8_t| {
            if FULL {
                let signed = vreinterpret_u8_s8(vqshrn_n_s16::<7>(sum));
                veor_u8(signed, vdup_n_u8(128))
            } else {
                vqshrun_n_s16::<7>(sum)
            }
        };
        let join =
            |[even, odd]: [uint8x8_t; 2]| vzip1q_u8(vcombine_u8(even, even), vcombine_u8(odd, odd));
        let red = join(columns.map(|c| narrow(vqaddq_s16(c, terms.red))));
        let green = join(columns.map(|c| narrow(vqaddq_s16(c, terms.green))));
        let blue = join(columns.map(|c| {
            let sum = vqaddq_s16(c, terms.blue);
            narrow(if FULL {
                sum
            } else {
                vqaddq_s16(sum, terms.rest)
            })
        }));
        // SAFETY: `out` compte exactement les 64 octets écrits.
        #[allow(unsafe_code)]
        unsafe {
            let out = out.as_mut_ptr().cast::<u8>();
            vst4q_u8(out, uint8x16x4_t(red, green, blue, vdupq_n_u8(255)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Toutes les valeurs, dans les deux dispositions et les deux échelles.
    #[test]
    fn blocks_match_the_scalar_reference_for_every_value() {
        let luma: Vec<u8> = (0..=255).collect();
        let mut out = [vec![0; 256], vec![0; 256]];
        for u in 0..=255u8 {
            for v in (u & 1..=255).step_by(if u % 17 == 0 { 2 } else { 6 }) {
                let (cb, cr) = ([u; 128], [v; 128]);
                let mixed: Vec<_> = [u, v].repeat(128);
                for full in [false, true] {
                    for chroma in [Chroma::Planes(&cb, &cr), Chroma::Mixed(&mixed)] {
                        let [a, b] = &mut out;
                        pair([&luma, &luma], chroma, [a, b], full);
                        let at = (i32::from(u) - 128, i32::from(v) - 128);
                        for (x, &y) in luma.iter().enumerate() {
                            let expected = texel(y, at, full);
                            assert_eq!([a[x], b[x]], [expected; 2], "{y} {u} {v} {full}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn each_point_keeps_its_own_chroma_at_every_width() {
        for w in [1, 2, 15, 16, 17, 31, 33, 48, 50] {
            let cw = w / 2 + w % 2;
            let line = |k: usize| (0..w).map(|x| (x * 37 + k) as u8).collect::<Vec<_>>();
            let (a, b) = (line(3), line(140));
            let cb: Vec<_> = (0..cw).map(|x| (x * 53 + 9) as u8).collect();
            let cr: Vec<_> = (0..cw).map(|x| (x * 71 + 200) as u8).collect();
            let mixed: Vec<_> = cb.iter().zip(&cr).flat_map(|(&u, &v)| [u, v]).collect();
            for full in [false, true] {
                for height in [1, 2] {
                    let mut out = [vec![7; w], vec![7; w * (height - 1)]];
                    let mut other = out.clone();
                    let [x, y] = &mut out;
                    pair([&a, &b[..y.len()]], Chroma::Planes(&cb, &cr), [x, y], full);
                    let [x, y] = &mut other;
                    pair([&a, &b[..y.len()]], Chroma::Mixed(&mixed), [x, y], full);
                    assert_eq!(out, other);
                    for (line, out) in [&a, &b].into_iter().zip(&out) {
                        for (x, &p) in out.iter().enumerate() {
                            let at = (i32::from(cb[x / 2]) - 128, i32::from(cr[x / 2]) - 128);
                            assert_eq!(p, texel(line[x], at, full), "{w} {x}");
                        }
                    }
                }
            }
        }
    }
}
