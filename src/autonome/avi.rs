//! RIFF AVI avec une piste vidéo MPEG-4 Visual. Lecture progressive du LIST movi.
use super::Result;
use std::io::{Read, Seek, SeekFrom};

fn bytes<const N: usize>(r: &mut impl Read) -> Result<[u8; N]> {
    let mut b = [0; N];
    r.read_exact(&mut b).map_err(|_| "champ AVI tronqué")?;
    Ok(b)
}
fn go(r: &mut impl Seek, n: u64) -> Result<()> {
    r.seek(SeekFrom::Start(n))
        .map_err(|_| "position AVI invalide")?;
    Ok(())
}
struct Chunk {
    tag: [u8; 4],
    start: u64,
    end: u64,
    next: u64,
}
fn chunk(r: &mut (impl Read + Seek), at: u64, end: u64) -> Result<Chunk> {
    if at > end || end - at < 8 {
        return Err("en-tête RIFF tronqué");
    }
    go(r, at)?;
    let tag = bytes(r)?;
    let size = u64::from(u32::from_le_bytes(bytes(r)?));
    if size + (size & 1) > end - at - 8 {
        return Err("taille RIFF excessive");
    }
    Ok(Chunk {
        tag,
        start: at + 8,
        end: at + 8 + size,
        next: at + 8 + size + (size & 1),
    })
}
fn four(data: &[u8]) -> u32 {
    u32::from_le_bytes([data[0], data[1], data[2], data[3]])
}

struct Rate {
    unit: u32,
    hz: u32,
}
fn header(
    r: &mut (impl Read + Seek),
    list: &Chunk,
    depth: usize,
    rate: &mut Option<Rate>,
    limit: &mut usize,
) -> Result<()> {
    let mut at = list.start + 4;
    while at < list.end {
        *limit = limit.checked_sub(1).ok_or("trop de champs AVI")?;
        let c = chunk(r, at, list.end)?;
        if c.tag == *b"LIST" && depth == 0 && c.end - c.start >= 4 && bytes::<4>(r)? == *b"strl" {
            header(r, &c, depth + 1, rate, limit)?;
        } else if c.tag == *b"strh" && depth == 1 {
            if rate.is_some() || c.end - c.start < 48 {
                return Err("AVI vidéo simple requis");
            }
            let h = bytes::<48>(r)?;
            if &h[..4] != b"vids"
                || !matches!(&h[4..8], b"FMP4" | b"XVID" | b"DIVX" | b"DX50" | b"MP4V")
            {
                return Err("codec AVI non pris en charge");
            }
            let (unit, hz) = (four(&h[20..]), four(&h[24..]));
            if unit == 0 || hz == 0 || u64::from(hz) > u64::from(unit) * 240 || four(&h[28..]) != 0
            {
                return Err("horloge AVI non prise en charge");
            }
            *rate = Some(Rate { unit, hz });
        }
        at = c.next;
    }
    Ok(())
}

pub struct Avi<R> {
    reader: R,
    at: u64,
    end: u64,
    rate: Rate,
    count: u64,
}
impl<R: Read + Seek> Avi<R> {
    pub fn open(mut reader: R) -> Result<Self> {
        let len = reader
            .seek(SeekFrom::End(0))
            .map_err(|_| "taille AVI absente")?;
        let root = chunk(&mut reader, 0, len)?;
        if root.tag != *b"RIFF"
            || root.next != len
            || root.end < 12
            || bytes::<4>(&mut reader)? != *b"AVI "
        {
            return Err("RIFF AVI simple attendu");
        }
        let mut at = 12;
        let mut rate = None;
        let mut limit = 16384_usize;
        while at < root.end {
            limit = limit.checked_sub(1).ok_or("trop de champs AVI")?;
            let c = chunk(&mut reader, at, root.end)?;
            if c.tag == *b"LIST" && c.end - c.start >= 4 {
                match &bytes::<4>(&mut reader)? {
                    b"hdrl" => header(&mut reader, &c, 0, &mut rate, &mut limit)?,
                    b"movi" => {
                        return Ok(Self {
                            reader,
                            at: c.start + 4,
                            end: c.end,
                            rate: rate.ok_or("piste AVI absente")?,
                            count: 0,
                        });
                    }
                    _ => (),
                }
            }
            at = c.next;
        }
        Err("données AVI absentes")
    }
    pub fn packet(&mut self) -> Result<Option<(i64, Vec<u8>)>> {
        for _ in 0..4096 {
            if self.at == self.end {
                return Ok(None);
            }
            let c = chunk(&mut self.reader, self.at, self.end)?;
            self.at = c.next;
            if c.tag == *b"JUNK" {
                continue;
            }
            if c.tag != *b"00dc" || !(1..=16_777_216).contains(&(c.end - c.start)) {
                return Err("paquet AVI non pris en charge");
            }
            let mut data = vec![0; (c.end - c.start) as usize];
            self.reader
                .read_exact(&mut data)
                .map_err(|_| "image AVI tronquée")?;
            let stamp = u128::from(self.count) * u128::from(self.rate.unit) * 1_000_000
                / u128::from(self.rate.hz);
            self.count += 1;
            return Ok(Some((
                i64::try_from(stamp).map_err(|_| "horloge AVI hors limites")?,
                data,
            )));
        }
        Err("trop de bourrage AVI")
    }
}
