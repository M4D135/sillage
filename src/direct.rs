//! Lecture d'un multiplex TS cadencé. Horodater avant les deux files de décodage.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use vibe_lib_core::{Input, PcrMonitor};
use std::io::{self, Cursor, Read};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Instant;
use symphonia::core::formats::TrackType::{Audio, Video};

type Packet = [u8; 188];
struct Packets {
    rx: mpsc::Receiver<Packet>,
    current: Cursor<Packet>,
}
fn queue() -> (mpsc::SyncSender<Packet>, Packets) {
    let (tx, rx) = mpsc::sync_channel(32768);
    let mut current = Cursor::new([0; 188]);
    current.set_position(188);
    (tx, Packets { rx, current })
}

impl Read for Packets {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.current.position() == 188 {
            let Ok(p) = self.rx.recv() else { return Ok(0) };
            self.current = Cursor::new(p);
        }
        self.current.read(buf)
    }
}

#[derive(Clone, Copy, Default)]
struct Reference {
    time_ns: u64,
    epoch: u64,
    ppm: Option<f64>,
}

pub struct Live {
    pub bench: bool,
    start: Instant,
    reference: Mutex<Reference>,
}

fn receive(
    live: Arc<Live>,
    mut meter: PcrMonitor,
    outputs: [mpsc::SyncSender<Packet>; 2],
) -> Result<Value> {
    let mut src = io::stdin().lock();
    let mut b = [0; 188];
    let mut next = 0;
    while src.read(&mut b[..1])? != 0 {
        src.read_exact(&mut b[1..])
            .context("Paquet direct tronqué")?;
        let ns = live.start.elapsed().as_nanos() as u64;
        meter.push(&b, ns)?;
        if ns >= next {
            let r = meter
                .reference()
                .map(|(time_ns, epoch, ppm)| Reference {
                    time_ns,
                    epoch,
                    ppm,
                })
                .unwrap_or_default();
            *live.reference.lock().unwrap() = r;
            next = ns + 500_000_000;
        }
        for tx in &outputs {
            match tx.try_send(b) {
                Ok(()) => (),
                Err(mpsc::TrySendError::Full(_)) => anyhow::bail!("File du direct saturée"),
                Err(mpsc::TrySendError::Disconnected(_)) => {
                    anyhow::bail!("Lecture du direct interrompue")
                }
            }
        }
    }
    let report = meter.report();
    ensure!(
        report["samples"].as_u64().unwrap_or(0) >= 2,
        "PCR insuffisantes"
    );
    Ok(report)
}

pub fn run(pid: u16, mute: bool, bench: bool) -> Result<()> {
    let meter = PcrMonitor::new(pid)?;
    let live = Arc::new(Live {
        start: Instant::now(),
        bench,
        reference: Default::default(),
    });
    let (ta, a) = queue();
    let (tv, v) = queue();
    let feed = live.clone();
    let receiver = std::thread::spawn(move || receive(feed, meter, [ta, tv]));
    let audio = Input::live_ts(a, Audio, pid)?;
    let video = Input::live_ts(v, Video, pid)?;
    let playback = crate::desktop::direct(audio, video, mute, live.clone())?;
    if playback["cancelled"] == true {
        return Ok(());
    }
    let report = receiver
        .join()
        .map_err(|_| anyhow::anyhow!("Arrêt du récepteur"))??;
    println!(
        "{}",
        json!({"pcr":report,"playback":playback,"wall_ms":live.start.elapsed().as_millis()})
    );
    Ok(())
}

// Les deux temps sont relatifs au premier tampon joué. Le contrôleur suit
// le rythme de la PCR, le signal d'erreur est mesuré au DAC, hors callback.
#[derive(Default)]
pub struct Servo {
    last: i64,
    epoch: u64,
    base: (i64, i64),
    offset: f64,
    integral: f64,
    ppm: f64,
    pub locked: bool,
    pub error_us: i64,
    pub peak_us: i64,
    pub locks: u64,
}

impl Servo {
    fn step(&mut self, r: Reference, dac: i64, media: i64) -> i32 {
        let elapsed = (dac - self.last).max(0) as f64 / 1e6;
        let dt = elapsed.min(2.);
        self.last = dac;
        if r.epoch != self.epoch {
            self.epoch = r.epoch;
            self.base = (dac, media);
            self.locked = false;
        }
        let target = if let Some(rate) = r.ppm.filter(|p| p.abs() <= 500.) {
            if !self.locked {
                self.offset = (dac - self.base.0) as f64 * rate / 1e6;
                self.integral = 0.;
                self.locks += 1;
                self.locked = true;
            } else {
                self.offset += elapsed * rate;
            }
            let err = ((dac - self.base.0) - (media - self.base.1)) as f64 + self.offset;
            self.error_us = err.round() as i64;
            self.peak_us = self.peak_us.max(self.error_us.abs());
            // Intégrateur borné pour le biais propre du périphérique.
            self.integral = (self.integral + err * dt / 6400.).clamp(-100., 100.);
            (rate + err / 20. + self.integral).clamp(-500., 500.)
        } else {
            if self.locked {
                self.base = (dac, media);
            }
            self.locked = false;
            0.
        };
        self.ppm += (target - self.ppm).clamp(-30. * dt, 30. * dt);
        self.ppm.round() as i32
    }

    pub fn tick(&mut self, live: &Live, dac: i64, media: i64) -> Option<i32> {
        if dac < self.last + 1_000_000 {
            return None;
        }
        let mut r = *live.reference.lock().unwrap();
        if (live.start.elapsed().as_nanos() as u64).saturating_sub(r.time_ns) > 2_000_000_000 {
            r.ppm = None;
        }
        Some(self.step(r, dac, media))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_feedback_tracks_an_independent_audio_device() {
        for (rate, device) in [
            (120., -60.),
            (-120., 60.),
            (0., 75.),
            (220., 30.),
            (-220., -30.),
        ] {
            let mut s = Servo::default();
            let mut pipeline = [0i32; 3];
            let mut previous = 0;
            let mut media = 0f64;
            for second in 1..=1800i64 {
                let cmd = pipeline[0];
                media += (1e6 + device) * (1. + f64::from(cmd) / 1e6);
                let r = Reference {
                    ppm: (second >= 60).then_some(rate),
                    ..Default::default()
                };
                let ppm = s.step(r, second * 1_000_000, media.round() as i64);
                assert!(ppm.abs() <= 500 && (ppm - previous).abs() <= 30);
                if second < 60 {
                    assert_eq!(ppm, 0);
                }
                if second >= 900 {
                    let expected = (1e6 + rate) * second as f64;
                    assert!(
                        (media - expected).abs() < 500.,
                        "phase = {} µs",
                        media - expected
                    );
                }
                previous = ppm;
                pipeline.rotate_left(1);
                pipeline[2] = ppm;
            }
            assert_eq!(s.locks, 1);
            assert!((rate - device - s.ppm).abs() < 2.);
        }
    }

    #[test]
    fn stale_outlier_and_new_epoch_never_replay_old_phase() {
        let mut s = Servo::default();
        for second in 1..=60 {
            s.step(
                Reference {
                    ppm: Some(200.),
                    ..Default::default()
                },
                second * 1_000_000,
                second * 1_000_000,
            );
        }
        let mut prior = s.ppm.round() as i32;
        for i in 61..=100 {
            let rate = if i < 70 { None } else { Some(8000.) };
            let cmd = s.step(
                Reference {
                    epoch: 1,
                    ppm: rate,
                    time_ns: 0,
                },
                i * 1_000_000,
                5_000_000 + i * 1_000_000,
            );
            assert!((cmd - prior).abs() <= 30 && !s.locked);
            prior = cmd;
        }
        assert_eq!(prior, 0);
        let ppm = s.step(
            Reference {
                epoch: 1,
                ppm: Some(0.),
                time_ns: 0,
            },
            101_000_000,
            106_000_000,
        );
        assert!(s.locked);
        assert_eq!(s.locks, 2);
        assert_eq!(ppm, 0);
        assert_eq!(s.error_us, 0);
    }
}
