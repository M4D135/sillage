//! Partie du son qui s’exécute dans le rappel de la carte. Elle tient aussi
//! l’horloge de la lecture, une date par trame remise à la sortie.
use crate::Control;
use crate::{BusFrame, LANES};
use rtrb::{Consumer, Producer};
use std::sync::{Arc, atomic::Ordering::Relaxed};

/// Piste décodée, à la fréquence de la sortie.
pub(crate) struct Voice {
    pub pcm: Consumer<BusFrame>,
    /// Date de la prochaine trame, en trames depuis le début du média.
    pub head: i64,
}

impl Voice {
    /// Vrai une fois le décodeur arrêté et sa dernière trame consommée.
    fn ended(&self) -> bool {
        self.pcm.is_abandoned() && self.pcm.is_empty()
    }

    fn skip_to(&mut self, at: i64) {
        let late = usize::try_from(at - self.head).unwrap_or(0);
        let n = late.min(self.pcm.slots());
        if let Ok(chunk) = self.pcm.read_chunk(n) {
            chunk.commit_all();
            self.head += n as i64;
        }
    }
}

/// Dates des trames remises par un rappel, en microsecondes.
#[derive(Clone, Copy, Default)]
pub(crate) struct Stamp {
    pub pass: u32,
    /// Instant où la première trame s’entend.
    pub wall: i64,
    pub from: i64,
    pub to: i64,
    /// La piste est finie ou absente.
    pub ended: bool,
}

impl Stamp {
    /// Le média n’avance jamais au-delà des trames déjà remises.
    pub fn media(&self, now: i64) -> i64 {
        (self.from + now - self.wall).min(self.to)
    }
}

pub(crate) struct Mixer {
    hz: u32,
    pub width: usize,
    pub control: Arc<Control>,
    stamps: Producer<Stamp>,
    pass: u32,
    /// Date de la prochaine trame à remettre.
    at: i64,
    running: bool,
    voice: Option<Voice>,
    next: Option<Voice>,
    old: Option<Voice>,
    gain: f32,
    refill: bool,
}

impl Mixer {
    pub fn new(hz: u32, control: Arc<Control>, stamps: Producer<Stamp>) -> Self {
        Self {
            hz,
            width: 2,
            control,
            stamps,
            pass: 0,
            at: 0,
            running: false,
            voice: None,
            next: None,
            old: None,
            gain: 0.0,
            refill: false,
        }
    }

    /// Silence et horloge arrêtée, en attendant la passe suivante. Rend les
    /// pistes à libérer hors du rappel.
    pub fn hold(&mut self) -> [Option<Voice>; 3] {
        self.running = false;
        self.gain = 0.0;
        self.refill = false;
        [self.voice.take(), self.next.take(), self.old.take()]
    }

    /// Lance une passe à cette date, qui peut précéder la première trame.
    pub fn start(&mut self, pass: u32, at: i64, voice: Option<Voice>) {
        (self.pass, self.at, self.voice, self.running) = (pass, at, voice, true);
    }

    /// Remplace la piste sans toucher à l’horloge.
    pub fn join(&mut self, voice: Voice) -> [Option<Voice>; 2] {
        [self.next.replace(voice), self.old.take()]
    }

    /// Trame suivante. Rien si le décodeur est en retard.
    fn frame(&mut self) -> Option<BusFrame> {
        if let Some(next) = &mut self.next {
            next.skip_to(self.at);
            if next.head >= self.at && !next.pcm.is_empty() || next.ended() {
                self.old = std::mem::replace(&mut self.voice, self.next.take());
            }
        }
        let Some(voice) = &mut self.voice else {
            return Some([0.0; LANES]);
        };
        voice.skip_to(self.at);
        if voice.head > self.at {
            return Some([0.0; LANES]);
        }
        if let Ok(sample) = voice.pcm.pop() {
            voice.head += 1;
            return Some(sample);
        }
        voice.ended().then_some([0.0; LANES])
    }

    /// Remplit un bloc entrelacé. `wall` est l’instant où il s’entendra.
    pub fn fill(&mut self, out: &mut [f32], channels: usize, wall: i64) {
        out.fill(0.0);
        if !self.running {
            return;
        }
        // Après un manque, attendre une vraie réserve. Reprendre à chaque
        // paquet reçu hacherait le son.
        if self.refill {
            self.refill = self.voice.as_ref().is_some_and(|v| {
                v.pcm.slots() < self.hz as usize * 3 / 10 && !v.pcm.is_abandoned()
            });
        }
        let paused = self.control.paused.load(Relaxed);
        let target = if paused { 0.0 } else { self.control.gain() };
        // Un changement de volume ou une pause s’étale sur dix millisecondes.
        let step = 100.0 / self.hz as f32;
        let from = self.at;
        let mut heard = false;
        for dst in out.chunks_exact_mut(channels) {
            if self.refill || paused && self.gain == 0.0 {
                break;
            }
            let Some(sample) = self.frame() else {
                self.refill = true;
                self.gain = 0.0;
                break;
            };
            self.gain += (target - self.gain).clamp(-step, step);
            write_frame(dst, &sample, self.width, self.gain);
            self.at += 1;
            heard = true;
        }
        let ended = self.voice.as_ref().is_none_or(Voice::ended);
        if heard && !ended {
            self.control.blocks.fetch_add(1, Relaxed);
        }
        let us = |at: i64| at * 1_000_000 / i64::from(self.hz);
        // Une file pleine signifie que personne ne suit l’horloge.
        let _ = self.stamps.push(Stamp {
            pass: self.pass,
            wall,
            from: us(from),
            to: us(self.at),
            ended,
        });
    }
}

/// Le masque Android place les voies arrière avant les latérales.
/// Le format MPEG 7.1 C d’Apple place les voies latérales avant les arrière.
#[cfg(any(test, target_os = "tvos"))]
pub(crate) fn apple_order(out: &mut [f32]) {
    for frame in out.chunks_exact_mut(8) {
        frame.swap(4, 6);
        frame.swap(5, 7);
    }
}

/// Le rabattement stéréo conserve les voix et les ambiances sans écrêtage.
/// LFE reste réservé au canal dédié.
fn write_frame(dst: &mut [f32], frame: &[f32], width: usize, gain: f32) {
    if dst.len() == 1 {
        dst[0] = (frame[0] + frame[1]) * 0.5 * gain;
    } else if dst.len() == 2 && width > 2 {
        let c = std::f32::consts::FRAC_1_SQRT_2;
        for side in 0..2 {
            let surround = if width == 8 {
                (frame[4 + side] + frame[6 + side]) * c
            } else {
                frame[4 + side]
            };
            let peak = if width == 8 { 2. + c } else { 1. + 2. * c };
            dst[side] = (frame[side] + c * (frame[2] + surround)) * (gain / peak);
        }
    } else {
        for (out, &v) in dst.iter_mut().zip(&frame[..width]) {
            *out = v * gain;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;

    const HZ: u32 = 1000;

    fn voice(head: i64, values: impl IntoIterator<Item = f32>) -> (Producer<BusFrame>, Voice) {
        let (mut tx, pcm) = RingBuffer::new(4096);
        for v in values {
            let mut f = [0.; LANES];
            f[..2].fill(v);
            tx.push(f).unwrap();
        }
        (tx, Voice { pcm, head })
    }

    fn mixer(volume: f32) -> (Mixer, Consumer<Stamp>, Arc<Control>) {
        let control = Arc::new(Control::default());
        control.volume(volume);
        let (tx, rx) = RingBuffer::new(64);
        let mut mixer = Mixer::new(HZ, control.clone(), tx);
        mixer.gain = control.gain();
        (mixer, rx, control)
    }

    fn left(mixer: &mut Mixer, frames: usize, wall: i64) -> Vec<f32> {
        let mut out = vec![9.0; frames * 2];
        mixer.fill(&mut out, 2, wall);
        out.chunks_exact(2).map(|s| s[0]).collect()
    }

    #[test]
    fn dates_follow_the_frames_really_played() {
        let (mut m, mut stamps, _) = mixer(1.0);
        assert_eq!(left(&mut m, 4, 0), [0.0; 4]);
        assert!(stamps.pop().is_err());
        let (tx, v) = voice(10, [0.1, 0.2, 0.3]);
        drop(tx);
        // La passe commence deux trames avant la piste.
        m.start(7, 8, Some(v));
        assert_eq!(left(&mut m, 6, 500), [0.0, 0.0, 0.1, 0.2, 0.3, 0.0]);
        let s = stamps.pop().unwrap();
        assert_eq!((s.pass, s.from, s.to, s.ended), (7, 8000, 14_000, true));
        assert_eq!(
            [400, 500, 3500, 9999].map(|t| s.media(t)),
            [7900, 8000, 11_000, 14_000]
        );
    }

    #[test]
    fn starvation_stops_the_clock_until_a_real_reserve_is_back() {
        let (mut m, mut stamps, _) = mixer(1.0);
        let (mut tx, v) = voice(0, [0.5; 3]);
        m.start(1, 0, Some(v));
        left(&mut m, 5, 0);
        assert_eq!(stamps.pop().unwrap().to, 3000);
        for _ in 0..299 {
            tx.push([0.25; LANES]).unwrap();
        }
        assert_eq!(left(&mut m, 5, 0), [0.0; 5]);
        assert_eq!(stamps.pop().unwrap().to, 3000);
        tx.push([0.25; LANES]).unwrap();
        let back = left(&mut m, 5, 0);
        // Le volume remonte sans claquement.
        assert!(back.windows(2).all(|w| w[0] < w[1]) && back[4] <= 0.25);
        assert_eq!(stamps.pop().unwrap().to, 8000);
        // La fin de la piste libère une réserve incomplète.
        left(&mut m, 400, 0);
        tx.push([0.25; LANES]).unwrap();
        drop(tx);
        left(&mut m, 2, 0);
        let last = std::iter::from_fn(|| stamps.pop().ok()).last().unwrap();
        assert!(last.ended && last.to == 305_000, "{}", last.to);
    }

    #[test]
    fn another_track_joins_on_its_exact_date() {
        let (mut m, _stamps, _) = mixer(1.0);
        let (_a, old) = voice(0, (0..100).map(|i| i as f32 / 1000.0));
        m.start(1, 0, Some(old));
        left(&mut m, 10, 0);
        // Ouverte en retard, puis rattrapée.
        let (mut tx, new) = voice(4, []);
        assert!(m.join(new).iter().all(Option::is_none));
        assert_eq!(left(&mut m, 2, 0), [0.010, 0.011]);
        for i in 4..40 {
            tx.push([0.5 + i as f32 / 1000.0; LANES]).unwrap();
        }
        assert_eq!(left(&mut m, 2, 0), [0.512, 0.513]);
        assert!(m.old.is_some());
        // En avance, l’ancienne piste joue encore jusqu’à ce que la nouvelle
        // ait des trames, puis le silence comble l’écart.
        assert!(m.hold().iter().flatten().count() == 2);
    }

    #[test]
    fn pause_fades_then_freezes_and_silence_keeps_the_date() {
        let (mut m, mut stamps, control) = mixer(1.0);
        let (_tx, v) = voice(0, [0.8; 200]);
        m.start(1, 0, Some(v));
        left(&mut m, 20, 0);
        control.paused.store(true, Relaxed);
        let out = left(&mut m, 40, 0);
        assert!(out[0] < 0.8 && out[8] > 0.0 && out[10..] == [0.0; 30]);
        left(&mut m, 40, 0);
        let all: Vec<_> = std::iter::from_fn(|| stamps.pop().ok()).collect();
        assert_eq!(all[1].to, all[2].to);
        control.paused.store(false, Relaxed);
        control.volume(0.0);
        left(&mut m, 30, 0);
        assert!(stamps.pop().unwrap().to > all[2].to);
    }

    #[test]
    fn apple_71_places_side_before_back() {
        let mut f = [
            0., 1., 2., 3., 4., 5., 6., 7., 8., 9., 10., 11., 12., 13., 14., 15.,
        ];
        apple_order(&mut f);
        assert_eq!(
            f,
            [
                0., 1., 2., 3., 6., 7., 4., 5., 8., 9., 10., 11., 14., 15., 12., 13.
            ]
        );
    }

    #[test]
    fn each_speaker_is_independent_and_stereo_preserves_dialogue() {
        for width in [6, 8] {
            for speaker in 0..width {
                let mut m = mixer(1.0).0;
                m.width = width;
                let (mut tx, pcm) = RingBuffer::new(8);
                let mut f = [0.; LANES];
                f[speaker] = 1.;
                tx.push(f).unwrap();
                m.start(1, 0, Some(Voice { pcm, head: 0 }));
                let mut dst = vec![0.; width];
                m.fill(&mut dst, width, 0);
                assert_eq!(dst, &f[..width]);
                let mut pair = [0.; 2];
                write_frame(&mut pair, &f, width, 1.);
                if speaker == 3 {
                    assert_eq!(pair, [0.; 2]);
                } else if speaker == 2 {
                    assert!(pair[0] > 0. && pair[0] == pair[1]);
                } else {
                    assert!(pair[speaker % 2] > 0. && pair[1 - speaker % 2] == 0.);
                }
            }
            let mut pair = [0.; 2];
            write_frame(&mut pair, &[1.; 8], width, 1.);
            assert!(pair.iter().all(|v| *v <= 1. && *v > 0.999));
        }
    }

    #[test]
    fn mono_and_surround_outputs_are_filled() {
        for channels in [1, 2, 6] {
            let (mut m, _stamps, _) = mixer(1.0);
            let (_tx, v) = voice(0, [0.5; 8]);
            m.start(1, 0, Some(v));
            let mut out = vec![9.0; channels * 4];
            m.fill(&mut out, channels, 0);
            for frame in out.chunks_exact(channels) {
                assert!(frame.iter().take(2).all(|&v| v == 0.5));
                assert!(frame.iter().skip(2).all(|&v| v == 0.0));
            }
        }
    }
}
