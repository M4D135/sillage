//! Même sortie en mémoire que tools/perf-vlc.c, sans son ni affichage.
use anyhow::{Context, Result, ensure};
use vibe_lib_core::Media;
use std::{
    io::Write,
    path::Path,
    time::{Duration, Instant},
};
use symphonia::core::formats::TrackType::Video;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    ensure!(args.len() == 3, "Fichier, hauteur et vitesse");
    let height: usize = args[1].parse()?;
    let speed: u64 = args[2].parse()?;
    ensure!((1..=64).contains(&speed), "Vitesse invalide");
    let origin = Instant::now();
    let media = Media::new(Path::new(&args[0]), None)?;
    let video = media.select(Video, None, 0)?.context("Vidéo absente")?;
    let trace = std::env::var_os("SILLAGE_DATES").is_some();
    let mut misses = 0u32;
    let mut worst = 0u128;
    let mut late_before = 0;
    let mut frames = 0;
    let mut start = None;
    video.video_ref(|f| {
        ensure!(
            f.width == height * 16 / 9 && f.height == height && f.pts == frames * 40000,
            "Image ou date inattendue"
        );
        let at = start.get_or_insert_with(Instant::now);
        let due = Duration::from_micros(f.pts as u64 / speed);
        let ready = at.elapsed();
        late_before += u32::from(ready.saturating_sub(due).as_micros() >= 40_000);
        vibe_lib_core::wait_until_presentation(*at + due);
        let sent = at.elapsed();
        let late = sent.saturating_sub(due).as_micros();
        if trace {
            eprintln!("@s {} {} {}", f.pts, due.as_micros(), sent.as_micros());
        }
        misses += u32::from(late >= 40_000);
        worst = worst.max(late);
        std::hint::black_box(&f.pixels);
        frames += 1;
        if matches!(frames, 1 | 10 | 185 | 200) {
            println!("{frames} {}", origin.elapsed().as_micros());
            std::io::stdout().flush()?;
        }
        Ok(true)
    })?;
    if misses > 0 && speed == 1 {
        eprintln!(
            "{} : {late_before} retards avant attente, {} après réveil",
            Path::new(&args[0])
                .file_name()
                .unwrap_or_default()
                .to_string_lossy(),
            misses - late_before
        );
    }
    println!("retards {misses} {worst}");
    println!("fin {frames} {frames} {frames}");
    Ok(())
}
