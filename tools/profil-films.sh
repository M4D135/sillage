#!/bin/bash
# Sur un Mac M5, dans la racine du dépôt. Un seul répertoire Cargo.
# Le dossier de mesures doit être dédié à cette campagne.
set -euo pipefail
mode=${1:?apprendre, mac ou tv}
work=${2:?dossier de mesures}
mkdir -p "$work" "${CARGO_TARGET_DIR:=target}"
work=$(cd "$work" && pwd)
export CARGO_TARGET_DIR=$(cd "$CARGO_TARGET_DIR" && pwd)
export SILLAGE_CPU=apple-m5
release="$CARGO_TARGET_DIR/release"
source tools/profil-commun.sh
case "$mode" in
    apprendre)
        ff=${3:?exécutable ffmpeg}
        src=${4:?dossier de neige.webm et chicago.webm}
        mkdir "$work/training" "$work/profils"
        bash tools/profil-extraits.sh "$ff" "$src" "$work/training"
        export SILLAGE_PROFILES="$work/profils"
        ;;
    mac|tv)
        export SILLAGE_PROFILES="$work/camera.profdata"
        test -s "$SILLAGE_PROFILES" || { echo "Lancer d'abord le mode apprendre" >&2; exit 1; }
        ;;
    *) echo "Mode attendu : apprendre, mac ou tv" >&2; exit 2 ;;
esac
# Cargo doit distinguer les profils et les étapes, même à sources identiques.
export RUSTC_WORKSPACE_WRAPPER="$work/profil-$mode"
rustc --edition 2024 support/profil.rs -o "$RUSTC_WORKSPACE_WRAPPER"
case "$mode" in
    apprendre)
        cargo build --locked --release --example perf --bin vibe-lib
        for f in 264-1080 265-1080 264-2160 265-2160; do
            "$release/vibe-lib" check "$work/training/$f.mp4" > "$work/train-$f.json"
            "$release/examples/perf" "$work/training/$f.mp4" "${f#*-}" 64 > "$work/train-$f.txt"
        done
        xcrun llvm-profdata merge -o "$work/camera.profdata" "$work"/profils/*.profraw
        xcrun llvm-profdata show "$work/camera.profdata"
        ;;
    mac)
        compiler_avec_profil "$work/compilation-mac.log" --bin vibe-lib --example perf --example chambre
        ;;
    tv)
        unset SILLAGE_CPU
        export TVOS_DEPLOYMENT_TARGET=17.0
        compiler_avec_profil "$work/compilation-tv.log" --target aarch64-apple-tvos \
            --no-default-features --example chambre
        ;;
esac
