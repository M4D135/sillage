#!/usr/bin/env bash
# Contrôle hors ligne. Utiliser le même dossier que pour construire.sh.
set -euo pipefail
D=$(cd "$(dirname "$0")" && pwd)
U=$(cd "$D/../.." && pwd)
test -f "$PUAE"
rustc --edition 2024 --cfg 'target_os="none"' -Aexplicit_builtin_cfgs_in_flags --crate-type rlib --crate-name vibe_autonome "$U"/src/autonome/mod.rs -O -o libvibe_autonome.rlib
rustc --edition 2024 --extern vibe_autonome=libvibe_autonome.rlib "$D/reference.rs" -o reference
./reference "$U"/autonome/tests/mires/mpeg2.m2v "$U"/autonome/tests/mires/mpeg2.yuv >reference.txt
cat reference.txt
python3 -B "$D/controle.py" A1200OG Vibe-A1200.adf 900
python3 -B "$D/controle.py" A500 Vibe-A500.adf 3250
