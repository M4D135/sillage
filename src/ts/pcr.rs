//! Comparaison entre l'horloge de l'émetteur et les instants de réception TS.
//! Aucun appel à l'horloge de la machine pendant l'analyse hors ligne.
use super::{packet::Packet, signed_delta};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::collections::VecDeque;

#[derive(Default)]
struct Fit {
    n: u64,
    start: u64,
    ns: u64,
    ticks: i64,
    last: Option<u64>,
    // Régression centrée de l'erreur cumulée sur la durée de réception.
    x: f64,
    y: f64,
    xx: f64,
    xy: f64,
    yy: f64,
}

impl Fit {
    fn sample(&mut self, at: u64, pcr: u64) -> Result<bool> {
        let mut wrap = false;
        if let Some(old) = self.last {
            let d = signed_delta(pcr, old);
            ensure!(d >= 0, "Recul PCR sans discontinuité");
            self.ticks = self
                .ticks
                .checked_add(d)
                .ok_or_else(|| anyhow::anyhow!("Durée PCR excessive"))?;
            wrap = pcr < old;
        } else {
            self.start = at;
        }
        self.last = Some(pcr);
        self.ns = at - self.start;
        self.n += 1;
        let x = self.ns as f64;
        let y = self.error_ns();
        let dx = x - self.x;
        let dy = y - self.y;
        self.x += dx / self.n as f64;
        self.y += dy / self.n as f64;
        self.xx += dx * (x - self.x);
        self.xy += dx * (y - self.y);
        self.yy += dy * (y - self.y);
        Ok(wrap)
    }
    fn error_ns(&self) -> f64 {
        (i128::from(self.ticks) * 1000 - i128::from(self.ns) * 27) as f64 / 27.0
    }
    fn slope(&self) -> Option<f64> {
        (self.n >= 32 && self.ns >= 60_000_000_000 && self.xx > 0.0).then(|| self.xy / self.xx)
    }
}

// Une livraison tardive réduit l'avance PCR sur la réception. Retenir
// par seconde PCR la plus grande avance. On utilise les dates de la paire
// retenue, jamais une date arrondie à la frontière de la seconde.
#[derive(Default)]
struct LowDelay {
    fit: Fit,
    second: i64,
    best: Option<(u64, u64, f64)>,
    window: VecDeque<(u64, i64)>,
}

fn ppm_between((rx, tick): (u64, i64), (later, end): (u64, i64)) -> Option<f64> {
    let elapsed = later - rx;
    let delta = i128::from(end - tick) * 1000 - 27 * i128::from(elapsed);
    (elapsed != 0).then(|| delta as f64 * 1e6 / (27.0 * elapsed as f64))
}

impl LowDelay {
    // Une attente au début raccourcit le temps reçu et augmente la pente.
    // Une attente à la fin la réduit. Pour chaque départ, prendre la plus
    // grande pente vers le dernier tiers, puis le minimum entre les départs.
    // On retrouve le rythme exact si le délai minimal est atteint dans
    // chacun des deux tiers extrêmes et que le rythme ne varie pas.
    fn envelope_ppm(&self) -> Option<f64> {
        let w = &self.window;
        let &(rx, first) = w.front()?;
        let &(later, last) = w.back()?;
        if w.len() < 32 || later - rx < 60_000_000_000 {
            return None;
        }
        let third = (last - first) / 3;
        w.iter()
            .take_while(|p| p.1 - first <= third)
            .filter_map(|&a| {
                w.iter()
                    .rev()
                    .take_while(|p| last - p.1 <= third)
                    .filter_map(|&b| ppm_between(a, b))
                    .max_by(f64::total_cmp)
            })
            .min_by(f64::total_cmp)
    }

    // Estimateur de Theil-Sen. Un blocage du récepteur peut retarder toutes
    // les arrivées de plusieurs secondes consécutives. La médiane des pentes
    // limite leur poids. Le calcul par paires a lieu uniquement au bilan.
    fn robust_ppm(&self) -> Option<f64> {
        let w = &self.window;
        if w.len() < 32 || w.back()?.0 - w.front()?.0 < 60_000_000_000 {
            return None;
        }
        let mut slopes = Vec::with_capacity(w.len() * (w.len() - 1) / 2);
        for (i, &a) in w.iter().enumerate() {
            slopes.extend(w.iter().skip(i + 1).filter_map(|&b| ppm_between(a, b)));
        }
        let n = slopes.len();
        let (left, mid, _) = slopes.select_nth_unstable_by(n / 2, f64::total_cmp);
        Some(if n.is_multiple_of(2) {
            (*mid + left.iter().copied().max_by(f64::total_cmp)?) / 2.0
        } else {
            *mid
        })
    }

    fn observe(&mut self, full: &Fit, rx: u64, pcr: u64) -> Result<()> {
        let second = full.ticks / 27_000_000;
        if self.second != second {
            if let Some((at, raw, _)) = self.best.take() {
                self.fit.sample(at, raw)?;
                let ticks = self.fit.ticks;
                while self
                    .window
                    .front()
                    .is_some_and(|&(_, old)| ticks - old >= 240 * 27_000_000)
                {
                    self.window.pop_front();
                }
                self.window.push_back((at, ticks));
            }
            self.second = second;
        }
        let lead = full.error_ns();
        if self.best.is_none_or(|(_, _, max)| lead > max) {
            self.best = Some((rx, pcr, lead));
        }
        Ok(())
    }
}

/// Mesure à mémoire constante pour un PID PCR fixé. Chaque nouvelle
/// discontinuité signale un changement de référence temporelle.
pub struct PcrMonitor {
    pid: u16,
    fit: Fit,
    low_delay: LowDelay,
    recent: Fit,
    next: Fit,
    arrival: Option<u64>,
    packets: u64,
    wraps: u64,
    cuts: u64,
    damaged: u64,
    duplicates: u64,
    last: Option<[u8; 188]>,
}

impl PcrMonitor {
    pub fn new(pid: u16) -> Result<Self> {
        ensure!((32..8191).contains(&pid), "PID PCR hors limites");
        Ok(Self {
            pid,
            fit: Fit::default(),
            low_delay: LowDelay::default(),
            recent: Fit::default(),
            next: Fit::default(),
            arrival: None,
            packets: 0,
            wraps: 0,
            cuts: 0,
            damaged: 0,
            duplicates: 0,
            last: None,
        })
    }

    /// Horodater à la réception du paquet complet, avant décodage. Les
    /// instants du même lot peuvent être égaux mais jamais décroissants.
    pub fn push(&mut self, raw: &[u8; 188], rx_ns: u64) -> Result<()> {
        ensure!(raw[0] == 0x47, "Synchronisation TS absente");
        ensure!(
            self.arrival.is_none_or(|prev| prev <= rx_ns),
            "Retour de l'horloge de réception"
        );
        self.arrival = Some(rx_ns);
        self.packets += 1;
        if u16::from_be_bytes([raw[1] & 31, raw[2]]) != self.pid {
            return Ok(());
        }
        if raw[1] & 128 != 0 {
            self.damaged += 1;
            return Ok(());
        }
        if self.last.as_ref() == Some(raw) {
            self.duplicates += 1;
            return Ok(());
        }
        let p = Packet::parse(raw)?;
        self.last = Some(*raw);
        if p.cut {
            self.cuts += 1;
            self.fit = Fit::default();
            self.low_delay = LowDelay::default();
            self.recent = Fit::default();
            self.next = Fit::default();
        }
        if let Some(pcr) = p.pcr {
            self.wraps += u64::from(self.fit.sample(rx_ns, pcr)?);
            self.low_delay.observe(&self.fit, rx_ns, pcr)?;
            // Deux fenêtres décalées d'une minute permettent de suivre un
            // changement de pente sans stocker les paquets ni leurs dates.
            self.recent.sample(rx_ns, pcr)?;
            if self.recent.ns >= 60_000_000_000 {
                self.next.sample(rx_ns, pcr)?;
                if self.next.ns >= 60_000_000_000 {
                    self.recent = std::mem::take(&mut self.next);
                    self.next.sample(rx_ns, pcr)?;
                }
            }
        }
        Ok(())
    }

    /// Durée PCR relative corrigée de sa pente par rapport à la réception.
    /// La correction n'est disponible qu'après une minute et 32 observations.
    pub fn corrected_elapsed_ns(&self) -> Option<u64> {
        self.elapsed_with(self.fit.slope()?)
    }

    /// Durée corrigée à partir des arrivées les moins retardées. Elle reste
    /// sensible à un changement durable du délai minimal de transport.
    pub fn low_delay_elapsed_ns(&self) -> Option<u64> {
        self.elapsed_with(self.low_delay.fit.slope()?)
    }

    fn elapsed_with(&self, slope: f64) -> Option<u64> {
        (slope > -1.0)
            .then(|| (self.fit.ticks as f64 * 1000.0 / 27.0 / (1.0 + slope)).round() as u64)
    }

    /// Convertit un intervalle PCR local en durée du récepteur. La pente
    /// de l'enveloppe suppose une latence minimale stable. Ne pas extrapoler
    /// un changement récent de vitesse à l'ensemble de la session.
    pub fn receiver_duration(&self, pcr_ticks: u64) -> Option<std::time::Duration> {
        let hz = 27_000_000.0 + self.low_delay.envelope_ppm()? * 27.0;
        std::time::Duration::try_from_secs_f64(pcr_ticks as f64 / hz).ok()
    }

    /// Dernière arrivée PCR, génération et vitesse du compteur par rapport au récepteur.
    pub fn reference(&self) -> Option<(u64, u64, Option<f64>)> {
        self.fit.last?;
        Some((
            self.fit.start + self.fit.ns,
            self.cuts,
            self.low_delay.envelope_ppm(),
        ))
    }

    pub fn report(&self) -> Value {
        let f = &self.fit;
        let slope = f.slope();
        json!({"pid":self.pid,"packets":self.packets,"wraps":self.wraps,
            "discontinuities":self.cuts,"damaged":self.damaged,"duplicates":self.duplicates,
            "samples":f.n,"receipt_ns":f.ns,"pcr_ticks":f.ticks,
            "drift_ppm":slope.map(|s|s*1e6),"recent_ppm":self.recent.slope().map(|s|s*1e6),"recent_ns":self.recent.ns,"error_us":f.error_ns()/1000.0,
            "low_delay_ppm":self.low_delay.fit.slope().map(|s|s*1e6),
            "envelope_ppm":self.low_delay.envelope_ppm(),
            "robust_ppm":self.low_delay.robust_ppm(),"robust_samples":self.low_delay.window.len(),
            "low_delay_samples":self.low_delay.fit.n,"low_delay_elapsed_ns":self.low_delay_elapsed_ns(),
            "residual_rms_us":slope.map(|s|((f.yy-s*f.xy).max(0.0)/f.n as f64).sqrt()/1000.0),
            "corrected_elapsed_ns":self.corrected_elapsed_ns()})
    }
}
