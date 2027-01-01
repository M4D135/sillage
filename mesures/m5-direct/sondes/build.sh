set -eu
d="$A/cargo/release/deps"
python3 make.py
rustc --edition 2024 -O vibe.rs -L dependency="$d" --extern vibe_lib="$A/cargo/release/libvibe_lib.rlib"
clang -std=gnu11 -O3 -I"$VLC/include" -L"$VLC/lib" -Wl,-rpath,"$VLC/lib" vlc.c -lvlc -lvlccore -o vlc
