# SPDX-License-Identifier: AGPL-3.0-only
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))


def download_models() -> int:
    import importlib.util

    scripts = ROOT / "scripts"
    script = scripts / "setup_models.py"
    if not script.is_file():
        raise SystemExit(f"the model setup script is missing: {script}")
    if str(scripts) not in sys.path:
        sys.path.insert(0, str(scripts))
    spec = importlib.util.spec_from_file_location("dictate_setup_models", script)
    if spec is None or spec.loader is None:
        raise SystemExit(f"cannot load the model setup script: {script}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    arguments = sys.argv[sys.argv.index("--download-models") + 1 :]
    return module.main(arguments)


def intelligence_admin() -> int:
    from dictate_cascade import admin

    return admin.main()


def main() -> int:
    if "--download-models" in sys.argv:
        return download_models()
    if "--intelligence" in sys.argv:
        return intelligence_admin()
    import serve

    return serve.main()


if __name__ == "__main__":
    raise SystemExit(main())
