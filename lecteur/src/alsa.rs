//! Sortie ALSA. PipeWire et PulseAudio fournissent tous deux sa sortie par
//! défaut. La bibliothèque du système est chargée à l’ouverture du son.
use super::Shared;
use anyhow::{Context, Result, ensure};
use libloading::Library;
use std::ffi::{CStr, c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};
use std::thread::JoinHandle;
use std::time::Instant;

const HZ: u32 = 48_000;
/// Dix millisecondes par écriture, soixante dans la file de la carte.
const BLOCK: usize = 480;
const LATENCY_US: c_uint = 60_000;

const PLAYBACK: c_int = 0;
const FLOAT_LE: c_int = 14;
const RW_INTERLEAVED: c_int = 3;

type Handle = *mut c_void;

/// Fonctions utilisées. Leur bibliothèque reste chargée aussi longtemps.
struct Api {
    set_params: unsafe extern "C" fn(Handle, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int,
    write: unsafe extern "C" fn(Handle, *const c_void, c_ulong) -> c_long,
    recover: unsafe extern "C" fn(Handle, c_int, c_int) -> c_int,
    delay: unsafe extern "C" fn(Handle, *mut c_long) -> c_int,
    drop: unsafe extern "C" fn(Handle) -> c_int,
    close: unsafe extern "C" fn(Handle) -> c_int,
    _library: Library,
}

pub(crate) struct Device {
    api: Api,
    handle: Handle,
    pub hz: u32,
}

// SAFETY: le pointeur n’a qu’un propriétaire, qui passe d’un fil à l’autre.
// ALSA autorise ce transfert et n’interdit que les appels simultanés.
unsafe impl Send for Device {}

impl Device {
    pub fn open() -> Result<Self> {
        Self::named(c"default")
    }

    fn named(name: &CStr) -> Result<Self> {
        // SAFETY: bibliothèque du système, dont l’initialisation est sans
        // effet sur le programme.
        let library =
            unsafe { Library::new("libasound.so.2") }.context("Bibliothèque ALSA absente")?;
        // SAFETY: chaque type reprend la déclaration de alsa/pcm.h.
        unsafe fn get<T: Copy>(library: &Library, name: &str) -> Result<T> {
            Ok(*unsafe { library.get::<T>(name.as_bytes()) }?)
        }
        type Open = unsafe extern "C" fn(*mut Handle, *const c_char, c_int, c_int) -> c_int;
        // SAFETY: comme ci-dessus.
        let (open, api) = unsafe {
            (
                get::<Open>(&library, "snd_pcm_open")?,
                Api {
                    set_params: get(&library, "snd_pcm_set_params")?,
                    write: get(&library, "snd_pcm_writei")?,
                    recover: get(&library, "snd_pcm_recover")?,
                    delay: get(&library, "snd_pcm_delay")?,
                    drop: get(&library, "snd_pcm_drop")?,
                    close: get(&library, "snd_pcm_close")?,
                    _library: library,
                },
            )
        };
        let mut handle = std::ptr::null_mut();
        // SAFETY: nom terminé par zéro et adresse de sortie valide.
        let status = unsafe { open(&mut handle, name.as_ptr(), PLAYBACK, 0) };
        ensure!(
            status >= 0 && !handle.is_null(),
            "Sortie sonore indisponible ({status})"
        );
        let device = Self {
            api,
            handle,
            hz: HZ,
        };
        // SAFETY: descripteur ouvert ci-dessus, encore sans autre utilisateur.
        let status = unsafe {
            (device.api.set_params)(handle, FLOAT_LE, RW_INTERLEAVED, 2, HZ, 1, LATENCY_US)
        };
        ensure!(status >= 0, "Réglage de la sortie sonore refusé ({status})");
        Ok(device)
    }

    pub fn start(self, mixer: Shared, origin: Instant, failed: Arc<AtomicBool>) -> Result<Stream> {
        let stop = Arc::new(AtomicBool::new(false));
        let ending = stop.clone();
        let worker = std::thread::Builder::new()
            .name("vibe-lib-alsa".into())
            .spawn(move || {
                let mut block = [0.0f32; 2 * BLOCK];
                while !ending.load(Relaxed) {
                    let wall = origin.elapsed().as_micros() as i64 + self.queued();
                    super::render(&mixer, &mut block, 2, wall);
                    if !self.write(&block) {
                        failed.store(true, Relaxed);
                        return;
                    }
                }
            })?;
        Ok(Stream {
            stop,
            worker: Some(worker),
        })
    }

    /// Temps restant avant que la prochaine trame écrite ne s’entende.
    fn queued(&self) -> i64 {
        let mut frames = 0;
        // SAFETY: descripteur ouvert et adresse de sortie valide.
        let status = unsafe { (self.api.delay)(self.handle, &mut frames) };
        if status < 0 {
            return 0;
        }
        // Un `c_long`, de 32 bits sur certaines cibles.
        #[allow(clippy::useless_conversion)]
        let frames = i64::from(frames);
        frames.max(0) * 1_000_000 / i64::from(HZ)
    }

    fn write(&self, block: &[f32]) -> bool {
        let mut rest = block;
        let mut attempts = 0;
        while !rest.is_empty() {
            // SAFETY: `rest` contient ce nombre de trames stéréo.
            let n = unsafe {
                (self.api.write)(self.handle, rest.as_ptr().cast(), rest.len() as c_ulong / 2)
            };
            if n >= 0 {
                rest = &rest[(2 * n as usize).min(rest.len())..];
                continue;
            }
            // Un manque ou une mise en veille se rattrape. Une carte retirée
            // ne revient pas.
            attempts += 1;
            // SAFETY: descripteur ouvert, code rendu par la même carte.
            if attempts > 3 || unsafe { (self.api.recover)(self.handle, n as c_int, 1) } < 0 {
                return false;
            }
        }
        true
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: dernier usage du descripteur, encore ouvert.
        unsafe {
            (self.api.drop)(self.handle);
            (self.api.close)(self.handle);
        }
    }
}

pub(crate) struct Stream {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Stream {
    /// PipeWire et PulseAudio déplacent eux-mêmes le son.
    pub fn moved(&self) -> bool {
        false
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Control, mixer::Mixer};
    use std::sync::Mutex;

    /// La carte fictive d’ALSA accepte tout. Elle vérifie les déclarations.
    #[test]
    fn null_card_consumes_the_mixer() {
        let Ok(device) = Device::named(c"null") else {
            eprintln!("ALSA absent de ce poste");
            return;
        };
        let (stamps, mut dates) = rtrb::RingBuffer::new(64);
        let mut mixer = Mixer::new(device.hz, Arc::new(Control::default()), stamps);
        mixer.start(1, 0, None);
        let failed = Arc::new(AtomicBool::new(false));
        let stream = device
            .start(Arc::new(Mutex::new(mixer)), Instant::now(), failed.clone())
            .unwrap();
        let limit = Instant::now() + std::time::Duration::from_secs(5);
        while dates.is_empty() && Instant::now() < limit {
            std::thread::yield_now();
        }
        drop(stream);
        assert!(!failed.load(Relaxed));
        assert_eq!(dates.pop().unwrap().to, 10_000);
    }
}
