from pathlib import Path

from PyInstaller.utils.hooks import collect_all

root = Path(SPECPATH)

scripts = root / "scripts"
datas = [
    (str(root / "glossary.txt"), "."),
    (str(scripts / "setup_models.py"), "scripts"),
    (str(scripts / "setup_data.py"), "scripts"),
    (str(scripts / "setup_fetch.py"), "scripts"),
    (str(scripts / "setup_install.py"), "scripts"),
    (str(root.parents[1] / "catalog" / "hashes.json"), "catalog"),
]
binaries = []
hiddenimports = [
    "serve",
    "dictate_cascade",
    "dictate_cascade.engine",
    "truststore",
    "numpy",
    "wave",
    "faster_whisper",
    "onnxruntime",
]

conversion_only = ("ctranslate2.converters", "ctranslate2.specs")

for package in (
    "sherpa_onnx",
    "faster_whisper",
    "onnxruntime",
    "ctranslate2",
    "tokenizers",
    "huggingface_hub",
):
    try:
        package_datas, package_binaries, package_hidden = collect_all(package)
    except Exception as error:
        print(f"collect_all skipped {package}: {error}")
        continue
    datas += package_datas
    binaries += package_binaries
    hiddenimports += [
        name for name in package_hidden if not name.startswith(conversion_only)
    ]

dropped = (
    "torch",
    "torchaudio",
    "torchvision",
    "tensorflow",
    "jax",
    "transformers",
    "PIL",
    "hf_xet",
    "scipy",
)


unused = ("sherpa-onnx-cxx-api.dll",)


def kept(entry: str) -> bool:
    path = Path(entry)
    if path.name.startswith("cudnn") or path.name in unused:
        return False
    if path.suffix in (".py", ".pyi", ".lib"):
        return path.suffix == ".py" and (
            "numpy" in path.parts or "scripts" in path.parts
        )
    if path.parent.name in ("converters", "specs", "models"):
        return False
    return not any(part in dropped for part in path.parts)


binaries = [entry for entry in binaries if kept(entry[0])]
datas = [entry for entry in datas if kept(entry[0])]

analysis = Analysis(
    ["dictate_engine.py"],
    pathex=[str(root), ],
    binaries=binaries,
    datas=datas,
    hiddenimports=hiddenimports,
    excludes=[
        "tkinter",
        "matplotlib",
        "pytest",
        "IPython",
        "torch",
        "torchaudio",
        "torchvision",
        "tensorflow",
        "jax",
        "transformers",
        "PIL",
        "hf_xet",
        "av",
        "pandas",
        "spacy",
        "thinc",
        "weasel",
        "pydantic",
        "pydantic_core",
        "cryptography",
        "rich",
        "pygments",
        "click",
        "jinja2",
        "safetensors",
        "google",
        "sqlite3",
    ],
    noarchive=False,
    module_collection_mode={"numpy": "py"},
    optimize=2,
)

for collected in (analysis.binaries, analysis.datas):
    collected[:] = [entry for entry in collected if kept(entry[0])]

pyz = PYZ(analysis.pure)

exe = EXE(
    pyz,
    analysis.scripts,
    [],
    exclude_binaries=True,
    name="dictate-engine",
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=False,
    noupx=True,
    console=True,
)

COLLECT(
    exe,
    analysis.binaries,
    analysis.datas,
    strip=False,
    upx=False,
    name="dictate-engine",
)
