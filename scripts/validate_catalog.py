#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CATALOG = ROOT / "catalog"

def load(name):
    with open(CATALOG / name, encoding="utf-8") as fh:
        return json.load(fh)

def main():
    errors = []
    models = load("models.json")
    hashes = load("hashes.json")
    artifacts = models.get("artifacts", [])
    ids = [a.get("id") for a in artifacts if a.get("id")]
    if len(ids) != len(set(ids)):
        errors.append("duplicate model ids in models.json")
    hash_manifests = set()
    files = hashes.get("files", {})
    for fname, entries in files.items():
        for entry in entries:
            if not entry.get("sha256"):
                errors.append(f"hash entry without sha256 for {fname}")
            if not entry.get("manifest"):
                errors.append(f"hash entry without manifest for {fname}")
            else:
                hash_manifests.add(entry["manifest"])
    missing = set()
    manifest_dir = CATALOG / "manifests"
    for m in hash_manifests:
        if not (manifest_dir / f"{m}.json").exists():
            missing.add(m)
    if missing:
        errors.append(f"hashes reference missing manifests: {sorted(missing)}")
    for a in artifacts:
        if a.get("status") == "verified" and not a.get("source"):
            errors.append(f"verified model {a.get('id')} has no source")
        if not a.get("languages"):
            errors.append(f"model {a.get('id')} has no languages")
        if a.get("rtf") is not None and not (0 < a["rtf"] < 10):
            errors.append(f"model {a.get('id')} has invalid rtf {a['rtf']}")
        if a.get("wer") is not None and not (0 <= a["wer"] <= 1.0):
            errors.append(f"model {a.get('id')} has invalid wer {a['wer']}")
    feats = load("features.json")
    for f in feats.get("features", []):
        proof = f.get("proof", "")
        if proof and not (ROOT / proof).exists():
            errors.append(f"feature proof missing: {f.get('name')} ({proof})")
    if errors:
        print("catalog validation failed:", file=sys.stderr)
        for e in errors:
            print(f" - {e}", file=sys.stderr)
        return 1
    print(f"catalog ok: {len(artifacts)} models, {len(files)} hashed files, {len(hash_manifests)} manifests")
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
