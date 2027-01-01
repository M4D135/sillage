set -eu
d="$A/cargo/release/deps"
python3 make-nav.py
rustc --edition 2024 -O nav.rs -L dependency="$d" --extern vibe_lib="$A/cargo/release/libvibe_lib.rlib" -o vibe-nav
rustc --edition 2024 -O audio.rs -L dependency="$d" --extern vibe_lib_core=$(ls "$d"/libvibe_lib_core*.rlib) -o vibe-pcm
for type in nav audio;do
 label=nav
 if test "$type" = audio;then label=pcm;fi
 clang -std=gnu11 -O3 -I"$VLC/include" -L"$VLC/lib" -Wl,-rpath,"$VLC/lib" "$type.c" -lvlc -lvlccore -o "vlc-$label"
done
python3 -B audio.py > audio.log 2>&1 || { tail -10 audio.log; exit 1; }
python3 -B navigation.py > navigation.log 2>&1 || { tail -6 navigation.log; exit 1; }
