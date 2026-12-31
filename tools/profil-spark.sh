#!/bin/bash
# A lancer depuis la racine du depot, sur Linux ARM64. Les deux extraits
# d'apprentissage proviennent de tools/profil-films.sh, hors plans mesures.
set -euo pipefail
mode=${1:?apprendre, spark ou windows-v3}
work=${2:?dossier du profil}
mkdir -p "$work" "${CARGO_TARGET_DIR:=target}"
work=$(cd "$work" && pwd)
CARGO_TARGET_DIR=$(cd "$CARGO_TARGET_DIR" && pwd)
export CARGO_TARGET_DIR
export SILLAGE_CPU=cortex-x925
export SILLAGE_PROFILES="$work/spark.profdata"
host=$(rustc -vV | sed -n 's/^host: //p')
test "$host" = aarch64-unknown-linux-gnu || { echo "Hôte Linux ARM64 requis" >&2; exit 1; }
args=()
case "$mode" in
    apprendre)
        for c in 264 265; do test -s "$work/training/$c.mp4"; done
        llvm="$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-profdata"
        test -x "$llvm" || { echo "Il manque llvm-tools-preview" >&2; exit 1; }
        test ! -e "$SILLAGE_PROFILES" || { echo "Profil déjà présent" >&2; exit 1; }
        mkdir "$work/pgo"
        export SILLAGE_PROFILES="$work/pgo"
        ;;
    spark) test -s "$SILLAGE_PROFILES" ;;
    windows-v3)
        test -s "$SILLAGE_PROFILES"
        export SILLAGE_CPU=x86-64-v3
        args=(--target x86_64-pc-windows-gnu)
        ;;
    *) echo "Mode attendu apprendre, spark ou windows-v3" >&2; exit 2 ;;
esac
# Cargo doit distinguer les profils et les architectures. Seuls le lecteur
# et les codecs de cet espace de travail sont instrumentés.
if [[ "$mode" == apprendre ]]; then
    key=gen
else
    key=$(sha256sum <"$SILLAGE_PROFILES" | cut -c1-16)
fi
export RUSTC_WORKSPACE_WRAPPER="$work/profil-$mode-$key"
rustc --edition 2024 support/profil.rs -o "$RUSTC_WORKSPACE_WRAPPER"
if [[ "$mode" == apprendre ]]; then
    cargo build --locked --release --example chambre --bin sillage
    for c in 264 265; do
        LLVM_PROFILE_FILE="$work/pgo/%m.profraw" "$CARGO_TARGET_DIR/release/sillage" \
            check "$work/training/$c.mp4" > "$work/train-$c.json"
    done
    "$llvm" merge -o "$work/spark.profdata" "$work"/pgo/*.profraw
else
    cargo build --locked --release "${args[@]}" --bin sillage \
        --example perf --example chambre --example verification
fi
