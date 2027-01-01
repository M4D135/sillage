//! Sections PSI, indépendantes du découpage des paquets TS. Une version en
//! construction ne modifie jamais les routes visibles par les décodeurs.
use super::{Announced, Codec, Program, Stats};
use anyhow::{Context, Result, ensure};
use std::collections::{BTreeMap, HashMap, HashSet};

const MAX_SECTION: usize = 1024;
const MAX_PENDING: usize = 4096;

pub struct Table {
    pub id: u16,
    pub version: u8,
    pub routes: Vec<(u16, u16)>,
    pub pcr: Option<u16>,
    pub streams: Vec<(u16, Codec)>,
    /// Toutes les pistes de la table, y compris celles que Vibe Lib ignore.
    pub announced: Vec<Announced>,
    pub single_packet: bool,
}

fn word(b: &[u8]) -> u16 {
    u16::from_be_bytes([b[0], b[1]])
}

fn crc(data: &[u8]) -> u32 {
    let mut value = u32::MAX;
    for b in data {
        value ^= u32::from(*b) << 24;
        for _ in 0..8 {
            value = (value << 1) ^ if value >> 31 == 0 { 0 } else { 0x04c11db7 };
        }
    }
    value
}

fn descriptors(data: &[u8]) -> Result<&[u8]> {
    ensure!(data.len() >= 2, "Longueur de descripteurs absente");
    let end = 2 + usize::from(word(data) & 0x0fff);
    let mut d = data.get(2..end).context("Descripteurs PMT tronqués")?;
    while !d.is_empty() {
        let n = usize::from(*d.get(1).context("Descripteur tronqué")?);
        d = d
            .get(n + 2..)
            .context("Taille de descripteur PMT invalide")?;
    }
    Ok(&data[end..])
}

impl Table {
    fn decode(parts: &BTreeMap<u8, Vec<u8>>, single_packet: bool) -> Result<Self> {
        let first = &parts[&0];
        let mut table = Table {
            id: word(&first[3..]),
            version: first[5] >> 1 & 31,
            routes: vec![],
            pcr: None,
            streams: vec![],
            announced: vec![],
            single_packet,
        };
        let mut seen = HashSet::new();
        for part in parts.values() {
            let b = &part[8..part.len() - 4];
            if first[0] == 0 {
                ensure!(b.len().is_multiple_of(4), "Entrée PAT tronquée");
                for row in b.chunks_exact(4) {
                    let program = word(row);
                    if program != 0 {
                        table.routes.push((program, word(&row[2..]) & 8191));
                    }
                }
            } else {
                // H.222.0 prescrit 0/0 pour les numéros de section d'une PMT.
                // Accepter en extension les parties cohérentes d'un même programme.
                ensure!(b.len() >= 4, "PMT trop courte");
                let pcr = word(b) & 8191;
                ensure!(
                    table.pcr.is_none_or(|p| p == pcr),
                    "PID PCR contradictoire entre sections PMT"
                );
                table.pcr = Some(pcr);
                let mut es = descriptors(&b[2..])?;
                while !es.is_empty() {
                    ensure!(es.len() >= 5, "Entrée PMT tronquée");
                    let pid = word(&es[1..]) & 8191;
                    ensure!(
                        (32..8191).contains(&pid) && seen.insert(pid),
                        "PID de piste invalide ou dupliqué"
                    );
                    let kind = es[0];
                    let body = &es[5..];
                    es = descriptors(&es[3..])?;
                    table.announced.push(Announced {
                        pid,
                        kind,
                        descriptors: body[..body.len() - es.len()].to_vec(),
                    });
                    let codec = match kind {
                        0x02 => Codec::Mpeg2,
                        0x1b => Codec::Avc,
                        0x24 => Codec::Hevc,
                        0x0f => Codec::Aac,
                        _ => continue,
                    };
                    table.streams.push((pid, codec));
                }
            }
        }
        if table.pcr == Some(8191) {
            table.pcr = None;
        }
        Ok(table)
    }
}

#[derive(Default)]
struct Set {
    last: u8,
    parts: BTreeMap<u8, Vec<u8>>,
}

// Les compteurs de continuité restent gérés au niveau du transport.
#[derive(Default)]
pub struct Psi {
    partial: HashMap<u16, Vec<u8>>,
    pending: HashMap<(u16, u16, u8), Set>,
    count: usize,
}

impl Psi {
    pub fn reset(&mut self, pid: u16) {
        self.partial.remove(&pid);
        self.pending.retain(|&(p, _, _), set| {
            if p == pid {
                self.count -= set.parts.len();
            }
            p != pid
        });
    }

    pub fn retain(&mut self, programs: &BTreeMap<u16, Program>) {
        let active: HashSet<_> = programs.values().map(|p| p.pmt).collect();
        self.partial.retain(|p, _| *p == 0 || active.contains(p));
        self.pending.retain(|&(pid, id, _), set| {
            let keep = pid == 0 || programs.get(&id).is_some_and(|p| p.pmt == pid);
            if !keep {
                self.count -= set.parts.len();
            }
            keep
        });
    }

    pub fn activated(&mut self, pid: u16, id: u16, version: u8, stats: &mut Stats) {
        // Écarter les anciennes parties, y compris au retour 31 -> 0.
        self.pending.retain(|&(p, n, v), set| {
            if (pid, id) == (p, n) && (version.wrapping_sub(v) & 31) <= 16 {
                stats.psi_abandoned += 1;
                self.count -= set.parts.len();
                false
            } else {
                true
            }
        });
    }

    pub fn unfinished(&self) -> usize {
        self.partial.values().filter(|v| !v.is_empty()).count() + self.pending.len()
    }

    fn collect(
        &mut self,
        pid: u16,
        part: Vec<u8>,
        single: bool,
        stats: &mut Stats,
    ) -> Result<Option<Table>> {
        ensure!(
            part.len() >= 12 && part[1] & 0xc0 == 0x80 && part[0] == if pid == 0 { 0 } else { 2 },
            "En-tête de section PSI invalide"
        );
        ensure!(crc(&part) == 0, "CRC PSI invalide sur PID {pid}");
        stats.psi_sections += 1;
        if part[5] & 1 == 0 {
            stats.future_sections += 1;
            return Ok(None);
        }
        let id = word(&part[3..]);
        let version = part[5] >> 1 & 31;
        let (number, last) = (part[6], part[7]);
        ensure!(number <= last, "Numéro de section PSI hors limites");
        let key = (pid, id, version);
        ensure!(self.count < MAX_PENDING, "Trop de sections PSI en attente");
        let set = self.pending.entry(key).or_insert_with(|| Set {
            last,
            ..Default::default()
        });
        ensure!(set.last == last, "Dernière section PSI contradictoire");
        if let Some(old) = set.parts.get(&number) {
            ensure!(*old == part, "Deux contenus pour la même section PSI");
            stats.psi_repeats += 1;
            return Ok(None);
        }
        set.parts.insert(number, part);
        self.count += 1;
        if set.parts.len() != usize::from(last) + 1 {
            return Ok(None);
        }
        let full = self.pending.remove(&key).context("Assemblage PSI absent")?;
        self.count -= full.parts.len();
        let table = Table::decode(&full.parts, single && last == 0)?;
        if last > 0 {
            if pid == 0 {
                stats.multi_pat += 1;
            } else {
                stats.multi_pmt += 1;
            }
        }
        Ok(Some(table))
    }

    pub fn push(
        &mut self,
        pid: u16,
        start: bool,
        data: &[u8],
        stats: &mut Stats,
    ) -> Result<Vec<Table>> {
        let mut buf = self.partial.remove(&pid).unwrap_or_default();
        let mut tables = Vec::new();
        let mut rest = data;
        if start {
            let (&pointer, b) = rest.split_first().context("Pointeur PSI absent")?;
            let (tail, next) = b
                .split_at_checked(pointer as usize)
                .context("Pointeur PSI excessif")?;
            ensure!(!next.is_empty(), "Section PSI manquante après le pointeur");
            if !buf.is_empty() {
                let complete = append(&mut buf, tail)?;
                ensure!(complete.is_some(), "Fin de section PSI manquante");
                if let Some(t) = self.collect(pid, std::mem::take(&mut buf), false, stats)? {
                    tables.push(t);
                }
            }
            rest = next;
        } else if buf.is_empty() {
            // Démarrage au milieu d'une section ou attente après une perte.
            return Ok(tables);
        }
        while !rest.is_empty() {
            if buf.is_empty() && rest[0] == 0xff {
                break;
            }
            if let Some(n) = append(&mut buf, rest)? {
                if let Some(t) = self.collect(pid, std::mem::take(&mut buf), start, stats)? {
                    tables.push(t);
                }
                rest = &rest[n..];
                if !start {
                    ensure!(
                        rest.iter().all(|v| *v == 0xff),
                        "Nouvelle section sans pointeur PSI"
                    );
                    break;
                }
            } else {
                self.partial.insert(pid, buf);
                break;
            }
        }
        Ok(tables)
    }
}

// Longueur totale incluant les trois octets d'en-tête et le CRC.
fn append(buf: &mut Vec<u8>, data: &[u8]) -> Result<Option<usize>> {
    let old = buf.len();
    let prefix = (3usize.saturating_sub(old)).min(data.len());
    buf.extend_from_slice(&data[..prefix]);
    if buf.len() < 3 {
        return Ok(None);
    }
    let total = 3 + usize::from(word(&buf[1..]) & 0xfff);
    ensure!(
        (12..=MAX_SECTION).contains(&total),
        "Longueur de section PSI invalide"
    );
    let n = (total - old).min(data.len());
    buf.extend_from_slice(&data[prefix..n]);
    Ok((buf.len() == total).then_some(n))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crc_mpeg2_check_value() {
        assert_eq!(crc(b"123456789"), 0x0376e6e7);
    }
}
