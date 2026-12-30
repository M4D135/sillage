#!/bin/bash
# Ce témoin de mesure autonome n'entre dans aucun binaire du lecteur.
set -euo pipefail
framework=${1:?Indiquer le dossier TVVLCKit.framework pour tvos-arm64}
dest=${2:?Indiquer le chemin du témoin à produire}
test -f "$framework/Headers/vlc/vlc.h" && test -f "$framework/TVVLCKit"
test ! -e "$dest"
xcrun --sdk appletvos clang -target arm64-apple-tvos17.0 -O2 -Wall -Wextra -Werror \
    -fobjc-arc -fblocks -I"$framework/Headers" -F"$(dirname "$framework")" \
    -framework TVVLCKit -framework UIKit -framework Foundation \
    -Wl,-rpath,@executable_path/Frameworks -o "$dest" "$(dirname "$0")/temoin.m"
