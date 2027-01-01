//! Complète les PTS MP4 classiques que Symphonia 0.6.1 livre sans ctts ni elst.
use anyhow::{Context, Result, bail, ensure};
use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom};
use symphonia::core::io::MediaSource;

pub(crate) fn be32(b: &[u8], p: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(
        *b.get(p..)
            .and_then(|b| b.first_chunk())
            .context("Champ MP4 tronqué")?,
    ))
}

pub(crate) fn be64(b: &[u8], p: usize) -> Result<u64> {
    Ok(u64::from_be_bytes(
        *b.get(p..)
            .and_then(|b| b.first_chunk())
            .context("Champ MP4 64 bits tronqué")?,
    ))
}

pub(crate) fn header(mut reader: impl Read, available: u64) -> Result<([u8; 4], u64, u64)> {
    let mut h = [0; 8];
    reader.read_exact(&mut h)?;
    let tag = h[4..].try_into()?;
    let (size, len) = match be32(&h, 0)? {
        0 => (available, 8),
        1 => {
            reader.read_exact(&mut h)?;
            (u64::from_be_bytes(h), 16)
        }
        n => (n as u64, 8),
    };
    ensure!(
        (len..=available).contains(&size),
        "Taille de boîte MP4 invalide"
    );
    Ok((tag, size, len))
}

pub(crate) fn find<'a>(data: &mut &'a [u8], tag: &[u8; 4]) -> Result<Option<&'a [u8]>> {
    while !data.is_empty() {
        let (kind, size, len) = header(*data, data.len() as u64)?;
        let (item, rest) = data.split_at(size as usize);
        *data = rest;
        if &kind == tag {
            return Ok(Some(&item[len as usize..]));
        }
    }
    Ok(None)
}

pub(crate) fn required<'a>(mut data: &'a [u8], tag: &[u8; 4]) -> Result<&'a [u8]> {
    find(&mut data, tag)?.with_context(|| format!("Boîte {} absente", String::from_utf8_lossy(tag)))
}

pub(crate) fn track_field(b: &[u8]) -> Result<u32> {
    match b.first() {
        Some(0) => be32(b, 12),
        Some(1) => be32(b, 20),
        _ => bail!("Version d'en-tête MP4 invalide"),
    }
}

/// Position et contenu de la boîte moov d’un MP4 classique.
pub(crate) fn movie(f: &mut dyn MediaSource) -> Result<(u64, Vec<u8>)> {
    let mut offset = 0;
    let total = f.byte_len().context("Taille du MP4 inconnue")?;
    let mut pos = 0;
    let mut moov = Vec::new();
    while pos < total {
        let (kind, size, len) = header(&mut *f, total - pos)?;
        match &kind {
            b"moof" => bail!("MP4 fragmenté non pris en charge"),
            b"moov" => {
                ensure!(
                    moov.is_empty() && size - len <= 32 * 1024 * 1024,
                    "moov multiple ou supérieur à 32 Mio"
                );
                offset = pos + len;
                moov.resize((size - len) as usize, 0);
                f.read_exact(&mut moov)?;
            }
            _ => {
                f.seek(SeekFrom::Start(pos + size))?;
            }
        }
        pos += size;
    }
    ensure!(
        find(&mut moov.as_slice(), b"mvex")?.is_none(),
        "MP4 fragmenté non pris en charge"
    );
    Ok((offset, moov))
}
// Symphonia 0.6.1 limite hvcC à 1 Kio. La vue ne masque que le dernier SEI
// d'identification x265. La taille des parents et les positions de mdat restent inchangées.
pub struct MovieView {
    file: Box<dyn MediaSource>,
    offset: u64,
    replacement: Vec<u8>,
}

impl MovieView {
    /// Ne substitue que les métadonnées validées, à taille constante.
    pub(crate) fn region(
        mut file: Box<dyn MediaSource>,
        offset: u64,
        replacement: Vec<u8>,
    ) -> Result<Self> {
        offset
            .checked_add(replacement.len() as u64)
            .context("Zone de métadonnées hors limites")?;
        file.rewind()?;
        Ok(Self {
            file,
            offset,
            replacement,
        })
    }

    pub fn x265(mut file: Box<dyn MediaSource>) -> Result<Self> {
        let (base, moov) = movie(&mut *file)?;
        file.rewind()?;
        let mut tracks = moov.as_slice();
        while let Some(trak) = find(&mut tracks, b"trak")? {
            let mut item = trak;
            for tag in [b"mdia", b"minf", b"stbl", b"stsd"] {
                item = required(item, tag)?;
            }
            let entries = item.get(8..).context("stsd tronqué")?;
            let Some(entry) =
                find(&mut &entries[..], b"hvc1")?.or(find(&mut &entries[..], b"hev1")?)
            else {
                continue;
            };
            let cfg = required(entry.get(78..).context("Entrée HEVC tronquée")?, b"hvcC")?;
            if cfg.len() <= 1024 {
                continue;
            }
            let p = cfg.as_ptr() as usize - moov.as_ptr() as usize;
            ensure!(
                be32(&moov, p - 8)? as usize == cfg.len() + 8 && cfg[22] > 0,
                "hvcC non standard"
            );
            let mut i = 23;
            for _ in 1..cfg[22] {
                let n = cfg.get(i..i + 3).context("Tableau hvcC tronqué")?;
                i += 3;
                for _ in 0..u16::from_be_bytes([n[1], n[2]]) {
                    let len = cfg.get(i..i + 2).context("Longueur hvcC tronquée")?;
                    i += 2 + usize::from(u16::from_be_bytes(len.try_into()?));
                }
            }
            let sei = cfg.get(i..).context("hvcC tronqué")?;
            ensure!(
                i <= 1024
                    && sei.len() >= 8
                    && sei[0] & 63 == 39
                    && sei[1..3] == [0, 1]
                    && usize::from(u16::from_be_bytes(sei[3..5].try_into()?)) + 5 == sei.len()
                    && sei[5..8] == [78, 1, 5]
                    && sei.windows(4).any(|s| s == b"x265"),
                "Grand hvcC non pris en charge"
            );
            let mut replacement = moov[p - 8..p + i].to_vec();
            replacement[..4].copy_from_slice(&((i + 8) as u32).to_be_bytes());
            replacement[8 + 22] -= 1;
            replacement.extend_from_slice(&(sei.len() as u32).to_be_bytes());
            replacement.extend_from_slice(b"free");
            return Ok(Self {
                file,
                offset: base + p as u64 - 8,
                replacement,
            });
        }
        bail!("hvcC x265 introuvable")
    }
}

impl Read for MovieView {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let pos = self.file.stream_position()?;
        let len = self.file.read(buf)?;
        let from = pos.max(self.offset);
        let to = (pos + len as u64).min(self.offset + self.replacement.len() as u64);
        if from < to {
            buf[(from - pos) as usize..(to - pos) as usize].copy_from_slice(
                &self.replacement[(from - self.offset) as usize..(to - self.offset) as usize],
            );
        }
        Ok(len)
    }
}
impl Seek for MovieView {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(pos)
    }
}
impl MediaSource for MovieView {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        self.file.byte_len()
    }
}

#[derive(Default)]
pub struct Timing {
    pub duration_us: Option<i64>,
    pub seek: (u32, i64),
    pub(crate) empty_us: i64,
    pub(crate) media_time: i64,
    runs: Option<VecDeque<(u32, i64)>>,
}

impl Timing {
    pub fn read(
        source: &mut dyn MediaSource,
        track_id: u32,
        start: i64,
        video: bool,
    ) -> Result<Self> {
        let (_, moov) = movie(source)?;
        let movie = track_field(required(&moov, b"mvhd")?)?;
        ensure!(movie != 0, "Échelle de temps MP4 nulle");
        let mut tracks = moov.as_slice();
        while let Some(trak) = find(&mut tracks, b"trak")? {
            if track_field(required(trak, b"tkhd")?)? != track_id {
                continue;
            }
            let mut time = Self::default();
            let mut tmp = trak;
            if let Some(mut edts) = find(&mut tmp, b"edts")?
                && let Some(elst) = find(&mut edts, b"elst")?
            {
                time.edits(elst, movie)?;
            }
            let mdia = required(trak, b"mdia")?;
            let stbl = required(required(mdia, b"minf")?, b"stbl")?;
            let mut cursor = stbl;
            if let Some(ctts) = find(&mut cursor, b"ctts")? {
                time.composition(ctts)?;
            }
            if start > 0 {
                let scale = track_field(required(mdia, b"mdhd")?)?;
                ensure!(scale > 0, "Échelle mdhd nulle");
                if video {
                    time.seek = time.keyframe(stbl, scale, start)?;
                } else if time.runs.is_none() {
                    // Laisser au décodeur audio un préroulage pour la transformée et les filtres.
                    let ticks = i128::from((start - time.empty_us - 250_000).max(0))
                        * i128::from(scale)
                        / 1_000_000;
                    time.seek = (0, ticks.try_into()?);
                }
            }
            return Ok(time);
        }
        bail!("Piste MP4 {track_id} absente")
    }

    // stss compte à partir de 1. stts et ctts sont des suites de répétitions.
    fn keyframe(&self, stbl: &[u8], scale: u32, target_us: i64) -> Result<(u32, i64)> {
        let mut boxes = stbl;
        let Some(stss) = find(&mut boxes, b"stss")? else {
            return Ok((0, 0));
        };
        let stts = required(stbl, b"stts")?;
        ensure!(
            be32(stss, 4)? as usize * 4 + 8 == stss.len()
                && be32(stts, 4)? as usize * 8 + 8 == stts.len(),
            "Index de recherche MP4 tronqué"
        );
        let mut keys = stss[8..]
            .chunks_exact(4)
            .map(|k| u32::from_be_bytes([k[0], k[1], k[2], k[3]]));
        let mut key = keys.next();
        let mut runs = self.runs.iter().flatten();
        let (mut stop, mut offset) = (0u64, 0);
        let (mut index, mut dts) = (0u64, 0i128);
        let mut best = (0, 0);
        for row in stts[8..].chunks_exact(8) {
            let count = u64::from(be32(row, 0)?);
            let delta = i128::from(be32(row, 4)?);
            ensure!(count > 0 && delta > 0, "Durée MP4 invalide");
            while let Some(n) = key {
                let sample = u64::from(n.checked_sub(1).context("Indice stss nul")?);
                if sample >= index + count {
                    break;
                }
                ensure!(sample >= index, "Index MP4 non trié");
                let ts = dts + i128::from(sample - index) * delta;
                while sample >= stop && self.runs.is_some() {
                    let &(len, off) = runs.next().context("Index ctts incomplet")?;
                    stop += u64::from(len);
                    offset = off;
                }
                let pts = (ts + i128::from(offset) - i128::from(self.media_time)) * 1_000_000
                    / i128::from(scale)
                    + i128::from(self.empty_us);
                if pts > i128::from(target_us) {
                    return Ok(best);
                }
                best = (n - 1, ts.try_into()?);
                key = keys.next();
            }
            dts += i128::from(count) * delta;
            index += count;
        }
        Ok(best)
    }

    pub fn skip_samples(&mut self, mut count: u32) -> Result<()> {
        if let Some(runs) = &mut self.runs {
            while count > 0 {
                let (n, _) = runs.front_mut().context("Index ctts trop court")?;
                let take = count.min(*n);
                count -= take;
                *n -= take;
                if *n == 0 {
                    runs.pop_front();
                }
            }
        }
        Ok(())
    }

    pub(crate) fn edits(&mut self, b: &[u8], movie: u32) -> Result<()> {
        let count = be32(b, 4)? as usize;
        let width = match b[0] {
            0 => 12,
            1 => 20,
            _ => bail!("Version elst invalide"),
        };
        ensure!(
            (1..=2).contains(&count) && b.len() == 8 + count * width,
            "Liste d'éditions complexe ou tronquée"
        );
        let scale = |ticks: u64| -> Result<i64> {
            Ok((i128::from(ticks) * 1_000_000 / i128::from(movie)).try_into()?)
        };
        let mut empty = 0;
        for (i, row) in b[8..].chunks_exact(width).enumerate() {
            let (duration, start) = if width == 12 {
                (be32(row, 0)? as u64, be32(row, 4)? as i32 as i64)
            } else {
                (be64(row, 0)?, be64(row, 8)? as i64)
            };
            ensure!(
                be32(row, width - 4)? == 0x10000,
                "Vitesse d’édition non unitaire"
            );
            if i + 1 < count {
                ensure!(start == -1, "Éditions multiples non prises en charge");
                empty = duration;
                self.empty_us = scale(empty)?;
            } else {
                ensure!(start >= 0, "Début d’édition négatif");
                self.media_time = start;
                if duration > 0 {
                    self.duration_us = Some(scale(
                        empty.checked_add(duration).context("Durée excessive")?,
                    )?);
                }
            }
        }
        Ok(())
    }

    fn composition(&mut self, b: &[u8]) -> Result<()> {
        let count = be32(b, 4)? as usize;
        ensure!(
            b[0] <= 1 && count > 0 && count <= 2_000_000 && b.len() == 8 + count * 8,
            "Table ctts invalide"
        );
        let mut runs = VecDeque::with_capacity(count);
        for row in b[8..].chunks_exact(8) {
            let n = be32(row, 0)?;
            ensure!(n != 0, "Entrée ctts vide");
            let off = be32(row, 4)?;
            runs.push_back((
                n,
                if b[0] == 1 {
                    off as i32 as i64
                } else {
                    off as i64
                },
            ));
        }
        self.runs = Some(runs);
        Ok(())
    }

    pub fn pts(&mut self, dts: i64, num: u32, den: u32) -> Result<i64> {
        ensure!(num > 0 && den > 0, "Base de temps invalide");
        let mut ticks = i128::from(dts) - i128::from(self.media_time);
        if let Some(runs) = &mut self.runs {
            let (n, off) = runs.front_mut().context("Table ctts épuisée")?;
            ticks += i128::from(*off);
            *n -= 1;
            if *n == 0 {
                runs.pop_front();
            }
        }
        Ok(
            (ticks * i128::from(num) * 1_000_000 / i128::from(den) + i128::from(self.empty_us))
                .try_into()?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_offsets_and_edits() -> Result<()> {
        let mut time = Timing::default();
        let mut edits = vec![1, 0, 0, 0, 0, 0, 0, 2];
        for (dur, ts) in [(120u64, -1i64), (2000, 10)] {
            edits.extend(dur.to_be_bytes());
            edits.extend(ts.to_be_bytes());
            edits.extend(0x10000u32.to_be_bytes());
        }
        time.edits(&edits, 1000)?;
        assert_eq!(time.duration_us, Some(2_120_000));
        let table = [0x01000000u32, 2, 2, (-5i32) as u32, 1, 3]
            .map(u32::to_be_bytes)
            .concat();
        time.composition(&table)?;
        assert_eq!(time.pts(20, 1, 1000)?, 125000);
        assert_eq!(time.pts(30, 1, 1000)?, 135000);
        assert_eq!(time.pts(40, 1, 1000)?, 153000);
        assert!(time.pts(50, 1, 1000).is_err());
        assert_eq!(Timing::default().pts(-2, 1, 1000)?, -2000);
        Ok(())
    }
    #[test]
    fn truncated_and_extended_boxes() {
        assert!(required(b"\0\0\0\x12trak", b"trak").is_err());
        assert_eq!(
            required(b"\0\0\0\x01trak\0\0\0\0\0\0\0\x11a", b"trak").unwrap(),
            b"a"
        );
        assert!(Timing::default().composition(&[0; 7]).is_err());
    }
}
