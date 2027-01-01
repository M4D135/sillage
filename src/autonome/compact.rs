//! MPEG-2 progressif sans allocation dynamique et sans flottants.
use super::Mpeg2;
use core::mem::MaybeUninit;

// En 4:2:0, les deux plans de chrominance occupent chacun un quart du plan Y.
#[derive(Clone, Debug)]
pub(super) struct Planes([u8; 4608]);
impl Planes {
    pub(super) fn blank() -> Self {
        Self([0; 4608])
    }
    fn band(n: usize) -> core::ops::Range<usize> {
        [0..3072, 3072..3840, 3840..4608][n].clone()
    }
}
impl core::ops::Index<usize> for Planes {
    type Output = [u8];
    fn index(&self, n: usize) -> &[u8] {
        &self.0[Self::band(n)]
    }
}
impl core::ops::IndexMut<usize> for Planes {
    fn index_mut(&mut self, n: usize) -> &mut [u8] {
        &mut self.0[Self::band(n)]
    }
}

// Cosinus de la transformée séparable en Q13. Les coefficients MPEG-2
// sont limités à [-2048,2047]. Une seule accumulation tient sur 32 bits.
pub(super) fn idct(b: [i32; 64]) -> [i32; 64] {
    if b[1..].iter().all(|&x| x == 0) {
        return [(b[0] + 4) >> 3; 64];
    }
    // Les termes pairs de la demi-matrice sont symétriques, les impairs
    // antisymétriques. Chaque produit sert donc deux fois. Une ligne
    // intermédiaire est bornée à 21641 après décalage, même à pleine échelle.
    let mut stage = [[0_i16; 8]; 8];
    let mut out = [0; 64];
    for y in 0..8 {
        let row = core::array::from_fn(|k| b[8 * y + k] as i16);
        let (even, odd) = half(row);
        for x in 0..4 {
            stage[x][y] = ((even[x] + odd[x] + 1024) >> 11) as i16;
            stage[7 - x][y] = ((even[x] - odd[x] + 1024) >> 11) as i16;
        }
    }
    for x in 0..8 {
        let (even, odd) = half(stage[x]);
        for y in 0..4 {
            out[8 * y + x] = (even[y] + odd[y] + 16384) >> 15;
            out[8 * (7 - y) + x] = (even[y] - odd[y] + 16384) >> 15;
        }
    }
    out
}
fn half(row: [i16; 8]) -> ([i32; 4], [i32; 4]) {
    let [a, b, c, d, e, f, g, h] = row.map(i32::from);
    let s0 = (a + e) * 2896;
    let s1 = (a - e) * 2896;
    let s2 = c * 3784 + g * 1567;
    let s3 = c * 1567 - g * 3784;
    let even = [s0 + s2, s1 + s3, s1 - s3, s0 - s2];
    let odd = if b | d | f | h == 0 {
        [0; 4]
    } else {
        [
            4017 * b + 3406 * d + 2276 * f + 799 * h,
            3406 * b - 799 * d - 4017 * f - 2276 * h,
            2276 * b - 4017 * d + 799 * f + 3406 * h,
            799 * b - 2276 * d + 3406 * f - 4017 * h,
        ]
    };
    (even, odd)
}
const PLANE: usize = 40 * 48;
#[derive(Default)]
pub struct Session {
    decoder: Mpeg2,
    offset: usize,
}

/// Appelée avant la première image. Le chargeur réserve 6 Kio alignés.
pub extern "C" fn vibe_init(slot: &mut MaybeUninit<Session>) {
    const {
        assert!(core::mem::size_of::<Session>() <= 6 * 1024);
    }
    slot.write(Session::default());
}
fn next(data: &[u8]) -> usize {
    let mut found = false;
    for (i, u) in data.windows(4).enumerate() {
        if matches!(u32::from_be_bytes([u[0], u[1], u[2], u[3]]), 0x100 | 0x1b3) {
            if found {
                return i;
            }
            found = u[3] == 0;
        }
    }
    data.len()
}

/// L'en-tête donne la longueur du flux élémentaire en octets, en grand-boutiste.
/// Le flux est lu tel quel. Les quatre plans sont ceux de la sortie Amiga.
pub extern "C" fn vibe_step(
    state: &mut Session,
    input: &[u8; 8192],
    display: &mut [u8; 4 * PLANE],
) -> i32 {
    let len = u32::from_be_bytes([input[0], input[1], input[2], input[3]]) as usize;
    if len == 0 || len > input.len() - 4 || state.offset > len {
        return -1;
    }
    if state.offset == len {
        state.offset = 0;
    }
    let data = &input[4 + state.offset..4 + len];
    let end = next(data);
    let Ok(frame) = state.decoder.decode_view(&data[..end]) else {
        return -2;
    };
    if (frame.width(), frame.height()) != (64, 48) {
        return -3;
    }
    let p = &frame.image.planes;
    let (y, u, v) = (&p[0], &p[1], &p[2]);
    for row in 0..48 {
        for pair in 0..32 {
            let i = row * 32 + pair;
            let cb = i32::from(u[(row / 2) * 32 + pair]) - 128;
            let cr = i32::from(v[(row / 2) * 32 + pair]) - 128;
            let red = 409 * cr + 128;
            let green = 128 - 100 * cb - 208 * cr;
            let blue = 516 * cb + 128;
            let mut planes = 0u32;
            for j in 0..2 {
                let base = 298 * (i32::from(y[2 * i + j]) - 16);
                let r = (base + red) >> 8;
                let g = (base + green) >> 8;
                let b = (base + blue) >> 8;
                let peak = r.max(g).max(b);
                let threshold = (peak / 2).max(56);
                let code = (u32::from(r > threshold) << 24)
                    | (u32::from(g > threshold) << 16)
                    | (u32::from(b > threshold) << 8)
                    | u32::from(peak > 170);
                planes = (planes << 4) | ((code << 4) - code);
            }
            let planes = planes.to_be_bytes();
            for c in 0..4 {
                display[PLANE * c + row * 40 + 4 + pair] = planes[c];
            }
        }
    }
    state.offset += end;
    state.offset as i32
}
