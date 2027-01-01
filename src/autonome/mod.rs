//! Décodage vidéo en Rust sûr, sans dépendance de production.
//! Les API reçoivent des flux élémentaires. Les dates restent à l'appelant.
#![forbid(unsafe_code)]
#![cfg_attr(target_os = "none", no_std)]
#[cfg(not(target_os = "none"))]
mod avi;
#[cfg(target_os = "none")]
pub mod compact;
#[cfg(not(target_os = "none"))]
pub use avi::Avi;
mod mpeg2;
mod tables;
#[cfg(not(target_os = "none"))]
mod visual;
#[cfg(not(target_os = "none"))]
mod visual_tables;
pub use mpeg2::Mpeg2;
#[cfg(not(target_os = "none"))]
pub use visual::Visual;

type Result<T> = core::result::Result<T, &'static str>;

/// Plans Y, Cb, Cr en 4:2:0 sur 8 bits, sans bourrage de fin de ligne.
#[derive(Clone, Debug)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    #[cfg(not(target_os = "none"))]
    pub planes: [Vec<u8>; 3],
    #[cfg(target_os = "none")]
    planes: compact::Planes,
}

/// Image empruntée jusqu'au prochain appel au décodeur. Les lignes visibles
/// excluent le bourrage des macroblocs de la référence MPEG-4.
pub struct View<'a> {
    image: &'a Image,
    width: usize,
    height: usize,
}

impl<'a> View<'a> {
    pub fn width(&self) -> usize {
        self.width
    }
    pub fn height(&self) -> usize {
        self.height
    }

    /// Plans Y, Cb et Cr dans cet ordre. Chaque itérateur exclut les marges.
    pub fn rows(&self) -> [impl ExactSizeIterator<Item = &'a [u8]> + Clone; 3] {
        core::array::from_fn(|c| {
            let div = if c == 0 { 1 } else { 2 };
            let w = self.width / div;
            self.image.planes[c]
                .chunks_exact(self.image.width / div)
                .take(self.height / div)
                .map(move |line| &line[..w])
        })
    }

    /// Détache uniquement les pixels visibles pour un usage asynchrone.
    #[cfg(not(target_os = "none"))]
    pub fn to_image(&self) -> Image {
        let planes = core::array::from_fn(|c| {
            let div = if c == 0 { 1 } else { 2 };
            let (w, h, step) = (self.width / div, self.height / div, self.image.width / div);
            let src = &self.image.planes[c];
            if w == step {
                return src[..w * h].to_vec();
            }
            let mut out = Vec::with_capacity(w * h);
            for row in src.chunks_exact(step).take(h) {
                out.extend_from_slice(&row[..w]);
            }
            out
        });
        Image {
            width: self.width,
            height: self.height,
            planes,
        }
    }
}

impl Image {
    fn blank(width: usize, height: usize) -> Result<Self> {
        if width == 0 || height == 0 || width > 4096 || height > 2304 || (width | height) & 1 != 0 {
            return Err("dimensions vidéo hors limites");
        }
        #[cfg(target_os = "none")]
        if width > 64 || height > 48 {
            return Err("image hors du profil mémoire");
        }
        #[cfg(not(target_os = "none"))]
        let count = width * height;
        Ok(Self {
            width,
            height,
            #[cfg(target_os = "none")]
            planes: compact::Planes::blank(),
            #[cfg(not(target_os = "none"))]
            planes: [vec![0; count], vec![0; count / 4], vec![0; count / 4]],
        })
    }

    fn predict(&mut self, reference: &Self, mb: usize, mv: [i32; 2], round: i32, visual: bool) {
        let cols = self.width.div_ceil(16);
        for c in 0..3 {
            let div = if c == 0 { 1 } else { 2 };
            let w = self.width / div;
            let h = self.height / div;
            let size = 16 / div;
            let (left, top) = ((mb % cols) * size, (mb / cols) * size);
            // En MPEG-4 Visual le déplacement chroma demi-pixel est impair
            // si le mouvement de luminance n'est pas un nombre entier de pixels.
            let [dx, dy] = mv.map(|v| {
                if visual && div == 2 {
                    (v >> 1) | (v & 1)
                } else {
                    v / div as i32
                }
            });
            let dst = &mut self.planes[c];
            let src = &reference.planes[c];
            let end = (left + size).min(w);
            let column = |x: i32| x.clamp(0, w as i32 - 1) as usize;
            let row = |y: i32| y.clamp(0, h as i32 - 1) as usize * w;
            for y in top..(top + size).min(h) {
                let r = row(y as i32 + (dy >> 1));
                let b = row(y as i32 + (dy >> 1) + 1);
                let start = left as i32 + (dx >> 1);
                if (dx | dy) & 1 == 0 && start >= 0 && start as usize + (end - left) <= w {
                    let i = r + start as usize;
                    dst[y * w + left..y * w + end].copy_from_slice(&src[i..i + end - left]);
                    continue;
                }
                for x in left..end {
                    let i = x as i32 + (dx >> 1);
                    let l = column(i);
                    let a = i32::from(src[r + l]);
                    let v = match (dx & 1, dy & 1) {
                        (0, 0) => a,
                        (1, 0) => (a + i32::from(src[r + column(i + 1)]) + 1 - round) >> 1,
                        (0, 1) => (a + i32::from(src[b + l]) + 1 - round) >> 1,
                        _ => {
                            let right = column(i + 1);
                            (a + i32::from(src[r + right])
                                + i32::from(src[b + l])
                                + i32::from(src[b + right])
                                + 2
                                - round)
                                >> 2
                        }
                    };
                    dst[y * w + x] = v as u8;
                }
            }
        }
    }

    fn block(&mut self, mb: usize, n: usize, values: [i32; 64], intra: bool) {
        let cols = self.width.div_ceil(16);
        let c = n.saturating_sub(3);
        let size = if c == 0 { 16 } else { 8 };
        let w = self.width * size / 16;
        let h = self.height * size / 16;
        let x = (mb % cols) * size + if c == 0 { n % 2 * 8 } else { 0 };
        let y = (mb / cols) * size + if c == 0 { n / 2 * 8 } else { 0 };
        if y >= h || x >= w {
            return;
        }
        let pixels = &mut self.planes[c];
        for j in 0..(h - y).min(8) {
            for i in 0..(w - x).min(8) {
                let p = &mut pixels[(y + j) * w + x + i];
                let base = if intra { 0 } else { i32::from(*p) };
                *p = (base + values[j * 8 + i]).clamp(0, 255) as u8;
            }
        }
    }
}

/// Lecture MSB. Les champs sont toujours limités à 24 bits par appel.
struct Bits<'a> {
    buf: &'a [u8],
    pos: usize,
}
impl<'a> Bits<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    fn left(&self) -> usize {
        self.buf.len().saturating_mul(8) - self.pos
    }
    fn peek(&self, n: usize) -> Result<u32> {
        if n > 24 || n > self.left() {
            return Err("flux vidéo tronqué");
        }
        if n == 0 {
            return Ok(0);
        }
        let b = &self.buf[self.pos / 8..];
        let word = if let Some(part) = b.first_chunk::<4>() {
            *part
        } else {
            let mut temp = [0; 4];
            temp[..b.len()].copy_from_slice(b);
            temp
        };
        Ok((u32::from_be_bytes(word) << (self.pos % 8)) >> (32 - n))
    }
    fn take(&mut self, n: usize) -> Result<u32> {
        let v = self.peek(n)?;
        self.pos += n;
        Ok(v)
    }
    fn flag(&mut self) -> Result<bool> {
        Ok(self.take(1)? != 0)
    }
    fn code(&mut self, tree: &Tree) -> Result<i32> {
        let mut i = 0;
        let n = self.left().min(16);
        let bits = self.peek(n)?;
        for len in 1..=n {
            let next = tree[i][((bits >> (n - len)) & 1) as usize];
            if next == 0 {
                return Err("mot de longueur variable invalide");
            }
            if next < 0 {
                self.pos += len;
                return Ok(-next - 32768);
            }
            i = next as usize;
        }
        Err("code trop long")
    }
    fn diff(&mut self, n: usize) -> Result<i32> {
        if n == 0 {
            return Ok(0);
        }
        let bits = self.take(n)? as i32;
        Ok(if bits < 1 << (n - 1) {
            bits + 1 - (1 << n)
        } else {
            bits
        })
    }
}
type Tree = [[i32; 2]; 160];
const fn tree(codes: &[(u32, i32)]) -> Tree {
    let mut t = [[0; 2]; 160];
    let mut next = 1;
    let mut k = 0;
    while k < codes.len() {
        let (word, value) = codes[k];
        let mut bit = 31 - word.leading_zeros();
        let mut at = 0;
        while bit > 0 {
            bit -= 1;
            let slot = ((word >> bit) & 1) as usize;
            if bit == 0 {
                assert!(t[at][slot] == 0);
                t[at][slot] = -32768 - value;
            } else {
                if t[at][slot] == 0 {
                    t[at][slot] = next;
                    next += 1;
                }
                at = t[at][slot] as usize;
            }
        }
        k += 1;
    }
    t
}

const ZIG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

// Transformée séparable. Les facteurs cosinus sont calculés une seule fois.
#[cfg(not(target_os = "none"))]
fn idct(block: [i32; 64]) -> [i32; 64] {
    use std::sync::OnceLock;
    static BASIS: OnceLock<[[f32; 8]; 8]> = OnceLock::new();
    if block[1..].iter().all(|&x| x == 0) {
        return [((block[0] + 4) >> 3); 64];
    }
    let basis = BASIS.get_or_init(|| {
        core::array::from_fn(|k| {
            core::array::from_fn(|x| {
                if k == 0 {
                    0.5 * std::f32::consts::FRAC_1_SQRT_2
                } else {
                    0.5 * (std::f32::consts::PI / 16.0 * ((2 * x + 1) * k) as f32).cos()
                }
            })
        })
    });
    let mut temp = [[0.0; 8]; 8];
    let mut out = [[0.0; 8]; 8];
    for y in 0..8 {
        for k in 0..8 {
            let v = block[8 * y + k];
            if v != 0 {
                for x in 0..8 {
                    temp[y][x] += v as f32 * basis[k][x];
                }
            }
        }
    }
    for k in 0..8 {
        if block[k * 8..k * 8 + 8].iter().all(|&x| x == 0) {
            continue;
        }
        for (y, r) in out.iter_mut().enumerate() {
            for (p, &v) in r.iter_mut().zip(&temp[k]) {
                *p += basis[k][y] * v;
            }
        }
    }
    core::array::from_fn(|i| (out[i / 8][i % 8] + 0.5).floor() as i32)
}

#[cfg(target_os = "none")]
use compact::idct;
