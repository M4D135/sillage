#!/usr/bin/env bash
# Exécuter dans un dossier de compilation dédié. Le flux ne passe par aucun outil vidéo.
set -euo pipefail
export LC_ALL=C
D=$(cd "$(dirname "$0")" && pwd)
U=$(cd "$D/../.." && pwd)
test "$PWD" != "$D" || { echo "Compiler hors des sources."; exit 1; }
SOURCE=${1:-$U/autonome/tests/mires/mpeg2.m2v}
LIB=${RUST_LIBRARY:-$(rustc --print sysroot)/lib/rustlib/src/rust/library}
test -f "$LIB/core/src/lib.rs"
test -f "$SOURCE"
test "$(rustc --version | cut -d' ' -f2)" = 1.96.1
mkdir -p compiler
# rust-src fournit core et les fonctions de copie du compilateur.
# L'option expérimentale de rustc ne s'applique qu'à ces commandes.
rc=(env RUSTC_BOOTSTRAP=1 rustc --target=m68k-unknown-none-elf --edition=2024
    -C target-cpu=M68000 -Zunstable-options -C panic=immediate-abort -C overflow-checks=no)
"${rc[@]}" -C opt-level=2 --crate-type rlib --crate-name core \
    "$LIB/core/src/lib.rs" -o compiler/libcore.rlib
rt=(--crate-name compiler_builtins --crate-type rlib --extern core=compiler/libcore.rlib
    --cfg 'feature="compiler-builtins"' --cfg 'feature="mem"' --cfg 'feature="unmangled-names"'
    "$LIB/compiler-builtins/compiler-builtins/src/lib.rs")
"${rc[@]}" -C opt-level=2 "${rt[@]}" -o compiler/libcompiler_builtins.rlib
"${rc[@]}" -C opt-level=s "${rt[@]}" -C codegen-units=1 --emit=llvm-ir -o builtins.ll
opt -S -passes='internalize,globaldce' -internalize-public-api-list=memcpy,memset \
    -o mini.ll builtins.ll
llvm-cbe mini.ll -o mini.c

# rustc détermine la disposition des structures pour m68k. Seules les deux
# entrées du lecteur sont exportées. Aucun code C maintenu à la main.
"${rc[@]}" -C opt-level=s -C relocation-model=static -C codegen-units=1 \
    --extern core=compiler/libcore.rlib --extern compiler_builtins=compiler/libcompiler_builtins.rlib \
    -L compiler --crate-type=rlib --crate-name vibe_autonome --emit=llvm-ir \
    -C strip=symbols -C no-vectorize-loops -C no-vectorize-slp \
    "$U/src/autonome/mod.rs" -o rust.ll
sed -E 's/_RNvNt[A-Za-z0-9_]+7compact9(vibe_(step|init))\(/\1(/g' rust.ll > direct.ll
opt -S -passes='internalize,globaldce' -internalize-public-api-list=vibe_init,vibe_step \
    -o petit.ll direct.ll
# La version épinglée de CBE ignore freeze. L'index de macrobloc provient
# d'un entier déjà initialisé. Refuser toute autre instruction de ce type.
if grep ' = freeze ' petit.ll | grep -vE ' = freeze i32 %at\.i\.i$'; then exit 1; fi
if grep -q 'load i24,' petit.ll; then echo "Lecture i24 non portable" >&2; exit 1; fi
sed -E 's/= freeze i32 (%at\.i\.i)$/= or i32 \1, 0/' petit.ll > lower.ll
llvm-cbe lower.ll -o programme.c
# CBE duplique les déclarations anticipées de certaines fonctions internes.
sed -E 's/^struct (l_array_[0-9]+_uint8_t _R.*\(.*\);)$/static struct \1/' programme.c > lowered.c
cc=(m68k-elf-gcc -std=gnu11 -ffreestanding -fwrapv -fno-strict-aliasing)
if test -n "${B68:-}"; then cc+=("-B$B68"); fi
"${cc[@]}" -m68000 -Os -fno-tree-loop-distribute-patterns -c mini.c -o mini.o
m68k-elf-as -m68000 "$D/boot.s" -o boot.o
m68k-elf-objcopy -O binary boot.o boot.bin
m68k-elf-as -m68000 "$D/driver.s" -o intro.o
for model in A500 A1200; do
    cpu=-m68000
    if test "$model" = A1200; then cpu=-m68020; fi
    "${cc[@]}" "$cpu" -DUINT0=0u -O2 -fstack-usage -fno-delete-null-pointer-checks \
        -ffunction-sections -fdata-sections -c lowered.c -o p.o
    cp p.su "$model.su"
    awk -F '\t' '{if($1 !~ /:vibe_init$/)sum+=$2} END{if(sum>19500 || sum==0) exit 1}' p.su
    m68k-elf-ld -T "$D/direct.ld" -o petit.elf --gc-sections --emit-relocs \
        --defsym init_session=vibe_init --defsym avance=vibe_step intro.o p.o mini.o \
        "$(m68k-elf-gcc "$cpu" -print-libgcc-file-name)"
    m68k-elf-readelf -rW petit.elf >relocs.txt
    m68k-elf-objcopy -O binary petit.elf programme.bin
    python3 -B "$D/pack68.py" "$SOURCE" "Vibe-$model.adf"
done
