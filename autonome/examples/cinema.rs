//! Cartouche MMC3 pour les 200 images du banc. Vidéo muette, 176 × 96.
#![forbid(unsafe_code)]
use std::{env, fs};
const W: usize = 176;
const H: usize = 96;
const N: usize = W * H / 64;
const FRAMES: usize = 200;
const GROUP: usize = 20;
const SHARED: usize = 160;
const FIXED: usize = 512 * 1024 - 8192;

// Trois masques de seuil codent quatre intensités. La somme des différences
// de bits mesure la distance L1 entre deux tuiles, sans dépendance SIMD.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Tile([u64; 3]);
impl Tile {
    fn pixel(self, i: usize) -> u8 {
        self.0.iter().map(|v| ((v >> i) & 1) as u8).sum()
    }
    fn add(&mut self, i: usize, x: u8) {
        for mask in &mut self.0[..x as usize] {
            *mask |= 1 << i;
        }
    }
    fn cost(self, b: Self) -> u32 {
        (self.0[0] ^ b.0[0]).count_ones()
            + (self.0[1] ^ b.0[1]).count_ones()
            + (self.0[2] ^ b.0[2]).count_ones()
    }
    fn store(self, buf: &mut [u8], i: usize) {
        let dst = &mut buf[i * 16..][..16];
        for y in 0..8 {
            for x in 0..8 {
                let l = self.pixel(y * 8 + x);
                dst[y] |= (l & 1) << (7 - x);
                dst[8 + y] |= (l >> 1) << (7 - x);
            }
        }
    }
}

fn tiles(shot: &[u8]) -> Vec<Tile> {
    // Un réglage de contraste par plan évite le pompage d'une image à l'autre.
    let mut hist = [0usize; 256];
    for &p in shot {
        hist[p as usize] += 1;
    }
    let quantile = |percent: usize| {
        let mut count = 0;
        hist.iter()
            .position(|v| {
                count += v;
                count * 100 >= percent * shot.len()
            })
            .unwrap() as i32
    };
    let lo = quantile(1);
    let span = (quantile(99) - lo).max(1);
    // Mélanger l'échelle linéaire et le rang réduit l'écrasement des tons
    // sombres sans déplacer les seuils entre deux images du même plan.
    let mut level = [0i32; 256];
    let mut below = 0;
    for (v, &n) in hist.iter().enumerate() {
        let rank = ((2 * below + n) * 24 / shot.len()) as i32;
        let linear = ((v as i32 - lo) * 48 / span).clamp(0, 48);
        level[v] = (rank + linear * 2 + 1) / 3;
        below += n;
    }
    let mut out = vec![Tile::default(); shot.len() / 64];
    for (i, &v) in shot.iter().enumerate() {
        let x = i % W;
        let y = i / W;
        let d = [-3, 1, 3, -1][2 * (y & 1) + (x & 1)];
        let l = level[v as usize];
        let high = if x >= 2 && x + 2 < W && y % H >= 2 && y % H + 2 < H {
            let surrounding = [i - 2, i + 2, i - W * 2, i + W * 2]
                .map(|j| level[shot[j] as usize])
                .iter()
                .sum::<i32>();
            (4 * l - surrounding) / 8
        } else {
            0
        };
        let val = (l + high + 8 + d).clamp(0, 63) / 16;
        out[(y / 8) * (W / 8) + x / 8].add((y % 8) * 8 + x % 8, val as u8);
    }
    out
}

fn nearest(v: Tile, table: &[Tile]) -> (u32, usize) {
    let mut best = (u32::MAX, 0);
    for (i, &b) in table.iter().enumerate() {
        let cost = v.cost(b);
        if cost < best.0 {
            best = (cost, i);
            if cost == 0 {
                break;
            }
        }
    }
    best
}

// Une table commune à vingt images puis les 64 motifs les plus utiles
// à chaque image. L'ordre des égalités rend le résultat reproductible.
fn dictionary(tiles: &[Tile]) -> Vec<Tile> {
    let mut table = vec![Tile::default()];
    let mut costs = vec![u32::MAX; tiles.len()];
    while table.len() < SHARED {
        let last = *table.last().unwrap();
        let mut farthest = (0, 0);
        for (i, (&v, c)) in tiles.iter().zip(&mut costs).enumerate() {
            *c = (*c).min(v.cost(last));
            if *c > farthest.0 {
                farthest = (*c, i);
            }
        }
        if farthest.0 == 0 {
            break;
        }
        table.push(tiles[farthest.1]);
    }
    for _ in 0..4 {
        let mut counts = vec![[[0u16; 4]; 64]; table.len()];
        for &v in tiles {
            let (_, n) = nearest(v, &table);
            for (i, freq) in counts[n].iter_mut().enumerate() {
                freq[v.pixel(i) as usize] += 1;
            }
        }
        for (tile, hist) in table.iter_mut().zip(counts) {
            if hist[0] == [0; 4] {
                continue;
            }
            let mut next = Tile::default();
            for (i, f) in hist.iter().enumerate() {
                let mut n = f.iter().sum::<u16>().div_ceil(2);
                for (j, &p) in f.iter().enumerate() {
                    if n <= p {
                        next.add(i, j as u8);
                        break;
                    }
                    n -= p;
                }
            }
            *tile = next;
        }
    }
    table
}

fn indices(frame: &[Tile], common: &[Tile], page: &mut [u8]) -> [u8; N] {
    let mut ids = [0; N];
    let mut cost = [0; N];
    for (i, &t) in frame.iter().enumerate() {
        let (e, j) = nearest(t, common);
        ids[i] = (64 + j) as u8;
        cost[i] = e;
    }
    for j in 0..64 {
        let i = (0..N).max_by_key(|&i| cost[i]).unwrap();
        if cost[i] == 0 {
            break;
        }
        let tile = frame[i];
        tile.store(page, j);
        for (k, &t) in frame.iter().enumerate() {
            let e = t.cost(tile);
            if e < cost[k] {
                cost[k] = e;
                ids[k] = j as u8;
            }
        }
    }
    ids
}

const FONT: &[u8] = b" ABCEFGHINOPRSTUVW25";
fn glyph(b: u8) -> u8 {
    224 + FONT.iter().position(|&x| x == b).unwrap() as u8
}
fn text_tiles(page: &mut [u8]) {
    let chars = [
        [0; 7],
        [14, 17, 17, 31, 17, 17, 17],
        [30, 17, 17, 30, 17, 17, 30],
        [14, 17, 16, 16, 16, 17, 14],
        [31, 16, 16, 30, 16, 16, 31],
        [31, 16, 16, 30, 16, 16, 16],
        [14, 17, 16, 23, 17, 17, 15],
        [17, 17, 17, 31, 17, 17, 17],
        [14, 4, 4, 4, 4, 4, 14],
        [17, 25, 25, 21, 19, 19, 17],
        [14, 17, 17, 17, 17, 17, 14],
        [30, 17, 17, 30, 16, 16, 16],
        [30, 17, 17, 30, 20, 18, 17],
        [15, 16, 16, 14, 1, 1, 30],
        [31, 4, 4, 4, 4, 4, 4],
        [17, 17, 17, 17, 17, 17, 14],
        [17, 17, 17, 17, 17, 10, 4],
        [17, 17, 17, 21, 21, 21, 10],
        [14, 17, 1, 2, 4, 8, 31],
        [31, 16, 16, 30, 1, 17, 14],
    ];
    for (i, rows) in chars.iter().enumerate() {
        let mut t = Tile::default();
        for (y, r) in rows.iter().enumerate() {
            for x in 0..5 {
                if r & (16 >> x) != 0 {
                    t.add(y * 8 + x + 1, 3);
                }
            }
        }
        t.store(page, 160 + i);
    }
    for n in 0..6 {
        let mut t = Tile::default();
        for y in 0usize..8 {
            for x in 0..8 {
                let v = match n {
                    0 if y == 3 || y == 4 => 1,
                    1 if y == 3 || y == 4 => 2,
                    2 if x > 0 && x < 8 - 2 * y.abs_diff(3) => 2,
                    3 if (x == 1 || x == 2 || x == 5 || x == 6) && y < 7 => 2,
                    4 if (1..=6).contains(&x) && (2..=5).contains(&y) => 1,
                    5 if (1..=6).contains(&x) && (2..=5).contains(&y) => 2,
                    _ => 0,
                };
                t.add(y * 8 + x, v);
            }
        }
        t.store(page, 180 + n);
    }
}

// Les listes de commandes contiennent une écriture immédiate par tuile.
// 12 × (12 + 22 × 6) cycles pour le film, avant le retour du balayage.
#[derive(Default)]
struct Code(Vec<u8>);
impl Code {
    fn emit(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v)
    }
    fn write(&mut self, a: u16, v: u8) {
        let [l, h] = a.to_le_bytes();
        self.emit(&[0xa9, v, 0x8d, l, h]);
    }
    fn address(&mut self, x: usize, y: usize) {
        let a = 0x2000 + 32 * y + x;
        self.write(0x2006, (a >> 8) as u8);
        self.write(0x2006, a as u8);
    }
    fn bank(&mut self, n: u8, i: u8) {
        self.write(0x8000, n);
        self.write(0x8001, i);
    }
    fn here(&self) -> u16 {
        0xe000 + self.0.len() as u16
    }
    fn branch(&mut self, opcode: u8) -> usize {
        self.emit(&[opcode, 0]);
        self.0.len() - 1
    }
    fn patch(&mut self, at: usize) {
        self.0[at] = i8::try_from(self.0.len() - at - 1).unwrap() as u8;
    }
}
fn display(ids: &[u8; N], i: usize) -> Vec<u8> {
    let mut p = Code::default();
    p.bank(2, i as u8);
    for b in 0..3 {
        p.bank(3 + b, 200 + 3 * (i / GROUP) as u8 + b);
    }
    for (row, line) in ids.chunks_exact(W / 8).enumerate() {
        p.address(5, row + 8);
        for &id in line {
            p.write(0x2007, id);
        }
    }
    p.address(5, 21);
    for x in 0..22 {
        p.write(0x2007, if x * FRAMES < 22 * (i + 1) { 245 } else { 244 });
    }
    p.address(5, 23);
    for &ch in if i < 100 { b"SNOW   " } else { b"CHICAGO" } {
        p.write(0x2007, glyph(ch));
    }
    p.emit(&[0x60]);
    assert!(p.0.len() <= 2048);
    p.0
}
fn screen() -> [u8; 1024] {
    let mut m = [224; 1024];
    m[960..].fill(0);
    for (x, y, s) in [(7, 5, "V I B E"), (21, 5, "25 FPS"), (22, 23, "START")] {
        for (i, ch) in s.bytes().enumerate() {
            m[32 * y + x + i] = glyph(ch);
        }
    }
    for y in 8..20 {
        m[32 * y + 3] = 248;
        m[32 * y + 28] = 248;
    }
    for y in 0..15 {
        for x in 0..16 {
            let palette = match (x, y) {
                (2..=6, 2) => 1,
                (_, 10) => 2,
                (1 | 14, 4..=9) => 3,
                _ => 0,
            };
            m[960 + y / 2 * 8 + x / 2] |= palette << ((y % 2) * 4 + (x % 2) * 2);
        }
    }
    m
}
fn player() -> Vec<u8> {
    let mut p = Code::default();
    p.emit(&[0x78, 0xd8, 0xa2, 0xff, 0x9a, 0xe8]); // SEI, CLD, pile
    for (addr, v) in [
        (0x4017, 0x40),
        (0x4010, 0),
        (0x2000, 0),
        (0x2001, 0),
        (0xe000, 0),
        (0xa000, 0),
    ] {
        p.write(addr, v);
    }
    p.emit(&[0x2c, 2, 0x20]);
    for _ in 0..2 {
        p.emit(&[0x2c, 2, 0x20, 0x10, 0xfb]);
    }
    p.emit(&[
        0xa9, 0, 0x85, 0, 0x85, 1, 0x85, 2, 0x85, 3, 0x85, 4, 0x85, 6,
    ]); // image, pause, bouton, NMI, phase, pointeur
    p.write(5, 255);
    p.write(0x2006, 0x3f);
    p.write(0x2006, 0);
    for c in [
        0x0f, 0x00, 0x10, 0x30, 0x0f, 0x16, 0x27, 0x15, 0x0f, 0x01, 0x26, 0x30, 0x0f, 0x00, 0x27,
        0x30,
    ] {
        p.write(0x2007, c);
    }
    p.address(0, 0);
    for i in 0..4 {
        p.emit(&[0xa2, 0, 0xbd, 0, 0xe8 + i, 0x8d, 7, 0x20, 0xe8, 0xd0, 0xf7]);
    }
    p.emit(&[0x2c, 2, 0x20]);
    p.write(0x2000, 0x90);
    let start = p.here().to_le_bytes();
    p.emit(&[0xa5, 3, 0xf0, 0xfc, 0xa9, 0, 0x85, 3, 0x2c, 2, 0x20]);
    p.write(0x4016, 1);
    p.write(0x4016, 0);
    for _ in 0..4 {
        p.emit(&[0xad, 0x16, 0x40]);
    }
    p.emit(&[
        0x29, 1, 0xf0, 12, 0xa6, 2, 0xd0, 6, 0xa5, 1, 0x49, 1, 0x85, 1, 0xa9, 1, 0x85, 2,
    ]);
    p.emit(&[0xa5, 0, 0xc5, 5]);
    let same = p.branch(0xf0);
    p.emit(&[0x85, 5, 0x29, 3, 0x0a, 0x0a, 0x0a, 0x09, 0x80, 0x85, 7]);
    p.write(0x8000, 6);
    p.emit(&[0xa5, 0, 0x4a, 0x4a, 0x8d, 1, 0x80, 0x20, 0xf0, 0xef]);
    p.patch(same);
    p.address(5, 5);
    p.emit(&[0xa5, 1, 0x18, 0x69, 246, 0x8d, 7, 0x20]);
    p.write(0x2005, 0);
    p.write(0x2005, 0);
    p.write(0x2001, 0x0a);
    // 5 images par groupe de 12 rafraîchissements en NTSC.
    p.emit(&[0xa5, 1]);
    let paused = p.branch(0xd0);
    p.emit(&[0xa5, 4, 0x18, 0x69, 5, 0x85, 4, 0xc9, 12]);
    let hold = p.branch(0x90);
    p.emit(&[0xe9, 12, 0x85, 4, 0xe6, 0, 0xa5, 0, 0xc9, 200]);
    let more = p.branch(0xd0);
    p.write(0, 0);
    for addr in [paused, hold, more] {
        p.patch(addr);
    }
    p.emit(&[0x4c, start[0], start[1]]);
    assert!(p.0.len() <= 2048);
    p.0.resize(8192, 0xea);
    p.0[0x800..0xc00].copy_from_slice(&screen());
    p.0[0xff0..0xff3].copy_from_slice(&[0x6c, 6, 0]);
    p.0[0x1ff7..].copy_from_slice(&[0xe6, 3, 0x40, 0xf7, 0xff, 0, 0xe0, 0xf9, 0xff]);
    p.0
}

fn rom(film: &[u8]) -> Result<Vec<u8>, &'static str> {
    if film.len() != W * H * FRAMES {
        return Err("200 images grises de 176 × 96 requises");
    }
    let mut bytes = b"NES\x1a\x20\x20\x40\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
    let mut prg = vec![0xea; 512 * 1024];
    let mut chr = vec![0; 256 * 1024];
    prg[FIXED..].copy_from_slice(&player());
    for (part, shot) in film.chunks_exact(100 * W * H).enumerate() {
        let images = tiles(shot);
        for (j, group) in images.chunks_exact(GROUP * N).enumerate() {
            let segment = part * (100 / GROUP) + j;
            let table = dictionary(group);
            let start = (200 + 3 * segment) * 1024;
            let page = &mut chr[start..start + 3072];
            for (k, t) in table.iter().enumerate() {
                t.store(page, k);
            }
            text_tiles(page);
            for (n, frame) in group.chunks_exact(N).enumerate() {
                let index = segment * GROUP + n;
                let ids = indices(frame, &table, &mut chr[index * 1024..][..1024]);
                let code = display(&ids, index);
                prg[index * 2048..][..code.len()].copy_from_slice(&code);
            }
        }
    }
    // Les crédits voyagent avec la cartouche quand elle quitte le dossier.
    let credits = include_bytes!("../CREDITS-CINEMA.txt");
    let end = FRAMES * 2048;
    assert!(end + credits.len() <= FIXED);
    prg[end..end + credits.len()].copy_from_slice(credits);
    bytes.extend(prg);
    bytes.extend(chr);
    Ok(bytes)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let input = fs::read(args.next().ok_or("film gris manquant")?)?;
    fs::write(
        args.next().ok_or("fichier de sortie manquant")?,
        rom(&input)?,
    )?;
    Ok(())
}
#[test]
fn title_and_video_are_separate() {
    assert!(rom(&[]).is_err());
    let bytes = rom(&vec![128; W * H * FRAMES]).unwrap();
    assert_eq!(bytes.len(), 16 + 768 * 1024);
    assert_eq!(bytes[6], 0x40);
    assert_eq!(
        &bytes[16 + FIXED + 0x1ffa..16 + FIXED + 0x2000],
        &[0xf7, 0xff, 0, 0xe0, 0xf9, 0xff]
    );
}
