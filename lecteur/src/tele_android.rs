//! Sortie PCM flottante Android TV. Le fil du mélangeur ne possède aucun
//! objet de l’activité. Les références locales restent sur le fil audio.
use super::{Shared, render};
use anyhow::{Context, Result, ensure};
use jni::{JNIEnv, JavaVM};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc,
};
use std::thread::{self, JoinHandle};
use std::time::Instant;

static VM: OnceLock<JavaVM> = OnceLock::new();
/// À appeler depuis l’activité avant la première lecture sonore.
pub fn install_android_vm(vm: JavaVM) {
    let _ = VM.set(vm);
}

const RATE: i32 = 48000;
const FRAMES: i32 = 480;
const SAMPLES: i32 = 2 * FRAMES;
pub(crate) struct Device {
    pub hz: u32,
}
pub(crate) struct Stream {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}
impl Device {
    pub fn open() -> Result<Self> {
        ensure!(VM.get().is_some(), "Machine Java absente");
        Ok(Self { hz: RATE as u32 })
    }
    pub fn start(self, mixer: Shared, origin: Instant, failed: Arc<AtomicBool>) -> Result<Stream> {
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let (ready, rx) = mpsc::sync_channel(1);
        let vm = VM.get().context("Machine Java absente")?;
        let handle = thread::Builder::new()
            .name("vibe-audio".into())
            .spawn(move || {
                let result = (|| -> Result<()> {
                    let mut env = vm.attach_current_thread()?;
                    let r = play(&mut env, mixer, origin, &done, &ready);
                    if env.exception_check().unwrap_or(false) {
                        let _ = env.exception_clear();
                    }
                    r
                })();
                if result.is_err() {
                    failed.store(true, Relaxed);
                }
            })?;
        let stream = Stream {
            stop,
            handle: Some(handle),
        };
        rx.recv().context("Impossible de démarrer AudioTrack")?;
        Ok(stream)
    }
}
fn play(
    env: &mut JNIEnv,
    mixer: Shared,
    origin: Instant,
    stop: &AtomicBool,
    ready: &mpsc::SyncSender<()>,
) -> Result<()> {
    // CHANNEL_OUT_STEREO, ENCODING_PCM_FLOAT, STREAM_MUSIC, MODE_STREAM.
    let class = "android/media/AudioTrack";
    let args = [RATE.into(), 12.into(), 4.into()];
    let min = env
        .call_static_method(class, "getMinBufferSize", "(III)I", &args)?
        .i()?;
    ensure!((1..=768000).contains(&min), "AudioTrack indisponible");
    let bytes = min.max(4 * SAMPLES * 4);
    let output = env.new_object(
        class,
        "(IIIIII)V",
        &[
            3.into(),
            RATE.into(),
            12.into(),
            4.into(),
            bytes.into(),
            1.into(),
        ],
    )?;
    let result = (|| -> Result<()> {
        ensure!(
            env.call_method(&output, "getState", "()I", &[])?.i()? == 1,
            "AudioTrack non initialisé"
        );
        let block = env.new_float_array(SAMPLES)?;
        env.call_method(&output, "play", "()V", &[])?;
        ready.send(())?;
        let mut data = [0f32; SAMPLES as usize];
        let mut frames = 0u64;
        while !stop.load(Relaxed) {
            let read = env
                .call_method(&output, "getPlaybackHeadPosition", "()I", &[])?
                .i()? as u32;
            let queued = (frames as u32).wrapping_sub(read).min(bytes as u32 / 8);
            let wall = origin.elapsed().as_micros() as i64
                + i64::from(queued) * 1_000_000 / i64::from(RATE);
            render(&mixer, &mut data, 2, wall);
            env.set_float_array_region(&block, 0, &data)?;
            let mut first = 0;
            while first < SAMPLES && !stop.load(Relaxed) {
                let n = env
                    .call_method(
                        &output,
                        "write",
                        "([FIII)I",
                        &[
                            (&block).into(),
                            first.into(),
                            (SAMPLES - first).into(),
                            1.into(),
                        ],
                    )?
                    .i()?;
                ensure!(
                    n >= 0 && n <= SAMPLES - first,
                    "Échec d’écriture AudioTrack"
                );
                if n == 0 {
                    thread::sleep(std::time::Duration::from_millis(3));
                }
                first += n;
                frames += (n / 2) as u64;
            }
        }
        Ok(())
    })();
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    for name in ["pause", "flush", "release"] {
        if env.call_method(&output, name, "()V", &[]).is_err() {
            let _ = env.exception_clear();
        }
    }
    result
}
impl Stream {
    pub fn moved(&self) -> bool {
        false
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(worker) = self.handle.take() {
            let _ = worker.join();
        }
    }
}
