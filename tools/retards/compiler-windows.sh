# Depuis la racine du depot. Utiliser les en-tetes de la meme version que le VLC Windows.
set -eu
inc=$1
out=$2
plugins=$inc
if [ -d "$inc/vlc/plugins" ]; then plugins=$inc/vlc/plugins; fi
grep -Eq '^# *define MODULE_SYMBOL +3_0_0f$' "$plugins/vlc_plugin.h" || {
    echo 'En-tetes incompatibles avec la sonde VLC 3 Windows' >&2
    exit 1
}
cc=${CC_x86_64_pc_windows_gnu:-x86_64-w64-mingw32-gcc}
mkdir -p "$out/chrono/sondes"
{
    echo 'LIBRARY libvlc.dll'
    echo EXPORTS
    grep -oE 'libvlc_[[:alnum:]_]+\(' tools/perf-vlc.c | tr -d '(' | sort -u
} >"$out/vlc.def"
printf 'LIBRARY libvlccore.dll\nEXPORTS\nmdate\n' >"$out/core.def"
for lib in vlc vlccore; do
    def=vlc
    if [ "$lib" = vlccore ]; then def=core; fi
    x86_64-w64-mingw32-dlltool -d "$out/$def.def" -l "$out/lib$lib.dll.a"
done
"$cc" -O2 -Wall -Wextra -Werror -I"$inc" tools/perf-vlc.c -L"$out" -lvlc -o "$out/perf-vlc.exe"
"$cc" -O2 -Wall -Wextra -Werror -I"$inc" -DSILLAGE_DATES tools/perf-vlc.c \
    -L"$out" -lvlc -lvlccore -o "$out/chrono/perf-chrono.exe"
"$cc" -std=gnu11 -O2 -shared -D__PLUGIN__ -D_FILE_OFFSET_BITS=64 \
    -DMODULE_STRING='"sillagetime"' -DMODULE_NAME=sillagetime -isystem "$plugins" \
    tools/retards/sonde.c -o "$out/chrono/sondes/libsillagetime_plugin.dll"
