//! MPEG-4 Visual, profil simple rectangulaire 4:2:0, trames I et P.
use super::{Bits, Image, Result, Tree, ZIG, idct, tree, visual_tables as t};

static MB_I: Tree = tree(t::I_TYPE);
static MB_P: Tree = tree(t::P_TYPE);
static CBPY: Tree = tree(t::CBPY);
static MV: Tree = tree(t::MV);
static AC_INTRA: Tree = tree(t::INTRA);
static AC_INTER: Tree = tree(t::INTER);
const HORIZ: [usize; 64] = [
    0, 1, 2, 3, 8, 9, 16, 17, 10, 11, 4, 5, 6, 7, 15, 14, 13, 12, 19, 18, 24, 25, 32, 33, 26, 27,
    20, 21, 22, 23, 28, 29, 30, 31, 34, 35, 40, 41, 48, 49, 42, 43, 36, 37, 38, 39, 44, 45, 46, 47,
    50, 51, 56, 57, 58, 59, 52, 53, 54, 55, 60, 61, 62, 63,
];
const VERT: [usize; 64] = [
    0, 8, 16, 24, 1, 9, 2, 10, 17, 25, 32, 40, 48, 56, 57, 49, 41, 33, 26, 18, 3, 11, 4, 12, 19,
    27, 34, 42, 50, 58, 35, 43, 51, 59, 20, 28, 5, 13, 6, 14, 21, 29, 36, 44, 52, 60, 37, 45, 53,
    61, 22, 30, 7, 15, 23, 31, 38, 46, 54, 62, 39, 47, 55, 63,
];

fn marker(b: &mut Bits) -> Result<()> {
    if !b.flag()? {
        return Err("marqueur MPEG-4 absent");
    }
    Ok(())
}
fn width(v: usize) -> usize {
    (usize::BITS - v.leading_zeros()).max(1) as usize
}

#[derive(Default)]
struct Layer {
    w: usize,
    h: usize,
    time: usize,
    packets: bool,
}
impl Layer {
    fn read(b: &mut Bits) -> Result<Self> {
        b.take(9)?;
        let version = if b.flag()? {
            let v = b.take(4)?;
            b.take(3)?;
            v
        } else {
            1
        };
        if b.take(4)? == 15 {
            b.take(16)?;
        }
        if b.flag()? {
            if b.take(2)? != 1 {
                return Err("chroma MPEG-4");
            }
            b.take(1)?;
            if b.flag()? {
                return Err("tampon VBV non pris en charge");
            }
        }
        if b.take(2)? != 0 {
            return Err("forme MPEG-4 non rectangulaire");
        }
        marker(b)?;
        let rate = b.take(16)? as usize;
        let time = width(rate.checked_sub(1).ok_or("cadence MPEG-4 nulle")?);
        marker(b)?;
        if b.flag()? {
            b.take(time)?;
        }
        marker(b)?;
        let w = b.take(13)? as usize;
        marker(b)?;
        let h = b.take(13)? as usize;
        marker(b)?;
        if b.flag()?
            || !b.flag()?
            || b.take(if version == 1 { 1 } else { 2 })? != 0
            || b.flag()?
            || b.flag()?
            || (version != 1 && b.flag()?)
            || !b.flag()?
        {
            return Err("profil MPEG-4 Visual non pris en charge");
        }
        let packets = !b.flag()?;
        if b.flag()? || version != 1 || b.flag()? {
            return Err("partition MPEG-4 non prise en charge");
        }
        if (w | h) & 1 != 0 || w == 0 || h == 0 {
            return Err("dimensions Visual impaires ou absentes");
        }
        Ok(Self {
            w,
            h,
            time,
            packets,
        })
    }
}
fn dc_size(b: &mut Bits, chroma: bool) -> Result<usize> {
    if chroma {
        let v = b.take(2)?;
        if v != 0 {
            return Ok(3 - v as usize);
        }
    } else {
        match b.take(2)? {
            3 => return Ok(1),
            2 => return Ok(2),
            1 => return Ok(if b.flag()? { 0 } else { 3 }),
            _ => (),
        }
    }
    for n in (if chroma { 3 } else { 4 })..=12 {
        if b.flag()? {
            return Ok(n);
        }
    }
    Err("longueur DC MPEG-4")
}

fn run_level(b: &mut Bits, intra: bool) -> Result<(bool, usize, i32)> {
    let table = if intra { &AC_INTRA } else { &AC_INTER };
    let mut code = b.code(table)?;
    let mut extension = 0;
    if code < 0 {
        if !b.flag()? {
            extension = 1;
        } else if !b.flag()? {
            extension = 2;
        } else {
            let last = b.flag()?;
            let run = b.take(6)? as usize;
            marker(b)?;
            let level = (b.take(12)? as i32 + 2048) % 4096 - 2048;
            marker(b)?;
            if level == 0 || level == -2048 {
                return Err("niveau MPEG-4 invalide");
            }
            return Ok((last, run, level));
        }
        code = b.code(table)?;
        if code < 0 {
            return Err("double échappement MPEG-4");
        }
    }
    let last = code >> 12;
    let mut run = (code >> 6) & 63;
    let mut level = code & 63;
    if extension != 0 {
        let entries = if intra { t::INTRA } else { t::INTER };
        let same = entries.iter().map(|x| x.1).filter(|v| v >> 12 == last);
        if extension == 1 {
            level += same
                .filter(|v| (v >> 6) & 63 == run)
                .map(|v| v & 63)
                .max()
                .ok_or("niveau hors table")?;
        } else {
            run += 1 + same
                .filter(|v| v & 63 == level)
                .map(|v| (v >> 6) & 63)
                .max()
                .ok_or("run hors table")?;
        }
    }
    if b.flag()? {
        level = -level;
    }
    Ok((last != 0, run as usize, level))
}

#[derive(Clone, Copy)]
struct Border {
    dc: i32,
    q: i32,
    top: [i32; 8],
    left: [i32; 8],
}
impl Default for Border {
    fn default() -> Self {
        Self {
            dc: 1024,
            q: 0,
            top: [0; 8],
            left: [0; 8],
        }
    }
}
fn div(v: i32, q: i32) -> i32 {
    (v + v.signum() * (q / 2)) / q
}
fn dc_scale(q: i32, c: usize) -> i32 {
    match (c, q) {
        (_, 1..=4) => 8,
        (0, 5..=8) => 2 * q,
        (0, 9..=24) => q + 8,
        (0, _) => 2 * q - 16,
        (_, 5..=24) => (q + 13) / 2,
        _ => q - 6,
    }
}
struct BlockState {
    across: usize,
    rows: Vec<Border>,
}
impl BlockState {
    fn new(across: usize) -> Self {
        Self {
            across,
            rows: vec![Border::default(); (across + 2) * 3],
        }
    }
    fn reset(&mut self) {
        self.rows.fill(Border::default());
    }
    fn decode(
        &mut self,
        b: &mut Bits,
        place: (usize, usize),
        mode: &Mode,
        c: usize,
        has_coeff: bool,
    ) -> Result<[i32; 64]> {
        let (x, y) = place;
        let at = |x: usize, y: usize| (y % 3) * (self.across + 2) + x;
        let pos = at(x + 1, y + 1);
        let mut coeff = [0_i32; 64];
        let q = mode.q;
        let mut index = 0;
        let scale = dc_scale(q, c);
        let mut order = &ZIG;
        let mut pred = Border::default();
        let mut up = false;
        if mode.intra {
            let a = self.rows[at(x, y + 1)];
            let d = self.rows[at(x, y)];
            let t = self.rows[at(x + 1, y)];
            up = (a.dc - d.dc).abs() < (d.dc - t.dc).abs();
            pred = if up { t } else { a };
            if mode.separate {
                let n = dc_size(b, c != 0)?;
                coeff[0] = b.diff(n)?;
                if n > 8 {
                    marker(b)?;
                }
                index = 1;
            }
            if mode.ac {
                order = if up { &HORIZ } else { &VERT };
            }
        }
        if has_coeff {
            loop {
                let (last, run, value) = run_level(b, mode.intra)?;
                index += run;
                coeff[*order.get(index).ok_or("bloc MPEG-4 trop long")?] = value;
                if last {
                    break;
                }
                index += 1;
            }
        }
        if mode.intra {
            coeff[0] = (coeff[0] + div(pred.dc, scale)).clamp(0, 2047) * scale;
            coeff[0] = coeff[0].clamp(0, 2047);
            if mode.ac && pred.q != 0 {
                for n in 1..8 {
                    let i = if up { n } else { n * 8 };
                    let ac = if up { pred.top[n] } else { pred.left[n] };
                    coeff[i] = (coeff[i] + div(ac * pred.q, q)).clamp(-2048, 2047);
                }
            }
            self.rows[pos] = Border {
                dc: coeff[0],
                q,
                top: std::array::from_fn(|i| coeff[i]),
                left: std::array::from_fn(|i| coeff[8 * i]),
            };
        } else {
            self.rows[pos] = Border::default();
        }
        for v in &mut coeff[usize::from(mode.intra)..] {
            if *v != 0 {
                *v = ((*v * 2 + v.signum()) * q - v.signum() * ((q + 1) & 1)).clamp(-2048, 2047);
            }
        }
        Ok(idct(coeff))
    }
}
struct Mode {
    q: i32,
    intra: bool,
    ac: bool,
    separate: bool,
}
fn median(a: i32, b: i32, c: i32) -> i32 {
    a.min(b).max(a.max(b).min(c))
}
fn mv_part(b: &mut Bits, prev: i32, fc: usize) -> Result<i32> {
    let delta = b.code(&MV)?;
    if delta == 0 {
        return Ok(prev);
    }
    let f = 1 << (fc - 1);
    let diff = (delta.abs() - 1) * f + b.take(fc - 1)? as i32 + 1;
    Ok((prev + delta.signum() * diff + 32 * f).rem_euclid(64 * f) - 32 * f)
}

#[derive(Default)]
pub struct Visual {
    layer: Layer,
    reference: Option<Image>,
}
impl Visual {
    pub fn decode(&mut self, data: &[u8]) -> Result<Image> {
        Ok(self.decode_view(data)?.to_image())
    }

    /// Décode sans copier les plans. La vue emprunte la référence interne.
    pub fn decode_view(&mut self, data: &[u8]) -> Result<super::View<'_>> {
        let result = self.picture(data);
        self.reference = None;
        let image = self.reference.insert(result?);
        let (width, height) = (self.layer.w, self.layer.h);
        Ok(super::View {
            image,
            width,
            height,
        })
    }
    fn picture(&mut self, data: &[u8]) -> Result<Image> {
        let mut starts = data
            .windows(3)
            .enumerate()
            .filter(|(_, s)| *s == [0, 0, 1])
            .map(|(i, _)| i)
            .peekable();
        let mut image = None;
        while let Some(i) = starts.next() {
            let end = starts.peek().copied().unwrap_or(data.len());
            let unit = data.get(i + 3..end).ok_or("code Visual tronqué")?;
            let (&code, payload) = unit.split_first().ok_or("code Visual vide")?;
            let mut b = Bits::new(payload);
            match code {
                0x20..=0x2f if image.is_none() => {
                    let layer = Layer::read(&mut b)?;
                    if (layer.w, layer.h) != (self.layer.w, self.layer.h) {
                        self.reference = None;
                    }
                    self.layer = layer;
                }
                0xb6 if image.is_none() => image = Some(self.vop(&mut b)?),
                0..=0x1f | 0xb0..=0xb3 | 0xb5 => (),
                _ => return Err("code Visual non pris en charge"),
            }
        }
        image.ok_or("VOP absent")
    }
    fn vop(&mut self, b: &mut Bits) -> Result<Image> {
        let l = &self.layer;
        let size = (l.w.next_multiple_of(16), l.h.next_multiple_of(16));
        let is_p = match b.take(2)? {
            0 => false,
            1 => true,
            _ => return Err("VOP B ou S non prise en charge"),
        };
        if is_p
            && !self
                .reference
                .as_ref()
                .is_some_and(|p| (p.width, p.height) == size)
        {
            return Err("référence Visual absente");
        }
        while b.flag()? {}
        marker(b)?;
        b.take(l.time)?;
        marker(b)?;
        if !b.flag()? {
            return self.reference.take().ok_or("VOP vide sans référence");
        }
        let rounding = i32::from(is_p && b.flag()?);
        let limit = [32, 13, 15, 17, 19, 21, 23, 0][b.take(3)? as usize];
        let mut q = b.take(5)? as i32;
        let fc = if is_p { b.take(3)? as usize } else { 1 };
        if q == 0 || fc == 0 {
            return Err("paramètres VOP invalides");
        }
        let mut out = match self.reference.as_ref() {
            Some(prev) if !is_p && (prev.width, prev.height) == size => {
                self.reference.take().ok_or("référence absente")?
            }
            _ => Image::blank(size.0, size.1)?,
        };
        let cols = l.w.div_ceil(16);
        let total = cols * l.h.div_ceil(16);
        let mut borders = [
            BlockState::new(cols * 2),
            BlockState::new(cols),
            BlockState::new(cols),
        ];
        let mut moves = vec![[0_i32; 2]; cols * 2];
        let mut first = 0;
        for mb in 0..total {
            let x = mb % cols;
            let y = mb / cols;
            if l.packets && mb > 0 {
                let pad = 8 - b.pos % 8;
                if b.peek(pad)? == (1 << (pad - 1)) - 1 && b.left() >= pad + 16 + fc {
                    let save = b.pos;
                    b.take(pad)?;
                    if b.peek(16 + fc)? == 1 {
                        b.take(16 + fc)?;
                        if b.take(width(total - 1))? as usize != mb {
                            return Err("numéro de paquet Visual");
                        }
                        q = b.take(5)? as i32;
                        if q == 0 || b.flag()? {
                            return Err("extension de paquet Visual");
                        }
                        first = mb;
                        for plane in &mut borders {
                            plane.reset();
                        }
                        moves.fill([0, 0]);
                    } else {
                        b.pos = save;
                    }
                }
            }
            let mut skip = false;
            let typ = loop {
                if is_p && b.flag()? {
                    skip = true;
                    break 0;
                }
                let t = b.code(if is_p { &MB_P } else { &MB_I })?;
                if t >= 0 {
                    break t;
                }
            };
            let kind = typ / 4;
            if kind == 2 || kind == 5 {
                return Err("quatre vecteurs Visual non gérés");
            }
            let intra = kind >= 3;
            let ac = intra && b.flag()?;
            let cbp = if skip {
                0
            } else {
                let luma = b.code(&CBPY)? ^ if intra { 0 } else { 15 };
                (luma << 2) | (typ & 3)
            };
            let separate = q < limit;
            if kind == 1 || kind == 4 {
                q = (q + [-1, -2, 1, 2][b.take(2)? as usize]).clamp(1, 31);
            }
            let mut mv = [0; 2];
            if !intra {
                if !skip {
                    for j in 0..2 {
                        let a = if x == 0 {
                            0
                        } else {
                            moves[(mb - 1) % (2 * cols)][j]
                        };
                        let top = moves[(mb + cols) % (2 * cols)][j];
                        let right = if x + 1 == cols {
                            0
                        } else {
                            moves[(mb + cols + 1) % (2 * cols)][j]
                        };
                        let prediction = if mb < first + cols {
                            a
                        } else {
                            median(a, top, right)
                        };
                        mv[j] = mv_part(b, prediction, fc)?;
                    }
                }
                out.predict(
                    self.reference.as_ref().ok_or("référence Visual absente")?,
                    mb,
                    mv,
                    rounding,
                    true,
                );
            }
            moves[mb % (2 * cols)] = mv;
            let mode = Mode {
                intra,
                q,
                separate,
                ac,
            };
            for n in 0_usize..6 {
                let c = n.saturating_sub(3);
                let place = if c == 0 {
                    (x * 2 + n % 2, y * 2 + n / 2)
                } else {
                    (x, y)
                };
                let coded = cbp & (32 >> n) != 0;
                let values = borders[c].decode(b, place, &mode, c, coded)?;
                if intra || coded {
                    out.block(mb, n, values, intra);
                }
            }
        }
        Ok(out)
    }
}
