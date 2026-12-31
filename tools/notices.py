"""Recenser la résolution Cargo locale et conserver les textes fournis avec les crates."""
import csv
import hashlib
import json
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[1]
output = root / "notices"
# Les API système appellent des crates différentes suivant la cible.
targets = ("aarch64-apple-darwin", "aarch64-unknown-linux-gnu", "x86_64-pc-windows-gnu")
packages = {}
for target in targets:
    data = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--offline", "--format-version", "1",
        "--filter-platform", target], cwd=root))
    for dep in data["packages"]:
        packages[dep["id"]] = dep

# Garder les références déjà publiées et partager les textes identiques.
seen = {}
for path in sorted(output.iterdir()):
    if path.is_file() and path.name != "crates.tsv":
        seen.setdefault(hashlib.sha256(path.read_bytes()).hexdigest(), path.name)
with (output / "crates.tsv").open("w", newline="", encoding="utf-8") as f:
    listing = csv.writer(f, delimiter="\t", lineterminator="\n")
    listing.writerow(["nom", "version", "licence déclarée", "auteurs déclarés", "dépôt", "textes"])
    for dep in sorted(packages.values(), key=lambda d: (d["name"], d["version"])):
        if dep["source"] is None and dep["name"] == "sillage":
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
print(len(packages)-1, "dépendances résolues,", len(seen), "textes distincts")
