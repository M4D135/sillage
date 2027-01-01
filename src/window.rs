//! Sortie en mémoire et événements de fenêtre en Rust.
use anyhow::{Context, Result, ensure};
use softbuffer::{Context as SoftContext, Surface};
use std::num::NonZeroU32;
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{Key, KeyCode, PhysicalKey};
use winit::platform::run_on_demand::EventLoopExtRunOnDemand;
use winit::window::{Window, WindowId};

type Screen = Surface<Arc<Window>, Arc<Window>>;

pub struct PlayerWindow {
    app: App,
    events: EventLoop<()>,
}

#[derive(Default)]
pub struct App {
    #[cfg(target_os = "macos")]
    shared: Option<vibe_lib_core::macos::Display>,
    screen: Option<Result<Screen>>,
    initial: LogicalSize<f64>,
    position: Option<winit::dpi::PhysicalPosition<i32>>,
    visible: bool,
    dirty: bool,
    shared_draws: u64,
    draws: u64,
    shift: bool,
    keys: Vec<(KeyCode, bool)>,
    closed: bool,
}

fn graphics(e: softbuffer::SoftBufferError) -> anyhow::Error {
    anyhow::anyhow!("Sortie vidéo indisponible ({e})")
}

impl App {
    fn create(&self, events: &ActiveEventLoop) -> Result<Screen> {
        let mut attrs = Window::default_attributes()
            .with_title("Vibe Lib")
            .with_visible(self.visible)
            .with_inner_size(self.initial);
        if let Some(pos) = self.position {
            attrs = attrs.with_position(pos);
        }
        let window = Arc::new(events.create_window(attrs)?);
        let context = SoftContext::new(window.clone()).map_err(graphics)?;
        Surface::new(&context, window).map_err(graphics)
    }
}

// Les lettres suivent la disposition du clavier. Les chiffres conservent
// leur rang physique pour que la rangée AZERTY fonctionne sans Maj.
fn shortcut(code: KeyCode, logical: &Key) -> Option<KeyCode> {
    if let Key::Character(c) = logical {
        match c.as_str() {
            "m" | "M" => return Some(KeyCode::KeyM),
            "b" | "B" => return Some(KeyCode::KeyB),
            "v" | "V" => return Some(KeyCode::KeyV),
            "p" | "P" => return Some(KeyCode::KeyP),
            _ if matches!(
                code,
                KeyCode::KeyM | KeyCode::KeyB | KeyCode::KeyV | KeyCode::KeyP
            ) =>
            {
                return None;
            }
            _ => {}
        }
    }
    Some(code)
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.screen.is_none() {
            self.screen = Some(self.create(events));
            #[cfg(target_os = "macos")]
            if let Some(Ok(s)) = self.screen.as_ref() {
                self.shared = vibe_lib_core::macos::Display::attach(s.window());
            }
            self.dirty = true;
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested | WindowEvent::Destroyed => self.closed = true,
            WindowEvent::Resized(_)
            | WindowEvent::RedrawRequested
            | WindowEvent::Occluded(false) => self.dirty = true,
            WindowEvent::Focused(false) => self.shift = false,
            WindowEvent::ModifiersChanged(m) => self.shift = m.state().shift_key(),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state == ElementState::Pressed && !event.repeat => {
                if let PhysicalKey::Code(code) = event.physical_key
                    && let Some(code) = shortcut(code, &event.logical_key)
                {
                    self.keys.push((code, self.shift));
                }
            }
            _ => {}
        }
    }
}

impl PlayerWindow {
    pub fn new(width: usize, height: usize, visible: bool) -> Result<Self> {
        let app = App {
            initial: LogicalSize::new(width as f64, height as f64),
            visible,
            ..App::default()
        };
        let mut builder = EventLoop::builder();
        #[cfg(target_os = "macos")]
        if !visible || std::env::var_os("SILLAGE_MESURE_AV").is_some() {
            use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
            builder
                .with_activation_policy(ActivationPolicy::Accessory)
                .with_activate_ignoring_other_apps(false);
        }
        Ok(Self {
            app,
            events: builder.build()?,
        })
    }

    pub fn draws(&self) -> (u64, u64) {
        (self.app.draws, self.app.shared_draws)
    }

    // Garder la boucle native active jusqu’à la fin du passage ou au saut.
    pub fn run<T, F>(&mut self, step: F) -> Result<T>
    where
        F: FnMut(&mut App) -> Result<ControlFlow<T, Duration>>,
    {
        // Sur macOS run_app_on_demand ferme les NSWindow à sa sortie.
        // Un saut doit donc recréer la surface, à la même géométrie.
        if self.app.closed {
            self.app = App {
                visible: self.app.visible,
                initial: self.app.initial,
                position: self.app.position,
                draws: self.app.draws,
                shared_draws: self.app.shared_draws,
                ..App::default()
            };
        }
        let mut runner = Runner {
            app: &mut self.app,
            step,
            result: None,
            deadline: Instant::now(),
        };
        self.events.run_app_on_demand(&mut runner)?;
        runner.result.context("Arrêt inattendu de la fenêtre")?
    }
}

struct Runner<'a, F, T> {
    app: &'a mut App,
    step: F,
    result: Option<Result<T>>,
    deadline: Instant,
}

impl<F, T> ApplicationHandler for Runner<'_, F, T>
where
    F: FnMut(&mut App) -> Result<ControlFlow<T, Duration>>,
{
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.app.resumed(events);
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.app.window_event(events, id, event);
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self.result.is_some() || self.app.screen.is_none() {
            return;
        }
        let now = Instant::now();
        if self.app.closed || self.app.dirty || !self.app.keys.is_empty() || now >= self.deadline {
            match (self.step)(self.app) {
                Ok(ControlFlow::Continue(wait)) => self.deadline = now + wait,
                Ok(ControlFlow::Break(value)) => self.result = Some(Ok(value)),
                Err(error) => self.result = Some(Err(error)),
            }
        }
        if self.result.is_some() {
            if !self.app.closed
                && let Some(Ok(s)) = self.app.screen.as_ref()
            {
                let w = s.window();
                self.app.initial = w.inner_size().to_logical(w.scale_factor());
                self.app.position = w.outer_position().ok();
            }
            events.exit();
        } else {
            events.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(self.deadline));
        }
    }
}

impl App {
    pub fn record(&mut self, _update: &vibe_lib_core::VideoUpdate) {
        #[cfg(target_os = "macos")]
        if let Some(display) = self.shared.as_mut() {
            display.record(_update);
        }
    }

    pub fn size(&self) -> Result<(u32, u32)> {
        let surface = self
            .screen
            .as_ref()
            .context("Fenêtre absente")?
            .as_ref()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let size = surface.window().inner_size();
        Ok((size.width, size.height))
    }

    pub fn set_title(&self, title: &str) {
        if let Some(Ok(s)) = &self.screen {
            s.window().set_title(title);
        }
    }

    pub fn keys(&mut self) -> impl Iterator<Item = (KeyCode, bool)> + '_ {
        self.keys.drain(..)
    }

    pub fn update(
        &mut self,
        frame: Option<&mut vibe_lib_core::VideoUpdate>,
        changed: bool,
    ) -> Result<bool> {
        if self.closed {
            return Ok(false);
        }
        let screen = self
            .screen
            .as_mut()
            .context("Fenêtre absente")?
            .as_mut()
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        if changed || self.dirty {
            let size = screen.window().inner_size();
            if let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
            {
                #[cfg(target_os = "macos")]
                if let Some(display) = self.shared.as_mut() {
                    // Avant la première date vidéo, la couche étire un seul
                    // pixel opaque. La sortie de secours ne garde donc pas
                    // une image noire pleine taille sous la vidéo.
                    let shown = match frame.as_deref() {
                        Some(f) => display.present_update(f, w.get(), h.get()),
                        None => display.present(&[0], 1, 1),
                    };
                    if shown {
                        self.dirty = false;
                        self.draws += u64::from(changed);
                        self.shared_draws += u64::from(changed);
                        return Ok(true);
                    }
                    display.hide();
                }
                let (pixels, width, height) = if let Some(f) = frame {
                    let rgb = f.frame()?;
                    (rgb.pixels.as_slice(), rgb.width, rgb.height)
                } else {
                    (&[0][..], 1, 1)
                };
                screen.resize(w, h).map_err(graphics)?;
                let mut out = screen.buffer_mut().map_err(graphics)?;
                scale(
                    pixels,
                    width,
                    height,
                    &mut out,
                    w.get() as usize,
                    h.get() as usize,
                )?;
                out.present().map_err(graphics)?;
                self.draws += u64::from(changed);
                self.dirty = false;
            }
        }
        Ok(true)
    }
}

fn scale(src: &[u32], sw: usize, sh: usize, dst: &mut [u32], w: usize, h: usize) -> Result<()> {
    ensure!(
        sw > 0
            && sh > 0
            && w > 0
            && h > 0
            && sw.checked_mul(sh) == Some(src.len())
            && w.checked_mul(h) == Some(dst.len()),
        "Dimensions du tampon vidéo invalides"
    );
    if (sw, sh) == (w, h) {
        dst.copy_from_slice(src);
        return Ok(());
    }
    let (dw, dh) = if w * sh <= h * sw {
        (w, (w * sh / sw).max(1))
    } else {
        ((h * sw / sh).max(1), h)
    };
    let (x, y) = ((w - dw) / 2, (h - dh) / 2);
    dst[..y * w].fill(0);
    dst[(y + dh) * w..].fill(0);
    for (dy, line) in dst[y * w..(y + dh) * w].chunks_exact_mut(w).enumerate() {
        let start = dy * sh / dh * sw;
        let row = &src[start..start + sw];
        line[..x].fill(0);
        line[x + dw..].fill(0);
        let out = &mut line[x..x + dw];
        if sw == dw {
            out.copy_from_slice(row);
        } else {
            // Accumulateur entier exact, sans division dans la boucle des pixels.
            let (step, rest) = (sw / dw, sw % dw);
            let (mut index, mut error) = (0, 0);
            for p in out {
                *p = row[index];
                index += step;
                error += rest;
                if error >= dw {
                    error -= dw;
                    index += 1;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn azerty_uses_letter_and_physical_number() {
        let map = |code, c: &str| shortcut(code, &Key::Character(c.into()));
        assert_eq!(map(KeyCode::Semicolon, "m"), Some(KeyCode::KeyM));
        assert_eq!(map(KeyCode::KeyM, ","), None);
        assert_eq!(map(KeyCode::Digit1, "&"), Some(KeyCode::Digit1));
    }
    #[test]
    fn scale_preserves_ratio_borders_and_new_content() -> Result<()> {
        let mut out = [99; 16];
        scale(&[1, 2], 2, 1, &mut out, 4, 4)?;
        assert_eq!(out, [0, 0, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2, 0, 0, 0, 0]);
        scale(&[3, 4], 1, 2, &mut out, 4, 4)?;
        assert_eq!(out, [0, 3, 3, 0, 0, 3, 3, 0, 0, 4, 4, 0, 0, 4, 4, 0]);
        scale(&[7; 16], 4, 4, &mut out, 4, 4)?;
        assert_eq!(out, [7; 16]);
        assert!(scale(&[], 0, 1, &mut out, 4, 4).is_err());
        Ok(())
    }
    #[test]
    fn odd_sizes_match_integer_sampling() -> Result<()> {
        let input: Vec<u32> = (1..=49).collect();
        for n in 1..=19 {
            let mut out = vec![0; n * n];
            scale(&input, 7, 7, &mut out, n, n)?;
            for (i, p) in out.iter().enumerate() {
                assert_eq!(*p, input[(i / n * 7 / n) * 7 + (i % n * 7 / n)]);
            }
        }
        Ok(())
    }
}
