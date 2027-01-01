//! Réserves de groupes d’images compressées, isolées par programme.
//! Un changement de table ne doit pas invalider les services inchangés.
use super::{Clock, Codec, PesBuf, Program, Stats, access::Parameters, packet, random_access};
use anyhow::{Result, ensure};
use std::collections::BTreeMap;
pub const TOTAL: usize = 16 * 1024 * 1024;
const MAX_SERVICE: usize = 8 * 1024 * 1024;
const MAX_PROGRAMS: usize = 8;
const MAX_UNITS: usize = 8192;

#[derive(Default)]
pub struct Pool {
    slots: BTreeMap<u16, Standby>,
}

impl Pool {
    pub fn configure(
        &mut self,
        programs: &BTreeMap<u16, Program>,
        selected: Option<u16>,
        recover: bool,
        stats: &mut Stats,
    ) {
        let mut next = BTreeMap::new();
        for (&n, p) in programs {
            if Some(n) == selected || p.pcr.is_none() {
                continue;
            }
            let Some(video) = p
                .streams
                .iter()
                .copied()
                .find(|(_, codec)| *codec != Codec::Aac)
            else {
                continue;
            };
            if next.len() == MAX_PROGRAMS {
                stats.reserve_overflow = stats.reserve_overflow.max(
                    programs
                        .values()
                        .filter(|s| {
                            s.pcr.is_some() && s.streams.iter().any(|(_, c)| *c != Codec::Aac)
                        })
                        .count()
                        .saturating_sub(MAX_PROGRAMS + 1),
                );
                break;
            }
            let prior = self.slots.remove(&n);
            let slot = prior
                .filter(|s| s.matches(p) && s.video == Some(video))
                .unwrap_or_else(|| Standby {
                    number: n,
                    pmt: p.pmt,
                    version: p.version,
                    video: Some(video),
                    headers: recover.then(Parameters::default),
                    pcr: p.pcr,
                    ..Default::default()
                });
            next.insert(n, slot);
        }
        self.slots = next;
        stats.reserve_peak = stats.reserve_peak.max(self.slots.len());
        let quota = self.quota();
        for slot in self.slots.values_mut() {
            if slot.usage() > quota {
                slot.evict(stats);
            }
        }
    }

    fn quota(&self) -> usize {
        MAX_SERVICE.min(TOTAL / self.slots.len().max(1))
    }

    pub fn take(&mut self, number: u16) -> Standby {
        self.slots.remove(&number).unwrap_or_default()
    }

    pub fn has_video(&self, pid: u16) -> bool {
        self.slots
            .values()
            .any(|s| s.video.is_some_and(|v| v.0 == pid))
    }
    pub fn previous(&self, pid: u16) -> Option<&[u8; 188]> {
        self.slots
            .values()
            .filter(|s| s.video.is_some_and(|v| v.0 == pid))
            .find_map(|s| s.last.as_ref())
    }

    pub fn observe(
        &mut self,
        pid: u16,
        b: &[u8; 188],
        master: &Clock,
        offset: i64,
        stats: &mut Stats,
    ) {
        let quota = self.quota();
        let mut bytes = 0;
        for slot in self.slots.values_mut() {
            if slot.accepts(pid)
                && slot.last.as_ref() != Some(b)
                && slot.push(pid, b, master, offset, stats, quota).is_err()
            {
                stats.lost_access += u64::from(super::access_hint(b));
                if b[1] & 128 == 0 {
                    slot.reset_headers();
                }
                slot.clear();
                stats.standby_losses += 1;
            }
            bytes += slot.usage();
        }
        stats.reserve_peak_bytes = stats.reserve_peak_bytes.max(bytes);
        debug_assert!(bytes <= TOTAL);
    }
}

#[derive(Default)]
pub struct Standby {
    pub number: u16,
    pmt: u16,
    version: Option<u8>,
    pub video: Option<(u16, Codec)>,
    pub pcr: Option<u16>,
    pub clock: Clock,
    pub last: Option<[u8; 188]>,
    pub ready: Vec<PesBuf>,
    pub open: Option<PesBuf>,
    pub bytes: usize,
    pub headers: Option<Parameters>,
}

impl Standby {
    pub fn matches(&self, p: &Program) -> bool {
        self.version == p.version && self.pmt == p.pmt && self.pcr == p.pcr
    }

    fn usage(&self) -> usize {
        self.bytes + self.headers.as_ref().map_or(0, Parameters::len)
    }

    fn reset_headers(&mut self) {
        if let Some(h) = &mut self.headers {
            *h = Parameters::default();
        }
    }

    fn evict(&mut self, stats: &mut Stats) {
        self.reset_headers();
        self.clear();
        stats.reserve_evictions += 1;
    }

    pub fn accepts(&self, pid: u16) -> bool {
        self.pcr == Some(pid) || self.video.is_some_and(|v| v.0 == pid)
    }

    fn clear(&mut self) {
        self.last = None;
        self.ready.clear();
        self.open = None;
        self.bytes = 0;
    }

    fn push(
        &mut self,
        pid: u16,
        b: &[u8; 188],
        master: &Clock,
        offset: i64,
        stats: &mut Stats,
        quota: usize,
    ) -> Result<()> {
        let p = packet::Packet::parse(b)?;
        if p.cut {
            self.reset_headers();
            self.clear();
            if self.pcr == Some(pid) {
                self.clock = Clock::default();
            }
        }
        if self.pcr == Some(pid)
            && let Some(raw) = p.pcr
        {
            if self.clock.last.is_none() {
                // Ancrer les deux compteurs lors de leur première observation
                // commune. Ne jamais soustraire des PTS de domaines différents.
                self.clock.origin = master.origin + master.elapsed;
            }
            if let Err(e) = self.clock.apply(raw, &mut Stats::default()) {
                self.clock = Clock::default();
                return Err(e);
            }
        }
        let Some((_, codec)) = self.video.filter(|v| v.0 == pid) else {
            return Ok(());
        };
        if p.payload.is_empty() {
            return Ok(());
        }
        if let Some(last) = &self.last
            && p.cc != ((last[3] & 15) + 1) & 15
        {
            self.clear();
            stats.standby_losses += 1;
            if !p.start {
                return Ok(());
            }
        }
        self.last = Some(*b);
        if p.start {
            if let Some(mut prev) = self.open.take() {
                ensure!(
                    prev.expected.is_none_or(|n| n == prev.data.len()),
                    "PES de réserve incomplet"
                );
                // Les paramètres appartiennent à cette réserve et à cette PMT.
                // Une perte écarte les images dépendantes, sans effacer la
                // configuration du dernier accès complet de la même piste.
                if let Some(h) = &mut self.headers
                    && h.process(&mut prev, self.ready.is_empty())
                {
                    prev.expected = None;
                    stats.restored_headers += 1;
                }
                let key = random_access(codec, &prev.data);
                if key {
                    self.ready.clear();
                    self.bytes = prev.data.len();
                }
                if !self.ready.is_empty() || key {
                    self.ready.push(prev);
                } else {
                    self.bytes = 0;
                }
            }
            let pes = packet::pes(p.payload)?;
            let pts = self.clock.project_pts(pes.pts)? + offset;
            ensure!(
                pts.unsigned_abs() <= 604_800_000_000,
                "PTS de réserve hors limites"
            );
            if self.usage() + pes.data.len() > quota || self.ready.len() >= MAX_UNITS {
                self.evict(stats);
                if pes.data.len() > quota {
                    return Ok(());
                }
                self.last = Some(*b);
            }
            self.bytes += pes.data.len();
            self.open = Some(PesBuf {
                checkpoint: None,
                pid,
                codec,
                pts,
                expected: pes.expected,
                data: pes.data.to_vec(),
            });
        } else if self.open.is_some() && self.usage() + p.payload.len() > quota {
            self.evict(stats);
        } else if let Some(pes) = &mut self.open {
            self.bytes += p.payload.len();
            pes.data.extend_from_slice(p.payload);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn programs() -> BTreeMap<u16, Program> {
        (1..=8)
            .map(|n| {
                (
                    n,
                    Program {
                        pmt: 4096 + n,
                        version: Some(0),
                        pcr: Some(256 + n),
                        streams: vec![(256 + n, Codec::Hevc)],
                        announced: Vec::new(),
                    },
                )
            })
            .collect()
    }
    fn start(pool: &mut Pool, stats: &mut Stats) {
        let first = &include_bytes!("../../tests/flux/hevc.ts")[3 * 188..4 * 188];
        for i in 1..=8 {
            let mut raw: [u8; 188] = first.try_into().unwrap();
            raw[2] = i;
            pool.observe(256 + i as u16, &raw, &Clock::default(), 0, stats);
        }
    }

    #[test]
    fn eight_full_reserves_evict_only_the_gop_over_budget() {
        let mut pool = Pool::default();
        let mut stats = Stats::default();
        pool.configure(&programs(), None, true, &mut stats);
        start(&mut pool, &mut stats);
        let quota = pool.quota();
        let mut p = [42; 188];
        p[..4].copy_from_slice(&[0x47, 1, 1, 0x10]);
        let count = (quota - pool.slots[&1].bytes) / 184;
        for i in 1..=8 {
            p[2] = i;
            for step in 1..=count {
                p[3] = 16 | (step as u8 & 15);
                pool.observe(256 + i as u16, &p, &Clock::default(), 0, &mut stats);
            }
        }
        let total: usize = pool
            .slots
            .values()
            .map(|s| s.open.as_ref().unwrap().data.len())
            .sum();
        assert_eq!(total, stats.reserve_peak_bytes);
        assert!(total <= TOTAL && total > TOTAL - 8 * 184);
        p[3] = 16 | ((count + 1) as u8 & 15);
        pool.observe(264, &p, &Clock::default(), 0, &mut stats);
        assert_eq!(stats.reserve_evictions, 1);
        assert_eq!(pool.slots[&8].bytes, 0);
        assert!(pool.slots[&8].open.is_none());
        for i in 1..8 {
            let slot = pool.take(i);
            assert!(slot.bytes > quota - 184);
            assert!(random_access(Codec::Hevc, &slot.open.unwrap().data));
        }
        assert_eq!(pool.slots.len(), 1);
    }

    #[test]
    fn changed_pmt_or_removed_service_never_reuses_a_stale_gop() {
        let mut programs = programs();
        let mut pool = Pool::default();
        let mut stats = Stats::default();
        pool.configure(&programs, None, true, &mut stats);
        start(&mut pool, &mut stats);
        programs.remove(&1);
        programs.get_mut(&2).unwrap().version = Some(1);
        programs.get_mut(&3).unwrap().pmt = 6000;
        pool.configure(&programs, Some(4), true, &mut stats);
        assert!(!pool.slots.contains_key(&1) && !pool.slots.contains_key(&4));
        for n in 2..=3 {
            assert!(pool.slots[&n].open.is_none());
        }
        assert!(pool.slots[&5].open.is_some());
    }
}
