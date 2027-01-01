"""Assembler puis tester l’archive autonome sur la machine de compilation."""
from pathlib import Path
import hashlib
import os
import plistlib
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
    player = release / ("vibe-lib" + ext)
    verifier = release / "examples" / ("verification" + ext)
    title = subprocess.check_output([player, "--version"], text=True, encoding="utf-8").strip()
    platform = {
        "linux x86_64": "Linux-x64",
        "linux aarch64": "Linux-arm64",
        "macos aarch64": "macOS-arm64",
        "windows x86_64": "Windows-x64",
    }[title.split(" · ")[1]]
    name = "vibe-lib-tools-" + platform
    output = Path("dist")
    output.mkdir(exist_ok=True)
    archive = output / (name + ".zip")
    with tempfile.TemporaryDirectory() as tmp:
        stage = Path(tmp) / name
        stage.mkdir()
        for src, dst in [(player, player.name), (verifier, "vibe-lib-verifier" + ext)]:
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
        extracted = verify_zip(stage, archive, [player.name, "vibe-lib-verifier" + ext])
        subprocess.run([extracted / ("vibe-lib-verifier" + ext)], cwd=extracted, check=True)

        lite = Path(tmp) / ("vibe-player-lite-" + platform)
        lite.mkdir()
        for folder in ["notices", "codecs", "lecteur"]:
            shutil.copytree(stage / folder, lite / folder)
        for doc in ["TIERS.md", "VERSION.txt", "player/README.md"]:
            shutil.copyfile(stage / doc if (stage / doc).exists() else Path(doc), lite / Path(doc).name)
        exe = lite / ("Vibe Player Lite.exe" if ext else "vibe-player-lite")
        if sys.platform == "darwin":
            app = lite / "Vibe Player Lite.app"
            exe = app / "Contents/MacOS/vibe-player-lite"
            exe.parent.mkdir(parents=True)
            version = title.split(" · ")[0].split()[-1]
            icon = Path("player/icon.png").read_bytes()
            resources = app / "Contents/Resources"
            resources.mkdir()
            (resources / "Vibe.icns").write_bytes(
                b"icns" + (16 + len(icon)).to_bytes(4, "big") + b"ic09" + (8 + len(icon)).to_bytes(4, "big") + icon
            )
            (app / "Contents/Info.plist").write_bytes(plistlib.dumps({
                "CFBundleName": "Vibe Player Lite",
                "CFBundleIdentifier": "fr.estrasse.vibe-player-lite",
                "CFBundleExecutable": exe.name,
                "CFBundleIconFile": "Vibe.icns",
                "CFBundleShortVersionString": version,
                "CFBundleVersion": version,
                "CFBundlePackageType": "APPL",
                "NSHighResolutionCapable": True,
            }))
        shutil.copy2(release / ("vibe-player-lite" + ext), exe)
        if sys.platform == "darwin":
            subprocess.run(["codesign", "--force", "--timestamp=none", "-s", "-", app], check=True)
        filename = exe.relative_to(lite).as_posix()
        check = verify_zip(lite, output / (lite.name + ".zip"), [filename])
        if sys.platform == "darwin":
            subprocess.run(["codesign", "--verify", "--strict", check / app.name], check=True)
        subprocess.run([check / filename, "--self-test"], cwd=check, check=True, timeout=40)


def verify_zip(stage, archive, executables):
    with zipfile.ZipFile(archive, "x", zipfile.ZIP_DEFLATED) as z:
        for path in sorted(stage.rglob("*")):
            if path.is_file():
                z.write(path, path.relative_to(stage.parent))
    check = stage.parent / "controle"
    with zipfile.ZipFile(archive) as z:
        z.extractall(check)
        for dst in executables:
            if os.name != "nt":
                info = z.getinfo(stage.name + "/" + dst)
                if not (info.external_attr >> 16) & stat.S_IXUSR:
                    raise ValueError(dst)
                (check / stage.name / dst).chmod(0o755)
    print(hashlib.sha256(archive.read_bytes()).hexdigest(), archive.name)
    return check / stage.name


if __name__ == "__main__":
    run()
