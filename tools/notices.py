"""Recenser la résolution Cargo locale et conserver les textes fournis avec les crates."""
import csv
import hashlib
import json
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[1]
output = root / "notices"
own = ("vibe-lib-core", "vibe-lib", "vibe-player-lite")
# Les API système appellent des crates différentes suivant la cible.
targets = ("aarch64-apple-darwin", "aarch64-unknown-linux-gnu", "x86_64-pc-windows-gnu")
packages = {}
engine = set()
for target in targets:
    data = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--offline", "--format-version", "1",
        "--filter-platform", target], cwd=root))
    for dep in data["packages"]:
        packages[dep["id"]] = dep
    # Ce que le moteur intégrable ajoute au programme qui l’emploie, sans les
    # macros ni les outils de construction.
    tree = subprocess.check_output([
        "cargo", "tree", "--locked", "--offline", "-p", own[1], "--target", target,
        "-e", "normal,no-proc-macro", "--prefix", "none"], cwd=root, text=True)
    engine |= {tuple(line.split()[:2]) for line in tree.splitlines()}

# Garder les références déjà publiées et partager les textes identiques.
seen = {}
texts = {}
for path in sorted(output.iterdir()):
    if path.is_file() and path.name != "crates.tsv":
        seen.setdefault(hashlib.sha256(path.read_bytes()).hexdigest(), path.name)
with (output / "crates.tsv").open("w", newline="", encoding="utf-8") as f:
    listing = csv.writer(f, delimiter="\t", lineterminator="\n")
    listing.writerow(["nom", "version", "licence déclarée", "auteurs déclarés", "dépôt", "textes"])
    for dep in sorted(packages.values(), key=lambda d: (d["name"], d["version"])):
        if dep["source"] is None and dep["name"] in own:
            continue
        folder = Path(dep["manifest_path"]).parent
        refs = []
        for path in sorted(folder.iterdir()):
            if path.is_file() and path.name.upper().startswith(("LICENSE", "LICENCE", "COPY", "NOTICE")):
                raw = path.read_bytes()
                sha = hashlib.sha256(raw).hexdigest()
                if sha not in seen:
                    name = dep["name"] + "-" + path.name + ".txt"
                    if (output / name).exists():
                        name = dep["name"] + "-" + dep["version"] + "-" + path.name + ".txt"
                    if (output / name).exists():
                        raise SystemExit(f"Textes distincts pour {name}")
                    seen[sha] = name
                    (output / name).write_bytes(raw)
                refs.append(seen[sha])
        if not refs and dep["name"] == "dispatch" and dep["version"] == "0.2.0":
            refs = ["dispatch-0.2.0-MIT.txt"]
        if not refs and dep["name"] == "dasp_sample":
            refs = ["dasp-LICENSE-MIT.txt", "dasp-LICENSE-APACHE.txt"]
        if not refs and dep["repository"] == "https://github.com/madsmtm/objc2":
            refs = ["objc2-LICENSE.md"]
        if not all((output / ref).is_file() for ref in refs):
            raise SystemExit(f"Notice manquante {refs}")
        listing.writerow([dep["name"], dep["version"], dep["license"], ", ".join(dep["authors"]),
                          dep["repository"], ", ".join(refs) or "voir dépôt amont"])
        texts[dep["id"]] = refs

# Un seul fichier à joindre au programme qui contient le moteur. La licence
# MIT suffit quand un paquet laisse le choix.
parts, shared = [], {}
for dep in sorted(packages.values(), key=lambda d: (d["name"], d["version"])):
    if dep["name"] in own or (dep["name"], "v" + dep["version"]) not in engine:
        continue
    parts.append(f"{dep['name']} {dep['version']} · {dep['license']} · {dep['repository']}")
    refs = [ref for ref in texts[dep["id"]] if "MIT" in ref.upper() and "MIT" in dep["license"]]
    for ref in refs or texts[dep["id"]]:
        shared.setdefault(ref, []).append(f"{dep['name']} {dep['version']}")
    if not texts[dep["id"]]:
        raise SystemExit(f"Texte manquant pour {dep['name']}")
with (root / "lecteur/LICENCES.txt").open("w", encoding="utf-8") as f:
    f.write("Bibliothèques du moteur Vibe Lib\n\n"
            "Les paquets Symphonia sont distribués sous MPL 2.0, sans modification. Leur source\n"
            "se télécharge sur https://crates.io aux versions indiquées et sur le dépôt cité.\n"
            "rust_h264 et rust_h265 sont modifiés, voir codecs/ORIGINES.md dans\n"
            "https://github.com/M4D135/vibe-lib.\n\n")
    f.write("\n".join(parts) + "\n")
    for ref, users in shared.items():
        text = (output / ref).read_text(encoding="utf-8").strip()
        f.write(f"\n{'=' * 78}\n{', '.join(users)}\n{'=' * 78}\n\n{text}\n")
print(len(texts), "dépendances résolues,", len(seen), "textes distincts,", len(parts), "pour le moteur")
