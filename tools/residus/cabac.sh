# Microcomparaison CABAC. Lancer à la racine du dépôt local complet.
set -eu
lab=${1:?dossier de travail absolu}
mkdir "$lab"
cp codecs/avc/LICENSE-* codecs/avc/src/cabac_tables.rs "$lab/"
git show 6795e6c:codecs/avc/src/cabac.rs > "$lab/cabac.rs"
sed 's/let m = norm_shift(mps);/let m = u32::from(mps < 256);/' "$lab/cabac.rs" > "$lab/mask.rs"
cp codecs/avc/src/cabac.rs "$lab/wide.rs"
cp tools/residus/cabac.rs "$lab/driver.rs"
rustc -C target-cpu=apple-m5 -O --edition 2021 "$lab/driver.rs" -o "$lab/test"
"$lab/test"
