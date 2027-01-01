//! Fil qui ouvre le média, suit l’horloge du son et présente les images.
use crate::BusFrame;
use crate::mixer::{Mixer, Stamp, Voice};
use crate::output::{self, Output, SILENT_HZ, device::Device};
use crate::resample::Resampler;
use crate::{Command, Feed, Inventory, Settings, Shared, Source, State, TrackKind};
use anyhow::{Result, anyhow, bail, ensure};
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::VecDeque;
use std::sync::atomic::{
    AtomicBool, AtomicU32,
    Ordering::{Relaxed, SeqCst},
};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use vibe_lib_core::{Input, Picture};

/// Images prêtes en plus de celles que le décodeur garde.
const AHEAD: usize = 3;
// Le canal garde encore une image pendant la présentation. Éviter
// d'en empiler une troisième à partir du Full HD.
fn short_queue(hardware: bool, width: usize, height: usize) -> bool {
    hardware || width.saturating_mul(height) >= 1920 * 1080
}

#[test]
fn presentation_uses_less_lookahead_for_large_frames() {
    assert!(!short_queue(false, 1280, 720));
    assert!(short_queue(true, 1280, 720));
    assert!(short_queue(false, 1080, 1920));
    assert!(short_queue(false, 3840, 2160));
}

/// Au-delà, la machine ne suit pas la cadence du film.
const TOO_LATE_US: i64 = 1_500_000;
/// Une piste vidéo qui se tait pendant que le son avance.
const MISSING_US: i64 = 5_000_000;
/// Au-delà, une piste audio sans aucune trame laisse l’image partir seule.
const MUTE: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(2);

/// Arrêt que le média n’explique pas.
#[derive(Debug)]
struct Interruption(&'static str);

impl std::fmt::Display for Interruption {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Interruption {}

pub(crate) fn run(
    shared: &Arc<Shared>,
    source: Source,
    settings: Settings,
    inbox: &Receiver<Command>,
) {
    vibe_lib_core::presentation_thread();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut controller = Controller::open(shared.clone(), source.clone(), settings)?;
        controller.play(inbox)
    }));
    let (error, interrupted) = match result {
        Ok(Ok(())) => return,
        Ok(Err(error)) => (format!("{error:#}"), error.is::<Interruption>()),
        Err(_) => ("Erreur interne de Vibe Lib".into(), false),
    };
    // Un arrêt demandé interrompt aussi les lectures, ce n’est pas un défaut.
    if shared.stop.swap(true, SeqCst) {
        return;
    }
    // Les autres fils n’ont plus rien à lire.
    source.cancel();
    let mut status = shared.status();
    (status.failure, status.interrupted) = (Some(error), interrupted);
    status.state = State::Failed;
    status.picture = None;
    drop(status);
    shared.wake();
}

/// Décodage vidéo depuis une position. L’abandon arrête son fil.
struct Pass {
    number: u32,
    /// Nombre de sauts demandés quand elle a commencé.
    request: u32,
    /// Début en microsecondes.
    start: i64,
    pictures: Receiver<Result<Arc<Picture>>>,
    queue: VecDeque<Arc<Picture>>,
    decoded: bool,
    cancel: Arc<AtomicBool>,
    opened: Instant,
    /// Arrivée et date de la première image.
    first: Option<Instant>,
    running: bool,
    done: bool,
    clock: i64,
    /// Date de l’image affichée et instant de sa remise.
    shown: Option<(i64, i64)>,
    /// Fin de la dernière image.
    end: i64,
}

impl Drop for Pass {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}

impl Pass {
    /// Complète la file, sans attendre.
    fn fill(&mut self) -> Result<()> {
        while !self.decoded && self.queue.len() < AHEAD {
            if self.queue.len() >= 2
                && self
                    .queue
                    .iter()
                    .all(|p| short_queue(p.from_hardware(), p.width(), p.height()))
            {
                break;
            }
            match self.pictures.try_recv() {
                Ok(picture) => {
                    self.first.get_or_insert_with(Instant::now);
                    self.queue.push_back(picture?);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => self.decoded = true,
            }
        }
        Ok(())
    }

    fn date(&self, picture: &Picture) -> i64 {
        self.start + picture.pts
    }
}

/// Piste audio en cours de décodage. L’abandon arrête son fil.
struct Sound {
    /// Présente tant que le mélangeur ne l’a pas reçue.
    voice: Option<Voice>,
    outcome: Receiver<Result<()>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.cancel.store(true, Relaxed);
    }
}

impl Sound {
    /// Assez de son pour démarrer sans manque.
    fn ready(&self, hz: u32) -> bool {
        self.voice
            .as_ref()
            .is_none_or(|v| v.pcm.slots() >= hz as usize / 5 || v.pcm.is_abandoned())
    }

    /// Aucune trame. Une piste annoncée peut rester vide.
    fn mute(&self) -> bool {
        self.voice.as_ref().is_some_and(|v| v.pcm.is_empty())
    }

    fn check(&self) -> Result<()> {
        match self.outcome.try_recv() {
            Ok(result) => result,
            Err(_) => Ok(()),
        }
    }
}

struct Controller {
    shared: Arc<Shared>,
    source: Source,
    patience: Duration,
    video: u32,
    /// Piste audio lue, son désactivé compris.
    audio: Option<u32>,
    /// Piste audio du direct, relue à chaque paquet par son décodeur.
    choice: Arc<AtomicU32>,
    captions: Arc<AtomicBool>,
    pass: Pass,
    sound: Option<Sound>,
    mixer: output::Shared,
    output: Output,
    failed: Arc<AtomicBool>,
    stamps: Consumer<Stamp>,
    last: Stamp,
    origin: Instant,
    hz: u32,
    width: usize,
    checked: Instant,
    silent: bool,
    hardware: bool,
}

impl Controller {
    fn open(shared: Arc<Shared>, source: Source, settings: Settings) -> Result<Self> {
        let captions = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(AtomicBool::new(false));
        let opened = Instant::now();
        let mut start = shared.status().position;
        let (inventory, live, width) = match &source {
            Source::File(origin)
                if cfg!(any(
                    feature = "tele",
                    target_os = "tvos",
                    target_os = "android"
                )) =>
            {
                let (inventory, n) = Inventory::read_for_tv(&**origin)?;
                (inventory, None, n)
            }
            Source::File(origin) => (Inventory::read(&**origin)?, None, 2),
            Source::Live(feed) => {
                start = 0;
                let (inventory, input) = tune(&**feed, settings.patience)?;
                (inventory, Some(input), 2)
            }
        };
        ensure!(!shared.stop.load(SeqCst), "Lecture arrêtée");
        if let Some(end) = inventory.duration_us {
            start = start.min(end);
        }
        let video = inventory.playable()?;
        let audio = inventory.choice(TrackKind::Audio).map(|t| t.id);
        ensure!(
            start == 0 || inventory.indexed || live.is_some(),
            "Fichier sans index"
        );
        {
            let mut status = shared.status();
            status.seekable = live.is_none() && inventory.duration_us.is_some();
            status.duration = inventory.duration_us;
            status.audio = audio;
            status.tracks = inventory.tracks;
        }
        // Sans piste audio, l’horloge du système suffit.
        let device = if settings.silent || audio.is_none() {
            None
        } else {
            Some(Device::open()?)
        };
        let hz = device.as_ref().map_or(SILENT_HZ, |d| d.hz);
        let choice = Arc::new(AtomicU32::new(audio.unwrap_or(0)));
        let sound = audio
            .map(|id| listen(&source, id, start, hz, width, &choice))
            .transpose()?;
        let mut pass = watch(
            &source,
            live,
            video,
            start,
            1,
            cancel,
            &captions,
            settings.hardware,
        )?;
        pass.opened = opened;
        let (stamps, dates) = RingBuffer::new(256);
        let mut mixer = Mixer::new(hz, shared.control.clone(), stamps);
        mixer.width = width;
        let mixer = Arc::new(Mutex::new(mixer));
        let origin = Instant::now();
        let failed = Arc::new(AtomicBool::new(false));
        let output = Output::start(device, mixer.clone(), origin, failed.clone())?;
        Ok(Self {
            shared,
            source,
            patience: settings.patience,
            video,
            audio,
            choice,
            captions,
            pass,
            sound,
            mixer,
            output,
            failed,
            stamps: dates,
            last: Stamp::default(),
            origin,
            hz,
            width,
            checked: origin,
            silent: settings.silent,
            hardware: settings.hardware,
        })
    }

    fn play(&mut self, inbox: &Receiver<Command>) -> Result<()> {
        loop {
            let wait = self.tick()?;
            // Un réveil court doit être précis. Le système arrondit celui
            // d’une file à une quinzaine de millisecondes sous Windows.
            let mut next = if wait <= Duration::from_millis(40) {
                vibe_lib_core::wait_until_presentation(Instant::now() + wait);
                inbox
                    .try_recv()
                    .map_err(|e| e == TryRecvError::Disconnected)
            } else {
                inbox
                    .recv_timeout(wait)
                    .map_err(|e| e == RecvTimeoutError::Disconnected)
            };
            let mut audio = None;
            loop {
                match next {
                    Ok(Command::Audio(id)) => audio = Some(id),
                    Ok(Command::Wake) => {}
                    Err(true) => return Ok(()),
                    Err(false) => break,
                }
                next = inbox
                    .try_recv()
                    .map_err(|e| e == TryRecvError::Disconnected);
            }
            if self.shared.stop.load(SeqCst) {
                return Ok(());
            }
            let (target, requests) = {
                let status = self.shared.status();
                (status.target, status.requests)
            };
            if let Some(target) = target.filter(|_| requests != self.pass.request) {
                self.audio = audio.or(self.audio);
                self.seek(target, requests)?;
            } else if let Some(id) = audio.filter(|&id| self.audio != Some(id)) {
                self.switch(id)?;
            }
        }
    }

    fn now(&self) -> i64 {
        self.origin.elapsed().as_micros() as i64
    }

    fn hold(&self) {
        let old = self
            .mixer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .hold();
        // Libérer les files hors du verrou.
        drop(old);
    }

    /// Repart de `target`. Seule la dernière demande compte.
    fn seek(&mut self, target: i64, request: u32) -> Result<()> {
        self.hold();
        self.pass.cancel.store(true, Relaxed);
        self.sound = None;
        let cancel = Arc::new(AtomicBool::new(false));
        let number = self.pass.number + 1;
        self.sound = self
            .audio
            .map(|id| listen(&self.source, id, target, self.hz, self.width, &self.choice))
            .transpose()?;
        self.pass = watch(
            &self.source,
            None,
            self.video,
            target,
            number,
            cancel,
            &self.captions,
            self.hardware,
        )?;
        self.pass.request = request;
        Ok(())
    }

    /// Change de piste audio sans interrompre l’image.
    fn switch(&mut self, id: u32) -> Result<()> {
        self.audio = Some(id);
        if matches!(self.source, Source::Live(_)) {
            // Le décodeur suit au paquet suivant, à la même date.
            self.choice.store(id, Relaxed);
            return Ok(());
        }
        let at = if self.pass.running {
            self.last.media(self.now()).max(self.pass.start)
        } else {
            self.pass.start
        };
        self.sound = Some(listen(
            &self.source,
            id,
            at,
            self.hz,
            self.width,
            &self.choice,
        )?);
        Ok(())
    }

    /// Relance la sortie après la perte de sa carte.
    fn reconnect(&mut self) -> Result<()> {
        ensure!(
            matches!(self.source, Source::File(_)),
            Interruption("Sortie sonore interrompue")
        );
        let device = Device::open()?;
        self.hz = device.hz;
        let (stamps, dates) = RingBuffer::new(256);
        self.mixer = Arc::new(Mutex::new(Mixer::new(
            self.hz,
            self.shared.control.clone(),
            stamps,
        )));
        self.mixer
            .lock()
            .map_err(|_| anyhow::anyhow!("Mélangeur interrompu"))?
            .width = self.width;
        self.failed = Arc::new(AtomicBool::new(false));
        self.stamps = dates;
        self.output = Output::start(
            Some(device),
            self.mixer.clone(),
            self.origin,
            self.failed.clone(),
        )?;
        let at = self.pass.clock.max(self.pass.start);
        self.seek(at, self.pass.request)
    }

    /// Date du son entendu maintenant.
    fn clock(&mut self) -> i64 {
        let now = self.now();
        self.output.tick(now);
        while let Ok(stamp) = self.stamps.pop() {
            if stamp.pass == self.pass.number {
                self.last = stamp;
            }
        }
        if self.last.pass != self.pass.number {
            return self.pass.start;
        }
        self.last.media(now)
    }

    fn tick(&mut self) -> Result<Duration> {
        if self.pass.done {
            // Un saut peut encore relancer la lecture.
            return Ok(Duration::from_millis(250));
        }
        if self.failed.load(Relaxed) {
            self.reconnect()?;
        }
        if self.checked.elapsed() > Duration::from_secs(2) {
            self.checked = Instant::now();
            if !self.silent && self.output.moved() {
                self.reconnect()?;
            }
            let captions = self.captions.load(Relaxed);
            self.shared.status().captions = captions;
        }
        if let Some(sound) = &self.sound {
            sound.check()?;
        }
        self.pass.fill()?;
        if self.pass.running {
            self.present()
        } else {
            self.prepare()
        }
    }

    /// Montre la première image dès qu’elle est prête, puis lance l’horloge
    /// une fois le son et la suite de la vidéo en réserve.
    fn prepare(&mut self) -> Result<Duration> {
        self.output.tick(self.now());
        let pass = &mut self.pass;
        let Some(first) = pass.first else {
            if pass.decoded {
                // Position au-delà de la dernière image.
                ensure!(pass.start > 0, "Aucune image");
                return self.finish();
            }
            ensure!(
                pass.opened.elapsed() < self.patience,
                "Première image trop tardive"
            );
            return Ok(POLL);
        };
        if pass.shown.is_none()
            && let Some(picture) = pass.queue.pop_front()
        {
            self.show(picture, 0);
        }
        // Une vidéo locale sans piste audio n'a pas d'horloge externe
        // à attendre. La seconde image suffit à connaître sa période.
        let delay = self.shared.control.delay_us.load(Relaxed);
        let local = self.audio.is_none()
            && self.sound.is_none()
            && matches!(self.source, Source::File(_))
            && delay == 0
            && !self.shared.control.paused.load(Relaxed);
        let now = self.now();
        let pass = &mut self.pass;
        let video = pass.decoded
            || pass.queue.len() >= if local { 1 } else { 2 }
            || first.elapsed().as_millis() > 150;
        let sound = self.sound.as_ref().is_none_or(|s| s.ready(self.hz));
        // Elle rejoindra l’image à ses premières trames.
        let alone = first.elapsed() > MUTE && self.sound.as_ref().is_some_and(Sound::mute);
        if !video || !sound && !alone {
            ensure!(
                pass.opened.elapsed() < self.patience + Duration::from_secs(4),
                "Son trop tardif"
            );
            return Ok(POLL);
        }
        // Un son retardé laisse l’image partir seule.
        let credit = if local {
            preview_time(
                pass.start,
                pass.shown,
                pass.queue.front().map(|p| p.pts),
                now,
            )
        } else {
            0
        };
        let at = (pass.start + credit - delay.max(0)) * i64::from(self.hz) / 1_000_000;
        let voice = self
            .sound
            .as_mut()
            .filter(|_| sound)
            .and_then(|s| s.voice.take());
        self.mixer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .start(pass.number, at, voice);
        pass.running = true;
        pass.clock = pass.start + delay.min(0);
        self.publish();
        Ok(POLL)
    }

    fn present(&mut self) -> Result<Duration> {
        // Une piste choisie en cours de route rejoint la lecture.
        if let Some(sound) = &mut self.sound
            && sound.voice.is_some()
            && sound.ready(self.hz)
            && let Some(voice) = sound.voice.take()
        {
            let old = self
                .mixer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .join(voice);
            drop(old);
        }
        let heard = self.clock();
        let delay = self.shared.control.delay_us.load(Relaxed);
        let wall = self.now();
        let paused = self.shared.control.paused.load(Relaxed);
        let pass = &mut self.pass;
        pass.clock = pass.clock.max(heard + delay);
        let clock = pass.clock;
        let mut due: Option<Arc<Picture>> = None;
        let mut hold = 0;
        let mut skipped = 0;
        while let Some(next) = pass.queue.front() {
            let pts = pass.start + next.pts;
            if pts > clock {
                break;
            }
            if let Some(previous) = &due {
                if catch_up(clock, pass.date(previous), pts) {
                    break;
                }
                skipped += 1;
            } else if let Some((last, at)) = pass.shown {
                hold = wait_between_frames(wall - at, pts - last, clock - pts);
                if hold > 0 {
                    break;
                }
            }
            due = pass.queue.pop_front();
            pass.fill()?;
        }
        if let Some(picture) = due {
            let late = clock - self.pass.date(&picture);
            ensure!(late < TOO_LATE_US, "Décodage trop lent");
            self.show(picture, skipped);
        } else {
            let pass = &self.pass;
            ensure!(
                pass.decoded || !pass.queue.is_empty() || clock - pass.end < MISSING_US,
                Interruption("Images absentes")
            );
        }
        self.publish();
        let pass = &self.pass;
        if pass.decoded && pass.queue.is_empty() && self.last.ended && clock >= pass.end {
            return self.finish();
        }
        Ok(if paused {
            Duration::from_millis(200)
        } else if let Some(next) = pass.queue.front() {
            let wait = (pass.start + next.pts - clock - 600).max(hold);
            Duration::from_micros(wait.clamp(500, 40_000) as u64)
        } else if pass.decoded {
            Duration::from_millis(20)
        } else {
            POLL
        })
    }

    fn show(&mut self, picture: Arc<Picture>, skipped: u64) {
        let wall = self.now();
        let pass = &mut self.pass;
        let pts = pass.start + picture.pts;
        let period = pass.shown.map_or(40_000, |(last, _)| pts - last);
        pass.end = pts + period.clamp(1, 250_000);
        pass.shown = Some((pts, wall));
        let mut status = self.shared.status();
        status.skipped += skipped;
        if status.requests == pass.request {
            status.hardware = picture.from_hardware();
            status.picture = Some(picture);
            status.shown += 1;
            drop(status);
            self.shared.wake();
        }
    }

    /// Publie la position et l’état, sauf si un nouveau saut attend.
    fn publish(&mut self) {
        let paused = self.shared.control.paused.load(Relaxed);
        let mut status = self.shared.status();
        if status.requests != self.pass.request {
            return;
        }
        status.target = None;
        status.position = self.pass.clock.max(self.pass.start);
        let state = if paused {
            State::Paused
        } else {
            State::Playing
        };
        if std::mem::replace(&mut status.state, state) != state {
            drop(status);
            self.shared.wake();
        }
    }

    fn finish(&mut self) -> Result<Duration> {
        self.pass.done = true;
        let mut status = self.shared.status();
        if status.requests == self.pass.request {
            status.target = None;
            status.position = status.duration.unwrap_or(self.pass.clock);
            status.state = State::Ended;
            drop(status);
            self.shared.wake();
        }
        Ok(Duration::ZERO)
    }
}

/// Attend la première image autonome d’un direct, dans un délai borné.
fn tune(feed: &dyn Feed, patience: Duration) -> Result<(Inventory, Input)> {
    let reader = feed.reader()?;
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("vibe-lib-direct".into())
        .spawn(move || {
            let _ = tx.send(Input::direct_video(reader));
        })?;
    match rx.recv_timeout(patience) {
        Ok(opened) => opened,
        Err(RecvTimeoutError::Timeout) => bail!("Première image trop tardive"),
        Err(RecvTimeoutError::Disconnected) => bail!("Erreur interne de Vibe Lib"),
    }
}

/// Décode la vidéo depuis `start` dans son propre fil.
#[allow(clippy::too_many_arguments)]
fn watch(
    source: &Source,
    live: Option<Input>,
    id: u32,
    start: i64,
    number: u32,
    cancel: Arc<AtomicBool>,
    captions: &Arc<AtomicBool>,
    hardware: bool,
) -> Result<Pass> {
    let (tx, pictures) = mpsc::sync_channel(1);
    let source = source.clone();
    let (stop, captions) = (cancel.clone(), captions.clone());
    thread::Builder::new()
        .name("vibe-lib-images".into())
        .spawn(move || {
            vibe_lib_core::decoding_thread();
            let decode = || -> Result<()> {
                let input = match (live, &source) {
                    (Some(input), _) => Some(input),
                    (None, Source::File(origin)) => {
                        Input::seekable(&**origin, TrackKind::Video, id, start)?
                    }
                    (None, Source::Live(_)) => bail!("Direct sans reprise"),
                };
                let Some(mut input) = input else {
                    return Ok(());
                };
                (input.strict, input.hardware) = (true, hardware);
                (input.cancel, input.captions) = (stop.clone(), captions);
                input.pictures(|picture| Ok(tx.send(Ok(picture)).is_ok()))
            };
            if let Err(error) = guard(decode)
                && !stop.load(Relaxed)
            {
                let _ = tx.send(Err(error.context("Vidéo")));
            }
        })?;
    Ok(Pass {
        number,
        request: 0,
        start,
        pictures,
        queue: VecDeque::new(),
        decoded: false,
        cancel,
        opened: Instant::now(),
        first: None,
        running: false,
        done: false,
        clock: start,
        shown: None,
        end: start,
    })
}

/// Décode une piste audio depuis `start`, à la fréquence de la sortie.
fn listen(
    source: &Source,
    id: u32,
    start: i64,
    hz: u32,
    width: usize,
    choice: &Arc<AtomicU32>,
) -> Result<Sound> {
    let (pcm, consumer) = RingBuffer::new(hz as usize / 2);
    let (tx, outcome) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let (source, choice, stop) = (source.clone(), choice.clone(), cancel.clone());
    thread::Builder::new()
        .name("vibe-lib-son".into())
        .spawn(move || {
            vibe_lib_core::decoding_thread();
            let decode = || -> Result<()> {
                let input = match &source {
                    Source::File(origin) => {
                        Input::seekable(&**origin, TrackKind::Audio, id, start)?
                    }
                    Source::Live(feed) => Some(Input::direct_audio(feed.reader()?, choice)?),
                };
                // La piste peut finir avant cette position.
                let Some(mut input) = input else {
                    return Ok(());
                };
                input.strict = true;
                input.cancel = stop.clone();
                pour(input, pcm, hz, width, &stop)
            };
            if let Err(error) = guard(decode)
                && !stop.load(Relaxed)
            {
                let _ = tx.send(Err(error.context("Son")));
            }
        })?;
    Ok(Sound {
        voice: Some(Voice {
            pcm: consumer,
            head: start * i64::from(hz) / 1_000_000,
        }),
        outcome,
        cancel,
    })
}

/// Un défaut interne rend la main à un autre moteur au lieu de figer l’image.
fn guard(work: impl FnOnce() -> Result<()>) -> Result<()> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(anyhow!("Erreur interne de Vibe Lib")))
}

fn pour(
    input: Input,
    mut pcm: Producer<BusFrame>,
    hz: u32,
    width: usize,
    stop: &AtomicBool,
) -> Result<()> {
    let mut resampler: Option<(u32, Resampler)> = None;
    let mut block = Vec::new();
    let mut put = |mut data: &[BusFrame]| {
        while !data.is_empty() {
            if pcm.is_abandoned() || stop.load(Relaxed) {
                return false;
            }
            (_, data) = pcm.push_partial_slice(data);
            if !data.is_empty() {
                // Seul le décodeur attend, jamais le rappel audio.
                thread::sleep(Duration::from_millis(20));
            }
        }
        true
    };
    input.audio_bus::<{ crate::LANES }>(width, |rate, data| {
        if rate == hz && resampler.is_none() {
            return Ok(put(data));
        }
        if resampler.as_ref().is_none_or(|(from, _)| *from != rate) {
            resampler = Some((rate, Resampler::new(rate, hz)?));
        }
        let Some((_, converter)) = &mut resampler else {
            return Ok(false);
        };
        block.clear();
        converter.push(data, &mut block);
        Ok(put(&block))
    })?;
    if let Some((_, converter)) = &mut resampler {
        block.clear();
        converter.finish(&mut block);
        put(&block);
    }
    Ok(())
}

/// Compter le temps déjà passé à l'écran une seule fois, sans dépasser
/// la date de la prochaine image ni avancer sur un trou après une recherche.
fn preview_time(start: i64, shown: Option<(i64, i64)>, next: Option<i64>, now: i64) -> i64 {
    match (shown, next) {
        (Some((pts, at)), Some(period)) if pts == start && period > 0 => {
            (now - at).clamp(0, period.min(100_000))
        }
        _ => 0,
    }
}

#[test]
fn preview_never_advances_past_the_next_frame() {
    let at = Some((500_000, 20_000));
    assert_eq!(preview_time(500_000, at, Some(40_000), 35_000), 15_000);
    assert_eq!(preview_time(500_000, at, Some(40_000), 110_000), 40_000);
    assert_eq!(preview_time(500_000, at, Some(1_000_000), 350_000), 100_000);
    assert_eq!(preview_time(500_000, at, None, 50_000), 0);
    assert_eq!(preview_time(499_000, at, Some(40_000), 50_000), 0);
    assert_eq!(preview_time(500_000, at, Some(-1000), 50_000), 0);
}

/// Écart minimal entre deux images. Un retard se résorbe par demi-périodes,
/// pour que chaque image reste visible.
fn wait_between_frames(elapsed: i64, period: i64, late: i64) -> i64 {
    let half = (period / 2).clamp(1, 20_000);
    let minimum = if late >= period {
        half.min(16_667)
    } else {
        half
    };
    (minimum - elapsed).max(0)
}

/// Vrai si l’image la plus ancienne mérite encore d’être montrée. Au plus
/// trois périodes de retard, plafonnées à 120 ms.
fn catch_up(now: i64, first: i64, second: i64) -> bool {
    let period = (second - first).clamp(0, 40_000);
    now - first < period * 3
}
