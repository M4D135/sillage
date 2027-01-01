//! H.262 progressif, 4:2:0, images I et P, un accès par appel.
use super::{Bits, Image, Result, Tree, ZIG, idct, tables, tree};
static ADDRESS: Tree = tree(tables::ADDRESS);
static PATTERN: Tree = tree(tables::PATTERN);
static MOTION: Tree = tree(tables::MOTION);
static COEFF: Tree = tree(tables::COEFF);
static DC: [Tree; 2] = [tree(tables::Y_DC), tree(tables::C_DC)];
const INTRA: [i32; 64] = [
    8, 16, 19, 22, 26, 27, 29, 34, 16, 16, 22, 24, 27, 29, 34, 37, 19, 22, 26, 27, 29, 34, 34, 38,
    22, 22, 26, 27, 29, 34, 37, 40, 22, 26, 27, 29, 32, 35, 40, 48, 26, 27, 29, 32, 35, 40, 48, 58,
    26, 27, 29, 34, 38, 46, 56, 69, 27, 29, 35, 38, 46, 56, 69, 83,
];
const SCALE: [i32; 32] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 18, 20, 22, 24, 28, 32, 36, 40, 44, 48, 52, 56, 64,
    72, 80, 88, 96, 104, 112,
];

fn motion(b: &mut Bits, prev: i32, fc: usize) -> Result<i32> {
    if !(1..=9).contains(&fc) {
        return Err("précision du mouvement");
    }
    let code = b.code(&MOTION)?;
    if code == 0 {
        return Ok(prev);
    }
    let f = 1 << (fc - 1);
    let delta = ((code >> 31) | 1) * ((code.abs() - 1) * f + b.take(fc - 1)? as i32 + 1);
    Ok((prev + delta + 16 * f).rem_euclid(32 * f) - 16 * f)
}

fn residual(b: &mut Bits, dc: Option<i32>, scale: i32, matrix: &[i32; 64]) -> Result<[i32; 64]> {
    let mut block = [0; 64];
    block[0] = dc.unwrap_or(0);
    let mut pos = usize::from(dc.is_some());
    let mut sum = block[0];
    loop {
        let code = if pos == 0 && b.peek(1)? == 1 {
            b.take(1)?;
            1
        } else {
            b.code(&COEFF)?
        };
        if code == 0 {
            if pos == 0 {
                return Err("bloc vide");
            }
            break;
        }
        let (run, level) = if code < 0 {
            let r = b.take(6)?;
            let l = (b.take(12)? as i32 + 2048) % 4096 - 2048;
            if l == 0 || l == -2048 {
                return Err("niveau interdit");
            }
            (r as usize, l)
        } else {
            let sign = if b.flag()? { -1 } else { 1 };
            ((code >> 8) as usize, (code & 255) * sign)
        };
        pos += run;
        let &index = ZIG.get(pos).ok_or("bloc MPEG-2 trop long")?;
        let add = if dc.is_some() { 0 } else { (level >> 31) | 1 };
        let value = ((2 * level + add) * scale * matrix[index] / 32).clamp(-2048, 2047);
        block[index] = value;
        sum += value;
        pos += 1;
    }
    block[63] ^= (sum & 1) ^ 1;
    Ok(idct(block))
}

struct Header {
    intra: bool,
    precision: usize,
    nonlinear: bool,
    f_code: [usize; 2],
}
impl Header {
    fn parse(b: &mut Bits, intra: bool) -> Result<Self> {
        let f_code = [b.take(4)? as usize, b.take(4)? as usize];
        b.take(8)?;
        let precision = b.take(2)? as usize;
        if b.take(2)? != 3 {
            return Err("image de champ MPEG-2");
        }
        b.take(1)?;
        if !b.flag()? || b.flag()? {
            return Err("prédiction de champ MPEG-2");
        }
        let nonlinear = b.flag()?;
        if b.take(2)? != 0 {
            return Err("balayage ou code intra non pris en charge");
        }
        b.take(2)?;
        if !b.flag()? {
            return Err("image MPEG-2 entrelacée");
        }
        Ok(Self {
            intra,
            precision,
            nonlinear,
            f_code,
        })
    }
    fn scale(&self, b: &mut Bits) -> Result<i32> {
        let n = b.take(5)? as usize;
        if n == 0 {
            return Err("quantification nulle");
        }
        Ok(if self.nonlinear {
            SCALE[n]
        } else {
            n as i32 * 2
        })
    }
}

#[derive(Default)]
pub struct Mpeg2 {
    width: usize,
    height: usize,
    reference: Option<Image>,
    intra: [[i32; 8]; 8],
    inter: [[i32; 8]; 8],
    progressive: bool,
}

impl Mpeg2 {
    fn sequence(&mut self, b: &mut Bits) -> Result<()> {
        self.width = b.take(12)? as usize;
        self.height = b.take(12)? as usize;
        b.take(8)?;
        b.take(18)?;
        if !b.flag()? {
            return Err("marqueur de séquence absent");
        }
        b.take(11)?;
        for (arr, default) in [(&mut self.intra, INTRA), (&mut self.inter, [16; 64])] {
            let a = arr.as_flattened_mut();
            a.copy_from_slice(&default);
            if b.flag()? {
                for &k in &ZIG {
                    a[k] = b.take(8)? as i32;
                    if a[k] == 0 {
                        return Err("matrice de quantification nulle");
                    }
                }
            }
        }
        self.progressive = false;
        Ok(())
    }
    fn slice(
        &self,
        out: &mut Image,
        h: &Header,
        row: usize,
        b: &mut Bits,
        next: &mut usize,
    ) -> Result<()> {
        let cols = self.width.div_ceil(16);
        let count = cols * self.height.div_ceil(16);
        let mut mb = row * cols;
        if mb >= count || mb < *next {
            return Err("numéro de tranche MPEG-2");
        }
        let mut q = h.scale(b)?;
        while b.flag()? {
            b.take(8)?;
        }
        let neutral = 128 << h.precision;
        let mut dc = [neutral; 3];
        let mut mv = [0; 2];
        while b.left() > 0 && (b.left() > 8 || b.peek(b.left())? != 0) {
            loop {
                let step = b.code(&ADDRESS)? as usize;
                mb += step.min(33);
                if mb > count {
                    return Err("adresse MPEG-2 hors image");
                }
                if step != 34 {
                    break;
                }
            }
            let at = mb - 1;
            if at < *next || (h.intra && at != *next) {
                return Err("macrobloc manquant");
            }
            if at != *next {
                mv = [0; 2];
                dc = [neutral; 3];
                for skipped in *next..at {
                    out.predict(
                        self.reference.as_ref().ok_or("référence absente")?,
                        skipped,
                        mv,
                        0,
                        false,
                    );
                }
            }
            let (intra, forward, pattern, quant) = if h.intra {
                let change = !b.flag()?;
                if change && !b.flag()? {
                    return Err("type de macrobloc intra");
                }
                (true, false, false, change)
            } else if b.flag()? {
                (false, true, true, false)
            } else if b.flag()? {
                (false, false, true, false)
            } else if b.flag()? {
                (false, true, false, false)
            } else if b.flag()? {
                let intra = b.flag()?;
                (intra, !intra, !intra, !intra)
            } else if b.flag()? {
                (false, false, true, true)
            } else if b.flag()? {
                (true, false, false, true)
            } else {
                return Err("type de macrobloc P");
            };
            if quant {
                q = h.scale(b)?;
            }
            if forward {
                for (v, f) in mv.iter_mut().zip(h.f_code) {
                    *v = motion(b, *v, f)?;
                }
            } else {
                mv = [0, 0];
            }
            if !intra {
                dc = [neutral; 3];
                out.predict(
                    self.reference.as_ref().ok_or("prédiction sans référence")?,
                    at,
                    mv,
                    0,
                    false,
                );
            }
            let cbp = if pattern {
                b.code(&PATTERN)?
            } else if intra {
                63
            } else {
                0
            };
            for n in 0_usize..6 {
                if cbp & (32 >> n) == 0 {
                    continue;
                }
                let c = n.saturating_sub(3);
                let initial = if intra {
                    let len = b.code(&DC[usize::from(c != 0)])?;
                    dc[c] += b.diff(len as usize)?;
                    if !(0..(1 << (8 + h.precision))).contains(&dc[c]) {
                        return Err("DC MPEG-2 invalide");
                    }
                    Some(dc[c] << (3 - h.precision))
                } else {
                    None
                };
                let table = if intra { &self.intra } else { &self.inter };
                let pixels = residual(
                    b,
                    initial,
                    q,
                    table.as_flattened().try_into().map_err(|_| "matrice")?,
                )?;
                out.block(at, n, pixels, intra);
            }
            *next = mb;
        }
        Ok(())
    }

    /// Une unité complète, sans préfixe PES. Une erreur invalide la référence.
    #[cfg(not(target_os = "none"))]
    pub fn decode(&mut self, data: &[u8]) -> Result<Image> {
        Ok(self.decode_view(data)?.to_image())
    }

    /// Décode sans copier les plans. La vue emprunte la référence interne.
    pub fn decode_view(&mut self, data: &[u8]) -> Result<super::View<'_>> {
        let result = self.picture(data);
        self.reference = None;
        let image = self.reference.insert(result?);
        let (width, height) = (self.width, self.height);
        Ok(super::View {
            image,
            width,
            height,
        })
    }
    fn picture(&mut self, data: &[u8]) -> Result<Image> {
        let mut next = 0;
        let mut frame = None;
        let mut head = None;
        let mut kind = None;
        let mut prefix = u32::MAX;
        let mut units = data
            .iter()
            .enumerate()
            .filter_map(|(i, &byte)| {
                prefix = (prefix << 8) | u32::from(byte);
                if prefix & 0x00ff_ffff == 1 {
                    Some(i - 2)
                } else {
                    None
                }
            })
            .peekable();
        while let Some(i) = units.next() {
            let end = units.peek().copied().unwrap_or(data.len());
            let unit = data.get(i + 3..end).ok_or("accès MPEG-2 incomplet")?;
            let (&code, payload) = unit.split_first().ok_or("code MPEG-2 incomplet")?;
            let mut b = Bits::new(payload);
            match code {
                0xb3 if kind.is_none() => self.sequence(&mut b)?,
                0x00 => {
                    if kind.is_some() || !self.progressive {
                        return Err("séquence MPEG-2 attendue");
                    }
                    b.take(10)?;
                    kind = Some(match b.take(3)? {
                        1 => true,
                        2 => false,
                        _ => return Err("type de trame MPEG-2 non géré"),
                    });
                    if kind == Some(false)
                        && !self
                            .reference
                            .as_ref()
                            .is_some_and(|p| (p.width, p.height) == (self.width, self.height))
                    {
                        return Err("référence MPEG-2 absente");
                    }
                    // En intra chaque macrobloc doit être entièrement écrit. Le
                    // contrôle de continuité dans slice interdit toute zone omise.
                    if kind == Some(true) {
                        frame = self
                            .reference
                            .take()
                            .filter(|p| (p.width, p.height) == (self.width, self.height));
                    }
                    if frame.is_none() {
                        frame = Some(Image::blank(self.width, self.height)?);
                    }
                }
                0xb5 => match b.take(4)? {
                    1 if kind.is_none() => {
                        b.take(8)?;
                        if !b.flag()? || b.take(2)? != 1 || b.take(4)? != 0 {
                            return Err("séquence MPEG-2 hors 4:2:0 progressif");
                        }
                        self.progressive = true;
                    }
                    8 if head.is_none() => {
                        head = Some(Header::parse(&mut b, kind.ok_or("image MPEG-2 absente")?)?)
                    }
                    2 | 7 => (),
                    _ => return Err("extension MPEG-2 non gérée"),
                },
                1..=0xaf => self.slice(
                    frame.as_mut().ok_or("trame absente")?,
                    head.as_ref().ok_or("extension image absente")?,
                    code as usize - 1,
                    &mut b,
                    &mut next,
                )?,
                0xb2 | 0xb8 | 0xb7 => (),
                _ => return Err("code MPEG-2 non géré"),
            }
        }
        if next != self.width.div_ceil(16) * self.height.div_ceil(16) {
            return Err("trame MPEG-2 incomplète");
        }
        frame.ok_or("image absente")
    }
}
