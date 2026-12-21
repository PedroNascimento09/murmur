# SPDX-License-Identifier: AGPL-3.0-only

from pathlib import Path

from setup_data import *
from setup_fetch import *

def install_stream(units) -> None:
    from_mirror = bool(os.environ.get("DICTATE_MODELS_SOURCE", "").strip())
    for unit in units:
        folder, base, files = STREAM_FILES[unit]
        for remote, local, digest, size in files:
            download(
                mirrored(f"{base}/{remote}"),
                MODELS / "stream" / folder / local,
                None if from_mirror else digest,
                None if from_mirror else size,
            )
        print(f"installed {unit} in {MODELS / 'stream' / folder}")


def install_sherpa_whisper() -> None:
    for remote, local, digest, size in SHERPA_WHISPER_FILES:
        download(
            f"https://huggingface.co/{SHERPA_WHISPER_REPO}/resolve/main/{remote}",
            MODELS / "stream" / "whisper-tiny" / local,
            digest,
            size,
        )


def install_pyannote() -> None:
    import os
    import urllib.error

    token = os.environ.get("HF_TOKEN", "").strip() or os.environ.get(
        "HUGGING_FACE_HUB_TOKEN", ""
    ).strip()
    if not token:
        raise SystemExit(
            "the pyannote weights are gated: accept the terms at "
            f"{PYANNOTE_TERMS} and save a read token in Settings, Licences"
        )
    folder = MODELS / "pyannote"
    auth = {"Authorization": f"Bearer {token}"}
    for repo, remote, local, digest, size in PYANNOTE_FILES:
        try:
            download(
                mirrored(f"https://huggingface.co/{repo}/resolve/main/{remote}"),
                folder / local,
                digest,
                size,
                auth,
            )
        except urllib.error.HTTPError as error:
            if error.code in (401, 403):
                raise SystemExit(
                    "Hugging Face refused this token: accept the terms at "
                    f"{PYANNOTE_TERMS} and use a read token with access to it"
                ) from error
            raise
    config = folder / "config.yaml"
    text = config.read_text(encoding="utf-8")
    text = text.replace(PYANNOTE_SEGMENTATION_REPO, str((folder / "segmentation").resolve()))
    text = text.replace(PYANNOTE_EMBEDDING_REPO, str((folder / "embedding").resolve()))
    config.write_text(text, encoding="utf-8")
    print(f"installed pyannote 3.1 in {folder}")


def install_voices(names=None) -> None:
    for name in DEFAULT_VOICES if names is None else names:
        url, path = VOICES[name]
        files = (
            (path, f"{name}.onnx", url),
            (path + ".json", f"{name}.onnx.json", url + ".json"),
        )
        for remote, local, source in files:
            target = MODELS / local
            digest, size = expected(VOICE_REPO, remote, target)
            download(source, target, digest, size)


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


def install_speakers() -> None:
    download(SPEAKER_URL, MODELS / SPEAKER_FILE)


PINNED = Path(__file__).resolve().parents[3] / "catalog" / "hashes.json"


def pinned(name: str) -> list[tuple[str, int]]:
    """Every digest the catalogue pins for this file name."""
    try:
        table = json.loads(PINNED.read_text(encoding="utf-8"))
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


OTHER_FORMATS = (".ot", ".h5", ".msgpack")


def install_kokoro() -> None:
    for name, digest, size in KOKORO_FILES:
        digest, size = known(name, digest, size)
        download(f"{KOKORO_BASE}/{name}", MODELS / name, digest, size)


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


def install_repo(repo: str, target: Path, skip: tuple = ()) -> None:
    for path, digest, size in repo_files(repo):
        if any(path.endswith(ending) for ending in skip):
            continue
        download(
            mirrored(f"https://huggingface.co/{repo}/resolve/main/{path}"),
            target / path,
            digest,
            size or None,
        )


def gated(name: str, terms: str, accept: bool) -> None:
    if accept:
        return
    raise SystemExit(
        f"the {name} weights may not be used commercially and are never shipped with Dictate. "
        f"Accepting does not make commercial use allowed, and the responsibility for the use is yours. "
        f"Read {terms} and run again with --accept-non-commercial."
    )


def install_qwen() -> None:
    for repo, folder in QWEN_REPOS:
        install_repo(repo, MODELS / folder)


def install_omnivoice(accept: bool) -> None:
    gated("OmniVoice", OMNIVOICE_TERMS, accept)
    install_repo(OMNIVOICE_REPO, MODELS / "omnivoice")


def install_moss() -> None:
    install_repo("OpenMOSS-Team/MOSS-TTS-Nano-100M", MODELS / "moss")


def install_supertonic() -> None:
    install_repo("Supertone/supertonic-3", MODELS / "supertonic")


PHONON_FILES = ("config.json", "default-voice.safetensors", "model.q8.gguf", "tokenizer.json")
PHONON_VOICES = (
    ("Zoey", "NbpkqMVS3CJeq2j8"),
    ("Easton", "LMDIYE0Oa377Qh6Z"),
    ("Hadley", "bXwrkHhURL1VFJdG"),
    ("Miles", "d9XCyhjo4JhkHF1d"),
    ("Maeve", "6PWnV0Nq4wu7RVBT"),
    ("Alfie", "X6NceqF285Gr04gb"),
    ("Bryony", "gfP44RlHwr2kEwk7"),
)
PHONON_REPO = "gradium/phonon-31m-en"
PHONON_VOICES_REPO = "gradium/phonon-voices"


def install_phonon() -> None:
    target = MODELS / "phonon"
    wanted = set(PHONON_FILES)
    for path, digest, size in repo_files(PHONON_REPO):
        if path in wanted:
            download(
                mirrored(f"https://huggingface.co/{PHONON_REPO}/resolve/main/{path}"),
                target / path,
                digest,
                size or None,
            )
    base = mirrored(f"https://huggingface.co/{PHONON_VOICES_REPO}/resolve/main")
    voice_files = ["voices.jsonl"] + [
        f"voices/{voice_id}.safetensors" for _, voice_id in PHONON_VOICES
    ]
    for relative in voice_files:
        digest, size = known(f"phonon/{relative}", None, None)
        download(f"{base}/{relative}", target / relative, digest, size or None)


def install_kitten() -> None:
    install_repo("KittenML/kitten-tts-2-mini", MODELS / "kitten")


def install_gpt_sovits() -> None:
    install_repo("lj1995/GPT-SoVITS", MODELS / "gpt-sovits")


def install_dots() -> None:
    install_repo("rednote-hilab/dots.tts-soar", MODELS / "dots")


def install_indextts(accept: bool) -> None:
    gated("IndexTTS-2", INDEXTTS_TERMS, accept)
    install_repo("IndexTeam/IndexTTS-2", MODELS / "indextts")
    missing = [name for name in INDEXTTS_FILES if not (MODELS / "indextts" / name).is_file()]
    if missing:
        raise SystemExit(
            f"the IndexTTS-2 download is incomplete: {', '.join(missing)} is missing"
        )


def install_ming() -> None:
    install_repo("inclusionAI/Ming-3.0-tts-0.5B", MODELS / "ming")


def install_confucius() -> None:
    install_repo("netease-youdao/Confucius4-TTS", MODELS / "confucius")
    missing = [
        name for name in CONFUCIUS_FILES if not (MODELS / "confucius" / name).is_file()
    ]
    if missing:
        raise SystemExit(
            f"the Confucius4-TTS download is incomplete: {', '.join(missing)} is missing"
        )


def install_moss_v15() -> None:
    install_repo("OpenMOSS-Team/MOSS-TTS-v1.5", MODELS / "moss-v15")


def install_dia() -> None:
    install_repo("nari-labs/Dia-1.6B-0626", MODELS / "dia")


def install_csm() -> None:
    try:
        from huggingface_hub import snapshot_download
    except Exception as error:
        raise SystemExit(
            "the CSM-1B weights are gated and need huggingface_hub to fetch them: "
            f"pip install huggingface_hub ({error})"
        ) from error
    try:
        snapshot_download(
            repo_id=CSM_REPO,
            local_dir=str(MODELS / "csm"),
            ignore_patterns=["ckpt.pt"],
        )
    except Exception as error:
        raise SystemExit(
            "the CSM-1B weights are gated: accept the card at "
            "https://huggingface.co/sesame/csm-1b and save a read token in "
            f"Settings, Licences ({error})"
        ) from error
    if not (MODELS / "csm" / "config.json").is_file():
        raise SystemExit("the CSM-1B download is incomplete: config.json is missing")


def install_melotts() -> None:
    for repo, code in MELOTTS_REPOS:
        install_repo(repo, MODELS / "melotts" / code)
    missing = [
        f"{code}/{name}"
        for _, code in MELOTTS_REPOS
        for name in ("config.json", "checkpoint.pth")
        if not (MODELS / "melotts" / code / name).is_file()
    ]
    if missing:
        raise SystemExit(
            f"the MeloTTS download is incomplete: {', '.join(missing)} is missing"
        )


def install_outetts(accept: bool) -> None:
    gated("OuteTTS 1.0", OUTETTS_TERMS, accept)
    install_repo(OUTETTS_REPO, MODELS / "outetts")


def install_zonos3() -> None:
    folder = MODELS / "zonos3"
    for name, digest, size in ZONOS3_FILES:
        digest, size = known(name, digest, size)
        download(f"{ZONOS3_BASE}/{name}", folder / name, digest, size)
    for language, name in ZONOS3_VOICES:
        for ending in (".wav", ".embedding.npy", ".codes.npy"):
            remote = f"{name}{ending}"
            digest, size = known(remote, None, None)
            download(
                f"{ZONOS3_BASE}/voices/{language}/{remote}",
                folder / "voices" / language / remote,
                digest,
                size,
            )


def install_voxcpm() -> None:
    install_repo(VOXCPM_REPO, MODELS / "voxcpm")


def install_fish(accept: bool) -> None:
    gated("Fish S2-Pro", FISH_TERMS, accept)
    install_repo(FISH_REPO, MODELS / "fish")


def install_nllb(accept: bool) -> None:
    gated("NLLB-200", NLLB_TERMS, accept)
    install_repo(NLLB_REPO, MODELS / "nllb-200")


def install_m2m100() -> None:
    install_repo(M2M100_REPO, MODELS / "m2m100-418m", skip=OTHER_FORMATS)


def install_opus_mul_en() -> None:
    install_repo(OPUS_MUL_EN_REPO, MODELS / "opus-mul-en", skip=OTHER_FORMATS)


def install_chatterbox() -> None:
    for name, digest, size in CHATTERBOX_FILES:
        digest, size = known(name, digest, size)
        download(
            f"{CHATTERBOX_BASE}/{name}?download=true",
            MODELS / "chatterbox" / name,
            digest,
            size,
        )


def mirrored(url: str) -> str:
    """Where a file is fetched from: the published source, or a local mirror.

    DICTATE_MODELS_SOURCE exists for the tests, which need a download they can stop
    and resume without gigabytes of weights; with it set the published digest is
    not checked, because the bytes are not the published ones.
    """
    base = os.environ.get("DICTATE_MODELS_SOURCE", "").strip().rstrip("/")
    return f"{base}/{url.rsplit('/', 1)[-1]}" if base else url


def install_xtts(accept: bool) -> None:
    if not accept:
        raise SystemExit(
            "the xtts weights are CPML: non commercial use only, and the output carries the "
            "same limit. Read https://coqui.ai/cpml and run again with --accept-non-commercial."
        )
    from_mirror = bool(os.environ.get("DICTATE_MODELS_SOURCE", "").strip())
    if from_mirror:
        print("the weights come from DICTATE_MODELS_SOURCE, so the published digests are not checked")
    for name, digest, size in XTTS_FILES:
        download(
            mirrored(f"{XTTS_BASE}/{name}"),
            MODELS / "xtts" / name,
            None if from_mirror else digest,
            None if from_mirror else size,
        )


def install_sherpa(units) -> None:
    import tarfile

    for unit in units:
        bundle, digest, size = SHERPA_BUNDLES[unit]
        target = MODELS / "sherpa" / bundle
        if any(target.glob("*.onnx")):
            print(f"present   {bundle}")
            continue
        archive = MODELS / "sherpa" / f"{bundle}.tar.bz2"
        download(f"{SHERPA_BASE}/{bundle}.tar.bz2", archive, digest, size)
        with tarfile.open(archive) as handle:
            handle.extractall(MODELS / "sherpa", filter="data")
        archive.unlink()
        print(f"unpacked  {bundle}")


def install_pack(source: str, target: str) -> None:
    from dictate_cascade import packs

    try:
        installed = packs.install(source, target)
    except packs.PackError as error:
        raise SystemExit(f"cannot install the {source}->{target} package: {error}") from error
    print(f"installed {source}->{target} in {installed}")


def warm_whisper(size: str) -> None:
    from faster_whisper import WhisperModel

    WhisperModel(size, device="cpu", compute_type="int8")
    print(f"whisper   {size} cached")


def warm_translation(source: str, target: str) -> None:
    from dictate_cascade import mt

    translator = mt.from_environment(source, target)
    if translator is None:
        raise SystemExit(f"no translation package installed for {source}->{target}")
    translator("Hello, this is a test.")
    print(f"cached    sentence model for {source}->{target}")


UNITS = (
    "parakeet",
    "parakeet-v2",
    "moonshine-base",
    "moonshine-tiny",
    "sensevoice",
    "whisper-torch-large-v3-turbo",
    "whisper-torch-large-v3",
    "whisperx",
    "whispercpp",
    "sherpa-whisper-tiny",
    "voice-pt",
    "voice-br",
    "voice-en",
    "voice-de",
    "voice-fr",
    "voice-es",
    "voice-it",
    "voice-nl",
    "voice-ru",
    "voice-pl",
    "voice-sv",
    "voice-cs",
    "voice-da",
    "voice-fi",
    "voice-el",
    "voice-ro",
    "voice-hu",
    "voice-tr",
    "voice-uk",
    "voice-ca",
    "voice-zonos3-en",
    "voice-zonos3-imogen",
    "voice-zonos3-rupert",
    "voice-zonos3-cillian",
    "voice-zonos3-jett",
    "voice-zonos3-sakura",
    "voice-zonos3-willow",
    "voice-zonos3-leonor",
    "voice-zonos3-thiago",
    "voice-kokoro-en",
    "voice-chatterbox-en",
    "voice-xtts-multi",
    "voice-qwen3-base",
    "voice-qwen3-vivian",
    "voice-qwen3-serena",
    "voice-qwen3-dylan",
    "voice-qwen3-eric",
    "voice-qwen3-ryan",
    "voice-qwen3-aiden",
    "voice-qwen3-ono-anna",
    "voice-qwen3-sohee",
    "voice-qwen3-uncle-fu",
    "voice-omnivoice",
    "voice-fish",
    "voice-moss-nano",
    "voice-supertonic-3",
    "voice-phonon-en",
    "voice-kitten-mini",
    "voice-gpt-sovits-clone",
    "voice-dots-clone",
    "voice-indextts-clone",
    "voice-ming-clone",
    "voice-confucius-clone",
    "voice-moss-v15",
    "voice-dia-en",
    "voice-csm-1b",
    "voice-melotts-multi",
    "voice-outetts-clone",
    "voice-voxcpm-clone",
    "voice-sherpa-pt",
    "voice-sherpa-en",
    "mt-nllb-200",
    "mt-m2m100-418m",
    "mt-opus-mul-en",
    "speakers",
    "pyannote-3.1",
    "whisper",
    "stream-en",
    "stream-paraformer",
    "stream-zh",
    "stream-zh-en",
)
