//! Lectures réelles sans carte son. L’horloge du système avance le mélangeur
//! et le son rendu reste consultable.
use super::*;
use std::path::PathBuf;
use std::sync::Condvar;
use std::time::Instant;

fn media(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../tests")
        .join(name)
}

fn file(name: &str) -> Source {
    Source::File(Arc::new(LocalFile(media(name))))
}

fn open(source: Source) -> Player {
    let settings = Settings {
        silent: true,
        ..Default::default()
    };
    Player::open(source, settings, || {}).unwrap()
}

/// Attend une condition et refuse tout arrêt de la lecture d’ici là.
fn until(player: &Player, what: &str, mut done: impl FnMut(&Player) -> bool) {
    let limit = Instant::now() + Duration::from_secs(25);
    while !done(player) {
        assert_ne!(
            player.state(),
            State::Failed,
            "{what} {:?}",
            player.failure()
        );
        assert!(Instant::now() < limit, "{what} trop long");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn failure(player: &Player) -> String {
    let limit = Instant::now() + Duration::from_secs(20);
    while player.state() != State::Failed {
        assert!(Instant::now() < limit, "{:?}", player.state());
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(player.picture().is_none());
    player.failure().unwrap()
}

/// Débuts des impulsions du son rendu, en trames.
fn pulses(player: &Player) -> Vec<usize> {
    let tap = player.shared.control.tap.lock().unwrap();
    let mut found: Vec<usize> = Vec::new();
    let mut last = None;
    for (n, frame) in tap.chunks_exact(2).enumerate() {
        if frame[0].abs() >= 0.25 {
            if last.is_none_or(|l| n - l > 4800) {
                found.push(n);
            }
            last = Some(n);
        }
    }
    found
}

#[test]
fn whole_files_are_presented_once_and_in_order() {
    for (name, images) in [
        ("media/avc.mp4", 50),
        ("media/hevc.mp4", 50),
        ("media/dual.mkv", 50),
    ] {
        let player = open(file(name));
        let began = Instant::now();
        let mut last = -1;
        until(&player, name, |p| {
            if let Some(picture) = p.picture() {
                assert!(picture.pts > last);
                last = picture.pts;
                assert_eq!((picture.width(), picture.height()), (160, 96));
            }
            p.state() == State::Ended
        });
        let stats = player.stats();
        assert_eq!(stats.shown + stats.skipped, images, "{name}");
        assert!(stats.blocks > 0 && player.seekable());
        assert_eq!(player.position(), player.duration(), "{name}");
        assert!(began.elapsed().as_millis() as u64 + 60 >= player.duration());
        // Le son annonce ses deux impulsions à leur date.
        let found = pulses(&player);
        assert_eq!(found.len(), 2, "{name} {found:?}");
        assert!(
            (found[1] - found[0]).abs_diff(57_600) <= 2,
            "{name} {found:?}"
        );
    }
}

#[test]
fn seeks_land_on_the_last_request_even_when_paused() {
    let player = open(file("media/minute.mp4"));
    until(&player, "départ", |p| p.position() > 100);
    assert_eq!(player.state(), State::Playing);
    for to in [5_000, 50_000, 12_000, 41_000, 30_000] {
        player.seek(to);
        assert_eq!((player.position(), player.state()), (to, State::Seeking));
        assert!(player.picture().is_none());
    }
    until(&player, "saut", |p| p.picture().is_some());
    until(&player, "reprise", |p| p.position() > 30_200);
    assert!(player.position() < 32_000);

    player.pause(true);
    until(&player, "pause", |p| p.state() == State::Paused);
    player.seek(45_000);
    until(&player, "saut en pause", |p| p.picture().is_some());
    until(&player, "pause", |p| p.state() == State::Paused);
    let shown = player.stats().shown;
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!((player.position(), player.stats().shown), (45_000, shown));
    player.pause(false);
    until(&player, "fin de pause", |p| p.position() > 45_300);
    // La même destination reste une nouvelle demande.
    player.seek(45_000);
    until(&player, "même saut", |p| p.state() == State::Playing);
    assert!(player.position() < 45_300);

    // Au-delà du film, la lecture finit. Un saut la relance.
    player.seek(999_000);
    until(&player, "fin", |p| p.state() == State::Ended);
    player.seek(1_000);
    until(&player, "relance", |p| p.picture().is_some());
    until(&player, "relance", |p| p.state() == State::Playing);
    assert!((1_000..3_000).contains(&player.position()));
}

#[test]
fn pictures_after_a_seek_match_the_continuous_decode() {
    let rgba = |p: &Picture| {
        let mut out = vec![0; p.width() * p.height()];
        p.write_rgba(&mut out).unwrap();
        out
    };
    let origin = LocalFile(media("media/minute.mp4"));
    let mut expected = None;
    let input = vibe_lib_core::Input::seekable(&origin, TrackKind::Video, 1, 0).unwrap();
    input
        .unwrap()
        .pictures(|p| {
            if p.pts >= 20_500_000 {
                expected = Some(rgba(&p));
            }
            Ok(expected.is_none())
        })
        .unwrap();
    let player = open(file("media/minute.mp4"));
    until(&player, "départ", |p| p.state() == State::Playing);
    player.pause(true);
    player.seek(20_500);
    let mut found = None;
    until(&player, "image", |p| {
        found = p.picture();
        found.is_some()
    });
    assert!(rgba(&found.unwrap()) == expected.unwrap());
}

#[test]
fn another_audio_track_joins_without_moving_the_picture() {
    let player = open(file("media/dual.mkv"));
    until(&player, "départ", |p| p.state() == State::Playing);
    assert_eq!(player.audio(), Some(2));
    assert!(player.select_audio(Some(3)));
    assert!(!player.select_audio(Some(1)) && !player.select_audio(Some(9)));
    let mut last = -1;
    until(&player, "fin", |p| {
        if let Some(picture) = p.picture() {
            assert!(picture.pts > last);
            last = picture.pts;
        }
        p.state() == State::Ended
    });
    let stats = player.stats();
    assert_eq!((stats.shown + stats.skipped, player.audio()), (50, Some(3)));
    // Seule la première piste porte des impulsions, à 0,4 et 1,6 seconde. La
    // seconde, muette, est à une autre fréquence.
    let heard = pulses(&player);
    assert!(heard.iter().all(|&n| n < 48_000), "{heard:?}");
}

#[test]
fn no_track_means_silence_with_the_same_clock() {
    let player = open(file("media/minute.mp4"));
    until(&player, "départ", |p| p.state() == State::Playing);
    assert!(player.select_audio(None) && player.audio().is_none());
    std::thread::sleep(Duration::from_millis(100));
    player.shared.control.tap.lock().unwrap().clear();
    let before = player.position();
    until(&player, "suite", |p| p.position() > before + 400);
    let tap = player.shared.control.tap.lock().unwrap();
    assert!(tap.len() > 10_000 && tap.iter().all(|&v| v == 0.0));
}

/// Direct dont la suite n’arrive jamais.
struct Air {
    data: Vec<u8>,
    ended: bool,
    gate: Arc<(Mutex<bool>, Condvar)>,
}

struct Tuner {
    air: Arc<Air>,
    at: usize,
}

impl Read for Tuner {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let n = out.len().min(self.air.data.len() - self.at);
        if n == 0 && !self.air.ended {
            let (closed, bell) = &*self.air.gate;
            let mut closed = closed.lock().unwrap();
            while !*closed {
                closed = bell.wait(closed).unwrap();
            }
        }
        out[..n].copy_from_slice(&self.air.data[self.at..][..n]);
        self.at += n;
        Ok(n)
    }
}

struct Channel(Arc<Air>);

impl Feed for Channel {
    fn reader(&self) -> Result<Box<dyn Read + Send>> {
        Ok(Box::new(Tuner {
            air: self.0.clone(),
            at: 0,
        }))
    }

    fn cancel(&self) {
        *self.0.gate.0.lock().unwrap() = true;
        self.0.gate.1.notify_all();
    }
}

fn air(data: Vec<u8>, ended: bool) -> Arc<Air> {
    Arc::new(Air {
        data,
        ended,
        gate: Default::default(),
    })
}

fn live(air: &Arc<Air>) -> Source {
    Source::Live(Arc::new(Channel(air.clone())))
}

#[test]
fn live_programmes_play_then_end() {
    for name in ["flux/avc.ts", "flux/hevc.ts"] {
        let data = std::fs::read(media(name)).unwrap();
        // La coupure tombe au milieu d’un paquet.
        let cut = data.len() - 60;
        let air = air(data[..cut].to_vec(), true);
        let player = open(live(&air));
        until(&player, name, |p| p.state() == State::Ended);
        let stats = player.stats();
        assert!(stats.shown + stats.skipped >= 98, "{stats:?}");
        assert!(stats.blocks > 0);
        assert!(!player.seekable() && player.duration() == 0);
        assert_eq!(player.audio(), Some(257));
        player.seek(1_000);
        assert_eq!(player.state(), State::Ended);
    }
}

#[test]
fn a_silent_sound_track_does_not_hold_the_pictures() {
    let mut data = std::fs::read(media("flux/avc.ts")).unwrap();
    // La table annonce toujours la piste, dont plus aucun paquet n’arrive.
    let sound = |p: &[u8]| u16::from_be_bytes([p[1] & 31, p[2]]) == 257;
    data = data
        .chunks_exact(188)
        .filter(|p| !sound(p))
        .collect::<Vec<_>>()
        .concat();
    let air = air(data, false);
    let player = open(live(&air));
    until(&player, "image", |p| p.picture().is_some());
    let began = Instant::now();
    until(&player, "départ", |p| p.position() > 500);
    assert!(began.elapsed() < Duration::from_secs(5));
    assert_eq!((player.audio(), player.stats().blocks), (Some(257), 0));
}

#[test]
fn stalled_live_keeps_its_date_and_stops_at_once() {
    let data = std::fs::read(media("flux/avc.ts")).unwrap();
    let air = air(data, false);
    let player = open(live(&air));
    until(&player, "départ", |p| p.position() > 3_000);
    let held = |p: &Player| {
        let at = p.position();
        std::thread::sleep(Duration::from_millis(400));
        p.position() == at
    };
    until(&player, "attente", held);
    assert_eq!(player.state(), State::Playing);
    let began = Instant::now();
    drop(player);
    assert!(began.elapsed() < Duration::from_millis(50));
    let limit = Instant::now() + Duration::from_secs(5);
    while Arc::strong_count(&air) > 1 {
        assert!(Instant::now() < limit, "fil de lecture oublié");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_silent_channel_gives_up_after_the_deadline() {
    let air = air(vec![], false);
    let settings = Settings {
        silent: true,
        patience: Duration::from_millis(200),
        ..Default::default()
    };
    let player = Player::open(live(&air), settings, || {}).unwrap();
    assert_eq!(failure(&player), "Première image trop tardive");
    drop(player);
    let limit = Instant::now() + Duration::from_secs(5);
    while Arc::strong_count(&air) > 1 {
        assert!(Instant::now() < limit, "fil de lecture oublié");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn unreadable_media_fail_with_their_reason() {
    let dir = tempfile::tempdir().unwrap();
    let whole = std::fs::read(media("media/minute.mp4")).unwrap();
    let mut noisy = whole.clone();
    // Abîmer les images, pas l’index en fin de fichier.
    for b in &mut noisy[5_000..30_000] {
        *b ^= 0x5a;
    }
    for (name, data) in [
        ("vide.mp4", &whole[..0]),
        ("coupe.mp4", &whole[..whole.len() / 2]),
        ("abime.mp4", &noisy),
        ("texte.mkv", b"<html>404</html>".as_slice()),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, data).unwrap();
        let player = open(Source::File(Arc::new(LocalFile(path))));
        let reason = failure(&player);
        assert!(!reason.is_empty(), "{name}");
        eprintln!("{name} {reason}");
    }
    for name in ["media/sample.mp3", "absent.mkv"] {
        failure(&open(file(name)));
    }
}
