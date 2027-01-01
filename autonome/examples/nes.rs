//! Génère une cartouche CNROM à partir de 16 accès MPEG-2 vidéo progressifs.
//! Le processeur 6502 de la console lit les tuiles préparées en Rust.
#![forbid(unsafe_code)]
use std::{env, fs};
use vibe_autonome::Mpeg2;

const TILES: usize = 16 * 7;
const BANK: usize = 8192;

fn tile(page: &mut [u8], id: usize, dot: impl Fn(usize, usize) -> u8) {
    let start = 16 * id;
    for y in 0..8 {
        for x in 0..8 {
            let v = dot(x, y);
            page[start + y] |= (v & 1) << (7 - x);
            page[start + 8 + y] |= (v >> 1) << (7 - x);
        }
    }
}

fn typeface(page: &mut [u8]) {
    let alphabet = [
        [14, 17, 17, 31, 17, 17, 17],
        [30, 17, 17, 30, 17, 17, 30],
        [14, 17, 16, 16, 16, 17, 14],
        [30, 17, 17, 17, 17, 17, 30],
        [31, 16, 16, 30, 16, 16, 31],
        [31, 16, 16, 30, 16, 16, 16],
        [14, 17, 16, 23, 17, 17, 15],
        [17, 17, 17, 31, 17, 17, 17],
        [14, 4, 4, 4, 4, 4, 14],
        [7, 2, 2, 2, 2, 18, 12],
        [17, 18, 20, 24, 20, 18, 17],
        [16, 16, 16, 16, 16, 16, 31],
        [17, 27, 21, 21, 17, 17, 17],
        [17, 25, 25, 21, 19, 19, 17],
        [14, 17, 17, 17, 17, 17, 14],
        [30, 17, 17, 30, 16, 16, 16],
        [14, 17, 17, 17, 21, 18, 13],
        [30, 17, 17, 30, 20, 18, 17],
        [15, 16, 16, 14, 1, 1, 30],
        [31, 4, 4, 4, 4, 4, 4],
        [17, 17, 17, 17, 17, 17, 14],
        [17, 17, 17, 17, 17, 10, 4],
        [17, 17, 17, 21, 21, 21, 10],
        [17, 17, 10, 4, 10, 17, 17],
        [17, 17, 10, 4, 4, 4, 4],
        [31, 1, 2, 4, 8, 16, 31],
    ];
    for (i, font) in alphabet.iter().enumerate() {
        tile(page, i + 1, |x, y| {
            if y < 7 && (1..=5).contains(&x) && font[y] & (1 << (5 - x)) != 0 {
                3
            } else {
                0
            }
        });
    }
    tile(page, 27, |x, y| {
        if x > 0 && x < 8 - 2 * y.abs_diff(3).min(4) {
            2
        } else {
            0
        }
    });
    tile(page, 28, |x, y| {
        if (x == 1 || x == 2 || x == 5 || x == 6) && y < 7 {
            2
        } else {
            0
        }
    });
    tile(page, 29, |_, y| if y < 3 { 1 } else { 0 });
    tile(page, 30, |_, y| if y < 3 { 2 } else { 0 });
    tile(page, 31, |_, _| 1);
}

fn screen() -> [u8; 1024] {
    let mut map = [0; 1024];
    // Titre à grands pixels.
    for (i, letter) in [
        [17, 17, 17, 10, 4],
        [7, 2, 2, 2, 7],
        [30, 17, 30, 17, 30],
        [31, 16, 30, 16, 31],
    ]
    .iter()
    .enumerate()
    {
        for (y, r) in letter.iter().enumerate() {
            for x in 0..5 {
                if r & (16 >> x) != 0 {
                    map[(4 + y) * 32 + 4 + i * 6 + x] = 31;
                }
            }
        }
    }
    for (row, msg) in [
        (2, "V I D E O"),
        (10, "R U S T"),
        (23, "START    PAUSE"),
        (26, "VIBE LIB"),
    ] {
        for (x, b) in msg.bytes().enumerate() {
            if b != 32 {
                map[row * 32 + (32 - msg.len()) / 2 + x] = b - 64;
            }
        }
    }
    // Les attributs portent sur quatre carrés de deux tuiles.
    for y in 0..15 {
        for x in 0..16 {
            let pal = if (2..=4).contains(&y) {
                1 + usize::from(x >= 8)
            } else if y == 10 {
                3
            } else {
                0
            };
            map[960 + (y / 2) * 8 + x / 2] |= (pal as u8) << ((y % 2) * 4 + (x % 2) * 2);
        }
    }
    map
}

struct Code(Vec<u8>);
impl Code {
    fn emit(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes)
    }
    fn write(&mut self, addr: u16, v: u8) {
        let [lo, hi] = addr.to_le_bytes();
        self.emit(&[0xa9, v, 0x8d, lo, hi]);
    }
    fn address(&mut self, addr: u16) {
        self.write(0x2006, (addr >> 8) as u8);
        self.write(0x2006, addr as u8);
    }
    fn label(&self) -> u16 {
        0xc000 + self.0.len() as u16
    }
    fn wait(&mut self) {
        self.emit(&[0x2c, 2, 0x20, 0x10, 0xfb]);
    }
}
fn program() -> Vec<u8> {
    let mut p = Code(Vec::new());
    p.emit(&[0x78, 0xd8, 0xa2, 0xff, 0x9a, 0xe8]); // SEI, CLD, pile, X=0
    p.write(0x4017, 0x40);
    p.write(0x4010, 0);
    p.write(0x2000, 0);
    p.write(0x2001, 0);
    p.emit(&[0x2c, 2, 0x20]);
    p.wait();
    p.wait();
    p.emit(&[0xa9, 0, 0x85, 0, 0x85, 1, 0x85, 2]); // temps, pause, bouton précédent
    p.address(0x3f00);
    for v in [
        0x0f, 0x15, 0x27, 0x30, 0x0f, 0x27, 0x27, 0x30, 0x0f, 0x15, 0x27, 0x30, 0x0f, 0x02, 0x26,
        0x30,
    ] {
        p.write(0x2007, v);
    }
    p.address(0x2000);
    for page in 0..4 {
        p.emit(&[
            0xa2,
            0,
            0xbd,
            0,
            0xc8 + page,
            0x8d,
            7,
            0x20,
            0xe8,
            0xd0,
            0xf7,
        ]);
    }
    // Une interruption verticale incrémente $03. Lire $2002 dans une boucle
    // de scrutation risquerait de manquer le début de la trame suivante.
    p.emit(&[0x2c, 2, 0x20]);
    p.write(3, 0);
    p.write(4, 0xff);
    p.write(0x2000, 0x80);
    let render = p.label();
    p.emit(&[0xa5, 3, 0xf0, 0xfc, 0xa9, 0, 0x85, 3, 0x2c, 2, 0x20]);
    p.write(0x4016, 1);
    p.write(0x4016, 0);
    for _ in 0..4 {
        p.emit(&[0xad, 0x16, 0x40]);
    } // Start
    p.emit(&[
        0x29, 1, 0xf0, 12, 0xa6, 2, 0xd0, 6, 0xa5, 1, 0x49, 1, 0x85, 1, 0xa9, 1, 0x85, 2,
    ]);
    // Les bits 2 à 5 identifient l’image. Le bit 0 identifie la pause.
    // Ne toucher ni à la carte ni aux tuiles tant que les deux restent stables.
    p.emit(&[0xa5, 0, 0x29, 0x3c, 0x05, 1, 0xc5, 4, 0xd0, 3, 0x4c]);
    let skip = p.0.len();
    p.emit(&[0, 0, 0x85, 4]);
    // Choix du banc par une écriture dans une table de valeurs identiques
    // en ROM pour les cartes qui présentent des conflits de bus.
    p.emit(&[0xa5, 0, 0x4a, 0x4a, 0x4a, 0x4a, 0xaa, 0x9d, 0, 0xcf]);
    // Bit 3 de l'horloge -> table de motifs. Bit 2 -> première tuile.
    p.emit(&[
        0xa5, 0, 0x29, 8, 0x0a, 0x09, 0x80, 0x8d, 0, 0x20, 0xa2, 32, 0xa5, 0, 0x29, 4, 0xf0, 2,
        0xa2, 144,
    ]);
    for row in 0..7 {
        p.address(0x2000 + (12 + row) * 32 + 8);
        for _ in 0..16 {
            p.emit(&[0x8e, 7, 0x20, 0xe8]);
        }
    }
    p.address(0x2000 + 20 * 32 + 8);
    p.emit(&[0xa5, 0, 0x4a, 0x4a, 0xaa]);
    for x in 0..16 {
        p.emit(&[0xa9, 29, 0xe0, x, 0x90, 2, 0xa9, 30, 0x8d, 7, 0x20]);
    }
    p.address(0x2000 + 23 * 32 + 15);
    p.emit(&[0xa5, 1, 0x18, 0x69, 27, 0x8d, 7, 0x20]);
    p.write(0x2005, 0);
    p.write(0x2005, 0);
    p.write(0x2001, 0x0a);
    let tick = p.label().to_le_bytes();
    p.0[skip..skip + 2].copy_from_slice(&tick);
    p.emit(&[0xa5, 1, 0xd0, 9, 0xa5, 0, 0x18, 0x69, 1, 0x29, 63, 0x85, 0]);
    let [lo, hi] = render.to_le_bytes();
    p.emit(&[0x4c, lo, hi]);
    let length = p.0.len();
    assert!(length <= 0x800);
    p.0.resize(16384, 0xea);
    p.0[0x800..0xc00].copy_from_slice(&screen());
    p.0[0xf00..0xf04].copy_from_slice(&[0, 1, 2, 3]);
    p.0[0x3ff7..0x3ffa].copy_from_slice(&[0xe6, 3, 0x40]); // INC $03 puis RTI
    p.0[0x3ffa..].copy_from_slice(&[0xf7, 0xff, 0, 0xc0, 0xf9, 0xff]);
    p.0
}
fn rom(source: &[u8]) -> Result<Vec<u8>, &'static str> {
    let mut out = b"NES\x1a\x01\x04\x30\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
    out.extend(program());
    let mut chr = vec![0; 4 * BANK];
    let mut decoder = Mpeg2::default();
    let mut bounds: Vec<_> = source
        .windows(4)
        .enumerate()
        .filter(|(_, b)| *b == [0, 0, 1, 0xb3])
        .map(|(i, _)| i)
        .collect();
    if bounds.len() != 16 {
        return Err("16 séquences intra attendues");
    }
    bounds.push(source.len());
    for (i, span) in bounds.windows(2).enumerate() {
        let frame = decoder.decode_view(&source[span[0]..span[1]])?;
        let [luma, _, _] = frame.rows();
        let lines: [&[u8]; 56] = std::array::from_fn(|y| {
            luma.clone()
                .nth((2 * y + 1) * frame.height() / 112)
                .unwrap()
        });
        let page = &mut chr[(i / 2) * 4096..][..4096];
        if i % 2 == 0 {
            typeface(page);
        }
        for t in 0..TILES {
            tile(page, 32 + (i % 2) * TILES + t, |x, y| {
                let sx = ((t % 16 * 8 + x) * 2 + 1) * frame.width() / 256;
                let sy = t / 16 * 8 + y;
                let l = lines[sy][sx];
                ((u16::from(l.saturating_sub(16)) * 3 + 109) / 219).min(3) as u8
            });
        }
    }
    out.extend(chr);
    Ok(out)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let source = fs::read(args.next().ok_or("vidéo MPEG-2 requise")?)?;
    let target = args.next().ok_or("chemin de la ROM requis")?;
    fs::write(target, rom(&source)?)?;
    Ok(())
}

#[cfg(test)]
#[test]
fn cnrom_layout() {
    let source = include_bytes!("../tests/mires/onde.m2v");
    assert!(rom(&source[..source.len() / 2]).is_err());
    let bytes = rom(source).unwrap();
    assert_eq!(bytes.len(), 16 + 16384 + 4 * BANK);
    assert_eq!(&bytes[..7], b"NES\x1a\x01\x04\x30");
    let mut unique = std::collections::BTreeSet::new();
    for page in bytes[16 + 16384..].chunks_exact(4096) {
        for image in page[32 * 16..].chunks_exact(TILES * 16) {
            assert!(unique.insert(image));
        }
    }
    assert_eq!(unique.len(), 16);
}
