use crate::direct::{Live, Servo};
use crate::window::PlayerWindow as Window;
use anyhow::{Context, Result, bail, ensure};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rtrb::{Consumer, RingBuffer};
use serde_json::{Value, json};
use sillage::{Input, Stereo, VideoUpdate, micros};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use winit::keyboard::KeyCode as Key;

const POLL: Duration = Duration::from_millis(2);

#[derive(Default)]
struct RateConverter {
    prev: Option<Stereo>,
    phase: u64,
    ppm: i32,
}

impl RateConverter {
    fn push(
        &mut self,
        hz: u32,
        dest: u32,
        data: &[Stereo],
        mut put: impl FnMut(Stereo) -> bool,
    ) -> bool {
        let denom = u64::from(dest) * 1_000_000;
        let step = u64::from(hz) * (1_000_000 + self.ppm) as u64;
        for &sample in data {
            let Some(prev) = self.prev.replace(sample) else {
                continue;
            };
            while self.phase < denom {
                let t = self.phase as f32 / denom as f32;
                let pair =
                    std::array::from_fn(|i| (prev[i] + t * (sample[i] - prev[i])).clamp(-1., 1.));
                if !put(pair) {
                    return false;
                }
                self.phase += step;
            }
            self.phase -= denom;
        }
        true
    }
}

#[derive(Default)]
struct Controls {
    paused: AtomicBool,
    mute: AtomicBool,
    underruns: AtomicU64,
    failed: AtomicBool,
    live: Option<Arc<Live>>,
    ppm: AtomicI32,
    lost_stamps: AtomicU64,
    report: std::sync::Mutex<Value>,
}

#[derive(Clone, Copy, Default)]
struct Stamp {
    wall: i64,
    start: i64,
    end: i64,
    eof: bool,
    dac: i64,
    pulse: Option<(i64, i64)>,
    rendered: u64,
}

impl Stamp {
    // Le premier rappel peut encore contenir du silence de pause. Une date
    // future du convertisseur ne doit pas non plus déclencher l’image zéro.
    fn awaiting_audio(self, wall: i64) -> bool {
        !self.eof && (self.rendered == 0 || self.media(wall) < 0)
    }

    fn media(self, now: i64) -> i64 {
        let t = self.start + (now - self.wall);
        if self.eof { t } else { t.min(self.end) }
    }
}

type TimedStereo = (Stereo, i64);

// En lecture locale, garder la réserve de 500 ms et publier le PCM par
// blocs. L’attente ne concerne que le producteur, jamais le rappel audio.
fn publish_pcm(tx: &mut rtrb::Producer<TimedStereo>, mut block: &[TimedStereo]) -> bool {
    while !block.is_empty() {
        if tx.is_abandoned() {
            return false;
        }
        (_, block) = tx.push_partial_slice(block);
        if !block.is_empty() {
            thread::sleep(Duration::from_millis(8));
        }
    }
    true
}

// Le rappel ne réserve rien. Si le bloc est incomplet, laisser les données
// en place pour la lecture de fin de piste ou de sous-alimentation.
fn render_pcm(rx: &mut Consumer<TimedStereo>, out: &mut [f32], muted: bool) -> Option<i64> {
    let n = out.len() / 2;
    if n == 0 {
        return None;
    }
    let chunk = rx.read_chunk(n).ok()?;
    let (a, b) = chunk.as_slices();
    let end = b.last().or_else(|| a.last())?.1;
    if !muted {
        let (left, right) = out.split_at_mut(2 * a.len());
        for (samples, frames) in [(left, a), (right, b)] {
            for (dst, (pair, _)) in samples.chunks_exact_mut(2).zip(frames) {
                dst.copy_from_slice(pair);
            }
        }
    }
    chunk.commit_all();
    Some(end)
}

struct Sound {
    _stream: cpal::Stream,
    stamps: Consumer<Stamp>,
    last: Stamp,
    pulses: Vec<(i64, i64)>,
    hz: u32,
    worker: Option<thread::JoinHandle<Result<()>>>,
}

impl Sound {
    fn start(input: Input, control: Arc<Controls>, origin: Instant) -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .context("Pas de sortie audio")?;
        let live = control.live.is_some();
        let bench = control.live.as_ref().is_some_and(|l| l.bench);
        // Seul le banc Mac impose les haut-parleurs internes du MacBook Air.
        #[cfg(target_os = "macos")]
        if bench || std::env::var_os("SILLAGE_MESURE_AV").is_some() {
            ensure!(
                matches!(
                    device.name()?.as_str(),
                    "Haut-parleurs MacBook Air" | "MacBook Air Speakers"
                ),
                "Sortie intégrée du MacBook Air attendue"
            );
        }
        let config = device.default_output_config()?;
        ensure!(
            config.sample_format() == cpal::SampleFormat::F32 && config.channels() == 2,
            "Une sortie stéréo f32 est requise"
        );
        let hz = config.sample_rate().0;
        let (mut writer, mut reader) = RingBuffer::new(if live {
            hz as usize * 3
        } else {
            hz as usize / 2
        });
        let speed = control.clone();
        let worker = thread::spawn(move || {
            let mut converter = RateConverter::default();
            let mut rate = 0;
            let mut position = 0u64;
            let mut block = [([0.; 2], 0i64); 256];
            let mut used = 0;
            let mut put = |sample, ppm: i32| {
                position += (1_000_000 + ppm) as u64;
                let sample = (sample, (position / hz as u64) as i64);
                if !live {
                    block[used] = sample;
                    used += 1;
                    if used < block.len() {
                        return true;
                    }
                    used = 0;
                    return publish_pcm(&mut writer, &block);
                }
                while writer.push(sample).is_err() {
                    if writer.is_abandoned() {
                        return false;
                    }
                    thread::sleep(POLL);
                }
                true
            };
            input.audio(|source, data| {
                rate = source;
                let ppm = speed.ppm.load(Relaxed);
                converter.ppm = ppm;
                Ok(converter.push(source, hz, data, |pair| put(pair, ppm)))
            })?;
            if let Some(tail) = converter.prev {
                let ppm = converter.ppm;
                converter.push(rate, hz, &[tail], |pair| put(pair, ppm));
            }
            if used > 0 {
                publish_pcm(&mut writer, &block[..used]);
            }
            Ok(())
        });
        let prefill = if live {
            hz as usize * 2
        } else {
            hz as usize / 10
        };
        while reader.slots() < prefill && !worker.is_finished() {
            thread::sleep(POLL);
        }
        let (mut tx, stamps) = RingBuffer::new(1024);
        let failed = control.clone();
        let mut end = 0;
        let mut first = None;
        let mut dac_origin = i64::MAX;
        // Réveiller la boucle de présentation sur chaque nouvelle date DAC.
        // Un signal déjà en attente est conservé sans empiler les réveils.
        let presenter = live.then(thread::current);
        let mut rendered = 0;
        let mut last_pulse = -1_000_000;
        let stream = device.build_output_stream(
            &config.config(),
            move |out: &mut [f32], info| {
                out.fill(0.);
                let ts = info.timestamp();
                let latency = ts.playback.duration_since(&ts.callback).unwrap_or_default();
                let mut wall = (origin.elapsed() + latency).as_micros() as i64;
                let start = end;
                let mut pulse = None;
                let mut dac = 0;
                let muted = control.mute.load(Relaxed);
                let mut eof = false;
                if !control.paused.load(Relaxed) {
                    let zero = first.get_or_insert(ts.playback);
                    dac = ts
                        .playback
                        .duration_since(zero)
                        .unwrap_or_default()
                        .as_micros() as i64;
                    if live {
                        // L'instant DAC est indépendant du retard de réveil.
                        // Ancrer les deux bases sur les premières livraisons.
                        if dac < 1_000_000 {
                            dac_origin = dac_origin.min(wall - dac);
                        }
                        wall = dac_origin + dac;
                    }
                    if !live && let Some(last) = render_pcm(&mut reader, out, muted) {
                        end = last;
                        rendered += (out.len() / 2) as u64;
                    } else {
                        for (i, dst) in out.chunks_exact_mut(2).enumerate() {
                            let Ok((pair, position)) = reader.pop() else {
                                eof = reader.is_abandoned() && reader.is_empty();
                                if !eof {
                                    control.underruns.fetch_add(1, Relaxed);
                                }
                                break;
                            };
                            if !muted {
                                dst.copy_from_slice(&pair);
                            }
                            if bench && pair[0].abs() >= 0.25 && position - last_pulse > 100_000 {
                                pulse = Some((position, wall + micros(i as u64, hz)));
                                last_pulse = position;
                            }
                            end = position;
                            rendered += 1;
                        }
                    }
                }
                if tx
                    .push(Stamp {
                        wall,
                        start,
                        end,
                        eof,
                        dac,
                        pulse,
                        rendered,
                    })
                    .is_err()
                {
                    control.lost_stamps.fetch_add(1, Relaxed);
                }
                if let Some(video) = &presenter {
                    video.unpark();
                }
            },
            move |_| failed.failed.store(true, Relaxed),
            None,
        )?;
        stream.play()?;
        Ok(Self {
            _stream: stream,
            stamps,
            worker: Some(worker),
            last: Stamp {
                wall: origin.elapsed().as_micros() as i64,
                ..Default::default()
            },
            hz,
            pulses: Vec::new(),
        })
    }

    fn clock(&mut self, wall: i64) -> Result<(i64, bool)> {
        if self.worker.as_ref().is_some_and(|h| h.is_finished()) {
            self.worker
                .take()
                .context("Fil absent")?
                .join()
                .map_err(|_| anyhow::anyhow!("Arrêt du décodeur audio"))??;
        }
        while let Ok(s) = self.stamps.pop() {
            if let Some(at) = s.pulse
                && self.pulses.len() < 4096
            {
                self.pulses.push(at);
            }
            if !self.last.eof {
                self.last = s;
            }
        }
        ensure!(
            self.last.eof || wall - self.last.wall < 2_000_000,
            "Sortie audio sans progression"
        );
        let now = self.last.media(wall);
        Ok((now, self.last.eof && now >= self.last.end))
    }
}

fn destination(key: Key, shift: bool, now: i64, duration: Option<i64>) -> Option<i64> {
    let step = if shift { 30_000_000 } else { 5_000_000 };
    let jump = match key {
        Key::Home | Key::Digit0 => 0,
        Key::ArrowLeft => now - step,
        Key::ArrowRight => now + step,
        _ => {
            let digit = [
                Key::Digit1,
                Key::Digit2,
                Key::Digit3,
                Key::Digit4,
                Key::Digit5,
                Key::Digit6,
                Key::Digit7,
                Key::Digit8,
                Key::Digit9,
            ]
            .iter()
            .position(|k| *k == key)?
                + 1;
            duration? * digit as i64 / 10
        }
    };
    Some(jump.clamp(0, duration.map_or(i64::MAX, |d| (d - 100_000).max(0))))
}

fn adjacent(active: u16, ids: &[u16], backward: bool) -> Option<u16> {
    if ids.len() < 2 {
        return None;
    }
    let pos = ids.iter().position(|&n| n == active)?;
    let delta = if backward { ids.len() - 1 } else { 1 };
    Some(ids[(pos + delta) % ids.len()])
}

pub enum Change {
    Program(u16),
    Rendition { subtitles: bool, backward: bool },
}

pub fn play(
    mut load: impl FnMut(i64, Option<Change>) -> Result<(Option<Input>, Option<Input>)>,
    mut start: i64,
    muted: bool,
    hls: [bool; 2],
) -> Result<()> {
    let mut window = None;
    let controls = Arc::new(Controls::default());
    controls.mute.store(muted, Relaxed);
    let mut paused = false;
    let mut change = None;
    loop {
        let (audio, video) = load(start, change.take())?;
        ensure!(
            audio.is_some() || video.is_some(),
            "Aucune piste à cette position"
        );
        match pass(audio, video, &mut window, &controls, start, paused, hls)? {
            Some((target, state, selected)) => {
                change = selected;
                start = target;
                paused = state;
            }
            None => return Ok(()),
        }
    }
}

pub fn direct(audio: Input, video: Input, mute: bool, live: Arc<Live>) -> Result<Value> {
    let controls = Arc::new(Controls {
        live: Some(live),
        ..Default::default()
    });
    controls.mute.store(mute, Relaxed);
    pass(
        Some(audio),
        Some(video),
        &mut None,
        &controls,
        0,
        false,
        [false, false],
    )?;
    Ok(controls.report.lock().unwrap().take())
}

// Les repères de la mire sont espacés de deux secondes. Un flash manqué
// ne doit jamais être apparié avec l'impulsion de la période précédente.
fn pair_markers(flashes: &[(i64, i64)], pulses: &[(i64, i64)]) -> Vec<i64> {
    let mut remaining = pulses;
    let mut errors = Vec::new();
    for &(pts, video) in flashes {
        let i = remaining.partition_point(|&(p, _)| p < pts - 2000);
        remaining = &remaining[i..];
        if let Some((&(p, audio), rest)) = remaining.split_first()
            && p <= pts + 2000
        {
            errors.push((video - audio).abs());
            remaining = rest;
        }
    }
    errors
}

// Lorsqu'une deuxième image est déjà due, le rattrapage doit progresser
// même avec des réveils espacés de 17 ms. Garder une durée de présentation
// non nulle, y compris si plusieurs images étaient prêtes au même réveil.
fn wait_between_frames(elapsed: i64, period: i64, late: i64) -> i64 {
    let half = (period / 2).clamp(1, 20_000);
    let minimum = if late >= period {
        half.min(16_667)
    } else {
        half
    };
    (minimum - elapsed).max(0)
}

fn catch_up(now: i64, first: i64, second: i64) -> bool {
    // Au plus trois périodes de retard, plafonnées à 120 ms. Une
    // demi-période par présentation résorbe un retard isolé sans rafale.
    let period = (second - first).clamp(0, 40_000);
    now - first < period * 3
}

fn pass(
    audio: Option<Input>,
    video: Option<Input>,
    window: &mut Option<Window>,
    controls: &Arc<Controls>,
    start: i64,
    mut paused: bool,
    hls: [bool; 2],
) -> Result<Option<(i64, bool, Option<Change>)>> {
    let bench = controls.live.as_ref().is_some_and(|l| l.bench);
    let mut servo = Servo::default();
    let mut flashes = Vec::new();
    let mut trace = vec![];
    let mut histogram = [0u64; 1001];
    let mut cancelled = false;
    let programs = video.as_ref().and_then(Input::programs);
    let duration = video.as_ref().and_then(|v| v.duration_us);
    controls
        .paused
        .store((video.is_some() && !bench) || paused, Relaxed);
    let (tx, rx) = mpsc::sync_channel::<Result<VideoUpdate>>(4);
    let has_video = video.is_some();
    let mut next = None;

    if let Some(video) = video {
        thread::spawn(move || {
            if let Err(e) = video.video_updates(|frame| Ok(tx.send(Ok(frame)).is_ok())) {
                let _ = tx.send(Err(e));
            }
        });
        let first = rx
            .recv()
            .context("Arrêt du décodeur vidéo")??
            .apply(Vec::new())?;
        if !bench && window.is_none() {
            let divisor = first.width.div_ceil(960).max(first.height.div_ceil(600));
            *window = Some(Window::new(
                first.width.div_ceil(divisor),
                first.height.div_ceil(divisor),
                true,
            )?);
        }
        next = Some(VideoUpdate::from(first));
    } else {
        drop(tx);
    }
    let origin = Instant::now();
    let measure = std::env::var_os("SILLAGE_MESURE_AV").is_some();
    let dates = measure && std::env::var_os("SILLAGE_DATES").is_some();
    let mut sound = audio
        .map(|a| Sound::start(a, controls.clone(), origin))
        .transpose()?;
    let mut clock = 0;
    let mut last_wall = origin.elapsed().as_micros() as i64;
    let mut done = !has_video;
    let mut current: Option<VideoUpdate> = None;
    let mut shown = 0;
    let mut skipped = 0;
    let mut late = 0;
    let mut video_end = 0;
    let mut title_time = -1;
    let mut first_draw = has_video;
    let mut first_skip = None;
    let mut late_pts = 0;
    let mut worst_gap = 0i64;
    let mut loop_stalls = 0u64;
    let mut worst_stamp_age = 0i64;
    let mut empty_episodes = 0u64;
    let mut waiting_for_video = false;
    let mut first_skip_gap = None;
    let mut delayed = 0u64;
    let mut last_frame_wall = None;
    let mut next_trace = 0;
    let mut audio_ended = sound.is_none();
    use std::ops::ControlFlow::{Break, Continue};
    let mut tick = |mut window: Option<&mut crate::window::App>| -> Result<_> {
        ensure!(!controls.failed.load(Relaxed), "Sortie audio interrompue");
        let wall = origin.elapsed().as_micros() as i64;
        let gap = wall - last_wall;
        worst_gap = worst_gap.max(gap);
        loop_stalls += u64::from(gap >= 40_000);
        let now = if audio_ended {
            clock + wall - last_wall
        } else {
            let (now, ended) = sound
                .as_mut()
                .context("Horloge audio absente")?
                .clock(wall)?;
            if let (Some(live), Some(sound)) = (&controls.live, &sound) {
                let t = sound.last;
                if !t.eof {
                    worst_stamp_age = worst_stamp_age.max(wall - t.wall);
                }
                if let Some(ppm) = servo.tick(live, t.dac, t.start) {
                    controls.ppm.store(ppm, Relaxed);
                    if trace.len() < 4096 && t.dac >= next_trace {
                        next_trace = (t.dac / 10_000_000 + 1) * 10_000_000;
                        let point = json!({"dac_us":t.dac,"media_us":t.start,"phase_us":servo.error_us,"ppm":ppm,"locked":servo.locked,"max_loop_us":worst_gap,
                            "shown":shown,"skipped":skipped,"underruns":controls.underruns.load(Relaxed)});
                        eprintln!("{point}");
                        trace.push(point);
                    }
                }
            }
            audio_ended = ended;
            now
        };
        if !paused {
            clock = clock.max(now);
        }
        last_wall = wall;
        let mut present: Option<VideoUpdate> = None;
        let mut hold_us = 0;
        // Une fois la surface prête, amorcer le son et synchroniser aussi la
        // toute première image locale. La pause garde son aperçu immédiat.
        let opening = first_draw
            && !paused
            && controls.live.is_none()
            && sound.as_ref().is_some_and(|s| s.last.awaiting_audio(wall));
        while !done && !opening {
            if next.is_none() {
                match rx.try_recv() {
                    Ok(frame) => next = Some(frame?),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        done = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            if next.as_ref().is_some_and(|f| f.pts > clock) && !(paused && first_draw) {
                break;
            }
            // Deux dates dues au même réveil ne justifient pas de remplacer
            // immédiatement la première image d’un fichier. Garder la même
            // borne de rattrapage que pour le direct, sans recaler l’horloge.
            if let Some(f) = &next {
                if let Some(prev) = &present {
                    if catch_up(clock, prev.pts, f.pts) {
                        break;
                    }
                } else if let (Some(last), Some(prev)) = (last_frame_wall, &current) {
                    hold_us = wait_between_frames(wall - last, f.pts - prev.pts, clock - f.pts);
                    if hold_us > 0 {
                        break;
                    }
                }
            }
            if let Some(ref previous) = present {
                first_skip.get_or_insert(previous.pts);
                first_skip_gap.get_or_insert(gap);
                skipped += 1;
            }
            let update = next.take().unwrap();
            if let Some(win) = window.as_deref_mut() {
                win.record(&update);
            }
            let direct = cfg!(target_os = "macos") && window.is_some() && controls.live.is_none();
            present = Some(update.compose(present.as_mut().or(current.as_mut()), direct)?);
        }
        if controls.live.is_some() {
            // Le délai de la précédente image est une estimation pour les
            // cadences variables. Compter une attente continue une seule fois.
            let empty = !done && next.is_none() && present.is_none() && clock >= video_end;
            empty_episodes += u64::from(empty && !waiting_for_video);
            waiting_for_video = empty;
        }
        let changed = present.is_some();
        if let Some(mut f) = present {
            last_frame_wall = Some(wall);
            if controls.live.is_some() {
                if let Some(prev) = &current
                    && clock - f.pts >= f.pts - prev.pts
                {
                    delayed += 1;
                }
                histogram[((clock - f.pts).max(0) / 1000).min(1000) as usize] += 1;
                if bench
                    && flashes.len() < 4096
                    && f.frame()?.pixels.iter().all(|p| p & 0xe0e0e0 == 0xe0e0e0)
                {
                    flashes.push((f.pts, wall));
                }
            }
            if clock - f.pts > late {
                late = clock - f.pts;
                late_pts = f.pts;
            }
            video_end = f.pts
                + current
                    .as_ref()
                    .map_or(40_000, |old| (f.pts - old.pts).clamp(1, 250_000));
            shown += 1;
            current = Some(f);
        }
        if let Some(win) = window {
            let redraw = if current.is_some() || opening {
                changed
            } else {
                first_draw
            };
            // Le rendu est mesuré à la remise à la sortie, avec la même
            // horloge média que le choix de l'image. Aucun recalage du PTS.
            let stamp = if dates && changed {
                let pts = current.as_ref().unwrap().pts;
                Some((pts, wall + pts - clock, origin.elapsed().as_micros()))
            } else {
                None
            };
            let open = win.update(current.as_mut(), redraw)?;
            if let Some((pts, due, sent)) = stamp {
                eprintln!("@s {pts} {due} {sent}");
            }
            if !open {
                cancelled = true;
                return Ok(Break(None));
            }
            if opening {
                controls.paused.store(false, Relaxed);
            } else if first_draw {
                first_draw = false;
                controls.paused.store(paused, Relaxed);
                if measure {
                    let size = win.size()?;
                    println!("start");
                    println!("window {} {}", size.0, size.1);
                }
            }
            let pos = (start + clock) / 1_000_000;
            if title_time != pos {
                title_time = pos;
                let state = if paused { " · pause" } else { "" };
                let channel = programs
                    .as_ref()
                    .filter(|(_, ids)| ids.len() > 1)
                    .map(|(n, _)| format!(" · programme {n}"))
                    .unwrap_or_default();
                win.set_title(&format!(
                    "Sillage{channel} · {:02}:{:02}:{:02}{state}",
                    pos / 3600,
                    pos / 60 % 60,
                    pos % 60
                ));
            }
            for (key, shift) in win.keys() {
                if key == Key::Escape {
                    cancelled = true;
                    return Ok(Break(None));
                }
                if key == Key::KeyM {
                    controls.mute.fetch_xor(true, Relaxed);
                }
                if controls.live.is_some() {
                    continue;
                }
                if key == Key::Space {
                    paused = !paused;
                    controls.paused.store(paused, Relaxed);
                    title_time = -1;
                }
                if key == Key::KeyP
                    && let Some((active, ids)) = &programs
                    && let Some(number) = adjacent(*active, ids, shift)
                {
                    return Ok(Break(Some((
                        start + clock,
                        paused,
                        Some(Change::Program(number)),
                    ))));
                }
                if (key == Key::KeyB && hls[0]) || (key == Key::KeyV && hls[1]) {
                    let at = (start + clock)
                        .min(duration.unwrap_or(i64::MAX).saturating_sub(1))
                        .max(0);
                    return Ok(Break(Some((
                        at,
                        paused,
                        Some(Change::Rendition {
                            subtitles: key == Key::KeyV,
                            backward: shift,
                        }),
                    ))));
                }
                if let Some(target) = destination(key, shift, start + clock, duration) {
                    return Ok(Break(Some((target, paused, None))));
                }
            }
            if cancelled {
                return Ok(Break(None));
            }
        }
        if done && audio_ended && clock >= video_end {
            return Ok(Break(None));
        }
        let delay = if controls.live.is_some() {
            Duration::from_micros(
                next.as_ref()
                    .map_or(1500, |f| (f.pts - clock - 1000).clamp(500, 8000))
                    as u64,
            )
        } else if paused {
            Duration::from_millis(32)
        } else if opening {
            Duration::from_micros(500)
        } else if let Some(f) = &next {
            Duration::from_micros((f.pts - clock - 600).max(hold_us).clamp(500, 40_000) as u64)
        } else if done {
            Duration::from_millis(8)
        } else {
            POLL
        };
        Ok(Continue(delay))
    };
    if let Some(win) = window.as_mut() {
        if let Some(action) = win.run(|app| tick(Some(app)))? {
            return Ok(Some(action));
        }
    } else {
        loop {
            let at = Instant::now();
            let Continue(delay) = tick(None)? else { break };
            if controls.live.is_some() {
                thread::park_timeout(delay);
            } else {
                sillage::wait_until_presentation(at + delay);
            }
        }
    }
    if let Some(live) = &controls.live {
        let sound = sound.as_ref().context("Sortie absente")?;
        let mut total = 0;
        let p99 = histogram.iter().position(|v| {
            total += v;
            total * 100 >= shown * 99
        });
        let mut av = pair_markers(&flashes, &sound.pulses);
        av.sort_unstable();
        *controls.report.lock().unwrap() = json!({"frames":shown,"skipped":skipped,"first_skip_us":first_skip,"max_late_us":late,"late_pts_us":late_pts,
            "loop_gaps_40ms":loop_stalls,"max_stamp_age_us":worst_stamp_age,
            "video_empty_episodes":empty_episodes,"first_skip_loop_us":first_skip_gap,
            "late_by_period":delayed,"max_loop_us":worst_gap,"dac_frames":sound.last.rendered,"late_p99_bucket_ms":p99,
            "underruns":controls.underruns.load(Relaxed),"lost_stamps":controls.lost_stamps.load(Relaxed),
            "output_hz":sound.hz,"media_us":sound.last.end,"dac_us":sound.last.dac,"locks":servo.locks,
            "peak_phase_us":servo.peak_us,"last_phase_us":servo.error_us,"locked_at_end":servo.locked,"trace":trace,"cancelled":cancelled,
            "bench":live.bench,"pairs":av.len(),"flashes":flashes.len(),"pulses":sound.pulses.len(),"max_av_us":av.last(),
            "av_p99_us":av.get(av.len()*99/100)});
        return Ok(None);
    }
    if measure && let Some(sound) = sound {
        let (draws, shared) = window.as_ref().map_or((0, 0), Window::draws);
        println!(
            "fin {shown} {skipped} {late} {} {} {} {} {} {} {} {draws} {shared}",
            sound.last.rendered,
            sound.hz,
            controls.underruns.load(Relaxed),
            controls.lost_stamps.load(Relaxed),
            u8::from(controls.mute.load(Relaxed)),
            u8::from(cancelled),
            clock
        );
    }
    if has_video && shown == 0 {
        bail!("Aucune image présentée");
    }
    println!(
        "images={shown} sautées={skipped} retard_max_us={late} pts_retard_us={late_pts} premier_saut_us={first_skip:?} sous_alimentations={} horloge_us={clock}",
        controls.underruns.load(Relaxed)
    );
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pcm_blocks_keep_samples_dates_and_short_tail() {
        let (mut tx, mut rx) = RingBuffer::new(7);
        let frames: Vec<_> = (0..16)
            .map(|i| ([i as f32 / 16., -(i as f32) / 16.], micros(i + 1, 48_000)))
            .collect();
        assert!(publish_pcm(&mut tx, &frames[..5]));
        let mut out = [0.; 10];
        assert_eq!(render_pcm(&mut rx, &mut out, false), Some(frames[4].1));
        assert_eq!(
            out.as_slice(),
            frames[..5].iter().flat_map(|x| x.0).collect::<Vec<_>>()
        );
        assert!(publish_pcm(&mut tx, &frames[5..12]));
        assert_eq!(render_pcm(&mut rx, &mut out, false), Some(frames[9].1));
        assert_eq!(
            out.as_slice(),
            frames[5..10].iter().flat_map(|x| x.0).collect::<Vec<_>>()
        );
        assert_eq!(render_pcm(&mut rx, &mut out, false), None);
        assert_eq!(rx.slots(), 2);
        assert!(publish_pcm(&mut tx, &frames[12..]));
        out.fill(0.);
        assert_eq!(render_pcm(&mut rx, &mut out, true), Some(frames[14].1));
        assert_eq!(out, [0.; 10]);
        assert_eq!(rx.pop().unwrap(), frames[15]);
        drop(rx);
        assert!(!publish_pcm(&mut tx, &frames[..1]));
    }

    #[test]
    fn program_navigation_wraps() {
        let ids = [101, 202, 303];
        assert_eq!(adjacent(101, &ids, true), Some(303));
        assert_eq!(adjacent(303, &ids, false), Some(101));
        assert_eq!(adjacent(101, &ids, false), Some(202));
        assert_eq!(adjacent(101, &[101], false), None);
    }
    #[test]
    fn seeks_are_bounded() {
        let d = Some(60_000_000);
        assert_eq!(destination(Key::Digit7, false, 0, d), Some(42_000_000));
        assert_eq!(
            destination(Key::ArrowRight, true, 20_000_000, d),
            Some(50_000_000)
        );
        assert_eq!(destination(Key::ArrowLeft, false, 300_000, d), Some(0));
        assert_eq!(
            destination(Key::ArrowLeft, true, 44_000_000, d),
            Some(14_000_000)
        );
        assert_eq!(
            destination(Key::ArrowRight, false, 2_000_000, d),
            Some(7_000_000)
        );
        assert_eq!(
            destination(Key::ArrowRight, false, 59_000_000, d),
            Some(59_900_000)
        );
        assert_eq!(destination(Key::Home, false, 35_000_000, None), Some(0));
        assert_eq!(destination(Key::Digit5, false, 0, None), None);
    }
    #[test]
    fn video_origin_waits_for_playback_and_not_just_the_callback() {
        let silence = Stamp::default();
        assert!(silence.awaiting_audio(12_000));
        let active = Stamp {
            wall: 20_000,
            end: 10_000,
            rendered: 480,
            ..silence
        };
        assert!(active.awaiting_audio(19_999));
        assert!(!active.awaiting_audio(20_000));
        let next = Stamp {
            wall: 30_000,
            start: 10_000,
            end: 20_000,
            ..active
        };
        assert!(!next.awaiting_audio(20_000));
        assert!(
            !Stamp {
                eof: true,
                ..silence
            }
            .awaiting_audio(0)
        );
    }
    #[test]
    fn audio_clock_latency_starvation_and_tail() {
        let s = Stamp {
            wall: 20_000,
            start: 10_000,
            end: 20_000,
            eof: false,
            ..Default::default()
        };
        assert_eq!(s.media(15_000), 5_000);
        assert_eq!(s.media(45_000), 20_000);
        assert_eq!(Stamp { eof: true, ..s }.media(45_000), 35_000);
    }
    #[test]
    fn short_stalls_recover_but_catch_up_never_grows_unbounded() {
        for period in [16_667, 20_000, 40_000, 80_000] {
            let limit = (3 * period).min(120_000);
            assert!(catch_up(limit - 1, 0, period));
            assert!(!catch_up(limit, 0, period));
            assert!(!catch_up(500_000, 0, period));
        }
        // Réveil après une absence de 95 ms, puis images de 20 ms
        // au lieu de 40. Le décalage se résorbe en cinq présentations.
        let mut now = 95_000;
        for i in 0..5 {
            let pts = i * 40_000;
            if now >= pts + 40_000 {
                assert!(catch_up(now, pts, pts + 40_000));
            }
            now = (now + 20_000).max(pts + 40_000);
        }
        assert_eq!(now, 200_000);
        assert!(!catch_up(10_000, 0, 0));
    }

    #[test]
    fn repeated_late_wakes_keep_a_visible_interval_and_bound_backlog() {
        let mut pts = 0;
        let mut last = 0;
        let mut times = Vec::new();
        // Une attente fixe de 20 ms repousserait l'image de 40 ms
        // au réveil de 161 ms, donc au-delà du seuil de 120 ms.
        for wall in [
            110_000, 110_000, 126_666, 127_000, 161_000, 178_000, 195_000, 198_000, 217_000,
            218_000, 240_000,
        ] {
            if wall >= pts && wait_between_frames(wall - last, 40_000, wall - pts) == 0 {
                assert!(catch_up(wall, pts, pts + 40_000));
                times.push(wall);
                last = wall;
                pts += 40_000;
            }
        }
        assert_eq!(
            times,
            [
                110_000, 127_000, 161_000, 178_000, 198_000, 218_000, 240_000
            ]
        );
        assert!(!catch_up(161_000, 40_000, 80_000));
    }

    #[test]
    fn file_keeps_both_frames_after_one_late_wake() {
        // À 87 ms les images de 40 et 80 ms sont toutes deux prêtes.
        // La première reste visible 20 ms sans reporter celle de 160 ms.
        let mut last = 0;
        let mut pts = 40_000;
        let mut draws = Vec::new();
        for wall in [87_000, 87_000, 106_999, 107_000, 120_000, 127_000, 160_000] {
            if wall >= pts && wait_between_frames(wall - last, 40_000, wall - pts) == 0 {
                if wall >= pts + 40_000 {
                    assert!(catch_up(wall, pts, pts + 40_000));
                }
                draws.push((pts, wall));
                last = wall;
                pts += 40_000;
            }
        }
        assert_eq!(
            draws,
            [
                (40_000, 87_000),
                (80_000, 107_000),
                (120_000, 127_000),
                (160_000, 160_000)
            ]
        );
        assert!(!catch_up(160_000, 40_000, 80_000));
    }

    #[test]
    fn fractional_rate_changes_keep_stereo_continuous() {
        for (src, dst) in [(44100, 48000), (48000, 44100), (48000, 48000)] {
            let mut converter = RateConverter::default();
            let count = src * 6;
            let mut consumed = 0u64;
            let mut frames = 0u64;
            let mut phase_error = 0f64;
            for step in 0..=count {
                let x = step.min(count - 1) as f32 / count as f32;
                let ppm = if step < src * 2 {
                    250
                } else if step < src * 4 {
                    -200
                } else {
                    100
                };
                converter.ppm = ppm;
                assert!(converter.push(src, dst, &[[x, -x]], |pair| {
                    let expected = (consumed as f64 / 1e6 * src as f64 / dst as f64)
                        .min((count - 1) as f64)
                        / count as f64;
                    phase_error = phase_error.max((f64::from(pair[0]) - expected).abs());
                    assert_eq!(pair[0], -pair[1]);
                    frames += 1;
                    consumed += (1_000_000 + ppm) as u64;
                    true
                }));
            }
            assert!(phase_error < 1e-6);
            assert!(frames < dst as u64 * 6);
            assert!((consumed as i64 - 6_000_000 * dst as i64).abs() <= 1_000_250);
        }
    }

    #[test]
    fn missing_marker_never_shifts_subsequent_pairs() {
        let audio = [(0, 100), (2_000_000, 2_000_100), (4_000_000, 4_000_100)];
        let video = [(0, 200), (4_000_000, 4_000_220)];
        assert_eq!(pair_markers(&video, &audio), [100, 120]);
        assert_eq!(pair_markers(&audio, &video), [100, 120]);
    }

    #[test]
    fn resampling_across_blocks() {
        for (src, dst) in [(44100, 48000), (48000, 44100), (48000, 48000)] {
            let mut conv = RateConverter::default();
            let mut n = 0;
            let mut accept = |v: Stereo| {
                assert_eq!(v, [0.25, -0.5]);
                n += 1;
                true
            };
            for _ in 0..100 {
                conv.push(
                    src,
                    dst,
                    &vec![[0.25, -0.5]; src as usize / 100],
                    &mut accept,
                );
            }
            conv.push(src, dst, &[[0.25, -0.5]], accept);
            assert_eq!(n, dst);
        }
    }
}
