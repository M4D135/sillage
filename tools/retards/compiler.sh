#!/bin/bash
# Utiliser les en-têtes et l'application officielle VLC de la même version.
set -euo pipefail
root="$1/Contents/MacOS"
src=$2
rel=$3
mkdir -p "$rel/sondes" "$rel/all" "$rel/qualite"
flags=(-O2 -Wall -Wextra -Werror -I"$root/include" -L"$root/lib" -Wl,-rpath,"$root/lib" -lvlc -lvlccore)
plugin=(-std=gnu11 -O2 -Wall -Wextra -Werror -fPIC -dynamiclib -D__PLUGIN__ -D_FILE_OFFSET_BITS=64
        -isystem "$src/include" -L"$root/lib" -Wl,-rpath,"$root/lib" -lvlccore)
clang "${plugin[@]}" -DMODULE_STRING='"sillagetime"' -DMODULE_NAME=sillagetime tools/retards/sonde.c -o "$rel/sondes/libsillagetime_plugin.dylib"
clang "${flags[@]}" -DSILLAGE_DATES -framework AppKit -fobjc-arc tools/fenetre-vlc.m -o "$rel/fenetre-chrono"
clang "${flags[@]}" -DSILLAGE_DATES tools/perf-vlc.c -o "$rel/perf-chrono"
clang "${plugin[@]}" -DMODULE_STRING='"sillageplans"' -DMODULE_NAME=sillageplans tools/retards/plans.c -o "$rel/qualite/libsillageplans_plugin.dylib"
clang "${flags[@]}" tools/retards/decoder.c -o "$rel/decoder"
# Le répertoire isolé reçoit uniquement des liens vers les modules d'origine.
for f in "$root"/plugins/*.dylib; do
    dest="$rel/all/${f##*/}"
    if ! test -e "$dest"; then ln -s "$f" "$dest"; fi
    test "$dest" -ef "$f"
done
clang "${flags[@]}" tools/retards/cache.c -o "$rel/charger"
VLC_PLUGIN_PATH="$rel/all" "$rel/charger"
test -s "$rel/all/plugins.dat"
