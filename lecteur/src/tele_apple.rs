//! AudioToolbox sur Apple TV. Une file série, trois blocs PCM entrelacés.
//! L'arrêt est immédiat avant libération du contexte de rappel.
use super::{Shared, render};
use anyhow::{Result, ensure};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;
const RATE: u32 = 48_000;
const BLOCK: u32 = 480;
const SIZE: u32 = BLOCK * 2 * 4;
type Queue = *mut c_void;
#[repr(C)]
struct Format {
    hz: f64,
    code: u32,
    flags: u32,
    packet_bytes: u32,
    packet_frames: u32,
    frame_bytes: u32,
    channels: u32,
    bits: u32,
    reserved: u32,
}
#[repr(C)]
struct Buffer {
    capacity: u32,
    data: *mut c_void,
    used: u32,
    user: *mut c_void,
    packet_capacity: u32,
    packets: *mut c_void,
    packet_count: u32,
}
#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioQueueNewOutput(
        format: *const Format,
        callback: unsafe extern "C" fn(*mut c_void, Queue, *mut Buffer),
        context: *mut c_void,
        run_loop: *mut c_void,
        mode: *mut c_void,
        flags: u32,
        out: *mut Queue,
    ) -> i32;
    fn AudioQueueAllocateBuffer(queue: Queue, bytes: u32, buffer: *mut *mut Buffer) -> i32;
    fn AudioQueueEnqueueBuffer(
        queue: Queue,
        buffer: *mut Buffer,
        n: u32,
        packets: *const c_void,
    ) -> i32;
    fn AudioQueueStart(queue: Queue, when: *const c_void) -> i32;
    fn AudioQueueStop(queue: Queue, now: u8) -> i32;
    fn AudioQueueDispose(queue: Queue, now: u8) -> i32;
}
struct Context {
    mixer: Shared,
    origin: Instant,
    failed: Arc<AtomicBool>,
    stopping: AtomicBool,
}
pub(crate) struct Device {
    pub hz: u32,
}
pub(crate) struct Stream {
    queue: Queue,
    context: *mut Context,
}

unsafe extern "C" fn refill(user: *mut c_void, q: Queue, b: *mut Buffer) {
    // SAFETY: AudioQueue conserve uniquement l'adresse du contexte alloué
    // par start. Drop ne le libère qu'après la destruction synchrone.
    let ctx = unsafe { &*user.cast::<Context>() };
    if !ctx.stopping.load(Ordering::Acquire) && !unsafe { submit(ctx, q, b, 2) } {
        ctx.failed.store(true, Ordering::Release);
    }
}
unsafe fn submit(ctx: &Context, q: Queue, b: *mut Buffer, ahead: i64) -> bool {
    // SAFETY: ce tampon vient d'être alloué ou a été rendu par la file.
    // Ses échantillons restent exclusifs jusqu'à l'appel d'enqueue.
    unsafe {
        if b.is_null()
            || (*b).capacity < SIZE
            || (*b).data.is_null()
            || !(*b).data.cast::<f32>().is_aligned()
        {
            return false;
        }
        let len = SIZE as usize / 4;
        let samples = (*b).data.cast::<f32>();
        std::ptr::write_bytes(samples, 0, len);
        let out = std::slice::from_raw_parts_mut(samples, len);
        let wall = ctx.origin.elapsed().as_micros() as i64
            + ahead * i64::from(BLOCK) * 1_000_000 / i64::from(RATE);
        render(&ctx.mixer, out, 2, wall);
        (*b).used = SIZE;
        AudioQueueEnqueueBuffer(q, b, 0, std::ptr::null()) == 0
    }
}
impl Device {
    pub fn open() -> Result<Self> {
        Ok(Self { hz: RATE })
    }
    pub fn start(self, mixer: Shared, origin: Instant, failed: Arc<AtomicBool>) -> Result<Stream> {
        let format = Format {
            hz: self.hz.into(),
            code: u32::from_be_bytes(*b"lpcm"),
            flags: 1 | 8,
            packet_bytes: 8,
            packet_frames: 1,
            frame_bytes: 8,
            channels: 2,
            bits: 32,
            reserved: 0,
        };
        let mut s = Stream {
            queue: null_mut(),
            context: Box::into_raw(Box::new(Context {
                mixer,
                origin,
                failed,
                stopping: AtomicBool::new(false),
            })),
        };
        // SAFETY: format PCM float natif compact, structures C déclarées selon
        // AudioQueue.h. La file possède les tampons et Stream possède la file.
        unsafe {
            let rc = AudioQueueNewOutput(
                &format,
                refill,
                s.context.cast(),
                null_mut(),
                null_mut(),
                0,
                &mut s.queue,
            );
            ensure!(rc == 0 && !s.queue.is_null(), "Création AudioQueue ({rc})");
            for i in 0..3 {
                let mut b = null_mut();
                let rc = AudioQueueAllocateBuffer(s.queue, SIZE, &mut b);
                ensure!(
                    rc == 0 && submit(&*s.context, s.queue, b, i),
                    "Préparation AudioQueue ({rc})"
                );
            }
            let rc = AudioQueueStart(s.queue, std::ptr::null());
            ensure!(rc == 0, "Démarrage AudioQueue ({rc})");
        }
        Ok(s)
    }
}
impl Stream {
    pub fn moved(&self) -> bool {
        false
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        // SAFETY: le propriétaire est unique. Si la destruction synchrone
        // échoue, le contexte reste valide pour un éventuel dernier rappel.
        unsafe {
            (*self.context).stopping.store(true, Ordering::Release);
            if !self.queue.is_null() {
                AudioQueueStop(self.queue, 1);
                if AudioQueueDispose(self.queue, 1) != 0 {
                    return;
                }
            }
            drop(Box::from_raw(self.context));
        }
    }
}
