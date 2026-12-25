# SPDX-License-Identifier: AGPL-3.0-only
"""Builds a CycloneDX 1.5 JSON bill of materials from Cargo.lock and the
speech sidecar requirements. No network access and no third-party packages."""

import json
import re
import sys
from pathlib import Path

VERSION = "1.5"
CARGO_PACKAGE = re.compile(r'^name = "([^"]+)"\nversion = "([^"]+)"', re.MULTILINE)
PYPI_PACKAGE = re.compile(r"^([A-Za-z0-9_.-]+)==([A-Za-z0-9_.+!-]+)")


def cargo_components(lock: Path) -> list[dict]:
    text = lock.read_text(encoding="utf-8")
    components = []
    for name, version in CARGO_PACKAGE.findall(text):
        components.append(
            {
                "type": "library",
                "name": name,
                "version": version,
                "purl": f"pkg:cargo/{name}@{version}",
            }
        )
    return components


def python_components(requirements: Path) -> list[dict]:
    components = []
    for line in requirements.read_text(encoding="utf-8").splitlines():
        match = PYPI_PACKAGE.match(line.strip())
        if match:
            name, version = match.groups()
            components.append(
                {
                    "type": "library",
                    "name": name,
                    "version": version,
                    "purl": f"pkg:pypi/{name}@{version}",
                }
            )
    return components


def main() -> int:
    if len(sys.argv) != 4:
        print("usage: sbom.py <Cargo.lock> <requirements.txt> <out.json>")
        return 2
    lock, requirements, out = (Path(arg) for arg in sys.argv[1:])
    components = cargo_components(lock) + python_components(requirements)
    if not components:
        print("no packages found", file=sys.stderr)
        return 1
    document = {
        "bomFormat": "CycloneDX",
        "specVersion": VERSION,
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "name": "murmur",
            }
        },
        "components": sorted(components, key=lambda item: (item["purl"],)),
    }
    out.write_text(json.dumps(document, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {len(components)} components to {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
