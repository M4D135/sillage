#![forbid(unsafe_code)]
#![cfg_attr(windows, windows_subsystem = "windows")]
mod files;
mod mark;
mod ui;
use anyhow::{Context, Result, ensure};
use softbuffer::Surface;
use std::{
    io::Write,
    num::NonZeroU32,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use vibe_lib::{LocalFile, Picture, Player, Settings, Source, State};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{CursorIcon, Fullscreen, Window, WindowId},
};

#[derive(PartialEq, Clone, Copy)]
enum Action {
    Open,
    Demo,
    Toggle,
    Prev,
    Next,
    Volume,
    Seek,
    Full,
    Mute,
    List,
    Item(usize),
}
enum Message {
    Frame,
    Files(Result<Vec<PathBuf>>),
}
type Screen = Surface<Arc<Window>, Arc<Window>>;
#[derive(Default)]
struct Model {
    phase: f32,
    items: Vec<PathBuf>,
    index: usize,
    demo: Option<tempfile::NamedTempFile>,
    player: Option<Player>,
    frame: Option<Arc<Picture>>,
    paused: bool,
    volume: f32,
    saved: f32,
    error: Option<String>,
    list: bool,
    scroll: usize,
    full: bool,
    controls: bool,
}
impl Model {
    fn state(&self) -> State {
        self.player.as_ref().map_or(State::Failed, Player::state)
    }
    fn name(&self, i: usize) -> String {
        if self.demo.is_some() {
            return "Démo Vibe Lib".into();
        }
        self.items[i]
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into()
    }
    fn play(&mut self, i: usize, wake: impl Fn() + Send + Sync + 'static) -> Result<()> {
        self.player = None;
        self.frame = None;
        self.error = None;
        self.index = i;
        self.paused = false;
        self.controls = true;
        self.scroll = i.saturating_sub(2);
        let path = self.items[i].clone();
        ensure!(
            path.is_file(),
            "Fichier introuvable. Sélectionnez une autre vidéo."
        );
        let settings = Settings {
            volume: self.volume,
            silent: self.demo.is_some(),
            ..Default::default()
        };
        self.player = Some(Player::open(
            Source::File(Arc::new(LocalFile(path))),
            settings,
            wake,
        )?);
        Ok(())
    }
    fn demo_file(&mut self) -> Result<()> {
        let mut f = tempfile::Builder::new().suffix(".mp4").tempfile()?;
        f.write_all(include_bytes!("../traversee.mp4"))?;
        self.items = vec![f.path().to_owned()];
        self.demo = Some(f);
        self.list = false;
        Ok(())
    }
    fn sound(&mut self, value: f32) {
        self.volume = value.clamp(0., 1.);
        if let Some(p) = &self.player {
            p.sound(self.volume, 0);
        }
    }
    fn next_item(&self) -> Option<usize> {
        (self.index + 1 < self.items.len()).then_some(self.index + 1)
    }
}
struct App {
    model: Model,
    proxy: EventLoopProxy<Message>,
    screen: Option<Screen>,
    hits: Vec<ui::Hit>,
    mouse: (f32, f32),
    paths: Vec<PathBuf>,
    selecting: bool,
    drag: Option<Action>,
    hide: Option<Instant>,
    pulse: Instant,
    active: bool,
    covered: bool,
    fatal: Option<anyhow::Error>,
}
impl App {
    fn redraw(&self) {
        if let Some(s) = &self.screen {
            s.window().request_redraw();
        }
    }
    fn play(&mut self, i: usize) -> Result<()> {
        let proxy = self.proxy.clone();
        let res = self.model.play(i, move || {
            let _ = proxy.send_event(Message::Frame);
        });
        if let Some(s) = &self.screen {
            s.window()
                .set_title(&format!("{}  ·  Vibe Player Lite", self.model.name(i)));
        }
        self.reveal();
        res
    }
    fn open(&mut self, paths: Vec<PathBuf>) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let items = files::expand(paths)?;
        self.model.player = None;
        self.model.demo = None;
        self.model.list = items.len() > 1;
        self.model.items = items;
        self.play(0)
    }
    fn show(&mut self, result: Result<()>) {
        if let Err(e) = result {
            self.model.error = Some(e.to_string());
            self.reveal();
        }
        self.redraw();
    }
    fn reveal(&mut self) {
        self.model.controls = true;
        self.hide = (self.model.full
            && !self.model.list
            && !self.model.paused
            && self.model.error.is_none())
        .then(|| Instant::now() + Duration::from_secs(3));
        if let Some(s) = &self.screen {
            s.window().set_cursor_visible(true);
        }
    }
    fn action(&mut self, a: Action, value: f32) -> Result<()> {
        use Action::*;
        self.model.error = None;
        let m = &mut self.model;
        let state = m.state();
        match a {
            Open if !self.selecting => {
                let proxy = self.proxy.clone();
                std::thread::Builder::new().spawn(move || {
                    let _ = proxy.send_event(Message::Files(files::pick()));
                })?;
                self.selecting = true;
            }
            Demo => {
                m.demo_file()?;
                return self.play(0);
            }
            Volume => m.sound(value),
            Mute => {
                if m.volume > 0. {
                    m.saved = m.volume;
                    m.sound(0.);
                } else {
                    m.sound(m.saved.max(0.05));
                }
            }
            _ if m.items.is_empty() => return Ok(()),
            List => m.list = !m.list,
            Full => {
                m.full = !m.full;
                if let Some(s) = &self.screen {
                    s.window()
                        .set_fullscreen(m.full.then_some(Fullscreen::Borderless(None)));
                }
            }
            Item(i) if i < m.items.len() => return self.play(i),
            Prev => {
                let i = m.index.saturating_sub(1);
                return self.play(i);
            }
            Next => {
                if let Some(i) = m.next_item() {
                    return self.play(i);
                }
            }
            Toggle if matches!(state, State::Ended | State::Failed) => {
                let i = m.index;
                return self.play(i);
            }
            Toggle => {
                if let Some(p) = &m.player {
                    m.paused = !m.paused;
                    p.pause(m.paused);
                }
            }
            Seek => {
                if let Some(p) = &m.player {
                    if p.seekable() {
                        p.seek((value * p.duration() as f32) as u64);
                    }
                }
            }
            _ => (),
        }
        self.reveal();
        Ok(())
    }
    fn update(&mut self) {
        let m = &mut self.model;
        if let Some(p) = &m.player {
            if let Some(frame) = p.picture() {
                m.frame = Some(frame);
            }
            match p.state() {
                State::Ended => {
                    if let Some(i) = m.next_item() {
                        let r = self.play(i);
                        self.show(r);
                    } else {
                        self.reveal();
                        self.hide = None;
                    }
                }
                State::Failed => {
                    m.error = Some(p.failure().unwrap_or_else(|| "Vidéo illisible".into()));
                    self.reveal();
                }
                _ => (),
            }
        }
        self.redraw();
    }
    fn paint(&mut self) -> Result<()> {
        let Some(s) = &mut self.screen else {
            return Ok(());
        };
        let size = s.window().inner_size();
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return Ok(());
        };
        let scale = s.window().scale_factor() as f32;
        if size.width as f32 / scale < 400. || size.height as f32 / scale < 250. {
            return Ok(());
        }
        let err = |e: softbuffer::SoftBufferError| anyhow::anyhow!("{e}");
        s.resize(w, h).map_err(err)?;
        let mut pixels = s.buffer_mut().map_err(err)?;
        self.hits = ui::draw(
            &self.model,
            &mut pixels,
            size.width as usize,
            scale,
            self.mouse,
        )?;
        pixels.present().map_err(err)
    }
    fn key(&mut self, key: Key, repeat: bool) -> Result<()> {
        use Action::*;
        use NamedKey::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Enter, Escape, F11, Space};
        let m = &self.model;
        match key {
            Key::Named(ArrowUp) => self.model.sound(m.volume + 0.05),
            Key::Named(ArrowDown) => self.model.sound(m.volume - 0.05),
            Key::Named(ArrowLeft | ArrowRight) => {
                if let Some(p) = &m.player {
                    let delta = if key == Key::Named(ArrowLeft) {
                        -5000
                    } else {
                        5000
                    };
                    p.seek(p.position().saturating_add_signed(delta));
                }
            }
            _ if repeat => return Ok(()),
            Key::Named(Space | Enter) => {
                return self.action(if m.items.is_empty() { Open } else { Toggle }, 0.);
            }
            Key::Named(Escape) if m.full => return self.action(Full, 0.),
            Key::Named(Escape) if m.list => return self.action(List, 0.),
            Key::Named(F11) => return self.action(Full, 0.),
            Key::Character(s) => {
                return self.action(
                    match s.to_lowercase().as_str() {
                        "f" => Full,
                        "o" => Open,
                        "m" => Mute,
                        "n" => Next,
                        "p" => Prev,
                        "l" => List,
                        _ => return Ok(()),
                    },
                    0.,
                );
            }
            _ => (),
        }
        self.reveal();
        Ok(())
    }
}
impl ApplicationHandler<Message> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        let create = || -> Result<Screen> {
            let w = Arc::new(
                events.create_window(
                    Window::default_attributes()
                        .with_window_icon(
                            winit::window::Icon::from_rgba(mark::icon(128), 128, 128).ok(),
                        )
                        .with_title("Vibe Player Lite  ·  Vibe Lib")
                        .with_inner_size(LogicalSize::new(900., 552.))
                        .with_min_inner_size(LogicalSize::new(520., 334.)),
                )?,
            );
            let ctx = softbuffer::Context::new(w.clone()).map_err(|e| anyhow::anyhow!("{e}"))?;
            Surface::new(&ctx, w).map_err(|e| anyhow::anyhow!("{e}"))
        };
        match create() {
            Ok(s) => self.screen = Some(s),
            Err(e) => {
                self.fatal = Some(e);
                events.exit();
            }
        }
    }
    fn user_event(&mut self, _: &ActiveEventLoop, msg: Message) {
        match msg {
            Message::Frame => self.update(),
            Message::Files(paths) => {
                self.selecting = false;
                let r = paths.and_then(|v| self.open(v));
                self.show(r);
            }
        }
    }
    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Focused(f) => self.active = f,
            WindowEvent::Occluded(f) => self.covered = f,
            WindowEvent::DroppedFile(p) => self.paths.push(p),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.paint() {
                    self.fatal = Some(e);
                    events.exit();
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.redraw(),
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                let r = self.key(event.logical_key, event.repeat);
                self.show(r);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let Some(s) = &self.screen else {
                    return;
                };
                let old = self.hits.iter().position(|h| h.contains(self.mouse));
                self.mouse = position.to_logical::<f32>(s.window().scale_factor()).into();
                let new = self.hits.iter().position(|h| h.contains(self.mouse));
                s.window().set_cursor(if new.is_some() {
                    CursorIcon::Pointer
                } else {
                    CursorIcon::Default
                });
                if old != new || !self.model.controls {
                    self.redraw();
                }
                self.reveal();
                if let Some(a) = self.drag {
                    if let Some(h) = self.hits.iter().find(|h| h.1 == a) {
                        let value = h.fraction(self.mouse.0);
                        let r = self.action(a, value);
                        self.show(r);
                    }
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                self.drag = None;
                if state == ElementState::Pressed {
                    if let Some(hit) = self.hits.iter().find(|h| h.contains(self.mouse)) {
                        let a = hit.1;
                        let value = hit.fraction(self.mouse.0);
                        if a == Action::Volume {
                            self.drag = Some(a);
                        }
                        let r = self.action(a, value);
                        self.show(r);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } if self.model.list => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if y != 0. {
                    self.model.scroll = self
                        .model
                        .scroll
                        .saturating_add_signed(if y > 0. { -1 } else { 1 })
                        .min(self.model.items.len() - 1);
                    self.redraw();
                }
            }
            _ => (),
        }
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if !self.paths.is_empty() {
            let paths = std::mem::take(&mut self.paths);
            let r = self.open(paths);
            self.show(r);
        }
        if self.hide.is_some_and(|t| t <= Instant::now()) {
            self.model.controls = false;
            self.hide = None;
            if let Some(s) = &self.screen {
                s.window().set_cursor_visible(false);
            }
            self.redraw();
        }
        let mut next = self.hide;
        if self.model.items.is_empty() && self.active && !self.covered && !self.selecting {
            let now = Instant::now();
            if now >= self.pulse {
                self.model.phase = (self.model.phase + 0.105) % std::f32::consts::TAU;
                self.pulse = now + Duration::from_millis(50);
                self.redraw();
            }
            next = Some(self.pulse);
        }
        events.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

fn check() -> Result<()> {
    let mut m = Model::default();
    let mut buf = vec![0; 900 * 552];
    ensure!(ui::draw(&m, &mut buf, 900, 1., (-1., -1.))?.len() == 2);
    m.demo_file()?;
    m.play(0, || {})?;
    let start = Instant::now();
    let p = m.player.as_ref().context("Démo absente")?;
    while m.frame.is_none() {
        ensure!(
            start.elapsed() < Duration::from_secs(12) && p.state() != State::Failed,
            "Lecture impossible {:?}",
            p.failure()
        );
        m.frame = p.picture();
        std::thread::sleep(Duration::from_millis(8));
    }
    ensure!(p.duration() >= 11_900 && p.seekable());
    p.pause(true);
    p.seek(6_000);
    while p.state() != State::Paused || p.position().abs_diff(6_000) > 100 {
        ensure!(
            start.elapsed() < Duration::from_secs(15) && p.state() != State::Failed,
            "Pause ou navigation impossible"
        );
        std::thread::sleep(Duration::from_millis(8));
    }
    p.pause(false);
    let hits = ui::draw(&m, &mut buf, 900, 1., (-1., -1.))?;
    ensure!(
        hits.iter().any(|h| h.1 == Action::Seek)
            && buf[250 * 900..251 * 900].iter().any(|p| *p != 0x020407)
    );
    m.list = true;
    ui::draw(&m, &mut buf, 900, 1., (-1., -1.))?;
    ensure!(buf[250 * 900 + 4] != 0x020407 && buf[250 * 900 + 580] != 0x020407);
    Ok(())
}
fn main() -> Result<()> {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if paths == [PathBuf::from("--self-test")] {
        return check();
    }
    let events = EventLoop::<Message>::with_user_event().build()?;
    let mut app = App {
        model: Model {
            volume: 0.75,
            controls: true,
            ..Default::default()
        },
        proxy: events.create_proxy(),
        screen: None,
        hits: vec![],
        mouse: (-1., -1.),
        paths,
        selecting: false,
        drag: None,
        hide: None,
        pulse: Instant::now(),
        active: true,
        covered: false,
        fatal: None,
    };
    events.run_app(&mut app)?;
    if let Some(e) = app.fatal {
        return Err(e);
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wave_moves_only_on_the_welcome_screen() {
        let mut m = Model::default();
        let mut a = vec![0; 600 * 400];
        let mut b = a.clone();
        let render = |m: &Model, out: &mut [u32]| {
            ui::draw(m, out, 600, 1., (-1., -1.)).unwrap();
        };
        render(&m, &mut a);
        m.phase = 1.;
        render(&m, &mut b);
        assert!(a != b);
        m.items.push("x.mp4".into());
        render(&m, &mut a);
        m.phase = 2.;
        render(&m, &mut b);
        assert!(a == b);
    }
    #[test]
    fn demo_and_controls() {
        check().unwrap();
    }
    #[test]
    fn playlist_stops_after_last_video() {
        let mut m = Model {
            items: vec!["a.mp4".into(), "b.mp4".into()],
            ..Default::default()
        };
        assert_eq!(m.next_item(), Some(1));
        m.index = 1;
        assert_eq!(m.next_item(), None);
        m.sound(1.05);
        assert_eq!(m.volume, 1.);
    }
}
