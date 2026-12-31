//! Pilote rustc du profilage local. RUSTC_WORKSPACE_WRAPPER le limite au lecteur
//! et aux deux codecs. Il ne fait pas partie du lecteur.
#![forbid(unsafe_code)]
use std::{env, ffi::OsString, io, os::unix::process::CommandExt, process::Command};

/// Identifiant stable d’une bibliothèque de cet espace de travail.
///
/// Cargo mêle le chemin de ce pilote et la cible à `-C metadata`, donc au nom
/// de chaque fonction compilée. LLVM retrouve les compteurs par ce nom. Un
/// profil appris avec un autre chemin ou pour une autre cible ne s’appliquerait
/// à aucune fonction, sans erreur de compilation. Le nom et le type suffisent
/// à distinguer les paquets de l’espace de travail.
///
/// L’ancien format des noms y ajoute une empreinte des types de la signature.
/// Ceux de la bibliothèque standard changent avec la cible. Le format v0
/// n’écrit que le chemin de la fonction et ses paramètres génériques. Une
/// autre cible n’y perd que les fonctions génériques sur un type de cette
/// bibliothèque.
fn stable_id(args: &[OsString]) -> Option<OsString> {
    let after = |name: &str| {
        let at = args.iter().position(|a| a == name)?;
        args.get(at + 1)?.to_str()
    };
    let name = after("--crate-name")?;
    let kind = if args.iter().any(|a| a == "--test") {
        "test"
    } else {
        after("--crate-type").unwrap_or("bin")
    };
    Some(format!("metadata=sillage-profil-{name}-{kind}").into())
}

fn main() -> io::Result<()> {
    let mut args: Vec<_> = env::args_os().skip(1).collect();
    assert!(!args.is_empty(), "rustc fourni par Cargo");
    let mut rustc = Command::new(args.remove(0));
    if let Some(id) = stable_id(&args) {
        for at in 1..args.len() {
            let metadata = args[at]
                .to_str()
                .is_some_and(|a| a.starts_with("metadata="));
            if metadata && args[at - 1] == "-C" {
                args[at] = id.clone();
            }
        }
    }
    rustc.args(args).arg("-Csymbol-mangling-version=v0");
    let profiles = env::var("SILLAGE_PROFILES").expect("Dossier ou profil manquant");
    if profiles.ends_with(".profdata") {
        rustc.arg(format!("-Cprofile-use={profiles}"));
        // Une fonction absente du profil n’est pas signalée par défaut.
        if env::var_os("SILLAGE_PROFILE_CHECK").is_some() {
            rustc.arg("-Cllvm-args=-pgo-warn-missing-function");
        }
    } else {
        rustc.arg(format!("-Cprofile-generate={profiles}"));
    }
    // Le binaire de distribution générique conserve la cible arm64 par défaut.
    if let Ok(cpu) = env::var("SILLAGE_CPU") {
        rustc.arg(format!("-Ctarget-cpu={cpu}"));
    }
    Err(rustc.exec())
}
