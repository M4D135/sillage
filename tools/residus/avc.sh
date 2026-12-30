# Laboratoire AVC isolé, sans modifier la bibliothèque du lecteur.
set -eu
lab=${1:?dossier de travail absolu}
mkdir "$lab"
cp codecs/avc/LICENSE-* codecs/avc/src/cabac{,_tables}.rs tools/residus/avc.rs "$lab/"
patch -s -o "$lab/mask.rs" "$lab/cabac.rs" < tools/residus/avc.patch
rustc -C target-cpu=apple-m5 -O --edition 2021 "$lab/avc.rs" -o "$lab/residus"
"$lab/residus"
