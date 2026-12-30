//! Produire une mire MPEG-TS avec de nouvelles tables, sans écraser un fichier.
#[path = "../tests/support/multiplex.rs"]
mod multiplex;
use anyhow::{Context, Result, ensure};
use std::io::Write;
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mode = args
        .next()
        .context("pat_move, pat_switch, add, late ou remove")?;
    let mode = mode.to_str().context("Mode invalide")?;
    ensure!(
        matches!(mode, "pat_move" | "pat_switch" | "add" | "late" | "remove"),
        "Mode inconnu"
    );
    let path = args.next().context("Fichier de sortie requis")?;
    ensure!(args.next().is_none(), "Argument superflu");
    let bytes = multiplex::mux(mode)?;
    std::fs::File::create_new(path)?.write_all(&bytes)?;
    Ok(())
}
