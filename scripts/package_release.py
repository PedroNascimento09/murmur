# SPDX-License-Identifier: AGPL-3.0-only
"""Build the Windows release assets and check the release tag version.

    python scripts/package_release.py check-version v0.1.2
    python scripts/package_release.py stage
    python scripts/package_release.py bundle target/release/bundle/nsis/Murmur_0.1.2_x64-setup.exe
"""

import hashlib
import re
import shutil
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RUNTIME = ROOT / "crates" / "dictate-app" / "runtime"
RELEASE = ROOT / "release"
ENGINE = ROOT / "engines" / "cascade" / "dist" / "dictate-engine"
BINARIES = ROOT / "target" / "release"
SETUP_NAME = "Murmur-Windows-Setup.exe"
UPDATE_NAME = "dictate-windows.zip"
SUMS_NAME = "SHA256SUMS.txt"


def fail(message: str) -> None:
    raise SystemExit(message)


def workspace_version() -> str:
    manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    if "[workspace.package]" not in manifest:
        fail("Cargo.toml has no [workspace.package] section")
    section = manifest.split("[workspace.package]", 1)[1].split("[", 1)[0]
    match = re.search(r'^version\s*=\s*"([^"]+)"', section, re.MULTILINE)
    if not match:
        fail("Cargo.toml has no workspace version")
    return match.group(1)


def citation_version() -> str:
    text = (ROOT / "CITATION.cff").read_text(encoding="utf-8")
    match = re.search(r'^version:\s*"?([^"\s]+)"?', text, re.MULTILINE)
    if not match:
        fail("CITATION.cff has no version")
    return match.group(1)


def check_version(tag: str) -> None:
    version = workspace_version()
    wanted = tag[1:] if tag.startswith("v") else tag
    if wanted != version:
        fail(f"tag {tag} does not match the workspace version v{version}")
    citation = citation_version()
    if citation != version:
        fail(f"CITATION.cff version {citation} does not match the workspace version v{version}")
    print(f"tag {tag} matches the workspace and citation versions")


def require_runtime() -> None:
    binary = BINARIES / "dictate.exe"
    app = BINARIES / "dictate-app.exe"
    engine = ENGINE / "dictate-engine.exe"
    for path in (binary, app, engine):
        if not path.is_file():
            fail(f"missing release file: {path}")
    if not ENGINE.is_dir():
        fail(f"missing engine folder: {ENGINE}")


def stage() -> None:
    require_runtime()
    if RUNTIME.exists():
        shutil.rmtree(RUNTIME)
    RUNTIME.mkdir(parents=True)
    shutil.copy2(BINARIES / "dictate.exe", RUNTIME / "dictate.exe")
    shutil.copytree(ENGINE, RUNTIME / "dictate-engine")
    print(f"staged runtime in {RUNTIME}")


def digest(path: Path) -> str:
    sha = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1024 * 1024), b""):
            sha.update(block)
    return sha.hexdigest()


def add_tree(archive: zipfile.ZipFile, source: Path, prefix: str) -> None:
    for path in sorted(source.rglob("*")):
        if path.is_file():
            name = f"{prefix}/{path.relative_to(source).as_posix()}"
            archive.write(path, name, compress_type=zipfile.ZIP_DEFLATED, compresslevel=6)


def write_update_archive(path: Path) -> None:
    payload = [
        (BINARIES / "dictate.exe", "dictate.exe"),
        (BINARIES / "dictate-app.exe", "dictate-app.exe"),
    ]
    loader = BINARIES / "WebView2Loader.dll"
    if loader.is_file():
        payload.append((loader, "WebView2Loader.dll"))
    with zipfile.ZipFile(path, "w") as archive:
        for source, name in payload:
            archive.write(source, name, compress_type=zipfile.ZIP_DEFLATED, compresslevel=6)
        add_tree(archive, ENGINE, "dictate-engine")
    with zipfile.ZipFile(path) as archive:
        names = set(archive.namelist())
    required = {"dictate.exe", "dictate-app.exe", "dictate-engine/dictate-engine.exe"}
    missing = sorted(required - names)
    if missing:
        fail(f"update archive is missing: {', '.join(missing)}")


def bundle(installer: str) -> None:
    require_runtime()
    source = Path(installer)
    if not source.is_file() or source.stat().st_size == 0:
        fail(f"missing Windows installer: {source}")
    with source.open("rb") as handle:
        if handle.read(2) != b"MZ":
            fail(f"not a Windows executable: {source}")
    if RELEASE.exists():
        shutil.rmtree(RELEASE)
    RELEASE.mkdir(parents=True)
    setup = RELEASE / SETUP_NAME
    shutil.copy2(source, setup)
    update = RELEASE / UPDATE_NAME
    write_update_archive(update)
    sums = RELEASE / SUMS_NAME
    lines = [f"{digest(path)}  {path.name}\n" for path in (setup, update)]
    sums.write_text("".join(lines), encoding="utf-8", newline="\n")
    for path in (setup, update, sums):
        print(f"wrote {path} ({path.stat().st_size} bytes)")


def main(argv: list[str]) -> int:
    if len(argv) == 3 and argv[1] == "check-version":
        check_version(argv[2])
    elif len(argv) == 2 and argv[1] == "stage":
        stage()
    elif len(argv) == 3 and argv[1] == "bundle":
        bundle(argv[2])
    else:
        fail("usage: package_release.py check-version <tag> | stage | bundle <installer>")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
