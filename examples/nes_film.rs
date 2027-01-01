//! Ramène les 200 images du banc à la définition de la cartouche. Aucun son.
#![forbid(unsafe_code)]
use std::{env, fs, path::PathBuf};
use vibe_lib_core::{Input, Inventory, LocalFile, TrackKind};

fn main() -> anyhow::Result<()> {
    let mut args = env::args_os().skip(1);
    let source = LocalFile(PathBuf::from(args.next().expect("chemin du film")));
    let target = args.next().expect("destination du flux gris");
    let id = Inventory::read(&source)?.playable()?;
    let Some(mut input) = Input::seekable(&source, TrackKind::Video, id, 0)? else {
        anyhow::bail!("flux absent")
    };
    input.strict = true;
    input.hardware = false;
    const W: usize = 176;
    const H: usize = 96;
    const S: usize = 5;
    let mut pixels = vec![0; W * H * S * S];
    let mut film = Vec::with_capacity(W * H * 200);
    input.pictures(|p| {
        let index = film.len() / (W * H);
        anyhow::ensure!(
            index < 200 && p.pts == index as i64 * 40_000,
            "horloge inattendue, image {index}"
        );
        p.write_xrgb(&mut pixels, W * S, W * S, H * S)?;
        for rows in pixels.chunks_exact(W * S * S) {
            for x in 0..W {
                let mut value = 0;
                for line in rows.chunks_exact(W * S) {
                    for &c in &line[x * S..(x + 1) * S] {
                        value += ((c >> 16) & 255) * 77 + ((c >> 8) & 255) * 150 + (c & 255) * 29;
                    }
                }
                film.push(((value + 3200) / 6400) as u8);
            }
        }
        Ok(true)
    })?;
    anyhow::ensure!(film.len() == 200 * W * H, "film incomplet");
    fs::write(target, film)?;
    Ok(())
}
