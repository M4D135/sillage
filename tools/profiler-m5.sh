#!/bin/bash
# Laboratoire macOS. Lancer à la racine du dépôt avec un dossier vide pour les mesures.
set -euo pipefail
ffmpeg=${1:?chemin du générateur de mires}
work=${2:?dossier de mesures}
mkdir -p "$work" "${CARGO_TARGET_DIR:=target}"
work=$(cd "$work" && pwd)
export CARGO_TARGET_DIR=$(cd "$CARGO_TARGET_DIR" && pwd)
mkdir "$work/entrainement" "$work/profils"
for c in 264 265; do
    set --
    if [[ $c == 265 ]]; then
        set -- -tag:v hvc1 -x265-params log-level=error:pools=none:frame-threads=1
    fi
    "$ffmpeg" -v error -nostdin -n -f lavfi -i 'testsrc=s=512x288:r=30:d=2,format=yuv420p,rotate=0.25*t,noise=alls=4:allf=t' \
        -an -filter_threads 1 -c:v "libx$c" -threads 1 -preset fast -g 30 -bf 2 \
        -pix_fmt yuv420p "$@" -map_metadata -1 "$work/entrainement/$c.mp4"
    # Also train on a fixed background with two independently moving objects.
    # This covers predicted and skipped blocks at a different size and cadence.
    scene="smptebars=size=864x480:rate=24:duration=5[bg];testsrc=size=176x112:rate=24:duration=5[a];smptehdbars=size=112x96:rate=24:duration=5[b];[bg][a]overlay=x=128+106*t:y=150+95*sin(3*t)[tmp];[tmp][b]overlay=x=590-90*t:y=312+48*cos(4*t),format=yuv420p"
    "$ffmpeg" -v error -nostdin -n -f lavfi -i "$scene" -an -filter_threads 1 -c:v "libx$c" -threads 1 -preset fast -g 48 -bf 3 \
        -pix_fmt yuv420p "$@" -map_metadata -1 "$work/entrainement/motion-$c.mp4"
done
export SILLAGE_CPU=apple-m5
export RUSTC_WORKSPACE_WRAPPER="$CARGO_TARGET_DIR/profil"
rustc --edition 2024 support/profil.rs -o "$RUSTC_WORKSPACE_WRAPPER"
export SILLAGE_PROFILES="$work/profils"
# Cargo ne voit pas un changement d'options internes du pilote rustc.
touch codecs/{avc,hevc}/src/lib.rs src/{lib,main}.rs examples/perf.rs
cargo build --release --locked --bin vibe-lib
for c in 264 265 motion-264 motion-265; do
    "$CARGO_TARGET_DIR/release/vibe-lib" check "$work/entrainement/$c.mp4" > "$work/$c.json"
done
xcrun llvm-profdata merge -o "$work/m5.profdata" "$work"/profils/*.profraw
xcrun llvm-profdata show "$work/m5.profdata"
export SILLAGE_PROFILES="$work/m5.profdata"
touch codecs/{avc,hevc}/src/lib.rs src/{lib,main}.rs examples/perf.rs
cargo build --release --locked --bin vibe-lib --example perf --message-format json-render-diagnostics > "$work/compilation.jsonl"
cp "$CARGO_TARGET_DIR/release/vibe-lib" "$work/sillage-m5"
cp "$CARGO_TARGET_DIR/release/examples/perf" "$work/perf-m5"
# Une bibliothèque encore instrumentée fausserait le temps de lecture.
for exe in "$work/perf-m5" "$work/sillage-m5"; do
    if xcrun nm "$exe" | grep '__llvm_profile' > /dev/null; then
        echo "Instrumentation résiduelle dans $exe" >&2
        exit 1
    fi
done
