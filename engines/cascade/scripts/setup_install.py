# SPDX-License-Identifier: AGPL-3.0-only

from pathlib import Path

from setup_data import *
from setup_fetch import *


def install_sherpa_whisper() -> None:
    for remote, local, digest, size in SHERPA_WHISPER_FILES:
        download(
            f"https://huggingface.co/{SHERPA_WHISPER_REPO}/resolve/main/{remote}",
            MODELS / "stream" / "whisper-tiny" / local,
            digest,
            size,
        )


def install_parakeet() -> None:
    for name in PARAKEET_FILES:
        target = MODELS / "parakeet" / name
        digest, size = expected(PARAKEET_REPO, name, target)
        download(f"{PARAKEET_BASE}/{name}", target, digest, size)


def install_parakeet_v2() -> None:
    for name in PARAKEET_FILES:
        target = MODELS / "parakeet-v2" / name
        digest, size = expected(PARAKEET_V2_REPO, name, target)
        download(f"{PARAKEET_V2_BASE}/{name}", target, digest, size)


def install_moonshine(folder: str) -> None:
    repo = MOONSHINE_REPOS[folder]
    for name in MOONSHINE_FILES:
        target = MODELS / "moonshine" / folder / name
        digest, size = expected(repo, name, target)
        download(f"https://huggingface.co/{repo}/resolve/main/{name}", target, digest, size)


def install_sensevoice() -> None:
    for name in SENSEVOICE_FILES:
        target = MODELS / "sensevoice" / name
        digest, size = expected(SENSEVOICE_REPO, name, target)
        download(f"{SENSEVOICE_BASE}/{name}", target, digest, size)


def install_whispercpp() -> None:
    import os
    import zipfile

    if os.name != "nt":
        raise SystemExit(
            "whisper.cpp ships as a Windows binary here; install whisper-cli on PATH "
            "and put ggml-base.bin in the whispercpp folder"
        )
    folder = MODELS / "whispercpp"
    archive = folder / "whisper-bin-x64.zip"
    download(WHISPERCPP_ZIP, archive, WHISPERCPP_ZIP_SHA, WHISPERCPP_ZIP_SIZE)
    with zipfile.ZipFile(archive) as handle:
        handle.extractall(folder / "bin", filter="data")
    archive.unlink()
    download(
        WHISPERCPP_MODEL,
        folder / "ggml-base.bin",
        WHISPERCPP_MODEL_SHA,
        WHISPERCPP_MODEL_SIZE,
    )


def install_whisperx() -> None:
    warm_whisper("base")
    for path, digest, size in repo_files(WHISPERX_ALIGN_REPO):
        if path not in WHISPERX_ALIGN_FILES:
            continue
        download(
            mirrored(f"https://huggingface.co/{WHISPERX_ALIGN_REPO}/resolve/main/{path}"),
            MODELS / "whisperx-align" / "en" / path,
            digest,
            size or None,
        )


def install_torch_whisper(name: str) -> None:
    repo = TORCH_WHISPER_REPOS[name]
    for path, digest, size in repo_files(repo):
        if path not in TORCH_WHISPER_FILES:
            continue
        download(
            mirrored(f"https://huggingface.co/{repo}/resolve/main/{path}"),
            MODELS / "torch-whisper" / name / path,
            digest,
            size or None,
        )


def pinned_file() -> Path:
    import sys

    candidates = []
    bundle = getattr(sys, "_MEIPASS", None)
    if bundle:
        candidates.append(Path(bundle) / "catalog" / "hashes.json")
    candidates.append(Path(__file__).resolve().parents[3] / "catalog" / "hashes.json")
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    return candidates[-1]


def pinned(name: str) -> list[tuple[str, int]]:
    """Every digest the catalogue pins for this file name."""
    try:
        table = json.loads(pinned_file().read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return []
    return [
        (pin["sha256"], int(pin["bytes"]))
        for pin in (table.get("files") or {}).get(name, [])
    ]


def known(name: str, digest: str | None, size: int | None) -> tuple[str | None, int | None]:
    """What to enforce: the published digest when one was given, and the
    catalogue's pin when this file has no published one, so a download is never
    accepted on the network's word alone when the build already knows better."""
    if digest is not None:
        return (digest, size)
    pins = pinned(name)
    return pins[0] if len(pins) == 1 else (None, size)


def repo_files(repo: str) -> list:
    url = f"{API}/{repo}/tree/main?recursive=true"
    with urllib.request.urlopen(url, timeout=30) as response:
        entries = json.load(response)
    files = []
    for entry in entries:
        if entry.get("type") != "file":
            continue
        lfs = entry.get("lfs") or {}
        digest = lfs.get("oid")
        if digest is not None and (
            len(digest) != 64
            or any(character not in "0123456789abcdef" for character in digest)
        ):
            digest = None
        files.append(
            (
                entry["path"],
                digest,
                int(lfs.get("size") or entry.get("size") or 0),
            )
        )
    return files


def mirrored(url: str) -> str:
    """Where a file is fetched from: the published source, or a local mirror.

    DICTATE_MODELS_SOURCE exists for the tests, which need a download they can stop
    and resume without gigabytes of weights; with it set the published digest is
    not checked, because the bytes are not the published ones.
    """
    base = os.environ.get("DICTATE_MODELS_SOURCE", "").strip().rstrip("/")
    return f"{base}/{url.rsplit('/', 1)[-1]}" if base else url


def warm_whisper(size: str) -> None:
    from faster_whisper import WhisperModel

    WhisperModel(size, device="cpu", compute_type="int8")
    print(f"whisper   {size} cached")
