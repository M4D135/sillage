use crate::rgba::{self, Chroma};
use anyhow::{Context, Result, anyhow, bail, ensure};
use rust_h264::{decoder::OrderedDecoder, threading::ThreadedDecoder};
use rust_h265::decoder::Decoder as H265Decoder;
use std::collections::VecDeque;
use std::sync::{Arc, mpsc};

/// Met à jour le contrôle de fidélité en RGB24, sans l’octet de bourrage RV32.
pub fn rgb_crc(crc: &mut crc32fast::Hasher, pixels: &[u32]) {
    let mut buffer = [0u8; 3072];
    for block in pixels.chunks(1024) {
        for (dst, px) in buffer.chunks_exact_mut(3).zip(block) {
            dst.copy_from_slice(&px.to_be_bytes()[1..]);
        }
        crc.update(&buffer[..block.len() * 3]);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub pts: i64,
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

#[inline]
fn row(luma: &[u8], cb: &[u8], cr: &[u8], rgb: &mut [u32]) {
    #[cfg(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    ))]
    let (luma, cb, cr, rgb) = {
        let (ys, tail) = luma.as_chunks::<16>();
        let (blocks, rest) = rgb.as_chunks_mut::<16>();
        for (((dst, y), u), v) in blocks
            .iter_mut()
            .zip(ys)
            .zip(cb.as_chunks::<8>().0)
            .zip(cr.as_chunks::<8>().0)
        {
            *dst = block_rgb([*y], *u, *v)[0];
        }
        let n = 8 * ys.len();
        (tail, &cb[n..], &cr[n..], rest)
    };
    for (i, (dst, &y)) in rgb.iter_mut().zip(luma).enumerate() {
        *dst = pixel(y, cb[i / 2], cr[i / 2]);
    }
}

// En 4:2:0, les deux lignes partagent les mêmes échantillons de chrominance.
#[inline]
fn rows(y: &[u8], next: &[u8], cb: &[u8], cr: &[u8], top: &mut [u32], bot: &mut [u32]) {
    #[cfg(any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_feature = "neon")
    ))]
    if !bot.is_empty() {
        let n = y.len() / 16 * 16;
        let (a, b) = (
            top[..n].as_chunks_mut::<16>().0,
            bot[..n].as_chunks_mut::<16>().0,
        );
        let (l, r) = (y[..n].as_chunks::<16>().0, next[..n].as_chunks::<16>().0);
        let (u, v) = (
            cb[..n / 2].as_chunks::<8>().0,
            cr[..n / 2].as_chunks::<8>().0,
        );
        for i in 0..n / 16 {
            #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
            {
                [a[i], b[i]] = rgb_pair([l[i], r[i]], u[i], v[i]);
            }
            #[cfg(not(all(target_arch = "x86_64", target_feature = "avx2")))]
            {
                [a[i], b[i]] = block_rgb([l[i], r[i]], u[i], v[i]);
            }
        }
        if n < y.len() {
            row(&y[n..], &cb[n / 2..], &cr[n / 2..], &mut top[n..]);
            row(&next[n..], &cb[n / 2..], &cr[n / 2..], &mut bot[n..]);
        }
        return;
    }
    row(y, cb, cr, top);
    if !bot.is_empty() {
        row(next, cb, cr, bot);
    }
}

#[cfg(test)]
fn convert(pts: i64, w: usize, h: usize, y: &[u8], u: &[u8], v: &[u8]) -> Result<Frame> {
    Picture::planar(pts, w, h, [y.into(), u.into(), v.into()]).render(Vec::new(), None)
}

// Regrouper les pixels pairs et impairs pour calculer chaque chroma une seule fois.
// Le demi-pas de la référence scalaire est inclus avant saturation.
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
#[inline]
fn block_rgb<const N: usize>(lines: [[u8; 16]; N], u: [u8; 8], v: [u8; 8]) -> [[u32; 16]; N] {
    // SAFETY: ce chemin n'existe que si la cible de compilation garantit NEON.
    // Les entrées et sorties sont des tableaux par valeur, sans pointeur brut.
    #[allow(unsafe_code)]
    unsafe {
        rgb16(lines, u, v)
    }
}

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
#[target_feature(enable = "neon")]
#[inline]
fn rgb16<const N: usize>(lines: [[u8; 16]; N], u: [u8; 8], v: [u8; 8]) -> [[u32; 16]; N] {
    use bytemuck::cast;
    use core::arch::aarch64::*;

    // Garder Y et les trois termes de chroma dans des i16. Le biais
    // répartit 64 - 149*16 entre les deux termes pour que le dernier
    // décalage convertisse directement une somme signée en octet.
    const BIAS: i16 = 5504;
    let offset = vdupq_n_s16(BIAS + 64 - 149 * 16);
    let center = |p: uint8x8_t| vreinterpretq_s16_u16(vsubl_u8(p, vdup_n_u8(128)));
    let u = center(cast(u));
    let v = center(cast(v));
    // Arrondi vers le bas de 409*V/2, y compris si V est négatif.
    let r = vmlaq_n_s16(vaddq_s16(offset, vshrq_n_s16::<1>(v)), v, 204);
    let g = vmlaq_n_s16(vmlaq_n_s16(offset, u, -50), v, -104);
    // 258*U dépasse i16. La dernière addition est toujours positive,
    // donc une saturation intermédiaire haute reste blanche. Une somme
    // sous -32768 reste négative même après l'ajout de 3438 au plus.
    let hi = vshlq_n_s16::<8>(u);
    let lo = vmlaq_n_s16(offset, u, 2);
    let channels = |luma: uint8x8_t| {
        let y = vreinterpretq_s16_u16(vmovl_u8(luma));
        let c = vmlaq_n_s16(vdupq_n_s16(-BIAS), y, 149);
        let channel = |l, chroma| vqshrun_n_s16::<7>(vqaddq_s16(l, chroma));
        [channel(vqaddq_s16(c, hi), lo), channel(c, g), channel(c, r)]
    };
    lines.map(|y| {
        let y: uint8x16_t = cast(y);
        let (a, b) = (vget_low_u8(y), vget_high_u8(y));
        let even = channels(vuzp1_u8(a, b));
        let odd = channels(vuzp2_u8(a, b));
        let expand = |[b, g, r]: [uint8x8_t; 3]| {
            let bg = vreinterpretq_u16_u8(vcombine_u8(vzip1_u8(b, g), vzip2_u8(b, g)));
            let red = vmovl_u8(r);
            [
                vreinterpretq_u32_u16(vzip1q_u16(bg, red)),
                vreinterpretq_u32_u16(vzip2q_u16(bg, red)),
            ]
        };
        let [a, b] = expand(even);
        let [c, d] = expand(odd);
        cast([
            vzip1q_u32(a, c),
            vzip2q_u32(a, c),
            vzip1q_u32(b, d),
            vzip2q_u32(b, d),
        ])
    })
}

// Les deux moitiés d’un registre AVX2 traitent chacune une ligne de 16
// pixels. Même chroma et arrondis que le chemin SSE2 pour les deux lignes.
#[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
#[inline(always)]
fn rgb_pair(y: [[u8; 16]; 2], u: [u8; 8], v: [u8; 8]) -> [[u32; 16]; 2] {
    use core::arch::x86_64::*;
    // SAFETY: AVX2 est garanti à la compilation. Les trois lectures
    // couvrent exactement leurs tableaux respectifs. Les 4 écritures
    // de chaque ligne sont disjointes et couvrent 16 pixels au total.
    #[allow(unsafe_code)]
    unsafe {
        let k = |x| _mm256_set1_epi16(x);
        let center = |p: [u8; 8]| {
            let bytes = _mm_loadl_epi64(p.as_ptr().cast());
            let words = _mm_cvtepu8_epi16(bytes);
            _mm256_sub_epi16(_mm256_broadcastsi128_si256(words), k(128))
        };
        let (u, v) = (center(u), center(v));
        const BIAS: i16 = 5504;
        let offset = k(BIAS + 64 - 149 * 16);
        let mul_add = |base, x, scale| _mm256_add_epi16(base, _mm256_mullo_epi16(x, k(scale)));
        let r = mul_add(_mm256_add_epi16(offset, _mm256_srai_epi16::<1>(v)), v, 204);
        let g = mul_add(mul_add(offset, u, -50), v, -104);
        let hi = _mm256_slli_epi16::<8>(u);
        let lo = mul_add(offset, u, 2);
        let channels = |y| {
            let c = mul_add(k(-BIAS), y, 149);
            let pack = |x, term| _mm256_srai_epi16::<7>(_mm256_adds_epi16(x, term));
            [pack(_mm256_adds_epi16(c, hi), lo), pack(c, g), pack(c, r)]
        };
        let y = _mm256_loadu_si256(y.as_ptr().cast());
        let even = channels(_mm256_and_si256(y, k(255)));
        let odd = channels(_mm256_srli_epi16::<8>(y));
        let perm = _mm256_broadcastsi128_si256(_mm_setr_epi8(
            0, 8, 1, 9, 2, 10, 3, 11, 4, 12, 5, 13, 6, 14, 7, 15,
        ));
        let join = |i: usize| _mm256_shuffle_epi8(_mm256_packus_epi16(even[i], odd[i]), perm);
        let (b, g, r) = (join(0), join(1), join(2));
        let mut out = [[0u32; 16]; 2];
        let mut store = |i: usize, px| {
            _mm_storeu_si128(
                out[0].as_mut_ptr().add(i).cast(),
                _mm256_castsi256_si128(px),
            );
            _mm_storeu_si128(
                out[1].as_mut_ptr().add(i).cast(),
                _mm256_extracti128_si256::<1>(px),
            );
        };
        let z = _mm256_setzero_si256();
        for (i, bg, ra) in [
            (0, _mm256_unpacklo_epi8(b, g), _mm256_unpacklo_epi8(r, z)),
            (8, _mm256_unpackhi_epi8(b, g), _mm256_unpackhi_epi8(r, z)),
        ] {
            store(i, _mm256_unpacklo_epi16(bg, ra));
            store(i + 4, _mm256_unpackhi_epi16(bg, ra));
        }
        out
    }
}

// x86-64 garantit SSE2. Chaque paire horizontale reçoit la même chroma.
// La décomposition entière est celle du noyau NEON, arrondis compris.
#[cfg(target_arch = "x86_64")]
#[inline]
fn block_rgb<const N: usize>(lines: [[u8; 16]; N], u: [u8; 8], v: [u8; 8]) -> [[u32; 16]; N] {
    use core::arch::x86_64::*;
    // SAFETY: les chargements non alignés lisent exactement les 8 ou 16 octets
    // de chaque tableau. Les quatre écritures de 16 octets sont disjointes
    // et recouvrent les 16 pixels du tableau résultat.
    #[allow(unsafe_code)]
    unsafe {
        let zero = _mm_setzero_si128();
        let k = |x| _mm_set1_epi16(x);
        let center = |p: [u8; 8]| {
            let bytes = _mm_loadl_epi64(p.as_ptr().cast());
            _mm_sub_epi16(_mm_unpacklo_epi8(bytes, zero), k(128))
        };
        let (u, v) = (center(u), center(v));
        const BIAS: i16 = 5504;
        let offset = k(BIAS + 64 - 149 * 16);
        let mul_add = |base, x, scale| _mm_add_epi16(base, _mm_mullo_epi16(x, k(scale)));
        let r = mul_add(_mm_add_epi16(offset, _mm_srai_epi16::<1>(v)), v, 204);
        let g = mul_add(mul_add(offset, u, -50), v, -104);
        let hi = _mm_slli_epi16::<8>(u);
        let lo = mul_add(offset, u, 2);
        // Une voie par paire. La saturation signée garde les dépassements
        // du bleu hors de la plage de sortie, comme dans la version ARM.
        let channels = |y| {
            let c = mul_add(k(-BIAS), y, 149);
            let pack = |x, term| _mm_srai_epi16::<7>(_mm_adds_epi16(x, term));
            [pack(_mm_adds_epi16(c, hi), lo), pack(c, g), pack(c, r)]
        };
        lines.map(|line| {
            let y = _mm_loadu_si128(line.as_ptr().cast());
            let even = channels(_mm_and_si128(y, k(255)));
            let odd = channels(_mm_srli_epi16::<8>(y));
            let join = |i: usize| {
                let both = _mm_packus_epi16(even[i], odd[i]);
                _mm_unpacklo_epi8(both, _mm_srli_si128::<8>(both))
            };
            let (blue, green, red) = (join(0), join(1), join(2));
            let mut out = [0u32; 16];
            let dst = out.as_mut_ptr().cast::<__m128i>();
            for (i, bg, ra) in [
                (
                    0,
                    _mm_unpacklo_epi8(blue, green),
                    _mm_unpacklo_epi8(red, zero),
                ),
                (
                    2,
                    _mm_unpackhi_epi8(blue, green),
                    _mm_unpackhi_epi8(red, zero),
                ),
            ] {
                _mm_storeu_si128(dst.add(i), _mm_unpacklo_epi16(bg, ra));
                _mm_storeu_si128(dst.add(i + 1), _mm_unpackhi_epi16(bg, ra));
            }
            out
        })
    }
}

#[inline]
fn pixel(y: u8, u: u8, v: u8) -> u32 {
    let c = 298 * (i32::from(y) - 16) + 128;
    let d = i32::from(u) - 128;
    let e = i32::from(v) - 128;
    let channel = |value: i32| (value >> 8).clamp(0, 255) as u32;
    (channel(c + 409 * e) << 16) | (channel(c - 100 * d - 208 * e) << 8) | channel(c + 516 * d)
}

/// Deux lignes de seize points, chacune en 0x00RRGGBB.
#[cfg(not(target_arch = "aarch64"))]
pub(crate) fn two_lines(luma: [[u8; 16]; 2], u: [u8; 8], v: [u8; 8]) -> [[u32; 16]; 2] {
    let [a, b] = luma;
    let mut out = [[0; 16]; 2];
    let [top, bottom] = &mut out;
    rows(&a, &b, &u, &v, top, bottom);
    out
}

/// Image 4:2:0 à huit bits et sa date en microsecondes.
// L'ordre de présentation et les sauts se décident sur les PTS. Ne
// conserver en attente que les plans 4:2:0 déjà fournis par les décodeurs.
pub struct Picture {
    pub pts: i64,
    /// Échelle des échantillons, suivie par [`Picture::write_rgba`] seulement.
    pub(crate) full_range: bool,
    width: usize,
    height: usize,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
    /// Image gardée par le système. Les trois plans sont alors vides.
    #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
    chip: Option<crate::hardware::Buffer>,
}
// Compare 64×2 pixels at a time, transfer only the changed 16×2 groups.
struct Tile {
    offset: u32,
    top: [u8; 16],
    bottom: [u8; 16],
    u: [u8; 8],
    v: [u8; 8],
}

/// The consumer returns empty buffers without waiting for the decoder.
/// A stalled or closed receiver cannot block presentation.
pub(crate) struct History {
    previous: Option<Arc<Picture>>,
    give: mpsc::SyncSender<Vec<Tile>>,
    take: mpsc::Receiver<Vec<Tile>>,
}

impl Default for History {
    fn default() -> Self {
        let (give, take) = mpsc::sync_channel(12);
        Self {
            previous: None,
            give,
            take,
        }
    }
}

pub(crate) struct Prepared {
    full: Option<Arc<Picture>>,
    pub(crate) pts: i64,
    width: usize,
    height: usize,
    tiles: Vec<Tile>,
    recycle: Option<mpsc::SyncSender<Vec<Tile>>>,
}

impl Prepared {
    #[cfg(feature = "desktop")]
    pub(crate) fn full(&self) -> Option<&Picture> {
        self.full.as_deref()
    }

    /// L’image entière, si elle a été préparée sans comparaison.
    pub(crate) fn into_full(self) -> Option<Picture> {
        Arc::into_inner(self.full?)
    }

    #[cfg(all(feature = "desktop", target_os = "macos"))]
    pub(crate) fn mark_changes(&self, mask: &mut Vec<u64>) -> Option<(usize, usize)> {
        if self.full.is_some() {
            return None;
        }
        mask.clear();
        mask.resize((self.width * self.height).div_ceil(4096), 0);
        // Une case représente deux lignes de 64 pixels. La seconde
        // reste implicite, seules les positions de départ sont marquées.
        for tile in &self.tiles {
            mask[tile.offset as usize / 4096] |= 1 << (tile.offset / 64 % 64);
        }
        Some((self.width, self.height))
    }

    pub fn from_picture(picture: Picture, history: &mut History, reuse: bool) -> Self {
        let (width, height, pts) = (picture.width, picture.height, picture.pts);
        let full = Arc::new(picture);
        if reuse {
            if let Some(old) = history.previous.replace(full.clone())
                && let Some(tiles) = full.changes(&old, &history.take)
            {
                return Self {
                    full: None,
                    pts,
                    width,
                    height,
                    tiles,
                    recycle: Some(history.give.clone()),
                };
            }
        } else {
            history.previous = None;
        }
        Self {
            full: Some(full),
            pts,
            width,
            height,
            tiles: Vec::new(),
            recycle: None,
        }
    }

    pub fn bytes(&self) -> usize {
        self.full
            .as_ref()
            .map_or_else(|| self.tiles.capacity() * size_of::<Tile>(), |p| p.bytes())
    }

    pub fn render(mut self, mut pixels: Vec<u32>) -> Result<Frame> {
        if let Some(full) = self.full {
            return full.render(pixels, None);
        }
        let (width, height) = (self.width, self.height);
        ensure!(
            pixels.len() == width * height,
            "Tampon de restitution absent"
        );
        for tile in &self.tiles {
            let (top, bottom) = pixels[tile.offset as usize..].split_at_mut(width);
            #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
            {
                let [a, b] = block_rgb([tile.top, tile.bottom], tile.u, tile.v);
                top[..16].copy_from_slice(&a);
                bottom[..16].copy_from_slice(&b);
            }
            #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
            {
                row(&tile.top, &tile.u, &tile.v, &mut top[..16]);
                row(&tile.bottom, &tile.u, &tile.v, &mut bottom[..16]);
            }
        }
        // At most 12 × 1 MiB outside the two bounded batches.
        if self.tiles.capacity() * size_of::<Tile>() <= 1024 * 1024
            && let Some(pool) = self.recycle
        {
            self.tiles.clear();
            let _ = pool.try_send(self.tiles);
        }
        Ok(Frame {
            pts: self.pts,
            width,
            height,
            pixels,
        })
    }
}

/// One bit per 16×2 group, including both chroma planes.
#[inline]
fn changes64(a: &Picture, b: &Picture, top: usize, bottom: usize, uv: usize) -> u8 {
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        // SAFETY: NEON is enabled at compile time. All reads use checked slices.
        #[allow(unsafe_code)]
        unsafe {
            changes64_neon(a, b, top, bottom, uv)
        }
    }
    #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
    {
        let mut mask = 0;
        for i in 0..4 {
            let y = top + i * 16;
            let z = bottom + i * 16;
            let c = uv + i * 8;
            if a.y[y..y + 16] != b.y[y..y + 16]
                || a.y[z..z + 16] != b.y[z..z + 16]
                || a.u[c..c + 8] != b.u[c..c + 8]
                || a.v[c..c + 8] != b.v[c..c + 8]
            {
                mask |= 1 << i;
            }
        }
        mask
    }
}

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
#[target_feature(enable = "neon")]
#[inline]
fn changes64_neon(a: &Picture, b: &Picture, top: usize, bottom: usize, uv: usize) -> u8 {
    use bytemuck::cast;
    use core::arch::aarch64::*;
    // Délimiter les quatre groupes une seule fois par plan. La largeur
    // et la géométrie ont été validées avant le parcours.
    let load_y = |p: &Picture, offset: usize| {
        let bytes: [u8; 64] = p.y[offset..offset + 64].try_into().unwrap();
        cast::<_, [uint8x16_t; 4]>(bytes)
    };
    let load_c = |p: &[u8]| {
        let bytes: [u8; 32] = p[uv..uv + 32].try_into().unwrap();
        cast::<_, [uint8x16_t; 2]>(bytes)
    };
    let (a0, b0, a1, b1) = (
        load_y(a, top),
        load_y(b, top),
        load_y(a, bottom),
        load_y(b, bottom),
    );
    let (ua, ub, va, vb) = (load_c(&a.u), load_c(&b.u), load_c(&a.v), load_c(&b.v));
    let y = |i: usize| vorrq_u8(veorq_u8(a0[i], b0[i]), veorq_u8(a1[i], b1[i]));
    let pair = |i: usize| {
        let c = vorrq_u8(veorq_u8(ua[i], ub[i]), veorq_u8(va[i], vb[i]));
        vorrq_u8(vpmaxq_u8(y(2 * i), y(2 * i + 1)), c)
    };
    let groups = vpmaxq_u8(pair(0), pair(1));
    // Une voie non nulle contribue son propre bit au masque de tuiles.
    let unchanged = vceqzq_u32(vreinterpretq_u32_u8(groups));
    vaddvq_u32(vbicq_u32(cast([1u32, 2, 4, 8]), unchanged)) as u8
}

impl Picture {
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    pub(crate) fn surface_size(&self) -> Option<(usize, usize)> {
        let (w, h) = (self.width, self.height);
        ((1..=8192).contains(&w)
            && (1..=8192).contains(&h)
            && w.is_multiple_of(16)
            && h.is_multiple_of(2)
            && self.y.len() == w * h
            && self.u.len() == w * h / 4
            && self.v.len() == w * h / 4)
            .then_some((w, h))
    }

    /// Écrire chaque groupe 16 × 2 sans lire la surface ni toucher au remplissage.
    #[cfg(all(feature = "desktop", target_os = "macos"))]
    pub(crate) fn write_opaque(
        &self,
        out: &mut [std::mem::MaybeUninit<u32>],
        stride: usize,
    ) -> bool {
        let Some((w, h)) = self.surface_size() else {
            return false;
        };
        if stride < w || out.len() / stride < h {
            return false;
        }
        for (pair, dst) in out[..stride * h].chunks_exact_mut(2 * stride).enumerate() {
            let (top, bot) = dst.split_at_mut(stride);
            let start = pair * 2 * w;
            let (y0, y1) = self.y[start..start + 2 * w].split_at(w);
            let c = pair * w / 2;
            let (u, v) = (&self.u[c..c + w / 2], &self.v[c..c + w / 2]);
            let (a, b) = (
                top[..w].as_chunks_mut::<16>().0,
                bot[..w].as_chunks_mut::<16>().0,
            );
            let (l, r) = (y0.as_chunks::<16>().0, y1.as_chunks::<16>().0);
            let (u, v) = (u.as_chunks::<8>().0, v.as_chunks::<8>().0);
            for i in 0..w / 16 {
                #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
                let [x, y] = block_rgb([l[i], r[i]], u[i], v[i]);
                #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
                let [x, y] = [l[i], r[i]].map(|line| {
                    let mut rgb = [0; 16];
                    row(&line, &u[i], &v[i], &mut rgb);
                    rgb
                });
                for (dst, src) in [(&mut a[i], x), (&mut b[i], y)] {
                    for (to, value) in dst.iter_mut().zip(src) {
                        to.write(value | 0xff00_0000);
                    }
                }
            }
        }
        true
    }

    fn changes(&self, old: &Self, pool: &mpsc::Receiver<Vec<Tile>>) -> Option<Vec<Tile>> {
        let (w, h) = (self.width, self.height);
        let compatible = |p: &Self| {
            p.width == w
                && p.height == h
                && p.y.len() == w * h
                && p.u.len() == w * h / 4
                && p.v.len() == w * h / 4
        };
        if w == 0
            || h == 0
            || w > 8192
            || h > 8192
            || !w.is_multiple_of(64)
            || !h.is_multiple_of(2)
            || !compatible(self)
            || !compatible(old)
        {
            return None;
        }
        // Des tuiles denses coûtent davantage qu'une conversion des plans en place.
        // La sonde peut uniquement imposer une image complète. Une mise à jour
        // partielle exige toujours une comparaison exhaustive de chaque groupe.
        if w * h >= 256 * 256 {
            let mut changed = 0;
            for i in 0..32 {
                let pair = (2 * i + 1) * (h / 2) / 64;
                let x = ((i * 13) % 32) * (w / 64) / 32 * 64;
                let y = pair * 2 * w + x;
                changed += changes64(self, old, y, y + w, (pair * w + x) / 2).count_ones();
                if changed >= 40 {
                    return None;
                }
            }
        }
        let limit = (self.bytes() / size_of::<Tile>()) & !7;
        let mut tiles = pool
            .try_recv()
            .ok()
            .filter(|v| v.capacity() <= limit)
            .unwrap_or_else(|| Vec::with_capacity(limit / 4));
        for pair in 0..h / 2 {
            let y = pair * 2 * w;
            let c = pair * w / 2;
            for x in (0..w).step_by(64) {
                let top = y + x;
                let bottom = top + w;
                let uv = c + x / 2;
                let mut mask = changes64(self, old, top, bottom, uv);
                while mask != 0 {
                    if tiles.len() >= limit {
                        return None;
                    }
                    let shift = mask.trailing_zeros() as usize * 16;
                    mask &= mask - 1;
                    let a = top + shift;
                    let b = bottom + shift;
                    let c = uv + shift / 2;
                    tiles.push(Tile {
                        offset: a as u32, // geometry above is bounded to 8192²
                        top: self.y[a..a + 16].try_into().unwrap(),
                        bottom: self.y[b..b + 16].try_into().unwrap(),
                        u: self.u[c..c + 8].try_into().unwrap(),
                        v: self.v[c..c + 8].try_into().unwrap(),
                    });
                }
            }
        }
        Some(tiles)
    }
}

impl Picture {
    /// Image de trois plans, en échelle réduite.
    fn planar(pts: i64, width: usize, height: usize, [y, u, v]: [Vec<u8>; 3]) -> Self {
        Self {
            pts,
            full_range: false,
            width,
            height,
            y,
            u,
            v,
            #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
            chip: None,
        }
    }

    /// Image que le système garde dans sa mémoire.
    #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
    pub(crate) fn from_chip(
        pts: i64,
        width: usize,
        height: usize,
        image: crate::hardware::Buffer,
    ) -> Self {
        Self {
            pts,
            full_range: false,
            width,
            height,
            y: Vec::new(),
            u: Vec::new(),
            v: Vec::new(),
            chip: Some(image),
        }
    }

    /// CVPixelBufferRef en lecture seule, sans transfert de propriété.
    /// La référence est valide tant que cette image est vivante. Un client
    /// qui la garde doit la retenir. Aucune adresse pour une image logicielle.
    #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
    pub fn apple_pixel_buffer(&self) -> Option<*const std::ffi::c_void> {
        self.chip.as_ref().map(crate::hardware::Buffer::pixel_buffer)
    }

    /// Vrai si l’image vient de la puce vidéo.
    pub fn from_hardware(&self) -> bool {
        #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
        if self.chip.is_some() {
            return true;
        }
        false
    }

    pub(crate) fn bytes(&self) -> usize {
        self.y.len() + self.u.len() + self.v.len()
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// Largeur et hauteur, une fois les plans contrôlés.
    fn geometry(&self) -> Result<(usize, usize)> {
        let (w, h) = (self.width, self.height);
        ensure!(
            w > 0 && h > 0 && w <= 8192 && h <= 8192,
            "géométrie invalide"
        );
        let chroma = w.div_ceil(2) * h.div_ceil(2);
        ensure!(
            self.y.len() == w * h && self.u.len() == chroma && self.v.len() == chroma,
            "plans YUV incomplets"
        );
        Ok((w, h))
    }

    /// Copie les pixels au format 0x00RRGGBB dans un rectangle de la fenêtre.
    /// Le pas entre deux lignes est exprimé en pixels. Deux lignes suffisent
    /// pour la conversion, même lorsque la source est en 4K.
    pub fn write_xrgb(
        &self,
        out: &mut [u32],
        stride: usize,
        width: usize,
        height: usize,
    ) -> Result<()> {
        let (w, h) = (self.width, self.height);
        ensure!(
            w > 0 && h > 0 && w <= 8192 && h <= 8192,
            "géométrie invalide"
        );
        ensure!(
            width > 0
                && height > 0
                && width <= stride
                && width <= 32768
                && height <= 32768
                && (height - 1)
                    .checked_mul(stride)
                    .and_then(|n| n.checked_add(width))
                    .is_some_and(|n| n <= out.len()),
            "zone d’affichage invalide"
        );
        let native = (width, height) == (w, h);
        let thumbnail = width * 4 <= w && height * 2 <= h;
        let cols: Vec<_> = (0..if native { 0 } else { width })
            .map(|x| (2 * x + 1) * w / (2 * width))
            .collect();
        let mut rows = vec![0; if native || thumbnail { 0 } else { 2 * w }];
        let mut dest = 0;
        let mut convert = |y: usize, top: &[u8], bottom: &[u8], uv: Chroma<'_>| {
            let at = |i: usize| (2 * i + 1) * h / (2 * height);
            if dest == height || at(dest) >= y + 2 {
                return;
            }
            let xrgb = |p: u32| u32::from_be_bytes(p.to_ne_bytes()) >> 8;
            // Plein écran à la taille de la source, directement dans la fenêtre.
            if native {
                let (a, rest) = out[y * stride..].split_at_mut(w);
                let b = if bottom.is_empty() {
                    &mut [][..]
                } else {
                    &mut rest[stride - w..stride]
                };
                rgba::pair([top, bottom], uv, [a, b], self.full_range);
                for line in [a, b] {
                    for p in line {
                        *p = xrgb(*p);
                    }
                }
                dest += 2;
                return;
            }
            // Une petite fenêtre ne doit pas convertir les pixels invisibles.
            if thumbnail {
                while dest < height && at(dest) < y + 2 {
                    let line = if at(dest) == y { top } else { bottom };
                    let start = dest * stride;
                    for (dst, &x) in out[start..start + width].iter_mut().zip(&cols) {
                        *dst = xrgb(rgba::texel(line[x], uv.at(x / 2), self.full_range));
                    }
                    dest += 1;
                }
                return;
            }
            let (a, b) = rows.split_at_mut(w);
            rgba::pair(
                [top, bottom],
                uv,
                [a, &mut b[..bottom.len()]],
                self.full_range,
            );
            while dest < height && at(dest) < y + 2 {
                let row = &rows[(at(dest) - y) * w..];
                let start = dest * stride;
                for (p, &x) in out[start..start + width].iter_mut().zip(&cols) {
                    *p = u32::from_be_bytes(row[x].to_ne_bytes()) >> 8;
                }
                dest += 1;
            }
        };
        let cw = w.div_ceil(2);
        #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
        if let Some(image) = &self.chip {
            return image.read(w, h, |luma, chroma| {
                for y in (0..h).step_by(2) {
                    let bottom = if y + 1 < h { luma.row(y + 1, w) } else { &[] };
                    convert(
                        y,
                        luma.row(y, w),
                        bottom,
                        Chroma::Mixed(chroma.row(y / 2, cw * 2)),
                    );
                }
            });
        }
        self.geometry()?;
        for y in (0..h).step_by(2) {
            let i = y / 2 * cw;
            let (a, b) = self.y[y * w..((y + 2).min(h)) * w].split_at(w);
            convert(
                y,
                a,
                b,
                Chroma::Planes(&self.u[i..i + cw], &self.v[i..i + cw]),
            );
        }
        Ok(())
    }

    /// Remplit une texture, quatre octets R, V, B et 255 par pixel. `out`
    /// couvre toute l’image, sans remplissage entre les lignes.
    pub fn write_rgba(&self, out: &mut [u32]) -> Result<()> {
        #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
        if let Some(image) = &self.chip {
            let (w, h) = (self.width, self.height);
            ensure!(out.len() == w * h, "Texture de taille différente");
            return image.read(w, h, |luma, chroma| {
                let cw = w.div_ceil(2) * 2;
                for (pair, dst) in out.chunks_mut(2 * w).enumerate() {
                    let (top, bot) = dst.split_at_mut(w);
                    let next = luma.row((2 * pair + 1).min(h - 1), w);
                    rgba::pair(
                        [luma.row(2 * pair, w), &next[..bot.len()]],
                        Chroma::Mixed(chroma.row(pair, cw)),
                        [top, bot],
                        self.full_range,
                    );
                }
            });
        }
        let (w, h) = self.geometry()?;
        ensure!(out.len() == w * h, "Texture de taille différente");
        let cw = w.div_ceil(2);
        for (pair, dst) in out.chunks_mut(2 * w).enumerate() {
            let (top, bot) = dst.split_at_mut(w);
            let luma = &self.y[pair * 2 * w..][..w + bot.len()];
            let chroma = Chroma::Planes(&self.u[pair * cw..][..cw], &self.v[pair * cw..][..cw]);
            rgba::pair(
                [&luma[..w], &luma[w..]],
                chroma,
                [top, bot],
                self.full_range,
            );
        }
        Ok(())
    }

    pub(crate) fn render(&self, mut pixels: Vec<u32>, previous: Option<&Self>) -> Result<Frame> {
        let (w, h) = self.geometry()?;
        let cw = w.div_ceil(2);
        let prev = previous.filter(|p| p.width == w && p.height == h && pixels.len() == w * h);
        pixels.resize(w * h, 0);
        // Une seule image antérieure, jamais de hachage ni de comparaison approchée.
        // Un bloc couvre deux lignes et les deux chromas correspondants.
        for (pair, dst) in pixels.chunks_mut(2 * w).enumerate() {
            let y = pair * 2 * w;
            let c = pair * cw;
            let (top, bot) = dst.split_at_mut(w);
            let u = &self.u[c..c + cw];
            let v = &self.v[c..c + cw];
            let luma = &self.y[y..y + w];
            let next = &self.y[y + w..y + w + bot.len()];
            if let Some(old) = prev
                && !bot.is_empty()
            {
                let mut x = 0;
                while x + 128 <= w {
                    let yy = y + x;
                    let cc = c + x / 2;
                    if luma[x..x + 128] != old.y[yy..yy + 128]
                        || next[x..x + 128] != old.y[yy + w..yy + w + 128]
                        || u[x / 2..x / 2 + 64] != old.u[cc..cc + 64]
                        || v[x / 2..x / 2 + 64] != old.v[cc..cc + 64]
                    {
                        let cb = &u[x / 2..x / 2 + 64];
                        let cr = &v[x / 2..x / 2 + 64];
                        row(&luma[x..x + 128], cb, cr, &mut top[x..x + 128]);
                        row(&next[x..x + 128], cb, cr, &mut bot[x..x + 128]);
                    }
                    x += 128;
                }
                row(&luma[x..], &u[x / 2..], &v[x / 2..], &mut top[x..]);
                row(&next[x..], &u[x / 2..], &v[x / 2..], &mut bot[x..]);
            } else {
                rows(luma, next, u, v, top, bot);
            }
        }
        Ok(Frame {
            pts: self.pts,
            width: w,
            height: h,
            pixels,
        })
    }
}

fn avc((f, pts): (rust_h264::decoder::Frame, i64)) -> Result<Picture> {
    ensure!(
        f.bit_depth == 8 && f.chroma_format == rust_h264::decoder::ChromaFormat::Yuv420,
        "AVC hors 8 bits 4:2:0"
    );
    Ok(Picture::planar(
        pts,
        f.width as usize,
        f.height as usize,
        [f.y, f.u, f.v],
    ))
}

fn should_queue_hevc_pts(is_rasl: bool, pts: i64, first: &mut Option<i64>) -> bool {
    if !is_rasl {
        first.get_or_insert(pts);
        true
    } else {
        first.is_some_and(|f| pts >= f)
    }
}

// Le décodeur conserve les références Main 10 à leur profondeur native.
// L'interface de restitution est en 8 bits, comme les surfaces NV12 du Mac.
fn plane_8bit(data: rust_h265::PixelData, depth: u8) -> Result<Vec<u8>> {
    use rust_h265::PixelData::{U8, U16};
    match (data, depth) {
        (U8(data), 8) => Ok(data),
        (U16(data), 10) => Ok(data
            .into_iter()
            .map(|v| ((v.min(1023) + 2) >> 2).min(255) as u8)
            .collect()),
        _ => bail!("Plan HEVC incohérent"),
    }
}

fn hevc(f: rust_h265::Frame, queue: &mut VecDeque<i64>) -> Result<Picture> {
    ensure!(
        matches!(f.bit_depth, 8 | 10) && f.chroma_format_idc == 1,
        "HEVC hors 8 ou 10 bits 4:2:0"
    );
    let pts = queue.pop_front().context("PTS HEVC absent")?;
    let [y, u, v] = [f.y, f.u, f.v].map(|plane| plane_8bit(plane, f.bit_depth));
    Ok(Picture::planar(
        pts,
        f.width as usize,
        f.height as usize,
        [y?, u?, v?],
    ))
}

pub(crate) fn take_nal<'a>(data: &mut &'a [u8], width: usize) -> Result<&'a [u8]> {
    ensure!(matches!(width, 1 | 2 | 4), "Préfixe NAL non pris en charge");
    let (size, rest) = data
        .split_at_checked(width)
        .context("Longueur NAL tronquée")?;
    let len = size
        .iter()
        .fold(0usize, |n, &byte| (n << 8) | byte as usize);
    ensure!(len > 0, "NAL vide");
    let (nal, tail) = rest.split_at_checked(len).context("NAL tronquée")?;
    *data = tail;
    Ok(nal)
}

// Sur macOS les fils créés par le décodeur ne conservent pas la classe
// de service du fil qui les lance. La rétablir une fois par fil vidéo.
fn picture_worker() {
    #[cfg(all(feature = "cadence", target_os = "macos"))]
    crate::apple_clock::video_worker();
}

/// Échelle des échantillons annoncée par les SPS lus jusqu’ici, vraie si elle
/// est pleine. Une image en attente ne porte pas la sienne. Un changement en
/// cours de lecture est donc refusé.
#[derive(Default)]
pub(crate) struct Range(Option<bool>);

impl Range {
    pub fn is_full(&self) -> bool {
        self.0 == Some(true)
    }

    pub fn join(&mut self, other: Self) -> Result<()> {
        other.0.map_or(Ok(()), |full| self.agree(full))
    }

    fn agree(&mut self, full: bool) -> Result<()> {
        ensure!(
            self.0.replace(full).is_none_or(|old| old == full),
            "Échelle vidéo variable"
        );
        Ok(())
    }
}

// La restitution applique une matrice unique, comme la sortie RV32 de VLC.
// Elle n’entrelace ni ne désentrelace.
pub(crate) fn admit_avc(sps: &rust_h264::sps::Sps, range: &mut Range) -> Result<()> {
    ensure!(sps.frame_mbs_only_flag, "Vidéo entrelacée");
    ensure!(
        sps.chroma_format_idc == 1
            && sps.bit_depth_luma_minus8 == 0
            && sps.bit_depth_chroma_minus8 == 0,
        "Vidéo hors 8 bits 4:2:0"
    );
    range.agree(sps.video_full_range_flag)
}

pub(crate) fn admit_hevc(nal: &rust_h265::NalUnit<'_>, range: &mut Range) -> Result<()> {
    if nal.nal_unit_type != rust_h265::NalUnitType::Sps || nal.nuh_layer_id > 0 {
        return Ok(());
    }
    let sps = rust_h265::parse_sps_info(nal)?;
    ensure!(!sps.signal.fields, "Vidéo entrelacée");
    ensure!(
        sps.chroma_format_idc == 1
            && matches!(sps.bit_depth_luma, 8 | 10)
            && sps.bit_depth_chroma == sps.bit_depth_luma,
        "HEVC hors 8 ou 10 bits 4:2:0"
    );
    range.agree(sps.signal.full_range)
}

/// Refuse avant de décoder ce que la restitution rendrait mal, d’après la
/// configuration d’un fichier.
pub(crate) fn admit_config(hevc: bool, config: &[u8]) -> Result<Range> {
    let mut range = Range::default();
    if hevc {
        for nal in &hvcc(config)? {
            admit_hevc(nal, &mut range)?;
        }
        return Ok(range);
    }
    let cfg =
        rust_h264::nal::parse_avcc_config(config).map_err(|e| anyhow!("avcC invalide {e}"))?;
    for nal in &cfg.sps_nals {
        let sps = rust_h264::sps::parse_sps(&nal.rbsp).map_err(|e| anyhow!("SPS illisible {e}"))?;
        admit_avc(&sps, &mut range)?;
    }
    Ok(range)
}

/// Examine ce qui précède l’image d’un accès. Vrai si des sous-titres CEA y
/// voyagent. `width` est la longueur des préfixes, nulle en Annex B.
pub(crate) fn admit_access(
    hevc: bool,
    width: usize,
    data: &[u8],
    range: &mut Range,
) -> Result<bool> {
    let mut rest = data;
    let mut captions = false;
    while !rest.is_empty() {
        let nal = if width > 0 {
            take_nal(&mut rest, width)?
        } else {
            let mark = |b: &[u8]| b.windows(3).position(|w| w == [0, 0, 1]);
            let Some(at) = mark(rest) else { break };
            rest = &rest[at + 3..];
            // Une image finit l’examen. Ne pas chercher sa fin.
            let end = match rest.first() {
                Some(&b) if vcl(hevc, b) => rest.len(),
                _ => mark(rest).unwrap_or(rest.len()),
            };
            let (nal, next) = rest.split_at(end);
            rest = next;
            nal
        };
        let Some(&head) = nal.first() else { continue };
        if vcl(hevc, head) {
            break;
        }
        match (hevc, if hevc { head >> 1 & 63 } else { head & 31 }) {
            (false, 7) | (true, 33) => {
                // Un NAL Annex B peut finir par des zéros de bourrage.
                let end = nal.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
                if hevc {
                    let nal = rust_h265::parse_nal(&nal[..end]).context("SPS illisible")?;
                    admit_hevc(&nal, range)?;
                } else {
                    let framed = [&[0, 0, 1], &nal[..end]].concat();
                    for nal in rust_h264::nal::parse_annex_b(&framed) {
                        let sps = rust_h264::sps::parse_sps(&nal.rbsp)
                            .map_err(|e| anyhow!("SPS illisible {e}"))?;
                        admit_avc(&sps, range)?;
                    }
                }
            }
            (false, 6) | (true, 39) => {
                captions |= nal.windows(5).any(|w| w == b"GA94\x03");
            }
            _ => {}
        }
    }
    Ok(captions)
}

fn vcl(hevc: bool, head: u8) -> bool {
    if hevc {
        head & 0x40 == 0
    } else {
        matches!(head & 31, 1..=5)
    }
}

pub(crate) fn hvcc(config: &[u8]) -> Result<Vec<rust_h265::NalUnit<'_>>> {
    ensure!(config.len() >= 23 && config[0] == 1, "hvcC invalide");
    let mut data = &config[23..];
    let mut nals = Vec::new();
    for _ in 0..config[22] {
        let (head, rest) = data.split_at_checked(3).context("Tableau hvcC tronqué")?;
        data = rest;
        for _ in 0..u16::from_be_bytes([head[1], head[2]]) {
            let nal = rust_h265::parse_nal(take_nal(&mut data, 2)?).context("NAL hvcC invalide")?;
            ensure!(!nal.nal_unit_type.is_vcl(), "Image dans hvcC");
            nals.push(nal);
        }
    }
    ensure!(data.is_empty(), "Fin hvcC invalide");
    Ok(nals)
}

pub(crate) enum AvcDecoder {
    Serial(Box<OrderedDecoder<i64>>),
    Parallel(Box<ThreadedDecoder>, VecDeque<i64>),
}

impl AvcDecoder {
    fn new(workers: usize) -> Self {
        if workers > 1 {
            Self::Parallel(
                Box::new(ThreadedDecoder::in_coded_order_with_init(
                    workers,
                    picture_worker,
                )),
                VecDeque::new(),
            )
        } else {
            Self::Serial(Box::new(OrderedDecoder::with_max_depth(1)))
        }
    }

    // Le PTS suit l’image qui s’ouvre, y compris si plusieurs tranches
    // partagent le même accès. Le tri de présentation reste celui de Input.
    fn push(
        &mut self,
        nal: &rust_h264::nal::NalUnit<'_>,
        pts: i64,
        out: &mut Vec<Picture>,
    ) -> Result<()> {
        match self {
            Self::Serial(d) => {
                for f in d.decode_nal_with_meta(nal, pts).context("Décodage AVC")? {
                    out.push(avc(f)?);
                }
            }
            Self::Parallel(d, q) => {
                let seq = d.pictures_started();
                let frames = d.decode_nal(nal).context("Décodage AVC parallèle")?;
                if d.pictures_started() != seq {
                    q.push_back(pts);
                }
                for f in frames {
                    out.push(avc((f, q.pop_front().context("PTS AVC absent")?))?);
                }
                ensure!(q.len() <= d.threads(), "File AVC incohérente");
            }
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<Vec<Picture>> {
        match self {
            Self::Serial(d) => d.flush_with_meta().into_iter().map(avc).collect(),
            Self::Parallel(d, q) => {
                let frames = d.flush_checked().context("Décodage AVC différé")?;
                ensure!(frames.len() == q.len(), "Images AVC manquantes");
                frames.into_iter().zip(q.drain(..)).map(avc).collect()
            }
        }
    }
}

pub(crate) enum Video {
    Mpeg2(Box<crate::autonome::Mpeg2>),
    Visual(Box<crate::autonome::Visual>),
    Avc(AvcDecoder, usize, Option<usize>),
    Hevc(Box<H265Decoder>, usize, VecDeque<i64>, Option<i64>),
    #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
    Chip(Box<crate::hardware::Chip>),
}

// En cas de signalisation absente ou illisible, garder la marge historique.
// Si le flux redéfinit ses paramètres, conserver la plus grande borne annoncée.
fn avc_depth(nal: &rust_h264::nal::NalUnit<'_>, depth: &mut Option<usize>) {
    if nal.nal_unit_type == rust_h264::nal::NalUnitType::Sps {
        let n = rust_h264::sps::parse_sps(&nal.rbsp)
            .ok()
            .and_then(|s| s.max_num_reorder_frames)
            .unwrap_or(16)
            .min(16) as usize;
        *depth = Some(n.max(depth.unwrap_or(0)));
    }
}

impl Video {
    /// Longueur des préfixes de NAL, nulle en Annex B.
    pub fn prefix(&self) -> usize {
        match self {
            Self::Mpeg2(_) | Self::Visual(_) => 0,
            Self::Avc(_, width, _) | Self::Hevc(_, width, ..) => *width,
            #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
            Self::Chip(chip) => chip.prefix(),
        }
    }

    pub fn is_hevc(&self) -> bool {
        match self {
            Self::Mpeg2(_) | Self::Visual(_) | Self::Avc(..) => false,
            Self::Hevc(..) => true,
            #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
            Self::Chip(chip) => chip.hevc(),
        }
    }

    /// Vrai tant que la puce vidéo décode.
    pub fn on_chip(&self) -> bool {
        match self {
            Self::Mpeg2(_) | Self::Visual(_) | Self::Avc(..) | Self::Hevc(..) => false,
            #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
            Self::Chip(chip) => chip.active(),
        }
    }

    pub fn hold(&self) -> usize {
        match self {
            Self::Avc(_, _, depth) => depth.unwrap_or(16),
            // La file de sortie HEVC assure déjà le réordonnancement du SPS.
            Self::Mpeg2(_) | Self::Visual(_) | Self::Hevc(..) => 0,
            #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
            Self::Chip(chip) => chip.hold(),
        }
    }

    pub fn annex_b(hevc: bool) -> Self {
        if hevc {
            Self::Hevc(
                Box::new(H265Decoder::new().with_display_order()),
                0,
                VecDeque::new(),
                None,
            )
        } else {
            Self::Avc(AvcDecoder::new(1), 0, None)
        }
    }

    pub fn new(is_hevc: bool, config: &[u8], workers: usize) -> Result<Self> {
        if is_hevc {
            let nals = hvcc(config)?;
            let mut d = Box::new(
                H265Decoder::new()
                    .with_display_order()
                    .with_threads(workers)
                    .with_worker_init(picture_worker),
            );
            for nal in &nals {
                d.decode_nal(nal).context("Paramètres HEVC")?;
            }
            Ok(Self::Hevc(
                d,
                (config[21] & 3) as usize + 1,
                VecDeque::new(),
                None,
            ))
        } else {
            let cfg = rust_h264::nal::parse_avcc_config(config)
                .map_err(|e| anyhow!("avcC invalide {e}"))?;
            let progressive = workers > 1
                && !cfg.sps_nals.is_empty()
                && cfg.sps_nals.iter().all(|n| {
                    rust_h264::sps::parse_sps(&n.rbsp).is_ok_and(|s| s.frame_mbs_only_flag)
                });
            let mut d = AvcDecoder::new(if progressive { workers } else { 1 });
            let mut depth = None;
            for nal in cfg.sps_nals.iter().chain(&cfg.pps_nals) {
                avc_depth(nal, &mut depth);
                d.push(nal, 0, &mut Vec::new()).context("Paramètres AVC")?;
            }
            Ok(Self::Avc(d, cfg.length_size, depth))
        }
    }

    #[cfg(test)]
    pub fn push(&mut self, pts: i64, data: &[u8]) -> Result<Vec<Picture>> {
        self.push_with_handoff(pts, data, &mut None)
    }

    /// En lecture matérielle, la reprise logicielle doit garder les octets
    /// comprimés. Lui céder le paquet du démultiplexeur sans le recopier.
    pub fn push_packet(
        &mut self,
        pts: i64,
        data: Vec<u8>,
        promote: &mut Option<usize>,
    ) -> Result<Vec<Picture>> {
        #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
        if let Self::Chip(chip) = self {
            return chip.push(pts, data);
        }
        self.push_with_handoff(pts, &data, promote)
    }

    pub fn push_with_handoff(
        &mut self,
        pts: i64,
        mut data: &[u8],
        promote: &mut Option<usize>,
    ) -> Result<Vec<Picture>> {
        ensure!(!data.is_empty(), "Paquet vidéo vide");
        let mut out = Vec::new();
        match self {
            #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
            Self::Chip(chip) => return chip.push(pts, data.to_vec()),
            Self::Visual(decoder) => {
                let frame = decoder.decode(data).map_err(anyhow::Error::msg)?;
                out.push(Picture::planar(
                    pts,
                    frame.width,
                    frame.height,
                    frame.planes,
                ));
            }
            Self::Mpeg2(decoder) => {
                let frame = decoder.decode(data).map_err(anyhow::Error::msg)?;
                out.push(Picture::planar(
                    pts,
                    frame.width,
                    frame.height,
                    frame.planes,
                ));
            }
            Self::Avc(d, ls, depth) => {
                let nals = if *ls == 0 {
                    let ns = rust_h264::nal::parse_annex_b(data);
                    ensure!(!ns.is_empty(), "Accès AVC Annex B vide");
                    ns
                } else {
                    // parse_avcc ignore les longueurs tronquées. Les vérifier avant de lui passer le paquet.
                    let mut check = data;
                    let mut count = 0;
                    while !check.is_empty() {
                        take_nal(&mut check, *ls)?;
                        count += 1;
                    }
                    let nals = rust_h264::nal::parse_avcc(data, *ls);
                    ensure!(nals.len() == count, "NAL AVC invalide");
                    nals
                };
                for nal in nals {
                    use rust_h264::nal::NalUnitType::{Slice, SliceIdr};
                    // first_mb_in_slice == 0 se code par un premier bit à 1.
                    // Conserver toutes les tranches d'une image sur le même décodeur.
                    if let Some(limit) = *promote
                        && matches!(nal.nal_unit_type, Slice | SliceIdr)
                        && nal.rbsp.first().is_some_and(|b| b & 0x80 != 0)
                    {
                        *promote = None;
                        let n = std::thread::available_parallelism()
                            .map_or(2, |n| n.get().clamp(2, limit));
                        if let AvcDecoder::Serial(serial) = d
                            && let Some((frames, next)) = serial.handoff(n, picture_worker)
                        {
                            for f in frames {
                                out.push(avc(f)?);
                            }
                            *d = AvcDecoder::Parallel(Box::new(next), VecDeque::new());
                        }
                    }
                    avc_depth(&nal, depth);
                    d.push(&nal, pts, &mut out)?;
                }
            }
            Self::Hevc(d, ls, q, first) => {
                if let Some(limit) = promote.take() {
                    // Conserver les références et la file de présentation.
                    let serial = std::mem::take(&mut **d);
                    **d = serial.with_threads(limit);
                }
                ensure!(q.len() < 32, "Plus de 32 images HEVC en attente");

                let nals = if *ls == 0 {
                    rust_h265::parse_annex_b(data)
                } else {
                    let mut nals = vec![];
                    while !data.is_empty() {
                        nals.push(
                            rust_h265::parse_nal(take_nal(&mut data, *ls)?)
                                .context("NAL HEVC invalide")?,
                        );
                    }
                    nals
                };
                use rust_h265::NalUnitType::{RaslN, RaslR};
                let picture = nals
                    .iter()
                    .find(|n| n.nal_unit_type.is_vcl())
                    .context("Accès HEVC sans image")?;
                // Après un saut sur une CRA, le décodeur ignore les images RASL
                // qui dépendent du groupe précédent. Elles ne consomment aucun PTS.
                let is_rasl = matches!(picture.nal_unit_type, RaslN | RaslR);
                if should_queue_hevc_pts(is_rasl, pts, first) {
                    // Une date par unité d'accès. Le décodeur livre les images par
                    // ordre de présentation, y compris au vidage de fin de flux.
                    q.insert(q.partition_point(|t| *t < pts), pts);
                }
                for nal in nals {
                    d.decode_nal(&nal).context("Décodage HEVC")?;
                    while let Some(f) = d.next_output() {
                        out.push(hevc(f, q)?);
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn finish(&mut self) -> Result<Vec<Picture>> {
        match self {
            #[cfg(all(feature = "materiel", any(target_os = "macos", target_os = "tvos")))]
            Self::Chip(chip) => chip.finish(),
            Self::Mpeg2(_) | Self::Visual(_) => Ok(Vec::new()),
            Self::Avc(d, _, _) => d.finish(),
            Self::Hevc(d, _, q, _) => {
                let mut out = Vec::new();
                while let Some(f) = d.flush() {
                    out.push(hevc(f, q)?);
                }
                if let Some(error) = d.next_error() {
                    return Err(error).context("Décodage HEVC différé");
                }
                ensure!(q.is_empty(), "Images HEVC manquantes");
                Ok(out)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn handoff_preserves_pts_and_all_three_planes() -> Result<()> {
        use symphonia::core::formats::TrackType;
        for path in ["tests/media/b264.mp4", "tests/media/b265.mp4"] {
            let read = |at: usize| -> Result<Vec<Picture>> {
                let mut input =
                    crate::Input::select(std::path::Path::new(path), TrackType::Video, None)?
                        .unwrap();
                let mut decoder = input.decoder()?;
                let mut result = Vec::new();
                let mut promote = None;
                let mut count = 0;
                while let Some((pts, packet, reset)) = input.packet()? {
                    assert!(!reset);
                    if count == at {
                        promote = Some(3);
                    }
                    result.extend(decoder.push_with_handoff(pts, &packet.data, &mut promote)?);
                    count += 1;
                }
                assert!(promote.is_none());
                if path.ends_with("264.mp4") && at < count {
                    assert!(matches!(decoder, Video::Avc(AvcDecoder::Parallel(..), ..)));
                }
                result.extend(decoder.finish()?);
                result.sort_by_key(|p| p.pts);
                Ok(result)
            };
            let reference = read(usize::MAX)?;
            assert_eq!(reference.len(), 50);
            for at in [1, 5, 17, 48] {
                let frames = read(at)?;
                assert_eq!(frames.len(), reference.len());
                for (a, b) in frames.iter().zip(&reference) {
                    assert_eq!((a.pts, a.width, a.height), (b.pts, b.width, b.height));
                    assert!(
                        a.y == b.y && a.u == b.u && a.v == b.v,
                        "{path} at {at}, pts {}",
                        a.pts
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn conversion_noir_blanc() {
        let f = convert(7, 2, 2, &[16, 235, 16, 235], &[128], &[128]).unwrap();
        assert_eq!(f.pts, 7);
        assert_eq!(f.pixels, vec![0x000000, 0xFFFFFF, 0x000000, 0xFFFFFF]);
    }
    #[test]
    fn rouge_bt601() {
        let f = convert(0, 1, 1, &[81], &[90], &[240]).unwrap();
        assert_eq!(f.pixels, vec![0xff0000]);
    }
    #[test]
    fn pairs_and_odd_edges_match_scalar_rgb() {
        for w in 1usize..=37 {
            let h = 9;
            let source = |n, factor| (0..n).map(|i| (i * factor + 37) as u8).collect::<Vec<_>>();
            let cw = w.div_ceil(2);
            let y = source(w * h, 149usize);
            let u = source(cw * 5, 19);
            let v = source(cw * 5, 97);
            let f = convert(0, w, h, &y, &u, &v).unwrap();
            for (i, p) in f.pixels.iter().enumerate() {
                let j = i / w / 2 * cw + (i % w) / 2;
                let c = i32::from(y[i]) - 16;
                let d = i32::from(u[j]) - 128;
                let e = i32::from(v[j]) - 128;
                let chan = |k: i32| ((298 * c + k + 128) >> 8).clamp(0, 255) as u32;
                assert_eq!(
                    *p,
                    chan(409 * e) << 16 | chan(-100 * d - 208 * e) << 8 | chan(516 * d)
                );
            }
        }
    }
    #[test]
    fn all_yuv_colours_match_scalar_rgb() {
        let luma: Vec<u8> = (0..=255).collect();
        for u in 0..=255 {
            for v in 0..=255 {
                let frame = convert(0, 256, 1, &luma, &[u; 128], &[v; 128]).unwrap();
                for (&y, &value) in luma.iter().zip(&frame.pixels) {
                    assert_eq!(value, pixel(y, u, v), "y={y} u={u} v={v}");
                }
            }
        }
    }

    #[cfg(all(target_arch = "x86_64", target_feature = "avx2"))]
    #[test]
    fn avx2_pair_preserves_both_rows_and_chroma_order() {
        for u in 0u8..=255 {
            for v in 0u8..=255 {
                for base in (0..256).step_by(16) {
                    let a = std::array::from_fn(|i| (base + i) as u8);
                    let b = std::array::from_fn(|i| 255 - a[i]);
                    let cb = std::array::from_fn(|i| u.wrapping_add(i as u8));
                    let cr = std::array::from_fn(|i| v.wrapping_sub(i as u8));
                    assert_eq!(rgb_pair([a, b], cb, cr), block_rgb([a, b], cb, cr));
                }
            }
        }
    }

    #[test]
    fn borrowed_video_updates_every_plane_and_recovers_on_resize() {
        let pic = |w: usize, h: usize| {
            Picture::planar(
                0,
                w,
                h,
                [
                    vec![105; w * h],
                    vec![128; w.div_ceil(2) * h.div_ceil(2)],
                    vec![128; w.div_ceil(2) * h.div_ceil(2)],
                ],
            )
        };
        let mut old = pic(259, 7);
        let mut pixels = old.render(vec![], None).unwrap().pixels;
        for i in 0..8 {
            let mut cur = if i < 6 { pic(259, 7) } else { pic(7, 259) };
            cur.pts = i;
            match i {
                1 => cur.y[127] += 1,
                2 => cur.y[259 + 128] += 1,
                3 => cur.u[130 + 63] += 1,
                4 => cur.v[260 + 64] += 1,
                5 => cur.v[519] += 1,
                _ => {}
            }
            let expected = cur.render(vec![], None).unwrap();
            let ptr = pixels.as_ptr();
            let got = cur.render(pixels, Some(&old)).unwrap();
            assert_eq!(got, expected);
            assert_eq!(ptr, got.pixels.as_ptr());
            pixels = got.pixels;
            old = cur;
        }
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn deferred_full_frame_is_the_base_for_the_next_delta() {
        let mut history = History::default();
        for fallback in [false, true] {
            let mut last = None;
            for (i, fill) in [36, 211, 211, 211].into_iter().enumerate() {
                let mut p = Picture::planar(
                    i as i64,
                    256,
                    256,
                    [vec![fill; 65536], vec![142; 16384], vec![112; 16384]],
                );
                if i == 2 {
                    p.v[16383] = 88;
                    p.y[0] = 70;
                }
                let mut reference = p.render(vec![], None).unwrap();
                reference.pts += 42;
                let update = crate::VideoUpdate {
                    pts: reference.pts,
                    data: crate::UpdateData::Yuv(Prepared::from_picture(p, &mut history, true)),
                };
                let mut output = update.compose(last.as_mut(), true).unwrap();
                assert_eq!(output.pts, reference.pts);
                if i < 2 {
                    assert!(matches!(output.data, crate::UpdateData::Yuv(_)));
                }
                if fallback || i >= 2 {
                    assert_eq!(*output.frame().unwrap(), reference);
                }
                last = Some(output);
            }
        }
    }

    #[test]
    fn dense_motion_and_unsampled_changes_both_render_exactly() {
        let mut history = History::default();
        let mut pixels = vec![];
        for (i, fill) in [36, 211, 211, 211].into_iter().enumerate() {
            let mut p = Picture::planar(
                i as i64,
                256,
                256,
                [vec![fill; 65536], vec![142; 16384], vec![112; 16384]],
            );
            if i == 2 {
                p.v[16383] = 88;
                p.y[0] = 70;
            }
            let expected = p.render(vec![], None).unwrap();
            let next = Prepared::from_picture(p, &mut history, true);
            assert_eq!(next.full.is_some(), i < 2);
            let got = next.render(pixels).unwrap();
            assert_eq!(got, expected);
            pixels = got.pixels;
        }
    }

    #[test]
    fn tile_must_compare_all_samples() {
        let pic = || Picture::planar(0, 64, 2, [vec![0; 128], vec![129; 32], vec![255; 32]]);
        let previous = pic();
        let mut current = pic();
        assert_eq!(changes64(&previous, &current, 0, 64, 0), 0);
        for n in 0..192 {
            let flip = |p: &mut Picture| match n {
                0..128 => p.y[n] ^= 1,
                128..160 => p.u[n - 128] ^= 128,
                _ => p.v[n - 160] ^= 255,
            };
            flip(&mut current);
            let expected = if n < 128 { (n % 64) / 16 } else { (n % 32) / 8 };
            assert_eq!(changes64(&previous, &current, 0, 64, 0), 1 << expected);
            flip(&mut current);
        }
    }

    #[cfg(all(feature = "desktop", target_os = "macos"))]
    #[test]
    fn dirty_mask_marks_all_planes_and_resets_after_resize() {
        let (w, h) = (192, 46);
        let mut previous = History::default();
        let mut mask = Vec::new();
        let image = |width: usize| {
            Picture::planar(
                0,
                width,
                h,
                [
                    vec![0; width * h],
                    vec![128; width * h / 4],
                    vec![128; width * h / 4],
                ],
            )
        };
        let first = Prepared::from_picture(image(w), &mut previous, true);
        assert!(first.mark_changes(&mut mask).is_none());
        let mut changed = image(w);
        changed.y[w + 17] = 12;
        changed.u[w / 2 * 11 + 32] = 9;
        changed.v[w * h / 4 - 1] = 54;
        let next = Prepared::from_picture(changed, &mut previous, true);
        assert_eq!(next.mark_changes(&mut mask), Some((w, h)));
        assert_eq!(mask, [1, 1 << 3, 1 << 6]);
        let resized = Prepared::from_picture(image(128), &mut previous, true);
        assert!(resized.mark_changes(&mut mask).is_none());
    }

    #[test]
    fn exact_tiles_recover_after_a_full_picture() {
        let mut old = History::default();
        let mut pixels = Vec::new();
        for n in 0..12 {
            let mut p = Picture::planar(
                n,
                256,
                64,
                [
                    vec![if n == 4 { 220 } else { 40 }; 256 * 64],
                    vec![128; 128 * 32],
                    vec![128; 128 * 32],
                ],
            );
            match n {
                1 => p.y[63] += 5,
                2 => p.u[4095] += 12,
                3 => p.v[32] -= 11,
                7 => p.y[256 * 64 - 1] = 241,
                _ => {}
            }
            let expected = p.render(Vec::new(), None).unwrap();
            let prepared = Prepared::from_picture(p, &mut old, true);
            assert_eq!(prepared.full.is_some(), matches!(n, 0 | 4 | 5));
            let got = prepared.render(pixels).unwrap();
            assert_eq!(got, expected);
            pixels = got.pixels;
        }
    }

    #[test]
    fn small_groups_and_recycled_capacity_survive_dense_frames() {
        let mut history = History::default();
        let mut pixels = vec![];
        for frame in 0..127 {
            let w = if frame < 60 { 192 } else { 320 };
            let mut p = Picture::planar(
                frame,
                w,
                20,
                [vec![0; 20 * w], vec![128; 5 * w], vec![128; 5 * w]],
            );
            if frame % 17 == 0 {
                p.y.fill(241);
            }
            for group in 0..4 {
                if frame & (1 << group) != 0 {
                    p.y[w + group * 16 + 15] = 106;
                    p.v[4 * w + group * 8 + 7] = 22;
                    p.u[group * 8] = 206;
                }
            }
            let expected = p.render(vec![], None).unwrap();
            let update = Prepared::from_picture(p, &mut history, frame != 89);
            if matches!(frame, 0 | 60 | 89 | 90) {
                assert!(update.full.is_some());
            }
            let current = update.render(pixels).unwrap();
            assert_eq!(current, expected);
            pixels = current.pixels;
        }
    }

    #[test]
    fn window_scaling_matches_rgba_and_preserves_margins() {
        let p = Picture::planar(
            0,
            17,
            5,
            [
                (0..85).map(|i| i * 2).collect(),
                vec![65; 27],
                vec![155; 27],
            ],
        );
        let mut rgba = vec![0; 85];
        p.write_rgba(&mut rgba).unwrap();
        for (w, h) in [(1, 1), (3, 2), (17, 5), (21, 16)] {
            let mut out = vec![u32::MAX; (w + 3) * h];
            p.write_xrgb(&mut out, w + 3, w, h).unwrap();
            for y in 0..h {
                for x in 0..w {
                    let offset = ((2 * y + 1) * 5 / (2 * h)) * 17 + (2 * x + 1) * 17 / (2 * w);
                    let [r, g, b, _] = rgba[offset].to_ne_bytes();
                    assert_eq!(out[y * (w + 3) + x], u32::from_be_bytes([0, r, g, b]));
                }
                assert_eq!(out[y * (w + 3) + w], u32::MAX);
            }
        }
        assert!(p.write_xrgb(&mut [0; 3], 2, 2, 2).is_err());
        assert!(p.write_xrgb(&mut [0; 3], usize::MAX, 1, 2).is_err());
    }

    #[test]
    fn full_range_texture_follows_the_reference_matrix() {
        let samples: Vec<u8> = (0..=255).step_by(15).collect();
        for &u in &samples {
            for &v in &samples {
                // Largeur et hauteur impaires, bords compris.
                let (w, h) = (samples.len() - 1, 3);
                let chroma = w.div_ceil(2) * 2;
                let planes = [samples[..w].repeat(h), vec![u; chroma], vec![v; chroma]];
                let mut p = Picture::planar(0, w, h, planes);
                p.full_range = true;
                let mut out = vec![0; w * h];
                p.write_rgba(&mut out).unwrap();
                for (i, pixel) in out.iter().enumerate() {
                    let y = f64::from(samples[i % w]);
                    let (d, e) = (f64::from(u) - 128.0, f64::from(v) - 128.0);
                    let expected = [
                        y + 1.402 * e,
                        y - 0.344_136 * d - 0.714_136 * e,
                        y + 1.772 * d,
                    ];
                    let [r, g, b, a] = pixel.to_ne_bytes();
                    assert_eq!(a, 255);
                    for (got, want) in [r, g, b].into_iter().zip(expected) {
                        let gap = f64::from(got) - want.clamp(0.0, 255.0);
                        assert!(gap.abs() <= 1.0, "{y} {u} {v} {gap}");
                    }
                }
            }
        }
    }

    /// Bits d’un jeu de paramètres, puis NAL avec ses octets d’échappement.
    #[derive(Default)]
    struct Bits(Vec<bool>);

    impl Bits {
        fn u(&mut self, count: u32, value: u32) -> &mut Self {
            self.0.extend((0..count).rev().map(|i| value >> i & 1 == 1));
            self
        }

        fn ue(&mut self, value: u32) -> &mut Self {
            let bits = (value + 1).ilog2();
            self.u(bits, 0).u(bits + 1, value + 1)
        }

        fn nal(&mut self, header: &[u8]) -> Vec<u8> {
            self.u(1, 1);
            while !self.0.len().is_multiple_of(8) {
                self.u(1, 0);
            }
            let mut out = header.to_vec();
            for byte in self.0.chunks(8) {
                let byte = byte.iter().fold(0, |v, &b| v << 1 | u8::from(b));
                if out.ends_with(&[0, 0]) && byte <= 3 {
                    out.push(3);
                }
                out.push(byte);
            }
            out
        }
    }

    fn avc_sps(frames: bool, full: bool) -> Vec<u8> {
        let mut b = Bits::default();
        b.u(8, 66).u(8, 0).u(8, 30);
        b.ue(0).ue(0).ue(2).ue(1).u(1, 0).ue(9).ue(5);
        b.u(1, frames.into());
        if !frames {
            b.u(1, 0);
        }
        // Prédiction directe, pas de recadrage, VUI réduite à l’échelle.
        b.u(1, 1).u(1, 0).u(1, 1);
        b.u(1, 0).u(1, 0).u(1, 1).u(3, 5).u(1, full.into()).u(1, 0);
        b.u(1, 0).u(1, 0).u(1, 0).u(1, 0).u(1, 0).u(1, 0);
        b.nal(&[0x67])
    }

    fn hevc_sps(depth: u32, fields: bool, full: bool) -> Vec<u8> {
        let mut b = Bits::default();
        b.u(4, 0).u(3, 0).u(1, 1);
        b.u(8, 2).u(32, 0x6000_0000).u(4, 0b1001).u(22, 0).u(22, 0);
        b.u(8, 93).ue(0).ue(1).ue(64).ue(64).u(1, 0);
        b.ue(depth - 8)
            .ue(depth - 8)
            .ue(0)
            .u(1, 1)
            .ue(0)
            .ue(0)
            .ue(0);
        b.ue(0).ue(1).ue(0).ue(1).ue(0).ue(0);
        b.u(4, 0).ue(0).u(3, 0).u(1, 1);
        b.u(1, 0).u(1, 0).u(1, 1).u(3, 5).u(1, full.into()).u(1, 0);
        b.u(1, 0).u(1, 0).u(1, fields.into()).u(1, 0);
        b.u(1, 0).u(1, 0).u(1, 0).u(1, 0);
        b.nal(&[0x42, 1])
    }

    #[test]
    fn parameter_sets_choose_the_range_or_refuse_the_video() {
        let access = |hevc, prefixed, nals: &[&[u8]], range: &mut Range| {
            let mut data = Vec::new();
            for nal in nals {
                if prefixed {
                    data.extend((nal.len() as u32).to_be_bytes());
                } else {
                    data.extend([0, 0, 1]);
                }
                data.extend(*nal);
            }
            admit_access(hevc, if prefixed { 4 } else { 0 }, &data, range)
        };
        let error = |r: Result<bool>| r.unwrap_err().to_string();
        let sei = [0x06, 4, 9, 181, 0, 49, b'G', b'A', b'9', b'4', 3, 0, 128];
        for prefixed in [false, true] {
            for hevc in [false, true] {
                let sps = |full| {
                    if hevc {
                        hevc_sps(8, false, full)
                    } else {
                        avc_sps(true, full)
                    }
                };
                let picture: &[u8] = if hevc {
                    &[0x26, 1, 0x80]
                } else {
                    &[0x65, 0x88]
                };
                for full in [false, true] {
                    let mut range = Range::default();
                    let ok = access(hevc, prefixed, &[&sps(full), picture], &mut range);
                    assert!(!ok.unwrap());
                    assert_eq!(range.is_full(), full);
                    // Sans SPS, puis avec le même, l’échelle reste connue.
                    access(hevc, prefixed, &[picture], &mut range).unwrap();
                    access(hevc, prefixed, &[&sps(full), picture], &mut range).unwrap();
                    assert_eq!(range.is_full(), full);
                    // Après l’image, rien n’est lu.
                    access(hevc, prefixed, &[picture, &sps(!full)], &mut range).unwrap();
                    let change = access(hevc, prefixed, &[&sps(!full), picture], &mut range);
                    assert_eq!(error(change), "Échelle vidéo variable");
                }
            }
            let mut range = Range::default();
            let captions = access(false, prefixed, &[&sei, &[0x65, 0x88]], &mut range);
            assert!(captions.unwrap());
            let late = access(false, prefixed, &[&[0x65, 0x88], &sei], &mut range);
            assert!(!late.unwrap());
            let refused =
                |hevc, sps: Vec<u8>| error(access(hevc, prefixed, &[&sps], &mut Range::default()));
            assert_eq!(refused(false, avc_sps(false, false)), "Vidéo entrelacée");
            assert_eq!(refused(true, hevc_sps(8, true, false)), "Vidéo entrelacée");
            access(
                true,
                prefixed,
                &[&hevc_sps(10, false, false)],
                &mut Range::default(),
            )
            .unwrap();
            let deep = refused(true, hevc_sps(12, false, false));
            assert_eq!(deep, "HEVC hors 8 ou 10 bits 4:2:0");
        }
    }

    #[test]
    fn hevc_main10_to_8bit_rounds_and_saturates() {
        use rust_h265::PixelData::{U8, U16};
        assert_eq!(
            plane_8bit(U16(vec![0, 1, 2, 64, 512, 940, 960, 1022, 1023]), 10).unwrap(),
            [0, 0, 1, 16, 128, 235, 240, 255, 255]
        );
        assert!(plane_8bit(U8(vec![1]), 10).is_err());
        assert!(plane_8bit(U16(vec![0]), 12).is_err());
    }

    #[test]
    fn hevc_rasl_first_does_not_queue_pts() {
        let mut first = None;
        assert!(!should_queue_hevc_pts(true, 50, &mut first));
        assert_eq!(first, None);
        assert!(should_queue_hevc_pts(false, 100, &mut first));
        assert_eq!(first, Some(100));
        assert!(!should_queue_hevc_pts(true, 90, &mut first));
        assert!(should_queue_hevc_pts(true, 110, &mut first));
        assert!(should_queue_hevc_pts(false, 80, &mut first));
    }

    #[test]
    fn erreurs() {
        assert!(convert(0, 2, 2, &[16], &[128], &[128]).is_err());
        assert!(Video::new(false, &[0, 1], 1).is_err());
        assert!(Video::new(true, &[0; 10], 1).is_err());
        assert!(take_nal(&mut &[0, 4, 0][..], 2).is_err());
    }
}
