"""Recenser la résolution Cargo locale et conserver les textes fournis avec les crates."""
import csv
import hashlib
import json
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[1]
output = root / "notices"
data = json.loads(subprocess.check_output([
    "cargo", "metadata", "--locked", "--offline", "--format-version", "1",
    "--filter-platform", "aarch64-apple-darwin"], cwd=root))
seen = {}
with (output / "crates.tsv").open("w", newline="", encoding="utf-8") as f:
    listing = csv.writer(f, delimiter="\t", lineterminator="\n")
    listing.writerow(["nom", "version", "licence déclarée", "auteurs déclarés", "dépôt", "textes"])
    for dep in sorted(data["packages"], key=lambda d: (d["name"], d["version"])):
        if dep["source"] is None and dep["name"] == "sillage":
            continue
        folder = Path(dep["manifest_path"]).parent
        refs = []
        for path in sorted(folder.iterdir()):
            if path.is_file() and path.name.upper().startswith(("LICENSE", "LICENCE", "COPY", "NOTICE")):
                raw = path.read_bytes()
                sha = hashlib.sha256(raw).hexdigest()
                if sha not in seen:
                    seen[sha] = dep["name"] + "-" + path.name + ".txt"
                    (output / seen[sha]).write_bytes(raw)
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
print(len(data["packages"])-1, "dépendances résolues,", len(seen), "textes distincts")
