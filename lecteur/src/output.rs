//! Sorties sonores. Sans périphérique, l’horloge du système avance le
//! mélangeur à la place de la carte.
use crate::mixer::Mixer;
use anyhow::Result;
use std::sync::{Arc, Mutex, atomic::AtomicBool};
use std::time::Instant;

pub(crate) type Shared = Arc<Mutex<Mixer>>;

pub(crate) enum Output {
    Device(device::Stream),
    Silent(Silent),
}

impl Output {
    /// Lance la sortie. `origin` est l’origine commune des dates.
    pub fn start(
        device: Option<device::Device>,
        mixer: Shared,
        origin: Instant,
        failed: Arc<AtomicBool>,
    ) -> Result<Self> {
        Ok(match device {
            Some(device) => Self::Device(device.start(mixer, origin, failed)?),
            None => Self::Silent(Silent {
                mixer,
                rendered: None,
                block: Vec::new(),
            }),
        })
    }

    /// Avance l’horloge d’une sortie sans périphérique.
    pub fn tick(&mut self, now: i64) {
        if let Self::Silent(silent) = self {
            silent.tick(now);
        }
    }

    /// Vrai si le système a désigné une autre sortie par défaut.
    pub fn moved(&self) -> bool {
        matches!(self, Self::Device(stream) if stream.moved())
    }
}

/// Fréquence du mélangeur en l’absence de périphérique.
pub(crate) const SILENT_HZ: u32 = 48_000;

pub(crate) struct Silent {
    mixer: Shared,
    /// Trames écoulées depuis l’origine et déjà rendues.
    rendered: Option<i64>,
    block: Vec<f32>,
}

impl Silent {
    fn tick(&mut self, now: i64) {
        let hz = i64::from(SILENT_HZ);
        let target = now * hz / 1_000_000;
        let from = self.rendered.replace(target).unwrap_or(target);
        // Un réveil tardif rattrape au plus deux secondes.
        let frames = usize::try_from(target - from)
            .unwrap_or(0)
            .min(2 * SILENT_HZ as usize);
        if frames == 0 {
            return;
        }
        self.block.resize(2 * frames, 0.0);
        if let Ok(mut mixer) = self.mixer.lock() {
            mixer.fill(&mut self.block, 2, from * 1_000_000 / hz);
            #[cfg(test)]
            mixer.control.tap.lock().unwrap().extend(&self.block);
        }
    }
}

/// Appelé par la carte. Le verrou n’est pris ailleurs que le temps de poser
/// une piste, entre deux passes.
#[allow(dead_code)]
fn render(mixer: &Mutex<Mixer>, out: &mut [f32], channels: usize, wall: i64) {
    for _ in 0..20_000 {
        if let Ok(mut mixer) = mixer.try_lock() {
            mixer
                .control
                .bus
                .store(channels as u32, std::sync::atomic::Ordering::Relaxed);
            return mixer.fill(out, channels, wall);
        }
        std::hint::spin_loop();
    }
    out.fill(0.0);
}

#[cfg(any(target_os = "macos", windows))]
pub(crate) mod device {
    use super::Shared;
    use anyhow::{Context, Result, ensure};
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    };
    use std::time::Instant;

    pub(crate) struct Device {
        device: cpal::Device,
        config: cpal::StreamConfig,
        pub hz: u32,
    }

    impl Device {
        pub fn open() -> Result<Self> {
            let device = cpal::default_host()
                .default_output_device()
                .context("Aucune sortie sonore")?;
            let config = device
                .default_output_config()
                .context("Sortie sonore indisponible")?;
            ensure!(
                config.sample_format() == cpal::SampleFormat::F32,
                "Format de la sortie sonore non pris en charge"
            );
            Ok(Self {
                device,
                hz: config.sample_rate().0,
                config: config.config(),
            })
        }

        pub fn start(
            self,
            mixer: Shared,
            origin: Instant,
            failed: Arc<AtomicBool>,
        ) -> Result<Stream> {
            let channels = usize::from(self.config.channels).max(1);
            let stream = self.device.build_output_stream(
                &self.config,
                move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    let ts = info.timestamp();
                    let latency = ts.playback.duration_since(&ts.callback).unwrap_or_default();
                    let wall = (origin.elapsed() + latency).as_micros() as i64;
                    super::render(&mixer, out, channels, wall);
                },
                move |_| failed.store(true, Relaxed),
                None,
            )?;
            stream.play()?;
            Ok(Stream {
                _stream: stream,
                name: self.device.name().ok(),
            })
        }
    }

    pub(crate) struct Stream {
        _stream: cpal::Stream,
        name: Option<String>,
    }

    impl Stream {
        /// La sortie par défaut du Mac suit d’elle-même le choix du système.
        pub fn moved(&self) -> bool {
            cfg!(windows)
                && cpal::default_host()
                    .default_output_device()
                    .is_some_and(|d| d.name().ok() != self.name)
        }
    }
}

#[cfg(target_os = "linux")]
#[path = "alsa.rs"]
#[allow(unsafe_code)]
pub(crate) mod device;

#[cfg(target_os = "android")]
#[path = "tele_android.rs"]
pub(crate) mod device;

#[cfg(target_os = "tvos")]
#[path = "tele_apple.rs"]
#[allow(unsafe_code)]
pub(crate) mod device;

#[cfg(not(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "android",
    target_os = "tvos",
    windows
)))]
pub(crate) mod device {
    use super::Shared;
    use anyhow::{Result, bail};
    use std::sync::{Arc, atomic::AtomicBool};
    use std::time::Instant;

    pub(crate) struct Device {
        pub hz: u32,
    }
    pub(crate) struct Stream;

    impl Device {
        pub fn open() -> Result<Self> {
            bail!("Sortie sonore absente de ce système")
        }

        pub fn start(self, _: Shared, _: Instant, _: Arc<AtomicBool>) -> Result<Stream> {
            bail!("Sortie sonore absente de ce système")
        }
    }

    impl Stream {
        pub fn moved(&self) -> bool {
            false
        }
    }
}
