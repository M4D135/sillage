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
case "$mode" in
    apprendre)
        ff=${3:?exécutable ffmpeg}
        src=${4:?dossier de neige.webm et chicago.webm}
        printf '%s  %s\n' b4528cbe6d8121a38693e0bf54b2cd8c4592870241f5fbbe0809f7b40be35853 "$src/neige.webm" \
            6f064302dbe36b4b07898b1218e2fdf95db0f9b3aadec790b70a4dd2106c4dbe "$src/chicago.webm" | shasum -a 256 -c -
        mkdir "$work/training" "$work/profils"
        # Les mesures emploient 3 à 7 s et 15 à 19 s sur les mêmes deux films.
        for c in 264 265; do
            params=(-crf 23 -threads 3)
            if [[ "$c" = 265 ]]; then
                params=(-crf 26 -tag:v hvc1 -x265-params log-level=error:pools=2:frame-threads=1)
            fi
            "$ff" -nostdin -v error -n -ss 12 -threads 2 -i "$src/neige.webm" \
                -ss 23 -threads 2 -i "$src/chicago.webm" -filter_complex_threads 2 \
                -filter_complex "[0:v]fps=25,trim=end_frame=75,setpts=PTS-STARTPTS[a];[1:v]fps=25,trim=end_frame=75,setpts=PTS-STARTPTS[d];[a][d]concat=n=2:v=1:a=0,scale=1920:1080:flags=bicubic,format=yuv420p" \
                -an -frames:v 150 -threads 3 -c:v "libx$c" -preset fast -g 50 -bf 3 "${params[@]}" \
                -map_metadata -1 "$work/training/$c.mp4"
        done
        export SILLAGE_PROFILES="$work/profils"
        ;;
    mac|tv)
        export SILLAGE_PROFILES="$work/camera.profdata"
        test -s "$SILLAGE_PROFILES"
        ;;
    *) echo "Mode attendu : apprendre, mac ou tv" >&2; exit 2 ;;
esac
# Cargo doit distinguer les profils et les étapes, même à sources identiques.
export RUSTC_WORKSPACE_WRAPPER="$work/profil-$mode"
rustc --edition 2024 support/profil.rs -o "$RUSTC_WORKSPACE_WRAPPER"
case "$mode" in
    apprendre)
        cargo build --locked --release --example chambre --bin sillage
        for c in 264 265; do
            "$release/sillage" check "$work/training/$c.mp4" > "$work/train-$c.json"
        done
        xcrun llvm-profdata merge -o "$work/camera.profdata" "$work"/profils/*.profraw
        xcrun llvm-profdata show "$work/camera.profdata"
        ;;
    mac)
        cargo build --locked --release --bin sillage --example perf --example chambre
        ;;
    tv)
        unset SILLAGE_CPU
        TVOS_DEPLOYMENT_TARGET=17.0 cargo build --locked --release --target aarch64-apple-tvos \
            --no-default-features --example chambre
        ;;
esac
