# SPDX-License-Identifier: AGPL-3.0-only

import hashlib
import json
import os
import sys
import time
import urllib.request
from pathlib import Path

from setup_data import *
import contextlib

def metadata(repo: str, path: str) -> tuple[str | None, int]:
    directory = path.rsplit("/", 1)[0] if "/" in path else ""
    url = f"{API}/{repo}/tree/main/{directory}" if directory else f"{API}/{repo}/tree/main"
    with urllib.request.urlopen(url, timeout=30) as response:
        entries = json.load(response)
    for entry in entries:
        if entry.get("type") != "file" or entry.get("path") != path:
            continue
        lfs = entry.get("lfs") or {}
        digest = lfs.get("oid")
        size = int(lfs.get("size") or entry.get("size") or 0)
        return (digest, size)
    raise LookupError(f"{repo} does not publish {path}")


def expected(repo: str, path: str, target: Path) -> tuple[str | None, int | None]:
    try:
        digest, size = metadata(repo, path)
    except Exception as error:
        print(f"warning   cannot read the published digest of {target.name}: {error}", file=sys.stderr)
        return (None, None)
    return (digest, size)


PROGRESS = MODELS / ".setup-progress.json"


def size_words(count: float) -> str:
    for unit in ("B", "KB", "MB", "GB"):
        if count < 1024 or unit == "GB":
            return f"{count:.1f} {unit}" if unit != "B" else f"{int(count)} B"
        count /= 1024
    return f"{count:.1f} GB"


def progress(target: Path, written: int, size: int | None, done: bool = False) -> None:
    """Show the bytes moving, and leave the same numbers where the window reads them."""
    share = f"{written * 100 / size:.0f}%" if size else size_words(written)
    total = f" of {size_words(size)}" if size else ""
    print(f"download  {target.name} {share}{total}", flush=True)
    with contextlib.suppress(OSError):
        PROGRESS.write_text(
            json.dumps(
                {
                    "file": target.name,
                    "written": written,
                    "total": size or 0,
                    "done": done,
                    "at": int(time.time()),
                }
            ),
            encoding="utf-8",
        )


def download(
    url: str,
    target: Path,
    sha256: str | None = None,
    size: int | None = None,
    headers: dict | None = None,
) -> None:
    if target.exists() and target.stat().st_size > 0:
        if size is None or target.stat().st_size == size:
            print(f"present   {target.name}")
            return
        print(f"repairing {target.name}, {target.stat().st_size} bytes is not the published {size}")
    target.parent.mkdir(parents=True, exist_ok=True)
    part = target.with_suffix(target.suffix + ".part")
    held = part.stat().st_size if part.exists() else 0
    if size is not None and held > size:
        part.unlink()
        held = 0
    if held and size is not None and held == size:
        print(f"checking  {target.name}, every byte is already here")
        verify(part, target, held, sha256, size)
        return
    print(f"download  {target.name}" + (f", resuming at {held} bytes" if held else ""))
    digest = hashlib.sha256()
    if held:
        with part.open("rb") as existing:
            for block in iter(lambda: existing.read(CHUNK), b""):
                digest.update(block)
    request_headers = dict(headers or {})
    if held:
        request_headers["Range"] = f"bytes={held}-"
    written = held
    try:
        request = urllib.request.Request(url, headers=request_headers)
        with urllib.request.urlopen(request, timeout=60) as response:
            resumed = held > 0 and getattr(response, "status", None) == 206
            if held and not resumed:
                written = 0
                digest = hashlib.sha256()
            last = 0.0
            with part.open("ab" if resumed else "wb") as sink:
                while True:
                    block = response.read(CHUNK)
                    if not block:
                        break
                    digest.update(block)
                    sink.write(block)
                    written += len(block)
                    now = time.monotonic()
                    if now - last >= 2.0 or (size is not None and written == size):
                        last = now
                        progress(target, written, size)
        if size is not None and written != size:
            print(f"kept      {written} bytes in {part.name}, run again to resume")
            raise SystemExit(
                f"{target.name} stopped at {written} bytes of the {size} published; "
                "nothing was installed, run again to pick up where it stopped"
            )
        verify(part, target, written, sha256, size)
        progress(target, written, size, done=True)
    except SystemExit:
        raise
    except BaseException:
        if written:
            print(f"kept      {written} bytes in {part.name}, run again to resume")
        raise


def verify(part: Path, target: Path, written: int, sha256: str | None, size: int | None) -> None:
    if sha256 is not None:
        digest = hashlib.sha256()
        with part.open("rb") as held:
            for block in iter(lambda: held.read(CHUNK), b""):
                digest.update(block)
        if digest.hexdigest() != sha256:
            part.unlink(missing_ok=True)
            raise SystemExit(
                f"{target.name} does not match the digest the server published; "
                "nothing was installed, run again"
            )
    if size is not None and written != size:
        raise SystemExit(
            f"{target.name} arrived with {written} bytes, the server published {size}; "
            "nothing was installed, run again"
        )
    part.replace(target)
