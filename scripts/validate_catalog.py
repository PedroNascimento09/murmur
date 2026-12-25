#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CATALOG = ROOT / "catalog"
MANIFEST_REQUIRED = {
    "manifest_version",
    "id",
    "name",
    "version",
    "task",
    "state",
    "evidence",
    "origin",
    "checksum",
    "files",
    "license",
    "languages",
    "runtime",
    "platforms",
    "resources",
}
UNBUILT_NOTES = ("not in this build yet", "cannot run", "no working windows build")


def load(path: Path):
    with open(path, encoding="utf-8") as fh:
        return json.load(fh)


def version_of(text: str) -> str | None:
    match = re.search(r'^version\s*=\s*"([^"]+)"', text, re.M)
    return match.group(1) if match else None


def main():
    errors = []
    cargo_version = version_of((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    citation = (ROOT / "CITATION.cff").read_text(encoding="utf-8")
    citation_version = None
    for line in citation.splitlines():
        if line.startswith("version:"):
            citation_version = line.split(":", 1)[1].strip()
    sidecar_version = version_of(
        (ROOT / "engines" / "cascade" / "pyproject.toml").read_text(encoding="utf-8")
    )
    if not cargo_version or cargo_version != citation_version or cargo_version != sidecar_version:
        errors.append(
            f"version mismatch: Cargo.toml {cargo_version!r}, CITATION.cff {citation_version!r}, "
            f"engines/cascade/pyproject.toml {sidecar_version!r}"
        )
    models = load(CATALOG / "models.json")
    hashes = load(CATALOG / "hashes.json")
    artifacts = models.get("artifacts", [])
    ids = [a.get("id") for a in artifacts if a.get("id")]
    if len(ids) != len(set(ids)):
        errors.append("duplicate model ids in models.json")

    files = hashes.get("files", {})
    hash_by_manifest = {}
    for fname, entries in files.items():
        for entry in entries:
            if not entry.get("sha256") or not re.fullmatch(r"[0-9a-f]{64}", entry.get("sha256", "")):
                errors.append(f"hash entry with invalid sha256 for {fname}")
            if not isinstance(entry.get("bytes"), int) or entry["bytes"] <= 0:
                errors.append(f"hash entry with invalid bytes for {fname}")
            manifest = entry.get("manifest")
            if not manifest:
                errors.append(f"hash entry without manifest for {fname}")
            else:
                hash_by_manifest.setdefault(manifest, {})[fname] = (
                    entry.get("sha256"),
                    entry.get("bytes"),
                )

    manifest_dir = CATALOG / "manifests"
    manifests = {}
    for path in sorted(manifest_dir.glob("*.json")):
        manifest = load(path)
        name = path.stem
        missing_keys = MANIFEST_REQUIRED - set(manifest)
        if missing_keys:
            errors.append(f"manifest {name} misses keys: {sorted(missing_keys)}")
            continue
        if manifest.get("id") != name:
            errors.append(f"manifest {name} has id {manifest.get('id')!r}")
        listed = {}
        for item in manifest.get("files", []):
            sha = item.get("sha256", "")
            if not re.fullmatch(r"[0-9a-f]{64}", sha):
                errors.append(f"manifest {name} file {item.get('name')} has invalid sha256")
            if not isinstance(item.get("bytes"), int) or item["bytes"] <= 0:
                errors.append(f"manifest {name} file {item.get('name')} has invalid bytes")
            listed[item.get("name")] = (sha, item.get("bytes"))
        if not listed:
            errors.append(f"manifest {name} lists no files")
        expected = hash_by_manifest.get(name)
        if expected is None:
            errors.append(f"manifest {name} is not referenced by hashes.json")
        elif expected != listed:
            errors.append(f"manifest {name} files do not match hashes.json")
        languages = manifest.get("languages", {})
        declared = languages.get("declared", [])
        validated = languages.get("validated", [])
        if not declared:
            errors.append(f"manifest {name} declares no languages")
        if not set(validated).issubset(set(declared)):
            errors.append(f"manifest {name} validates languages it does not declare")
        checksum = manifest.get("checksum", "")
        if not isinstance(checksum, str) or not checksum.startswith("sha256:"):
            errors.append(f"manifest {name} has an invalid checksum")
        manifests[name] = manifest

    missing = set(hash_by_manifest) - set(manifests)
    if missing:
        errors.append(f"hashes reference missing manifests: {sorted(missing)}")

    for artifact in artifacts:
        model_id = artifact.get("id")
        status = artifact.get("status")
        if status not in ("verified", "documented"):
            errors.append(f"model {model_id} has unknown status {status!r}")
        if status == "verified":
            manifest = manifests.get(model_id)
            if manifest is None:
                errors.append(f"verified model {model_id} has no manifest")
            else:
                if manifest.get("state") != "compatible" or manifest.get("evidence") != "validated":
                    errors.append(f"verified model {model_id} has an unverified manifest")
                declared = set(manifest.get("languages", {}).get("declared", []))
                listed = set(artifact.get("languages", []))
                if declared != listed:
                    errors.append(
                        f"model {model_id} languages differ from its manifest: {sorted(listed)} vs {sorted(declared)}"
                    )
        note = artifact.get("note", "").lower()
        if status == "verified" and any(phrase in note for phrase in UNBUILT_NOTES):
            errors.append(f"model {model_id} is marked verified but its note says it cannot run here")
        if not artifact.get("languages"):
            errors.append(f"model {model_id} has no languages")
        if artifact.get("rtf") is not None and not (0 < artifact["rtf"] < 10):
            errors.append(f"model {model_id} has invalid rtf {artifact['rtf']}")
        if artifact.get("wer") is not None and not (0 <= artifact["wer"] <= 1.0):
            errors.append(f"model {model_id} has invalid wer {artifact['wer']}")

    feats = load(CATALOG / "features.json")
    for feature in feats.get("features", []):
        proof = feature.get("proof", "")
        if proof and not (ROOT / proof).exists():
            errors.append(f"feature proof missing: {feature.get('name')} ({proof})")

    if errors:
        print("catalog validation failed:", file=sys.stderr)
        for error in errors:
            print(f" - {error}", file=sys.stderr)
        return 1
    verified = sum(1 for artifact in artifacts if artifact.get("status") == "verified")
    print(
        f"catalog ok: {len(artifacts)} models ({verified} verified), "
        f"{len(files)} hashed files, {len(manifests)} manifests"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
