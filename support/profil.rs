//! Pilote rustc du profilage local. RUSTC_WORKSPACE_WRAPPER le limite au lecteur
//! et aux deux codecs. Il ne fait pas partie du lecteur.
#![forbid(unsafe_code)]
use std::{env, io, os::unix::process::CommandExt, process::Command};

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let mut rustc = Command::new(args.next().expect("rustc fourni par Cargo"));
    rustc.args(args);
    let profiles = env::var("SILLAGE_PROFILES").expect("Dossier ou profil manquant");
    let phase = if profiles.ends_with(".profdata") {
        "use"
    } else {
        "generate"
    };
    rustc.arg(format!("-Cprofile-{phase}={profiles}"));
    // Le binaire de distribution générique conserve la cible arm64 par défaut.
    if let Ok(cpu) = env::var("SILLAGE_CPU") {
        rustc.arg(format!("-Ctarget-cpu={cpu}"));
    }
    Err(rustc.exec())
}
