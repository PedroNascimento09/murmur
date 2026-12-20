# SPDX-License-Identifier: AGPL-3.0-only
"""Rebuild `catalog/hashes.json` from the manifests that pin a file.

The pinned digests are the only upstream truth a build carries: a download is
accepted when it matches one of them, and `dictate models verify` removes a file
that does not. Run this after adding or versioning a model, and commit the
result beside the manifests it came from.

    python scripts/catalog_hashes.py [--check]
"""

import glob
import io
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFESTS = ROOT / "catalog" / "manifests"
TARGET = ROOT / "catalog" / "hashes.json"


def build() -> dict:
    files: dict[str, list[dict]] = {}
    for path in sorted(glob.glob(str(MANIFESTS / "*.json"))):
        entry = json.loads(io.open(path, encoding="utf-8").read())
        for item in entry.get("files") or []:
            name = item.get("name")
            digest = item.get("sha256")
            size = item.get("bytes")
            if not name or not digest or len(digest) != 64 or not size:
                continue
            pins = files.setdefault(name, [])
            pin = {
                "sha256": digest,
                "bytes": int(size),
                "manifest": entry.get("id"),
            }
            if pin not in pins:
                pins.append(pin)
    return {"version": 2, "files": dict(sorted(files.items()))}


def main(argv=None) -> int:
    arguments = sys.argv[1:] if argv is None else argv
    text = json.dumps(build(), indent=2, ensure_ascii=False) + "\n"
    if "--check" in arguments:
        current = TARGET.read_text(encoding="utf-8") if TARGET.exists() else ""
        if current != text:
            print("catalog/hashes.json is stale, run python scripts/catalog_hashes.py")
            return 1
        print("catalog/hashes.json matches the manifests")
        return 0
    TARGET.write_text(text, encoding="utf-8")
    table = json.loads(text)
    print(
        f"pinned {len(table['files'])} files, "
        f"{sum(len(pins) for pins in table['files'].values())} digests"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
