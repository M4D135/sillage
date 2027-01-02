//! Lecture Vibe Lib pour une application qui affiche elle-même les images.
//!
//! L’ouverture, le décodage et le son ont leurs propres fils. Aucune fonction
//! de [`Player`] n’attend un fichier, un réseau ou une carte son. Ce que
//! Vibe Lib ne rend pas fidèlement arrête la lecture avec un motif, jamais
//! avec une image fausse. L’application passe alors à un autre moteur, à la
//! position rendue par [`Player::position`].
#![deny(unsafe_code)]
mod controller;
mod mixer;
mod output;
mod resample;

// Les ordinateurs gardent leur tampon compact de deux échantillons par trame.
const LANES: usize = if cfg!(any(
    target_os = "android",
    target_os = "tvos",
    feature = "tele",
    test
)) {
    8
} else {
    2
};
type BusFrame = [f32; LANES];

#[cfg(target_os = "android")]
pub use output::device::install_android_vm;

pub use anyhow::Result;
use std::io::Read;
use std::sync::atomic::{
    AtomicBool, AtomicI64, AtomicU32, AtomicU64,
    Ordering::{Relaxed, SeqCst},
};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::Duration;
pub use vibe_lib_core::{Inventory, LocalFile, MediaSource, Origin, Picture, TrackInfo, TrackKind};

/// Notices à joindre à toute application qui contient ce moteur.
pub const LICENCES: &str = include_str!("../LICENCES.txt");

/// Direct en cours de réception. Tous ses lecteurs commencent au même octet et
/// avancent seuls. Une lecture vide signale la fin.
pub trait Feed: Send + Sync {
    fn reader(&self) -> Result<Box<dyn Read + Send>>;
    /// Libère les lectures en attente, définitivement.
    fn cancel(&self);
}

#[derive(Clone)]
pub enum Source {
    /// Fichier MP4 ou Matroska.
    File(Arc<dyn Origin>),
    /// Programme MPEG-TS.
    Live(Arc<dyn Feed>),
}

impl Source {
    fn cancel(&self) {
        match self {
            Self::File(origin) => origin.cancel(),
            Self::Live(feed) => feed.cancel(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// Position de départ, en millisecondes. Sans effet sur un direct.
    pub start: u64,
    /// Course du curseur, de zéro à un.
    pub volume: f32,
    /// Retard du son sur l’image, en millisecondes.
    pub delay: i32,
    /// Délai accordé à la première image.
    pub patience: Duration,
    /// N’ouvre aucune sortie sonore. L’horloge du système la remplace.
    pub silent: bool,
    /// Décode avec la puce vidéo du Mac ou de l’Apple TV quand elle accepte la vidéo. Le
    /// décodeur Rust prend sinon sa place, images identiques.
    pub hardware: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            start: 0,
            volume: 1.0,
            delay: 0,
            patience: Duration::from_secs(8),
            silent: false,
            hardware: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Opening,
    /// Un saut attend sa première image.
    Seeking,
    Playing,
    Paused,
    Ended,
    /// Lecture abandonnée. Voir [`Player::failure`].
    Failed,
}

/// Compteurs croissants depuis l’ouverture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Images remises à l’application.
    pub shown: u64,
    /// Images sautées pour rester à l’heure.
    pub skipped: u64,
    /// Blocs de son remis à la sortie.
    pub blocks: u64,
    /// La dernière image vient de la puce vidéo.
    pub hardware: bool,
}

/// Réglages lus par le rappel audio.
#[derive(Default)]
pub(crate) struct Control {
    pub paused: AtomicBool,
    pub muted: AtomicBool,
    gain: AtomicU32,
    pub delay_us: AtomicI64,
    pub blocks: AtomicU64,
    pub bus: AtomicU32,
    /// Son rendu sans périphérique, pour les tests.
    #[cfg(test)]
    pub tap: Mutex<Vec<f32>>,
}

impl Control {
    /// Même courbe que VLC, au cube de la course du curseur.
    pub fn volume(&self, volume: f32) {
        self.gain
            .store(volume.clamp(0.0, 1.0).powi(3).to_bits(), Relaxed);
    }

    pub fn gain(&self) -> f32 {
        if self.muted.load(Relaxed) {
            0.0
        } else {
            f32::from_bits(self.gain.load(Relaxed))
        }
    }
}

pub(crate) enum Command {
    Audio(u32),
    /// Un réglage a changé ou un saut est demandé.
    Wake,
}

#[derive(Default)]
pub(crate) struct Status {
    pub state: State,
    pub position: i64,
    pub duration: Option<i64>,
    pub seekable: bool,
    /// Destination du dernier saut, tant que sa lecture n’a pas commencé.
    pub target: Option<i64>,
    /// Nombre de sauts demandés.
    pub requests: u32,
    pub picture: Option<Arc<Picture>>,
    pub tracks: Vec<TrackInfo>,
    /// Piste audio choisie, absente si le son est désactivé.
    pub audio: Option<u32>,
    pub captions: bool,
    pub failure: Option<String>,
    pub interrupted: bool,
    pub shown: u64,
    pub skipped: u64,
    pub hardware: bool,
}

pub(crate) struct Shared {
    pub control: Arc<Control>,
    pub stop: AtomicBool,
    status: Mutex<Status>,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    pub fn status(&self) -> MutexGuard<'_, Status> {
        self.status.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn wake(&self) {
        (self.wake)();
    }
}

/// Lecture en cours. L’abandon de cette valeur l’arrête sans attendre.
pub struct Player {
    shared: Arc<Shared>,
    commands: mpsc::Sender<Command>,
    source: Source,
}

impl Player {
    /// Lance l’ouverture et rend la main. `wake` est appelée depuis un autre
    /// fil à chaque image et à chaque changement d’état.
    pub fn open(
        source: Source,
        settings: Settings,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self> {
        let control = Control::default();
        control.volume(settings.volume);
        control
            .delay_us
            .store(i64::from(settings.delay) * 1000, Relaxed);
        let start = i64::try_from(settings.start)?.saturating_mul(1000);
        let shared = Arc::new(Shared {
            control: Arc::new(control),
            stop: AtomicBool::new(false),
            status: Mutex::new(Status {
                position: start,
                ..Default::default()
            }),
            wake: Box::new(wake),
        });
        let (commands, inbox) = mpsc::channel();
        let (own, media) = (shared.clone(), source.clone());
        std::thread::Builder::new()
            .name("vibe-lib".into())
            .spawn(move || controller::run(&own, media, settings, &inbox))?;
        Ok(Self {
            shared,
            commands,
            source,
        })
    }

    fn send(&self, command: Command) {
        // Le fil de lecture a pu s’arrêter de lui-même.
        let _ = self.commands.send(command);
    }

    pub fn state(&self) -> State {
        self.shared.status().state
    }

    /// Motif de l’arrêt, une fois l’état [`State::Failed`] atteint.
    pub fn failure(&self) -> Option<String> {
        self.shared.status().failure.clone()
    }

    /// Vrai si l’arrêt vient du réseau ou de la carte son. Le même média
    /// peut être rouvert ici plus tard.
    pub fn interrupted(&self) -> bool {
        self.shared.status().interrupted
    }

    /// Dernière image présentée depuis l’appel précédent.
    pub fn picture(&self) -> Option<Arc<Picture>> {
        self.shared.status().picture.take()
    }

    /// Position en millisecondes, ou destination d’un saut en cours.
    pub fn position(&self) -> u64 {
        let status = self.shared.status();
        (status.target.unwrap_or(status.position).max(0) / 1000) as u64
    }

    /// Durée en millisecondes, nulle si elle est inconnue.
    pub fn duration(&self) -> u64 {
        (self.shared.status().duration.unwrap_or(0).max(0) / 1000) as u64
    }

    pub fn seekable(&self) -> bool {
        self.shared.status().seekable
    }

    pub fn seek(&self, ms: u64) {
        let mut status = self.shared.status();
        if !status.seekable || status.failure.is_some() {
            return;
        }
        let end = status.duration.unwrap_or(i64::MAX);
        let to = i64::try_from(ms).unwrap_or(i64::MAX).saturating_mul(1000);
        status.target = Some(to.min(end));
        status.requests += 1;
        // Aucune image de l’ancienne position ne doit suivre la demande.
        status.picture = None;
        if status.state != State::Opening {
            status.state = State::Seeking;
        }
        drop(status);
        self.send(Command::Wake);
    }

    pub fn pause(&self, paused: bool) {
        self.shared.control.paused.store(paused, Relaxed);
        self.send(Command::Wake);
    }

    /// Volume de zéro à un et retard du son sur l’image en millisecondes.
    pub fn sound(&self, volume: f32, delay: i32) {
        let control = &self.shared.control;
        control.volume(volume);
        control.delay_us.store(i64::from(delay) * 1000, Relaxed);
        self.send(Command::Wake);
    }

    /// Canaux remis à la sortie PCM. Le récepteur peut ensuite les adapter.
    /// Zéro avant le premier bloc ou en mode silencieux.
    pub fn pcm_channels(&self) -> u32 {
        self.shared.control.bus.load(Relaxed)
    }

    pub fn stats(&self) -> Stats {
        let status = self.shared.status();
        Stats {
            shown: status.shown,
            skipped: status.skipped,
            blocks: self.shared.control.blocks.load(Relaxed),
            hardware: status.hardware,
        }
    }

    /// Toutes les pistes du média, y compris celles que Vibe Lib ne lit pas.
    pub fn tracks(&self) -> Vec<TrackInfo> {
        self.shared.status().tracks.clone()
    }

    /// Piste audio en cours, absente si le son est désactivé.
    pub fn audio(&self) -> Option<u32> {
        self.shared.status().audio
    }

    /// Choisit une piste audio, ou coupe le son avec `None`. Faux si Vibe Lib
    /// ne lit pas cette piste.
    pub fn select_audio(&self, id: Option<u32>) -> bool {
        let mut status = self.shared.status();
        let known = |id| {
            status
                .tracks
                .iter()
                .any(|t| t.id == id && t.kind == TrackKind::Audio && t.refusal.is_none())
        };
        if !id.is_none_or(known) {
            return false;
        }
        status.audio = id;
        drop(status);
        self.shared.control.muted.store(id.is_none(), Relaxed);
        self.send(id.map_or(Command::Wake, Command::Audio));
        true
    }

    /// Des sous-titres CEA accompagnent les images. Vibe Lib ne les affiche pas.
    pub fn captions(&self) -> bool {
        self.shared.status().captions
    }

    /// Arrête la lecture sans attendre la fin de ses fils.
    pub fn stop(&self) {
        self.shared.stop.store(true, SeqCst);
        self.source.cancel();
        self.send(Command::Wake);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests;
