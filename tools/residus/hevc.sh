# Après préparation des corpus et tests des deux bibliothèques selon codecs/ORIGINES.md.
set -eu
lab=${1:?dossier de travail absolu}
ff=${2:?générateur FFmpeg}
mires=${3:?dossier des MP4 de test}
deps="${CARGO_TARGET_DIR:-target}/release/deps"
mkdir "$lab"
cp codecs/hevc/LICENSE-* "$lab/"
cp -R codecs/hevc/src "$lab/src"
ln -s "$(pwd)/codecs/hevc/testdata" "$lab/testdata"
patch -d "$lab" -p1 < tools/residus/hevc.patch

sha=$(find "$deps" -name 'libsha2-*.rlib' |head -1)
crc=$(find "$deps" -name 'libcrc32fast-*.rlib' |head -1)
for height in 720 1080;do
 if ! test -s "$lab/$height.hevc"; then "$ff" -nostdin -n -v error -i "$mires/265-$height.mp4" -an -c:v copy -bsf:v hevc_mp4toannexb "$lab/$height.hevc";fi
done
export CARGO_MANIFEST_DIR="$lab"
rustc --edition 2024 --test --crate-name rust_h265 -C opt-level=1 -C codegen-units=1 -L "dependency=$deps" --extern "sha2=$sha" "$lab/src/lib.rs" -o "$lab/test"
(cd "$lab" && RUST_H265_WPP_DIR="$lab/testdata" "$lab/test" --include-ignored --test-threads=2) >"$lab/tests.log" || { tail -18 "$lab/tests.log";exit 1; }
for build in reference scan;do
 if [ "$build" = reference ];then source_file=codecs/hevc/src/lib.rs;else source_file="$lab/src/lib.rs";fi
 rustc --edition 2024 --crate-name rust_h265 --crate-type rlib -C opt-level=3 -C codegen-units=1 -C target-cpu=apple-m5 "$source_file" -o "$lab/lib$build.rlib"
 rustc --edition 2024 -O -C target-cpu=apple-m5 "tools/residus/hevc.rs" -L "dependency=$deps" --extern "crc32fast=$crc" --extern "rust_h265=$lab/lib$build.rlib" -o "$lab/$build"
done
python3 tools/residus/chronos-hevc.py "$lab"
