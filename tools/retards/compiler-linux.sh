#!/bin/bash
# En-têtes et bibliothèques libVLC et libvlccore de la même distribution 3.0.x.
set -euo pipefail
inc=${1:?Dossier include contenant vlc/}
lib=${2:?Dossier des bibliothèques libvlc et libvlccore}
rel=${3:?Dossier release de Cargo}
mkdir -p "$rel/sondes"
flags=(-O2 -Wall -Wextra -Werror -L"$lib" -Wl,-rpath,"$lib")
cc "${flags[@]}" -I"$inc" tools/perf-vlc.c -lvlc -o "$rel/perf-vlc"
cc "${flags[@]}" -I"$inc" -DSILLAGE_DATES tools/perf-vlc.c -lvlc -lvlccore -o "$rel/perf-chrono"
cc "${flags[@]}" -std=gnu11 -fPIC -shared -D__PLUGIN__ -D_FILE_OFFSET_BITS=64 \
    -DMODULE_STRING='"sillagetime"' -DMODULE_NAME=sillagetime -isystem "$inc/vlc/plugins" \
    tools/retards/sonde.c -lvlccore -o "$rel/sondes/libsillagetime_plugin.so"
