use anyhow::{Context, Result, bail, ensure};
mod access;
mod packet;
pub mod pcr;
mod psi;
mod standby;
pub(crate) const RESERVE_BYTES: usize = standby::TOTAL;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::io::Read;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Mpeg2,
    Avc,
    Hevc,
    Aac,
}

// Position reprise uniquement devant une suite PAT, PMT, image autonome avec PCR.
#[derive(Clone, Copy, Default)]
pub struct Checkpoint {
    pub byte: u64,
    ticks: i64,
    offset: i64,
    pub shift: i64,
}

pub struct Unit {
    pub floor: Option<i64>,
    pub default_audio: bool,
    pub checkpoint: Option<Checkpoint>,
    pub pid: u16,
    pub codec: Codec,
    pub pts: i64,
    pub data: Vec<u8>,
    pub asc: Option<[u8; 2]>,
    pub reset: bool,
}

#[derive(Default, Debug, Clone)]
pub struct Stats {
    pub psi_sections: u64,
    pub future_sections: u64,
    pub psi_abandoned: u64,
    pub psi_repeats: u64,
    pub multi_pat: u64,
    pub multi_pmt: u64,
    pub psi_errors: u64,
    pub psi_pending: usize,
    pub preroll_count: u64,
    pub preroll_bytes: u64,
    pub standby_losses: u64,
    pub reserve_peak: usize,
    pub reserve_peak_bytes: usize,
    pub reserve_overflow: usize,
    pub reserve_evictions: u64,
    pub repaired: u64,
    pub restored_headers: u64,
    pub reordered: u64,
    pub lost_access: u64,
    pub longest_recovery_us: i64,
    pub unresolved: Vec<u16>,
    pub handoffs: Vec<serde_json::Value>,
    pub pcr_handoffs: u64,
    pub pcr_shift_us: i64,
    pub dts_pcr_min_us: Option<i64>,
    pub dts_pcr_max_us: Option<i64>,
    pub gaps: u64,
    pub unaligned_bytes: u64,
    pub filtered_packets: u64,
    pub damaged: u64,
    pub duplicates: u64,
    pub discarded: u64,
    pub resumed: u64,
    pub packets: u64,
    pub pcr_pid: Option<u16>,
    pub version: Option<u8>,
    pub changes: u64,
    pub pat_version: Option<u8>,
    pub pat_changes: u64,
    pub table_events: Vec<serde_json::Value>,
    pub programs_added: u64,
    pub programs_removed: u64,
    pub pmt_moves: u64,
    pub switches: u64,
    pub audio_switches: u64,
    pub added: u64,
    pub removed: u64,
    pub remaps: u64,
    pub clock_changes: u64,
    pub pcr_reanchors: u64,
    pub pcr_count: u64,
    pub origin_90: i64,
    pub pcr_us: i64,
    pub max_gap_us: i64,
    pub discontinuities: u64,
    pub wraps: u64,
}

const PTS_MOD: u64 = 1 << 33;
const PCR_MOD: u64 = PTS_MOD * 300;
const MAX_PES: usize = 16 * 1024 * 1024;

// PCR = base * 300 + extension, en ticks à 27 MHz.
// Calcul signé avant division, notamment pour les images B et le passage par zéro.
fn signed_delta(new: u64, old: u64) -> i64 {
    let half = PCR_MOD as i64 / 2;
    (new as i64 - old as i64 + half).rem_euclid(PCR_MOD as i64) - half
}

#[derive(Default, Debug)]
struct Clock {
    last: Option<u64>,
    elapsed: i64,
    origin: i64,
}

impl Clock {
    fn apply(&mut self, ticks: u64, stats: &mut Stats) -> Result<()> {
        ensure!(ticks < PCR_MOD, "PCR hors limites");
        if let Some(old) = self.last {
            let step = signed_delta(ticks, old);
            ensure!(step >= 0, "Recul PCR sans discontinuité");
            stats.wraps += u64::from(ticks < old);
            stats.max_gap_us = stats.max_gap_us.max(step / 27);
            self.elapsed = self
                .elapsed
                .checked_add(step)
                .context("Horloge PCR excessive")?;
        }
        if stats.pcr_count == 0 {
            stats.origin_90 = (ticks / 300) as i64;
        }
        self.last = Some(ticks);
        stats.pcr_count += 1;
        stats.pcr_us = self.elapsed / 27;
        Ok(())
    }

    fn project_pts(&self, raw: u64) -> Result<i64> {
        let delta = signed_delta(raw * 300, self.last.context("PCR requis avant PTS")?);
        Ok(self
            .elapsed
            .checked_add(self.origin)
            .and_then(|v| v.checked_add(delta))
            .context("PTS excessif")?
            / 27)
    }
}

fn sample_rate(index: u8) -> Result<u32> {
    Ok(match index {
        0 => 96_000,
        1 => 88_200,
        2 => 64_000,
        3 => 48_000,
        4 => 44_100,
        5 => 32_000,
        6 => 24_000,
        7 => 22_050,
        8 => 16_000,
        9 => 12_000,
        10 => 11_025,
        11 => 8_000,
        12 => 7_350,
        _ => bail!("indice de fréquence AAC non supporté: {index}"),
    })
}

type AdtsFrame = (Vec<u8>, [u8; 2], u32);

fn parse_adts(mut data: &[u8]) -> Result<Vec<AdtsFrame>> {
    let mut out = Vec::new();
    while !data.is_empty() {
        ensure!(data.len() >= 7, "trame ADTS tronquée");
        ensure!(
            data[0] == 0xff && data[1] & 0xf6 == 0xf0,
            "synchronisation ADTS absente"
        );
        ensure!(
            data[2] >> 6 == 1 && data[6] & 3 == 0,
            "AAC-LC à un bloc requis"
        );
        let sf = (data[2] >> 2) & 15;
        let channels = (data[2] & 1) << 2 | data[3] >> 6;
        ensure!(
            (1..=2).contains(&channels),
            "canaux AAC non supportés: {channels}"
        );
        let rate = sample_rate(sf)?;
        let frame_len = (usize::from(data[3] & 3) << 11)
            | (usize::from(data[4]) << 3)
            | usize::from(data[5] >> 5);
        let header_len = if data[1] & 1 == 0 { 9 } else { 7 };
        ensure!(
            frame_len > header_len && frame_len <= data.len(),
            "longueur ADTS invalide"
        );
        let asc = [0x10 | (sf >> 1), ((sf & 1) << 7) | (channels << 3)];
        ensure!(out.len() < 8192, "Trop de trames par PES");
        out.push((data[header_len..frame_len].to_vec(), asc, rate));
        data = &data[frame_len..];
    }
    ensure!(!out.is_empty(), "PES audio sans trame ADTS");
    Ok(out)
}

struct PesBuf {
    checkpoint: Option<Checkpoint>,
    pid: u16,
    codec: Codec,
    pts: i64,
    expected: Option<usize>,
    data: Vec<u8>,
}

pub fn random_access(codec: Codec, data: &[u8]) -> bool {
    if codec == Codec::Aac {
        return false;
    }
    if codec == Codec::Mpeg2 {
        let mut sequence = false;
        for head in data.windows(6).filter(|n| n[..3] == [0, 0, 1]) {
            if head[3] == 0xb3 {
                sequence = true;
            }
            if head[3] == 0 {
                return sequence && head[5] & 0x38 == 8;
            }
        }
        return false;
    }
    let mut params = 0;
    for nal in data.windows(4).filter(|n| n[..3] == [0, 0, 1]) {
        let ty = if codec == Codec::Avc {
            nal[3] & 31
        } else {
            (nal[3] >> 1) & 63
        };
        params |= match (codec, ty) {
            (Codec::Avc, 7) | (Codec::Hevc, 33) => 1,
            (Codec::Avc, 8) | (Codec::Hevc, 34) => 2,
            (Codec::Hevc, 32) => 4,
            _ => 0,
        };
        if params == (if codec == Codec::Avc { 3 } else { 7 })
            && matches!((codec, ty), (Codec::Avc, 5) | (Codec::Hevc, 16..=21))
        {
            return true;
        }
    }
    false
}

#[derive(Clone, Copy, Default)]
pub struct Options {
    pub program: Option<u16>,
    pub recover: bool,
}

/// Piste telle que la table du programme l’annonce.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Announced {
    pub pid: u16,
    pub kind: u8,
    pub descriptors: Vec<u8>,
}

type Vet = fn(&[Announced]) -> Result<()>;

#[derive(Default)]
pub struct Program {
    pub pmt: u16,
    pub version: Option<u8>,
    pub pcr: Option<u16>,
    pub streams: Vec<(u16, Codec)>,
    pub announced: Vec<Announced>,
}

// Réaligner l'entrée par paquets complets. La recherche d'un nouveau début
// vérifie trois octets de synchronisation espacés de 188, jamais un 0x47 isolé.
struct Framing<R> {
    inner: R,
    ahead: VecDeque<[u8; 188]>,
    data: Vec<u8>,
    start: usize,
    end: usize,
    remaining: usize,
    skipped: u64,
    recover: bool,
    eof: bool,
}

impl<R: Read> Framing<R> {
    fn ready(&mut self) -> std::io::Result<()> {
        use std::io::{Error, ErrorKind};
        let mut scanned = 0;
        loop {
            if self.end - self.start < 4 * 188 && !self.eof {
                self.data.copy_within(self.start..self.end, 0);
                self.end -= self.start;
                self.start = 0;
                while self.end < 4 * 188 {
                    let n = self.inner.read(&mut self.data[self.end..])?;
                    if n == 0 {
                        self.eof = true;
                        break;
                    }
                    self.end += n;
                }
            }
            let data = &self.data[self.start..self.end];
            if data.is_empty() {
                return Ok(());
            }
            if data.len() < 188 {
                if self.recover {
                    // La coupure d’un direct tombe rarement sur une limite.
                    self.skipped += data.len() as u64;
                    self.start = self.end;
                    return Ok(());
                }
                return Err(Error::new(
                    ErrorKind::UnexpectedEof,
                    "Dernier paquet TS incomplet",
                ));
            }
            let aligned = |i: usize| {
                data.get(i) == Some(&0x47)
                    && data.get(i + 188) == Some(&0x47)
                    && data.get(i + 376) == Some(&0x47)
            };
            if !self.recover
                || (data[0] == 0x47
                    && (data.len() == 188 || data[188] == 0x47 || !(1..188).any(aligned)))
            {
                self.remaining = 188;
                return Ok(());
            }
            let skip = (1..=188).find(|&i| aligned(i)).unwrap_or(188);
            self.start += skip;
            self.skipped += skip as u64;
            scanned += skip;
            if scanned > 65536 {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    "Synchronisation TS introuvable",
                ));
            }
        }
    }
}

impl<R: Read> Framing<R> {
    fn next(&mut self) -> Result<Option<[u8; 188]>> {
        if let Some(raw) = self.ahead.pop_front() {
            return Ok(Some(raw));
        }
        self.read_raw()
    }

    fn read_raw(&mut self) -> Result<Option<[u8; 188]>> {
        self.ready()?;
        if self.remaining == 0 {
            return Ok(None);
        }
        let b = self.data[self.start..self.start + 188].try_into()?;
        self.start += 188;
        self.remaining = 0;
        Ok(Some(b))
    }
}

// Examiner uniquement le prochain paquet du même PID. Un tour complet
// du compteur ne doit pas transformer un paquet ultérieur en copie.
impl<R: Read> Framing<R> {
    fn repair(
        &mut self,
        raw: &mut [u8; 188],
        previous: Option<&[u8; 188]>,
        tables: &HashSet<u16>,
        stats: &mut Stats,
    ) -> Result<()> {
        let damaged = raw[1] & 128 != 0;
        let cc = raw[3] & 15;
        if raw[3] & 16 == 0 || (!damaged && previous.is_none_or(|p| cc != (((p[3] & 15) + 2) & 15)))
        {
            return Ok(());
        }
        let pid = u16::from_be_bytes([raw[1] & 31, raw[2]]);
        if damaged
            && let Some(prev) = previous
            && same_packet(raw, prev)
        {
            *raw = *prev;
            stats.repaired += 1;
            return Ok(());
        }
        if !damaged && packet::Packet::parse(raw).is_ok_and(|p| p.cut) {
            return Ok(());
        }
        for i in 0..32 {
            if i >= self.ahead.len() {
                let Some(next) = self.read_raw()? else {
                    break;
                };
                self.ahead.push_back(next);
            }
            let candidate = &mut self.ahead[i];
            let next = u16::from_be_bytes([candidate[1] & 31, candidate[2]]);
            if next == 0 || tables.contains(&next) || candidate[0] != 0x47 {
                break;
            }
            if next != pid {
                continue;
            }
            let Ok(parsed) = packet::Packet::parse(candidate) else {
                break;
            };
            if damaged {
                if same_packet(raw, candidate) {
                    *raw = *candidate;
                    stats.repaired += 1;
                }
            } else if !parsed.cut && !parsed.payload.is_empty() && (parsed.cc + 1) & 15 == cc {
                std::mem::swap(raw, candidate);
                stats.reordered += 1;
            }
            break;
        }
        Ok(())
    }
}

fn same_packet(damaged: &[u8; 188], clean: &[u8; 188]) -> bool {
    if damaged[1] & 127 != clean[1] || damaged[2..4] != clean[2..4] || clean[3] & 192 != 0 {
        return false;
    }
    if damaged[1] & 64 == 0 {
        return true;
    }
    let mut copy = *damaged;
    copy[1] &= 127;
    let times = |b: &[u8; 188]| {
        let p = packet::Packet::parse(b).ok()?;
        let pes = packet::pes(p.payload).ok()?;
        Some((pes.pts, pes.dts, p.pcr))
    };
    times(clean).is_some_and(|t| Some(t) == times(&copy))
}

fn access_hint(p: &[u8; 188]) -> bool {
    p[1] & 64 != 0 && p[3] & 32 != 0 && p[4] >= 1 && p[5] & 64 != 0
}

pub struct Demux<R: Read> {
    pub options: Options,
    /// Écarter ce qui précède la première image autonome.
    pub await_access: bool,
    /// Examine les pistes de la première table, avant d’attendre leurs données.
    pub vet: Option<Vet>,
    pub programs: BTreeMap<u16, Program>,
    pub selected: Option<u16>,
    waiting: HashSet<u16>,
    last_packets: HashMap<u16, [u8; 188]>,
    pub stats: Stats,
    pub streams: Vec<(u16, Codec)>,
    reader: Framing<R>,
    psi: psi::Psi,
    tables: HashSet<u16>,
    standby: standby::Pool,
    video_tail: VecDeque<i64>,
    recovery_since: HashMap<u16, i64>,
    parameters: access::Parameters,
    video_floor: Option<i64>,
    codecs: HashMap<u16, Codec>,
    logical: HashMap<u16, u16>,
    default_audio: Option<u16>,
    awaiting_pmt: bool,
    probe_clock: bool,
    multiplex: Option<u16>,
    continuity: HashMap<u16, u8>,
    clock: Clock,
    offset: Option<i64>,
    cadence: HashMap<u16, (i64, i64)>,
    pes: Vec<PesBuf>,
    pending: VecDeque<Unit>,
    reset_pending: HashSet<u16>,
    eof: bool,
    pat: Option<u64>,
    pmt: Option<u64>,
    base: u64,
}

impl<R: Read> Demux<R> {
    pub fn new(reader: R, options: Options) -> Self {
        let reader = Framing {
            inner: reader,
            ahead: VecDeque::new(),
            data: vec![0; 16384],
            recover: options.recover,
            start: 0,
            end: 0,
            remaining: 0,
            skipped: 0,
            eof: false,
        };
        Self {
            stats: Stats::default(),
            options,
            await_access: false,
            vet: None,
            programs: BTreeMap::new(),
            selected: None,
            waiting: HashSet::new(),
            last_packets: HashMap::new(),
            streams: Vec::new(),
            reader,
            psi: Default::default(),
            tables: Default::default(),
            standby: Default::default(),
            video_tail: VecDeque::new(),
            recovery_since: HashMap::new(),
            parameters: Default::default(),
            video_floor: None,
            codecs: HashMap::new(),
            logical: HashMap::new(),
            default_audio: None,
            awaiting_pmt: false,
            probe_clock: false,
            multiplex: None,
            continuity: HashMap::new(),
            clock: Clock::default(),
            offset: Some(0),
            cadence: HashMap::new(),
            pes: Vec::new(),
            pending: VecDeque::new(),
            reset_pending: HashSet::new(),
            eof: false,
            pat: None,
            pmt: None,
            base: 0,
        }
    }

    pub fn resume(&mut self, checkpoint: Checkpoint) {
        self.base = checkpoint.byte;
        self.clock.origin = checkpoint.ticks;
        self.offset = Some(checkpoint.offset);
    }

    fn lose(&mut self, pid: u16) {
        if let Some(p) = self
            .pes
            .iter()
            .find(|p| p.pid == pid && p.codec != Codec::Aac)
        {
            self.stats.lost_access += u64::from(random_access(p.codec, &p.data));
        }
        if self.codecs.get(&pid).is_some_and(|c| *c != Codec::Aac)
            && let Some(&cut) = self.video_tail.iter().max()
        {
            self.recovery_since.entry(pid).or_insert(cut);
        }
        let n = self.pes.len();
        self.pes.retain(|p| p.pid != pid);
        self.stats.discarded += (n - self.pes.len()) as u64;
        self.waiting.insert(pid);
    }

    fn take_reset(&mut self, pid: u16) -> bool {
        self.reset_pending.remove(&pid)
    }

    fn flush_pes(&mut self, pid: u16) -> Result<()> {
        let Some(idx) = self.pes.iter().position(|p| p.pid == pid) else {
            return Ok(());
        };
        let pes = self.pes.remove(idx);
        self.emit_pes(pes)
    }

    fn flush_all(&mut self) -> Result<()> {
        while !self.pes.is_empty() {
            let pes = self.pes.remove(0);
            self.emit_pes(pes)?;
        }
        Ok(())
    }

    fn emit_pes(&mut self, mut pes: PesBuf) -> Result<()> {
        let waiting = self.waiting.contains(&pes.pid);
        if self.options.recover && pes.codec != Codec::Aac {
            if pes.data.is_empty() || pes.expected.is_some_and(|n| n != pes.data.len()) {
                self.stats.discarded += 1;
                self.lose(pes.pid);
                return Ok(());
            }
            if self.parameters.process(&mut pes, waiting) {
                self.stats.restored_headers += 1;
                // La longueur indiquée par le transport a déjà été vérifiée.
                pes.expected = None;
            }
        }
        if waiting {
            if pes.codec != Codec::Aac && !random_access(pes.codec, &pes.data) {
                // Une PMT MPEG-2 peut masquer un flux AVC ou HEVC. Exiger un
                // jeu complet de paramètres et une entrée autonome avant
                // d'annoncer la contradiction, sans confondre une tranche isolée.
                if pes.codec == Codec::Mpeg2
                    && !pes.data.windows(4).any(|s| s == [0, 0, 1, 0])
                    && (random_access(Codec::Avc, &pes.data)
                        || random_access(Codec::Hevc, &pes.data))
                {
                    bail!("Codec vidéo incompatible avec l'annonce MPEG-2");
                }
                ensure!(
                    !self.await_access
                        || !self.video_tail.is_empty()
                        || !access::open_entry(pes.codec, &pes.data),
                    "Direct sans image IDR"
                );
                self.stats.discarded += 1;
                return Ok(());
            }
            if let Some(then) = self.recovery_since.remove(&pes.pid) {
                self.stats.longest_recovery_us = self.stats.longest_recovery_us.max(pes.pts - then);
            }
            self.waiting.remove(&pes.pid);
            self.reset_pending.insert(pes.pid);
            self.stats.resumed += 1;
        }
        ensure!(!pes.data.is_empty(), "PES vide sur PID {}", pes.pid);
        ensure!(
            pes.expected.is_none_or(|n| n == pes.data.len()),
            "Longueur PES incorrecte sur PID {}",
            pes.pid
        );
        let pts = pes.pts;
        let logical = self.logical.get(&pes.pid).copied().unwrap_or(pes.pid);
        match pes.codec {
            Codec::Mpeg2 | Codec::Avc | Codec::Hevc => {
                let reset = self.take_reset(pes.pid);
                if self.video_tail.len() == 32 {
                    self.video_tail.pop_front();
                }
                self.video_tail.push_back(pts);
                self.pending.push_back(Unit {
                    floor: self.video_floor,
                    default_audio: false,
                    checkpoint: pes.checkpoint,
                    pid: logical,
                    codec: pes.codec,
                    pts,
                    data: pes.data,
                    asc: None,
                    reset,
                });
            }
            Codec::Aac => {
                let frames = parse_adts(&pes.data)?;
                let rate = frames[0].2;
                for (i, (frame, asc, hz)) in frames.into_iter().enumerate() {
                    ensure!(hz == rate, "Fréquence AAC variable");
                    let offset = (i as i128 * 1024 * 1_000_000 / i128::from(rate)) as i64;
                    let reset = self.take_reset(pes.pid);
                    self.pending.push_back(Unit {
                        floor: None,
                        default_audio: self.default_audio == Some(logical),
                        checkpoint: None,
                        pid: logical,
                        codec: Codec::Aac,
                        pts: pts.saturating_add(offset),
                        data: frame,
                        asc: Some(asc),
                        reset,
                    });
                }
            }
        }
        Ok(())
    }

    fn prepare_standby(&mut self) {
        if self.options.program.is_none() {
            self.standby.configure(
                &self.programs,
                self.selected,
                self.options.recover,
                &mut self.stats,
            );
        }
    }

    fn handoff(&mut self, number: u16) -> Result<()> {
        let mut spare = self.standby.take(number);
        let p = &self.programs[&number];
        let available = spare.number == number
            && p.version.is_some()
            && spare.matches(p)
            && spare.clock.last.is_some();
        // Une référence P déjà reçue peut précéder une image B encore
        // manquante. Fermer l'ancienne piste au premier trou que la réserve
        // peut réellement remplir, et non au plus grand PTS observé.
        self.video_floor = self.video_tail.iter().max().map(|t| t + 1);
        if available {
            if let Some(key) = spare.ready.first().or(spare.open.as_ref())
                && random_access(key.codec, &key.data)
            {
                let tail = self.video_tail.make_contiguous();
                tail.sort_unstable();
                // Les images B peuvent encore être en transit dans les deux
                // programmes. Ne couper que sur une cadence locale établie.
                if let Some(step) = self
                    .codecs
                    .iter()
                    .find(|(_, c)| **c != Codec::Aac)
                    .and_then(|(pid, _)| self.cadence.get(pid))
                    .map(|&(_, d)| d)
                    .filter(|&d| d > 0)
                    && let Some(gap) = tail
                        .windows(2)
                        .rev()
                        .find(|w| w[1] - w[0] > step + step / 2 && w[0] + step >= key.pts - 1)
                {
                    self.video_floor = Some(gap[0] + 1);
                }
            }
            self.stats.pcr_handoffs += 1;
            if let (Some(a), Some(b)) = (spare.clock.last, self.clock.last) {
                self.stats.pcr_shift_us = (signed_delta(a, b)
                    - (spare.clock.elapsed + spare.clock.origin
                        - self.clock.elapsed
                        - self.clock.origin))
                    / 27;
            }
            self.clock = spare.clock;
        }
        if self.stats.handoffs.len() < 64 {
            self.stats.handoffs.push(serde_json::json!({"packet":self.stats.packets,"program":number,"pcr_ready":available,
                "bytes":if available{spare.bytes}else{0},
                "random_access":available && spare.ready.first().or(spare.open.as_ref()).is_some_and(|p|random_access(p.codec,&p.data))}));
        }
        self.video_tail.clear();
        // Une PMT déjà validée reste utilisable dès la publication de la PAT.
        if let Some(version) = p.version {
            self.apply_pmt(
                version,
                p.pcr.context("PMT sans PID PCR")?,
                p.streams.clone(),
            )?;
        }
        self.probe_clock = !available;
        if available && let Some((pid, _)) = spare.video {
            self.parameters = spare.headers.take().unwrap_or_default();
            self.waiting.insert(pid);
            if let Some(cut) = self.video_floor {
                self.recovery_since.insert(pid, cut - 1);
            }
            if let Some(b) = spare.last {
                self.continuity.insert(pid, b[3] & 15);
                self.last_packets.insert(pid, b);
            }
            self.stats.preroll_bytes += spare.bytes as u64;
            self.stats.preroll_count += spare.ready.len() as u64 + u64::from(spare.open.is_some());
            for pes in spare.ready {
                self.emit_pes(pes)?;
            }
            if let Some(pes) = spare.open.take() {
                self.pes.push(pes);
            }
        }
        Ok(())
    }

    fn apply_pat(&mut self, pat: psi::Table) -> Result<()> {
        let version = pat.version;
        let initial = self.multiplex.is_none();
        ensure!(
            self.multiplex.is_none_or(|id| id == pat.id),
            "Identifiant du multiplex modifié"
        );
        let mut routes = BTreeMap::new();
        let mut first = None;
        for (number, pid) in pat.routes {
            first.get_or_insert(number);
            ensure!(
                (32..8191).contains(&pid) && routes.insert(number, pid).is_none(),
                "Route PAT invalide ou dupliquée"
            );
        }
        let first = first.context("PAT sans programme")?;
        if self.stats.pat_version == Some(version) {
            ensure!(
                routes.len() == self.programs.len()
                    && routes
                        .iter()
                        .all(|(n, p)| self.programs.get(n).is_some_and(|r| r.pmt == *p)),
                "PAT modifiée sans changement de version"
            );
            return Ok(());
        }
        let selected = self
            .options
            .program
            .or(self.selected.filter(|n| routes.contains_key(n)))
            .unwrap_or(first);
        ensure!(
            routes.contains_key(&selected),
            "Programme MPEG-TS {selected} absent de la PAT"
        );
        if !initial {
            self.stats.pat_changes += 1;
            if self.stats.table_events.len() < 64 {
                self.stats.table_events.push(serde_json::json!({
                    "packet": self.stats.packets, "pat": version, "program": selected, "routes": routes
                }));
            }
            let switched = self.selected != Some(selected);
            self.stats.switches += u64::from(switched);
            if switched || self.programs[&selected].pmt != routes[&selected] {
                self.flush_all()?;
                self.awaiting_pmt = true;
                self.pmt = None;
            }
        }
        let mut old = std::mem::take(&mut self.programs);
        for (number, pmt) in routes {
            let program = match old.remove(&number) {
                Some(p) if p.pmt == pmt => p,
                other => {
                    if !initial {
                        self.stats.pmt_moves += u64::from(other.is_some());
                        self.stats.programs_added += u64::from(other.is_none());
                    }
                    self.continuity.remove(&pmt);
                    self.last_packets.remove(&pmt);
                    Program {
                        pmt,
                        ..Default::default()
                    }
                }
            };
            self.programs.insert(number, program);
        }
        self.stats.programs_removed += old.len() as u64;
        self.psi.activated(0, pat.id, version, &mut self.stats);
        self.stats.pat_version = Some(version);
        self.multiplex = Some(pat.id);
        let switched = self.selected.is_some_and(|n| n != selected);
        self.selected = Some(selected);
        self.tables = self.programs.values().map(|p| p.pmt).collect();
        self.psi.retain(&self.programs);
        if switched {
            self.handoff(selected)?;
        }
        self.prepare_standby();
        Ok(())
    }

    fn retire(&mut self, pid: u16) -> Result<()> {
        self.flush_pes(pid)?;
        self.continuity.remove(&pid);
        self.last_packets.remove(&pid);
        self.waiting.remove(&pid);
        self.reset_pending.remove(&pid);
        self.cadence.remove(&pid);
        self.recovery_since.remove(&pid);
        Ok(())
    }

    // Conserver les correspondances certaines avant de rapprocher, par type,
    // les pistes restantes. Plusieurs remplacements simultanés sont ambigus.
    fn apply_pmt(&mut self, version: u8, clock: u16, streams: Vec<(u16, Codec)>) -> Result<()> {
        ensure!(!streams.is_empty(), "Aucune piste TS reconnue");
        let codecs: HashMap<_, _> = streams.iter().copied().collect();
        ensure!(codecs.len() == streams.len(), "PID en double");
        if !self.awaiting_pmt && self.stats.version == Some(version) {
            ensure!(
                self.stats.pcr_pid == Some(clock) && self.codecs == codecs,
                "PMT modifiée sans changement de version"
            );
            return Ok(());
        }
        self.awaiting_pmt = false;
        self.parameters = Default::default();
        if self.stats.version.is_some() {
            ensure!(
                streams.iter().all(|(p, c)| self
                    .codecs
                    .get(p)
                    .is_none_or(|old| (*c == Codec::Aac) == (*old == Codec::Aac))),
                "PID réutilisé entre audio et vidéo"
            );
            self.stats.changes += 1;
            if self.stats.pcr_pid != Some(clock) {
                self.stats.clock_changes += 1;
                self.probe_clock = true;
            }
            let mut ids = HashMap::new();
            for audio in [false, true] {
                let mut lost = Vec::new();
                for (&pid, &codec) in &self.codecs {
                    if (codec == Codec::Aac) != audio {
                        continue;
                    }
                    if codecs
                        .get(&pid)
                        .is_some_and(|c| (*c == Codec::Aac) == audio)
                    {
                        ids.insert(pid, self.logical[&pid]);
                        if codecs[&pid] != codec {
                            lost.push(pid);
                        }
                    } else {
                        lost.push(pid);
                    }
                }
                let mut fresh = streams
                    .iter()
                    .filter(|(p, c)| (*c == Codec::Aac) == audio && !ids.contains_key(p))
                    .map(|(p, _)| *p)
                    .collect::<Vec<_>>();
                let changed = lost
                    .iter()
                    .copied()
                    .filter(|pid| ids.contains_key(pid))
                    .collect::<Vec<_>>();
                lost.retain(|pid| !ids.contains_key(pid));
                for pid in changed {
                    self.retire(pid)?;
                    self.waiting.insert(pid);
                }
                if !fresh.is_empty() && !lost.is_empty() {
                    ensure!(
                        lost.len() == 1 && fresh.len() == 1,
                        "Réaffectation de PID ambiguë"
                    );
                    let old = lost.remove(0);
                    let new = fresh.remove(0);
                    ids.insert(new, self.logical[&old]);
                    let cadence = self.cadence.get(&old).copied();
                    self.retire(old)?;
                    if let Some(value) = cadence {
                        self.cadence.insert(new, value);
                    }
                    self.continuity.remove(&new);
                    self.stats.remaps += 1;
                    if !audio {
                        self.waiting.insert(new);
                    }
                }
                for old in lost {
                    self.retire(old)?;
                    self.stats.removed += 1;
                }
                for new in fresh {
                    ids.insert(new, new);
                    self.continuity.remove(&new);
                    self.waiting.insert(new);
                    self.stats.added += 1;
                }
            }
            ensure!(
                ids.values().collect::<HashSet<_>>().len() == ids.len(),
                "Collision d’identifiants de piste"
            );
            self.logical = ids;
        } else {
            self.logical = codecs.keys().map(|&pid| (pid, pid)).collect();
            if self.await_access {
                let video = streams.iter().filter(|(_, c)| *c != Codec::Aac);
                self.waiting.extend(video.map(|(pid, _)| *pid));
                ensure!(!self.waiting.is_empty(), "Codec vidéo du direct inconnu");
            }
        }
        self.streams = streams
            .iter()
            .map(|(pid, c)| (self.logical[pid], *c))
            .collect();
        // Figé sur chaque unité avant sa mise en file, ce choix reste valable
        // même si une autre PMT est déjà arrivée au moment de la lecture.
        if self
            .default_audio
            .is_none_or(|pid| !self.streams.contains(&(pid, Codec::Aac)))
        {
            let next = self
                .streams
                .iter()
                .find(|(_, c)| *c == Codec::Aac)
                .map(|p| p.0);
            self.stats.audio_switches += u64::from(self.default_audio.is_some() && next.is_some());
            self.default_audio = next;
        }
        if self.stats.version.is_some() && self.stats.table_events.len() < 64 {
            self.stats.table_events.push(serde_json::json!({
                "packet": self.stats.packets, "pmt": version, "pcr_pid": clock,
                "tracks": streams.iter().map(|(pid,c)|serde_json::json!({
                    "pid":pid,"id":self.logical[pid],"codec":format!("{c:?}")
                })).collect::<Vec<_>>()
            }));
        }
        self.stats.version = Some(version);
        self.stats.pcr_pid = Some(clock);
        self.codecs = codecs;
        Ok(())
    }

    fn read_psi(&mut self, pid: u16, packet: &packet::Packet) -> Result<()> {
        let tables = match self
            .psi
            .push(pid, packet.start, packet.payload, &mut self.stats)
        {
            Ok(tables) => tables,
            Err(_) if self.options.recover => {
                self.stats.psi_errors += 1;
                self.psi.reset(pid);
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        for t in tables {
            let position = t.single_packet.then_some(self.stats.packets);
            if pid == 0 {
                self.pat = position;
                self.apply_pat(t)?;
            } else if let Some(program) = self.programs.get_mut(&t.id).filter(|p| p.pmt == pid) {
                if program.version == Some(t.version) {
                    ensure!(
                        program.pcr == t.pcr && program.streams == t.streams,
                        "PMT modifiée sans changement de version"
                    );
                }
                self.psi.activated(pid, t.id, t.version, &mut self.stats);
                program.version = Some(t.version);
                program.pcr = t.pcr;
                program.streams.clone_from(&t.streams);
                program.announced = t.announced;
                if Some(t.id) == self.selected {
                    if let Some(vet) = self.vet.take() {
                        vet(&program.announced)?;
                    }
                    self.pmt = position;
                    self.apply_pmt(t.version, t.pcr.context("PMT sans PID PCR")?, t.streams)?;
                } else {
                    self.prepare_standby();
                }
            }
        }
        Ok(())
    }

    pub fn next_unit(&mut self) -> Result<Option<Unit>> {
        loop {
            if let Some(unit) = self.pending.pop_front() {
                return Ok(Some(unit));
            }
            if self.eof {
                return Ok(None);
            }
            let Some(mut raw) = self.reader.next()? else {
                self.stats.psi_pending = self.psi.unfinished();
                ensure!(
                    self.stats.version.is_some(),
                    "PAT ou PMT incomplète en fin de flux"
                );
                self.eof = true;
                ensure!(!self.awaiting_pmt, "Nouvelle PMT absente en fin de flux");
                self.flush_all()?;
                if !self.waiting.is_empty() {
                    ensure!(
                        self.options.recover,
                        "Fin du TS avant récupération d’une piste"
                    );
                    self.stats.unresolved = self.waiting.iter().copied().collect();
                    self.stats.unresolved.sort_unstable();
                }
                continue;
            };
            self.stats.packets += 1;
            self.stats.unaligned_bytes = self.reader.skipped;
            ensure!(raw[0] == 0x47, "Synchronisation TS absente");
            let pid = u16::from_be_bytes([raw[1] & 31, raw[2]]);
            let table = pid == 0 || self.tables.contains(&pid);
            let selected = !self.awaiting_pmt && self.codecs.contains_key(&pid);
            let clock = !self.awaiting_pmt && Some(pid) == self.stats.pcr_pid;
            if self.options.recover && !table && (selected || self.standby.has_video(pid)) {
                let prev = if selected {
                    self.last_packets.get(&pid)
                } else {
                    self.standby.previous(pid)
                };
                self.reader
                    .repair(&mut raw, prev, &self.tables, &mut self.stats)?;
            }
            if !table {
                self.standby.observe(
                    pid,
                    &raw,
                    &self.clock,
                    self.offset.unwrap_or_default(),
                    &mut self.stats,
                );
            }
            if !selected && !clock && !table {
                self.stats.filtered_packets += u64::from((32..8191).contains(&pid));
                continue;
            }
            if (self.options.recover || table) && self.last_packets.get(&pid) == Some(&raw) {
                self.stats.duplicates += 1;
                continue;
            }
            let packet = match packet::Packet::parse(&raw) {
                Ok(p) => p,
                Err(_) if self.options.recover && raw[1] & 128 != 0 => {
                    self.stats.damaged += 1;
                    if selected {
                        if raw[1] & 64 != 0
                            && self
                                .continuity
                                .get(&pid)
                                .is_some_and(|cc| (cc + 1) & 15 == raw[3] & 15)
                        {
                            self.flush_pes(pid)?;
                        }
                        self.stats.lost_access += u64::from(access_hint(&raw));
                        self.lose(pid);
                    }
                    if table {
                        self.psi.reset(pid);
                    }
                    self.last_packets.remove(&pid);
                    self.continuity.remove(&pid);
                    continue;
                }
                Err(e) => return Err(e.context(format!("sur PID {pid}"))),
            };
            if packet.cut {
                self.continuity.remove(&pid);
                self.last_packets.remove(&pid);
                if table {
                    self.psi.reset(pid);
                }
                if clock && self.clock.last.is_some() {
                    self.flush_all()?;
                    self.stats.discontinuities += 1;
                    self.clock = Clock::default();
                    self.offset = None;
                    self.standby = Default::default();
                    self.parameters = Default::default();
                    self.prepare_standby();
                    self.reset_pending.extend(self.codecs.keys().copied());
                }
            }
            if !packet.payload.is_empty() {
                if let Some(prev) = self.continuity.insert(pid, packet.cc)
                    && packet.cc != (prev + 1) & 15
                {
                    ensure!(
                        self.options.recover,
                        "rupture compteur de continuité sur PID {pid}"
                    );
                    self.stats.gaps += 1;
                    if selected {
                        self.lose(pid);
                    }
                    if table {
                        self.psi.reset(pid);
                    }
                }
                if self.options.recover || table {
                    self.last_packets.insert(pid, raw);
                }
            }
            if clock && let Some(raw) = packet.pcr {
                // Après déplacement du PID, un compteur peut repartir d'une
                // autre origine. Ne pas masquer les reculs en régime établi.
                if std::mem::take(&mut self.probe_clock)
                    && let Some(old) = self.clock.last
                    && !(0..=13_500_000).contains(&signed_delta(raw, old))
                {
                    self.clock.last = None;
                    self.offset = None;
                    self.stats.pcr_reanchors += 1;
                }
                self.clock.apply(raw, &mut self.stats)?;
            }
            if packet.payload.is_empty() {
                continue;
            }
            if table {
                self.read_psi(pid, &packet)?;
                continue;
            }
            let Some(codec) = self.codecs.get(&pid).copied() else {
                continue;
            };
            if packet.start {
                self.flush_pes(pid)?;
                let pes = match packet::pes(packet.payload) {
                    Ok(p) if self.clock.last.is_some() || !self.options.recover => p,
                    _ if self.options.recover => {
                        self.stats.discarded += 1;
                        self.stats.lost_access += u64::from(access_hint(&raw));
                        self.lose(pid);
                        continue;
                    }
                    Err(e) => return Err(e),
                    Ok(p) => p,
                };
                let dts = self.clock.project_pts(pes.dts)?;
                let lead =
                    signed_delta(pes.dts * 300, self.clock.last.context("PCR absente")?) / 27;
                self.stats.dts_pcr_min_us =
                    Some(self.stats.dts_pcr_min_us.map_or(lead, |t| t.min(lead)));
                self.stats.dts_pcr_max_us =
                    Some(self.stats.dts_pcr_max_us.map_or(lead, |t| t.max(lead)));
                // Après une coupure, estimer le DTS suivant sur la première piste
                // et appliquer le même décalage aux autres pour préserver la synchro.
                let prev = self.cadence.get(&pid).copied();
                let offset = *self
                    .offset
                    .get_or_insert_with(|| prev.map_or(0, |(t, step)| t + step - dts));
                let current = dts + offset;
                self.cadence.insert(
                    pid,
                    (current, prev.map_or(0, |(t, _)| (current - t).max(0))),
                );
                let pts = self.clock.project_pts(pes.pts)? + offset;
                ensure!(pts.unsigned_abs() <= 604_800_000_000, "PTS TS hors limites");
                let expected = pes.expected;
                let n = self.stats.packets;
                let checkpoint = if codec != Codec::Aac
                    && self.stats.changes == 0
                    && self.stats.pat_changes == 0
                    && self.stats.unaligned_bytes == 0
                    && self.programs.len() == 1
                    && n >= 3
                    && self.pat == Some(n - 2)
                    && self.pmt == Some(n - 1)
                    && self.stats.pcr_pid == Some(pid)
                    && packet.pcr.is_some()
                    && self
                        .streams
                        .iter()
                        .filter(|(_, c)| *c != Codec::Aac)
                        .count()
                        == 1
                    && self.pes.iter().all(|p| p.expected == Some(p.data.len()))
                {
                    Some(Checkpoint {
                        byte: self.base + (n - 3) * 188,
                        ticks: self.clock.origin + self.clock.elapsed,
                        offset,
                        shift: 0,
                    })
                } else {
                    None
                };
                self.pes.push(PesBuf {
                    checkpoint,
                    pid,
                    codec,
                    pts,
                    expected,
                    data: pes.data.to_vec(),
                });
            } else {
                let Some(buf) = self.pes.iter_mut().rev().find(|b| b.pid == pid) else {
                    if self.waiting.contains(&pid) {
                        continue;
                    }
                    bail!("continuation PES sans début sur PID {pid}");
                };
                let data = packet.payload;
                ensure!(
                    buf.data.len() + data.len() <= MAX_PES,
                    "PES volumineux sur PID {pid}"
                );
                buf.data.extend_from_slice(data);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adts_frame(payload: &[u8], sf: u8, channels: u8) -> Vec<u8> {
        let frame_len = 7 + payload.len();
        vec![
            0xFF,
            0xF1,
            0x40 | (sf << 2) | (channels >> 2),
            ((channels & 3) << 6) | (((frame_len >> 11) & 3) as u8),
            (frame_len >> 3) as u8,
            ((frame_len & 7) << 5 | 31) as u8,
            0xFC,
        ]
        .into_iter()
        .chain(payload.iter().copied())
        .collect()
    }

    #[test]
    fn pcr_extension_and_wrap() -> Result<()> {
        let mut clock = Clock::default();
        let mut s = Stats::default();
        assert!(clock.project_pts(0).is_err());
        clock.apply(PCR_MOD - 27_000_000 / 2 + 54, &mut s)?;
        assert_eq!(clock.project_pts(0)?, 499998);
        clock.apply(27_000_000 / 2 + 54, &mut s)?;
        assert_eq!((s.wraps, s.pcr_us, s.max_gap_us), (1, 1_000_000, 1_000_000));
        assert!(clock.apply(1, &mut s).is_err());
        Ok(())
    }

    #[test]
    fn pts_projection_around_pcr_and_wrap() -> Result<()> {
        let mut clock = Clock::default();
        clock.apply((PTS_MOD - 90) * 300, &mut Stats::default())?;
        assert_eq!(clock.project_pts(PTS_MOD - 90)?, 0);
        assert_eq!(clock.project_pts(PTS_MOD - 180)?, -1000);
        assert_eq!(clock.project_pts(90)?, 2000);
        Ok(())
    }

    #[test]
    fn aac_multiple_frames_and_asc() {
        let mut data = adts_frame(&[1, 2, 3], 4, 2);
        data.extend(adts_frame(&[4, 5], 4, 2));
        let frames = parse_adts(&data).unwrap();
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].0, vec![1, 2, 3]);
        assert_eq!(frames[1].0, vec![4, 5]);
        // AAC-LC (type 2), 44 100, stéréo.
        assert_eq!(frames[0].1, [0x12, 0x10]);
        assert_eq!(frames[0].2, 44_100);
        let mut demux = Demux::new(&[][..], Default::default());
        demux
            .emit_pes(PesBuf {
                checkpoint: None,
                pid: 257,
                codec: Codec::Aac,
                pts: 101,
                expected: None,
                data: data.repeat(50),
            })
            .unwrap();
        assert_eq!(demux.pending[1].pts, 101 + 23_219);
        assert_eq!(
            demux.pending[99].pts,
            101 + 99 * 1024i64 * 1_000_000 / 44100
        );
    }

    #[test]
    fn aac_truncated_and_unsupported() {
        let mut bad = adts_frame(&[1, 2, 3], 4, 2);
        bad.truncate(9);
        assert!(parse_adts(&bad).is_err());
        assert!(parse_adts(&[0, 1, 2]).is_err());
        // Profil non AAC-LC.
        let mut f = adts_frame(&[9], 4, 2);
        f[2] = 0x00;
        assert!(parse_adts(&f).is_err());
        let mut f = adts_frame(&[9], 4, 2);
        f[6] |= 1;
        assert!(parse_adts(&f).is_err());
        let f = adts_frame(&[9], 4, 3);
        assert!(parse_adts(&f).is_err());
    }
}
