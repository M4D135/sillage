//! Conversion de fréquence par filtres polyphasés à phase linéaire. Le rapport
//! des deux fréquences est exact, donc aucune dérive ne s’accumule.
use crate::{BusFrame, LANES};
use anyhow::{Result, ensure};
use std::f64::consts::PI;

const TAPS: usize = 64;

pub(crate) struct Resampler {
    /// Filtres rangés par phase, `taps` coefficients chacun.
    table: Vec<f32>,
    taps: usize,
    phases: usize,
    step: usize,
    phase: usize,
    /// Échantillons encore utiles, précédés d’une demi-fenêtre de silence.
    history: Vec<BusFrame>,
    at: usize,
}

/// Fonction de Bessel modifiée d’ordre zéro, pour la fenêtre de Kaiser.
fn bessel(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > 1e-12 * sum {
        term *= (x / (2.0 * k)).powi(2);
        sum += term;
        k += 1.0;
    }
    sum
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Result<Self> {
        let (mut a, mut b) = (from, to);
        while b > 0 {
            (a, b) = (b, a % b);
        }
        let (step, phases) = ((from / a) as usize, (to / a) as usize);
        ensure!(
            phases <= 8192 && step <= 32 * phases,
            "Conversion de {from} à {to} Hz non prise en charge"
        );
        // Vers une fréquence plus basse, le filtre s’élargit d’autant.
        let taps = (TAPS * step.div_ceil(phases)).max(TAPS);
        let scale = (phases as f64 / step as f64).min(1.0);
        // La bande de transition finit à la fréquence de Nyquist.
        let cutoff = scale * (1.0 - 2.16 / TAPS as f64 * 2.0);
        let (beta, half) = (6.76, taps as f64 / 2.0);
        let mut table = Vec::with_capacity(taps * phases);
        for phase in 0..phases {
            let row = table.len();
            for k in 0..taps {
                let t = k as f64 - (half - 1.0) - phase as f64 / phases as f64;
                let x = PI * cutoff * t;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                let edge = (1.0 - (t / half).powi(2)).max(0.0);
                table.push((sinc * bessel(beta * edge.sqrt())) as f32);
            }
            let sum: f32 = table[row..].iter().sum();
            for c in &mut table[row..] {
                *c /= sum;
            }
        }
        Ok(Self {
            table,
            taps,
            phases,
            step,
            phase: 0,
            history: vec![[0.0; LANES]; taps / 2 - 1],
            at: 0,
        })
    }

    pub fn push(&mut self, input: &[BusFrame], out: &mut Vec<BusFrame>) {
        self.history.extend_from_slice(input);
        while let Some(window) = self.history.get(self.at..self.at + self.taps) {
            let filter = &self.table[self.phase * self.taps..][..self.taps];
            let mut sum = [0.0; LANES];
            for (s, c) in window.iter().zip(filter) {
                for (value, input) in sum.iter_mut().zip(s) {
                    *value += input * c;
                }
            }
            out.push(sum);
            self.phase += self.step;
            self.at += self.phase / self.phases;
            self.phase %= self.phases;
        }
        let used = self.at.min(self.history.len());
        self.history.drain(..used);
        self.at -= used;
    }

    /// Rend la fin de la piste, encore retenue par la demi-fenêtre.
    pub fn finish(&mut self, out: &mut Vec<BusFrame>) {
        self.push(&vec![[0.0; LANES]; self.taps / 2], out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: u32, f: f64, n: usize) -> Vec<BusFrame> {
        (0..n)
            .map(|i| {
                let v = (2.0 * PI * f * i as f64 / f64::from(hz)).sin() as f32;
                {
                    let mut f = [0.; LANES];
                    f[0] = v;
                    f[1] = -0.5 * v;
                    f
                }
            })
            .collect()
    }

    #[test]
    fn surround_resampling_never_crosses_channels() {
        for lane in 0..8 {
            let mut input = [[0.; 8]; 441];
            input[220][lane] = 0.5;
            let mut out = Vec::new();
            let mut r = Resampler::new(44_100, 48_000).unwrap();
            for chunk in input.chunks(37) {
                r.push(chunk, &mut out);
            }
            r.finish(&mut out);
            assert_eq!(out.len(), 480);
            assert!(out.iter().any(|frame| frame[lane].abs() > 0.2));
            for mut frame in out {
                frame[lane] = 0.;
                assert_eq!(frame, [0.; 8]);
            }
        }
    }

    #[test]
    fn keeps_level_phase_and_length() {
        for (from, to) in [
            (44_100, 48_000),
            (48_000, 44_100),
            (96_000, 48_000),
            (32_000, 48_000),
            (8_000, 48_000),
        ] {
            let n = from as usize / 2;
            let input = tone(from, 1000.0, n);
            let mut whole = Vec::new();
            let mut r = Resampler::new(from, to).unwrap();
            r.push(&input, &mut whole);
            r.finish(&mut whole);
            assert_eq!(whole.len(), (n * to as usize).div_ceil(from as usize));
            let expected = tone(to, 1000.0, whole.len());
            for (a, b) in whole.iter().zip(&expected).skip(200).take(to as usize / 3) {
                assert!((a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3);
            }
            // Le découpage des blocs ne change pas un seul échantillon.
            let mut parts = Vec::new();
            let mut r = Resampler::new(from, to).unwrap();
            for part in input.chunks(77) {
                r.push(part, &mut parts);
            }
            r.finish(&mut parts);
            assert_eq!(whole, parts);
        }
    }

    #[test]
    fn rejects_what_would_alias() {
        // 23 kHz n’existe plus à 44,1 kHz. 18 kHz passe intact.
        for (f, low, high) in [(23_000.0, 0.0, 1e-3), (18_000.0, 0.98, 1.02)] {
            let mut out = Vec::new();
            let mut r = Resampler::new(48_000, 44_100).unwrap();
            r.push(&tone(48_000, f, 24_000), &mut out);
            let peak = out[2000..20_000]
                .iter()
                .fold(0.0f32, |m, s| m.max(s[0].abs()));
            assert!((low..high).contains(&peak), "{f} Hz {peak}");
        }
    }
}
