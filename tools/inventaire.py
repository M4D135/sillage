"""Reproduire l'inventaire statique depuis l'archive officielle sans exécuter son contenu."""
import argparse
import csv
import hashlib
import io
import re
import tarfile
from collections import Counter
from pathlib import Path

VERSION = "3.0.24"
SHA256 = "e7cab503d1d7d5849b89d2cf0e1ee60d0ef6d012407791b644b9cfc0cc225fdf"
OUT = Path(__file__).resolve().parents[1] / "parite"
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("archive", type=Path)
parser.add_argument("--check", action="store_true", help="Comparer aux fichiers suivis par Git")
args = parser.parse_args()
if hashlib.sha256(args.archive.read_bytes()).hexdigest() != SHA256:
    raise SystemExit("Empreinte de l'archive inattendue")

files, targets = [], set()
built, documented = set(), set()
coverage = {}
if (OUT / "preuves.tsv").exists():
    with (OUT / "preuves.tsv").open(encoding="utf-8") as f:
        for row in csv.DictReader(f, delimiter="\t"):
            key = row["type"], row["nom"]
            if key in coverage or not row["preuve"]:
                raise SystemExit(f"Preuve absente ou redondante {key}")
            file, _, test = row["preuve"].partition("#")
            proof = OUT.parent / file
            if not proof.is_file() or not proof.stat().st_size or (test and f"fn {test}(" not in proof.read_text()):
                raise SystemExit(f"Référence de preuve invalide {key}")
            coverage[key] = row["preuve"]


def add(kind, group, name, line=1):
    targets.add((kind, group, name, path, line))


with tarfile.open(args.archive, "r:xz") as tar:
    for member in tar:
        if not member.isfile():
            continue
        path = member.name.removeprefix(f"vlc-{VERSION}/")
        data = tar.extractfile(member).read()
        files.append((path, len(data), hashlib.sha256(data).hexdigest()))
        folder, _, filename = path.rpartition("/")
        if path in ("AUTHORS", "THANKS", "COPYING", "COPYING.LIB"):
            if data != (OUT / "videolan" / path).read_bytes():
                raise SystemExit(f"Attribution différente {path}")
        if path.startswith("contrib/src/") and filename == "rules.mak":
            add("contrib", "recette", folder.split("/")[-1])
        if path.startswith("include/vlc/"):
            add("en-tête", "libVLC", filename)
            # L'unique bloc #if 0 de ces en-têtes entoure trois prototypes VLM.
            clean = re.sub(r"/\*.*?\*/|^#if 0\b.*?^#endif", lambda m: "\n" * m[0].count("\n"),
                           data.decode(), flags=re.S | re.M)
            for fn in re.finditer(r"\bLIBVLC_(?:API|DEPRECATED)\b[^;{}#]*?\b(libvlc_\w+)\s*\(", clean):
                add("prototype", filename, fn[1], 1 + clean.count("\n", 0, fn.start(1)))
        if path == "share/vlc.desktop.mimetypes":
            for n, line in enumerate(data.decode().splitlines(), 1):
                if mime := line.partition("#")[0].strip():
                    add("mime", "bureau", mime, n)
        if path.startswith("share/") and path.endswith(".lua"):
            add("script", folder, filename)
        if path.startswith("po/") and path.endswith(".po"):
            add("langue", "interface", filename[:-3])
        if path.startswith(("src/", "lib/", "bin/", "compat/", "test/", "modules/")) and path.endswith(
            (".c", ".cpp", ".mm", ".m", ".S", ".cc", ".sh", ".qml", ".ui")
        ):
            add("test" if "/test/" in path or path.startswith("test/") else "source", folder, filename)
        if path.endswith((".sym", ".am", ".h", ".c", ".m", ".mm", ".cpp", ".hpp", ".cc", ".ac", "MODULES_LIST")):
            lines = data.decode("utf-8", errors="replace").splitlines()
        else:
            continue
        codec = "inconnu"
        for n, line in enumerate(lines, 1):
            if path == "modules/MODULES_LIST" and (m := re.match(r"\s*\*\s*([^:]+):", line)):
                name = m[1].strip()
                documented.add(name)
                add("catalogue", "MODULES_LIST", name, n)
            if path.startswith("modules/") and path.endswith(".am"):
                if m := re.match(r"\s*lib([\w-]+)_plugin_la_SOURCES\s*=", line):
                    built.add(m[1])
                    add("plugin", folder, m[1], n)
                if m := re.match(r"\s*lib([\w-]+)_plugin_la_LIBADD\s*\+?=\s*(.*)", line):
                    for dep in re.findall(r"\$\(([^)]+)\)|(-l[^ ]+|-framework [\w]+)", m[2]):
                        add("liaison", m[1], dep[0] or dep[1], n)
            if path.startswith("modules/") or path == "src/libvlc-module.c":
                if m := re.search(r'\bset_capability\s*\(\s*"([^"]+)"', line):
                    add("capacité", folder, m[1], n)
                if m := re.match(r'\s*add_((?:obsolete_)?(?:bool|integer(?:_with_range)?|float(?:_with_range)?|'
                                 r'string|password|key|directory|loadfile|savefile|module(?:_list)?(?:_cat)?))'
                                 r'\s*\(\s*"([^"]+)"', line):
                    add("option", m[1], m[2], n)
            if path in ("lib/libvlc.sym", "src/libvlccore.sym") and re.fullmatch(r"\w+", line.strip()):
                add("symbole", filename[:-4], line.strip(), n)
            if path == "include/vlc_fourcc.h" and (m := re.match(r"#\s*define\s+VLC_CODEC_(\w+)", line)):
                add("fourcc", "vlc_fourcc.h", m[1], n)
            if path == "src/misc/fourcc_list.h":
                if m := re.match(r"\s*B\(VLC_CODEC_(\w+)", line):
                    codec = m[1]
                if m := re.match(r'\s*[AE]\("([^"]+)"', line):
                    add("alias", codec, m[1], n)
            if path == "include/vlc/libvlc_events.h" and (m := re.match(r"\s*(libvlc_[A-Z]\w+)\s*(?:[,=]|$)", line)):
                add("événement", "libVLC", m[1], n)
            if path == "include/vlc_actions.h" and (m := re.match(r"\s*ACTIONID_(\w+)", line)):
                add("action", "raccourci", m[1], n)
            if path == "modules/control/oldrc.c" and (m := re.match(r'\s*ADD\(\s*"([^"]+)"', line)):
                add("commande", "rc", m[1], n)
            if path == "configure.ac" and not line.lstrip().startswith(("dnl", "#")):
                if m := re.search(r"AC_ARG_(ENABLE|WITH)\(\[?([\w-]+)", line):
                    add("configuration", m[1], m[2], n)
                if m := re.search(r"(PKG_\w+|AC_CHECK_LIB|AC_SEARCH_LIBS)\((.+)", line):
                    pos = {"PKG_CHECK_MODULES": 1, "PKG_ENABLE_MODULES_VLC": 2, "PKG_CHECK_EXISTS": 0,
                           "PKG_WITH_MODULES": 1, "AC_CHECK_LIB": 0, "AC_SEARCH_LIBS": 1}.get(m[1])
                    if pos is not None:
                        fields = (" ".join(lines[n-1:n+3]).split("(", 1)[1]).split(",")
                        add("dépendance", m[1], fields[pos].strip(" []()"), n)
                if m := re.search(r"\bSYS=(\w+)", line):
                    add("plateforme", "système", m[1], n)
                if m := re.search(r"AM_CONDITIONAL\(\[?HAVE_(\w+)", line):
                    add("condition", "Automake", m[1], n)
            if path.endswith(".am"):
                for m in re.finditer(r"\b(test_[a-z0-9_-]+|vlc-demux-[a-z0-9-]+)(?=\s|$)", line):
                    add("banc", folder, m[1], n)


def emit(name, header, rows):
    buf = io.StringIO()
    writer = csv.writer(buf, delimiter="\t", lineterminator="\n")
    writer.writerow(header.split())
    writer.writerows(rows)
    dest = OUT / name
    raw = buf.getvalue().encode()
    if args.check:
        if dest.read_bytes() != raw:
            raise SystemExit(f"Inventaire modifié {name}")
    else:
        dest.write_bytes(raw)


# Les implémentations de démultiplexage et de multiplexage ont parfois le
# même nom de fichier. Accepter une preuve au chemin exact pour les distinguer.
def evidence(kind, name, path):
    key = (kind, path) if kind == "source" and (kind, path) in coverage else (kind, name)
    return key

unused = coverage.keys() - {evidence(t[0], t[2], t[3]) for t in targets}
if unused:
    raise SystemExit(f"Preuves sans cible {unused}")
emit("fichiers.tsv", "chemin octets sha256", sorted(files))
emit("ecarts.tsv", "type famille nom source ligne état preuve", (
    (*row, "partiel" if key in coverage else "ouvert", coverage.get(key, ""))
    for row in sorted(targets) for key in [evidence(row[0], row[2], row[3])]
))
emit("plugins.tsv", "nom automake catalogue", (
    (name, int(name in built), int(name in documented)) for name in sorted(built | documented)
))
exports = {r[2] for r in targets if r[:2] == ("symbole", "libvlc")}
headers = {r[2]: f"{r[3]}#{r[4]}" for r in targets if r[0] == "prototype"}
emit("libvlc.tsv", "nom manifeste_sym prototype_public", (
    (name, int(name in exports), headers.get(name, "")) for name in sorted(exports | headers.keys())
))
print(len(files), "fichiers,", len(targets), "repères,", len(coverage), "correspondances partielles")
print("Plugins", len(built), "cibles,", len(documented), "noms documentés,", len(built ^ documented), "écarts de noms")
print(dict(sorted(Counter(t[0] for t in targets).items())))
