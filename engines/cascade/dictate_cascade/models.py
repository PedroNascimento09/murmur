# SPDX-License-Identifier: AGPL-3.0-only
import os
import sys
from pathlib import Path


def frozen() -> bool:
    return bool(getattr(sys, "frozen", False))


def data_root() -> Path:
    override = os.environ.get("DICTATE_DATA_DIR")
    if override:
        return Path(override)
    if sys.platform == "win32":
        base = os.environ.get("APPDATA") or Path.home() / "AppData" / "Roaming"
    elif sys.platform == "darwin":
        base = Path.home() / "Library" / "Application Support"
    else:
        base = os.environ.get("XDG_DATA_HOME") or Path.home() / ".local" / "share"
    return Path(base) / "dictate"


def models_dir() -> Path:
    override = os.environ.get("DICTATE_MODELS_DIR")
    if override:
        return Path(override)
    if frozen():
        return data_root() / "models"
    return Path(__file__).resolve().parent.parent / "models"
