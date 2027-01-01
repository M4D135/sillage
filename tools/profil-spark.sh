#!/bin/bash
# A lancer depuis la racine du depot, sur Linux ARM64. Le profil du Spark
# s'apprend avec le lecteur. Celui de Windows y ajoute les fonctions propres
# aux processeurs x86, apprises par les deux codecs seuls sous QEMU.
set -euo pipefail
mode=${1:?apprendre, apprendre-x86, spark ou windows-v3}
work=${2:?dossier du profil}
mkdir -p "$work" "${CARGO_TARGET_DIR:=target}"
work=$(cd "$work" && pwd)
CARGO_TARGET_DIR=$(cd "$CARGO_TARGET_DIR" && pwd)
export CARGO_TARGET_DIR
host=$(rustc -vV | sed -n 's/^host: //p')
test "$host" = aarch64-unknown-linux-gnu || { echo "Hôte Linux ARM64 requis" >&2; exit 1; }
source tools/profil-commun.sh
llvm="$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-profdata"
clips=(264-1080 265-1080 264-2160 265-2160)
bins=(--bin vibe-lib --example perf --example chambre --example verification)
args=()
neuf() {
    test -x "$llvm" || { echo "Il manque llvm-tools-preview" >&2; exit 1; }
    test ! -e "$1" || { echo "Profil déjà présent : $1" >&2; exit 1; }
}
appris() {
    test -s "$1" || { echo "Lancer d'abord le mode $2, il manque $1" >&2; exit 1; }
}
case "$mode" in
    apprendre)
        ff=${3:?exécutable ffmpeg}
        src=${4:?dossier de neige.webm et chicago.webm}
        neuf "$work/spark.profdata"
        bash tools/profil-extraits.sh "$ff" "$src" "$work/training"
        export SILLAGE_CPU=cortex-x925 SILLAGE_PROFILES="$work/pgo"
        mkdir "$SILLAGE_PROFILES"
        ;;
    apprendre-x86)
        ff=${3:?exécutable ffmpeg}
        qemu=${QEMU:-qemu-x86_64}
        neuf "$work/windows.profdata"
        appris "$work/spark.profdata" apprendre
        for f in "${clips[@]}"; do
            nom=h264
            [[ $f = 264* ]] || nom=hevc
            "$ff" -nostdin -v error -y -i "$work/training/$f.mp4" -map 0:v:0 -c copy \
                -bsf:v "${nom}_mp4toannexb" -f "$nom" "$work/training/$f.$nom"
        done
        export SILLAGE_CPU=x86-64-v3 SILLAGE_PROFILES="$work/pgo-x86"
        mkdir "$SILLAGE_PROFILES"
        # Exécutable statique, sans compilateur C ni bibliothèques x86
        export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
        args=(--target x86_64-unknown-linux-musl)
        ;;
    spark)
        export SILLAGE_CPU=cortex-x925 SILLAGE_PROFILES="$work/spark.profdata"
        appris "$SILLAGE_PROFILES" apprendre
        ;;
    windows-v3)
        export SILLAGE_CPU=x86-64-v3 SILLAGE_PROFILES="$work/windows.profdata"
        appris "$SILLAGE_PROFILES" apprendre-x86
        args=(--target x86_64-pc-windows-gnu)
        ;;
    *) echo "Mode attendu apprendre, apprendre-x86, spark ou windows-v3" >&2; exit 2 ;;
esac
# Cargo doit distinguer les profils et les architectures. Seuls le lecteur
# et les codecs de cet espace de travail sont instrumentés.
key=gen
if [[ -f "$SILLAGE_PROFILES" ]]; then
    key=$(sha256sum <"$SILLAGE_PROFILES" | cut -c1-16)
fi
export RUSTC_WORKSPACE_WRAPPER="$work/profil-$mode-$key"
rustc --edition 2024 support/profil.rs -o "$RUSTC_WORKSPACE_WRAPPER"
case "$mode" in
    apprendre)
        cargo build --locked --release --bin vibe-lib --example perf
        release="$CARGO_TARGET_DIR/release"
        for f in "${clips[@]}"; do
            LLVM_PROFILE_FILE="$work/pgo/%m-$f-c.profraw" "$release/vibe-lib" \
                check "$work/training/$f.mp4" > "$work/train-$f.json"
            LLVM_PROFILE_FILE="$work/pgo/%m-$f-p.profraw" "$release/examples/perf" \
                "$work/training/$f.mp4" "${f#*-}" 64 > "$work/train-$f.txt"
        done
        "$llvm" merge -o "$work/spark.profdata" "$work"/pgo/*.profraw
        ;;
    apprendre-x86)
        # Mêmes options des codecs que dans le lecteur, donc mêmes fonctions
        cargo build --locked --release "${args[@]}" -p rust_h265 --example annexb_hevc
        cp "$CARGO_TARGET_DIR/x86_64-unknown-linux-musl/release/examples/annexb_hevc" "$work/annexb-hevc"
        cargo build --locked --release "${args[@]}" -p rust_h264 --features dev-internals --example annexb_avc
        cp "$CARGO_TARGET_DIR/x86_64-unknown-linux-musl/release/examples/annexb_avc" "$work/annexb-h264"
        for f in "${clips[@]}"; do
            nom=h264
            [[ $f = 264* ]] || nom=hevc
            for fils in 1 3; do
                LLVM_PROFILE_FILE="$work/pgo-x86/%m-$f-$fils.profraw" \
                    "$qemu" -cpu max "$work/annexb-$nom" "$work/training/$f.$nom" $fils 48
            done
        done
        "$llvm" merge -o "$work/windows.profdata" "$work/spark.profdata" "$work"/pgo-x86/*.profraw
        ;;
    *) compiler_avec_profil "$work/compilation-$mode.log" "${args[@]}" "${bins[@]}" ;;
esac
