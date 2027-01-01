"""Assembler puis tester l’archive autonome sur la machine de compilation."""
from pathlib import Path
import hashlib
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import zipfile


def run():
    root = Path(__file__).resolve().parents[1]
    os.chdir(root)
    release = Path(os.environ.get("CARGO_TARGET_DIR", "target")) / "release"
    ext = ".exe" if os.name == "nt" else ""
    player = release / ("sillage" + ext)
    verifier = release / "examples" / ("verification" + ext)
    title = subprocess.check_output([player, "--version"], text=True, encoding="utf-8").strip()
    platform = {
        "linux x86_64": "Linux-x64",
        "linux aarch64": "Linux-arm64",
        "macos aarch64": "macOS-arm64",
        "windows x86_64": "Windows-x64",
    }[title.split(" · ")[1]]
    name = "Sillage-" + platform
    output = Path("dist")
    output.mkdir(exist_ok=True)
    archive = output / (name + ".zip")
    with tempfile.TemporaryDirectory() as tmp:
        stage = Path(tmp) / name
        stage.mkdir()
        for src, dst in [(player, player.name), (verifier, "sillage-verifier" + ext)]:
            path = stage / dst
            shutil.copy2(src, path)
            if sys.platform == "darwin":
                subprocess.run(["codesign", "--force", "--timestamp=none", "-s", "-", path], check=True)
                subprocess.run(["codesign", "--verify", "--strict", path], check=True)
        for doc in ["GUIDE.md", "TIERS.md", "PLATEFORMES.md"]:
            shutil.copyfile(doc, stage / doc)
        # Seuls les médias synthétiques et les notices suivis par Git sont admis.
        paths = subprocess.check_output([
            "git", "ls-files", "-z", "--", "tests/media", "tests/flux", "tests/segments",
            "notices", "codecs/ORIGINES.md", "codecs/*/LICENSE-*", "lecteur/LICENCES.txt",
        ]).decode().split("\0")
        for entry in filter(None, paths):
            if Path(entry).is_symlink():
                raise ValueError(entry)
            dest = stage / entry
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(entry, dest)
        (stage / "VERSION.txt").write_text(title + "\n" + subprocess.check_output(
            ["git", "rev-parse", "HEAD"], text=True), encoding="utf-8")
        with zipfile.ZipFile(archive, "x", zipfile.ZIP_DEFLATED) as z:
            for path in sorted(stage.rglob("*")):
                if path.is_file():
                    z.write(path, path.relative_to(stage.parent))
        check = Path(tmp) / "controle"
        with zipfile.ZipFile(archive) as z:
            z.extractall(check)
            for dst in [player.name, "sillage-verifier" + ext]:
                if not ext:
                    info = z.getinfo(name + "/" + dst)
                    if not (info.external_attr >> 16) & stat.S_IXUSR:
                        raise ValueError(dst)
                    (check / name / dst).chmod(0o755)
        subprocess.run([check / name / ("sillage-verifier" + ext)], cwd=check / name, check=True)
    print(hashlib.sha256(archive.read_bytes()).hexdigest(), archive.name)


if __name__ == "__main__":
    run()
