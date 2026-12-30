//! Lecture des champs de transport et du début PES, sans hypothèse sur les
//! tables actuellement en vigueur. Les PID ignorés ne créent aucun état PES.
use anyhow::{Context, Result, ensure};

pub struct Packet<'a> {
    pub start: bool,
    pub cc: u8,
    pub cut: bool,
    pub pcr: Option<u64>,
    pub payload: &'a [u8],
}

impl<'a> Packet<'a> {
    pub fn parse(b: &'a [u8; 188]) -> Result<Self> {
        ensure!(b[1] & 128 == 0, "Indicateur d’erreur de transport");
        ensure!(b[3] & 192 == 0, "paquet chiffré");
        let body = b[3] & 16 != 0;
        let adapt = b[3] & 32 != 0;
        ensure!(body || adapt, "En-tête TS invalide");
        let end = if adapt { 5 + usize::from(b[4]) } else { 4 };
        ensure!(
            if body { end < 188 } else { end == 188 },
            "Longueur d’adaptation TS incorrecte"
        );
        let flags = if end > 5 { b[5] } else { 0 };
        let pcr = if flags & 16 != 0 {
            ensure!(end >= 12, "PCR tronquée");
            let base = u64::from_be_bytes([0, 0, b[6], b[7], b[8], b[9], b[10], b[11]]) >> 15;
            let ext = u16::from_be_bytes([b[10] & 1, b[11]]);
            ensure!(ext < 300, "Extension PCR hors limites");
            Some(base * 300 + u64::from(ext))
        } else {
            None
        };
        Ok(Self {
            start: b[1] & 64 != 0,
            cc: b[3] & 15,
            cut: flags & 128 != 0,
            pcr,
            payload: &b[end..],
        })
    }
}

pub struct Pes<'a> {
    pub pts: u64,
    pub dts: u64,
    pub expected: Option<usize>,
    pub data: &'a [u8],
}

fn timestamp(b: &[u8], prefix: u8) -> Result<u64> {
    ensure!(
        b.len() >= 5 && b[0] >> 4 == prefix && b[0] & b[2] & b[4] & 1 == 1,
        "Horodatage PES invalide"
    );
    Ok(u64::from(b[0] & 14) << 29
        | u64::from(b[1]) << 22
        | u64::from(b[2] & 254) << 14
        | u64::from(b[3]) << 7
        | u64::from(b[4]) >> 1)
}

pub fn pes(b: &[u8]) -> Result<Pes<'_>> {
    ensure!(
        b.len() >= 9 && b[..3] == [0, 0, 1] && b[6] & 192 == 128,
        "Début PES invalide"
    );
    let end = 9 + usize::from(b[8]);
    let header = b.get(9..end).context("En-tête PES tronqué")?;
    let flags = b[7] >> 6;
    ensure!(flags >= 2, "PES sans PTS");
    let pts = timestamp(header, flags)?;
    let dts = if flags == 3 {
        timestamp(&header[5..], 1)?
    } else {
        pts
    };
    let size = usize::from(u16::from_be_bytes([b[4], b[5]]));
    let expected = if size == 0 {
        None
    } else {
        Some(size.checked_sub(end - 6).context("Taille PES invalide")?)
    };
    Ok(Pes {
        pts,
        dts,
        expected,
        data: &b[end..],
    })
}
