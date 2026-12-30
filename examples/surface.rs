//! Présentation sur une surface macOS invisible, sans son ni changement d'écran.
#![forbid(unsafe_code)]
#[cfg(feature = "desktop")]
#[path = "../src/window.rs"]
mod window;

fn main() -> anyhow::Result<()> {
    #[cfg(feature = "desktop")]
    {
        let mut window = window::PlayerWindow::new(64, 48, false)?;
        use std::{ops::ControlFlow, time::Duration};
        for range in [0..2, 2..5] {
            let mut steps = range;
            window.run(|app| {
                let Some(i) = steps.next() else {
                    return Ok(ControlFlow::Break(()));
                };
                let (w, h) = app.size()?;
                let (width, height) = match i {
                    1 => (63, 41),
                    3 => (80, 68),
                    _ => (w as usize, h as usize),
                };
                let frame = vec![0x1b2c3d; width * height];
                app.record(&sillage::VideoUpdate::from(sillage::Frame {
                    pts: i * 40_000,
                    width,
                    height,
                    pixels: frame.clone(),
                }));
                anyhow::ensure!(app.update(&frame, width, height, true)?);
                app.set_title("Sillage · surface de contrôle");
                anyhow::ensure!(app.update(&frame, width, height, false)?);
                let _ = app.keys().count();
                Ok(ControlFlow::Continue(Duration::from_millis(10)))
            })?;
        }
        let (draws, shared) = window.draws();
        anyhow::ensure!(draws == 5);
        #[cfg(target_os = "macos")]
        anyhow::ensure!(shared >= 2, "Surface partagée non utilisée");
        println!("images={draws} partagées={shared}");
    }
    Ok(())
}
