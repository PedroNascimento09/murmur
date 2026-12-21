# SPDX-License-Identifier: AGPL-3.0-only
import importlib.util
import json
import os
import re
from dataclasses import replace
from pathlib import Path

from .corrections import CLEAN_MODES
from .intelligence import Intelligence, config_path, settings_from_config
from .models import models_dir
from .streaming import StreamingSession
from .vad import announce, energy_trim, gate_from_environment

SAMPLE_RATE = 16_000
MIN_SEGMENT_SECONDS = 2.5
MODEL_DIR = models_dir()
REQUIRED_MODULES = ("numpy", "sherpa_onnx")
DEFAULT_THREADS = 4
STT_BACKENDS = (
    "parakeet",
    "parakeet-v2",
    "moonshine",
    "sensevoice",
    "torch-whisper",
    "whisperx",
    "whispercpp",
    "sherpa-whisper",
    "whisper",
)
STT_DEVICES = {
    "parakeet": ("cuda", "directml"),
    "parakeet-v2": ("cuda", "directml"),
    "torch-whisper": ("cuda",),
    "whisperx": ("cuda",),
    "whisper": ("cuda",),
}
INFERENCE_BACKENDS = ("cpu", "cuda", "directml", "vulkan")
WHISPER_SIZES = (
    "tiny",
    "base",
    "small",
    "medium",
    "large-v2",
    "large-v3",
    "large-v3-turbo",
    "distil-large-v3",
)
PARAKEET_DIR = MODEL_DIR / "parakeet"
PARAKEET_V2_DIR = MODEL_DIR / "parakeet-v2"
MOONSHINE_DIR = MODEL_DIR / "moonshine"
MOONSHINE_FILES = (
    "preprocess.onnx",
    "encode.int8.onnx",
    "uncached_decode.int8.onnx",
    "cached_decode.int8.onnx",
    "tokens.txt",
)
SENSEVOICE_DIR = MODEL_DIR / "sensevoice"
SENSEVOICE_FILES = ("model.int8.onnx", "tokens.txt")
TORCH_WHISPER_DIR = MODEL_DIR / "torch-whisper"
TORCH_WHISPER_FILES = (
    "config.json",
    "preprocessor_config.json",
    "tokenizer.json",
    "model.safetensors",
)
WHISPERCPP_DIR = MODEL_DIR / "whispercpp"
SHERPA_WHISPER_DIR = MODEL_DIR / "stream" / "whisper-tiny"
SHERPA_WHISPER_FILES = (
    "tiny-encoder.int8.onnx",
    "tiny-decoder.int8.onnx",
    "tokens.txt",
)
WHISPERX_ALIGN_DIR = MODEL_DIR / "whisperx-align"
WHISPERX_ALIGN_FILES = (
    "config.json",
    "preprocessor_config.json",
    "model.safetensors",
    "vocab.json",
    "special_tokens_map.json",
)
PARAKEET_FILES = ("encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt")
GLOSSARY_FILE = Path(__file__).resolve().parent.parent / "glossary.txt"
UNLOAD_DEFAULT_MINUTES = 30
UNLOAD_LIMIT_MINUTES = 1_440
UNITS = ("recognition",)


class EngineUnavailable(RuntimeError):
    pass


def available() -> bool:
    return all(importlib.util.find_spec(name) is not None for name in REQUIRED_MODULES)


def configured_unload() -> int:
    minutes = None
    try:
        payload = json.loads(config_path().read_text(encoding="utf-8"))
        minutes = payload.get("unload") if isinstance(payload, dict) else None
    except (OSError, ValueError):
        minutes = None
    if isinstance(minutes, bool) or not isinstance(minutes, int):
        from_environment = os.environ.get("DICTATE_UNLOAD_MINUTES")
        try:
            minutes = int(from_environment) if from_environment else UNLOAD_DEFAULT_MINUTES
        except ValueError:
            minutes = UNLOAD_DEFAULT_MINUTES
    return max(0, min(minutes, UNLOAD_LIMIT_MINUTES))


def policy_table() -> tuple[int, dict[str, int], bool]:
    policies: dict[str, int] = {}
    manage = True
    try:
        payload = json.loads(config_path().read_text(encoding="utf-8"))
    except (OSError, ValueError):
        payload = {}
    if isinstance(payload, dict):
        stored = payload.get("policies")
        if isinstance(stored, dict):
            for unit, minutes in stored.items():
                if (
                    unit in UNITS
                    and isinstance(minutes, int)
                    and not isinstance(minutes, bool)
                ):
                    policies[unit] = max(0, min(minutes, UNLOAD_LIMIT_MINUTES))
        if isinstance(payload.get("manage_memory"), bool):
            manage = payload["manage_memory"]
    return configured_unload(), policies, manage


def pcm16_to_float(pcm16: bytes):
    import numpy as np

    usable = len(pcm16) - (len(pcm16) % 2)
    if usable == 0:
        return np.zeros(0, dtype="float32")
    samples = np.frombuffer(pcm16, dtype="<i2", count=usable // 2)
    return samples.astype("float32") / 32_768.0


def float_to_pcm16(samples) -> bytes:
    import numpy as np

    clipped = np.clip(np.asarray(samples, dtype="float32"), -1.0, 1.0)
    return (clipped * 32_767).astype("<i2").tobytes()


def wav_bytes(samples) -> bytes:
    import io
    import wave

    buffer = io.BytesIO()
    with wave.open(buffer, "wb") as handle:
        handle.setnchannels(1)
        handle.setsampwidth(2)
        handle.setframerate(SAMPLE_RATE)
        handle.writeframes(float_to_pcm16(samples))
    return buffer.getvalue()


def rms(samples) -> float:
    if len(samples) == 0:
        return 0.0
    import numpy as np

    values = np.asarray(samples, dtype="float32")
    return float(np.sqrt(np.mean(values * values)))


def trim_silence(samples):
    return energy_trim(samples)


def load_glossary(path: Path) -> dict[str, str]:
    if not path.exists():
        return {}
    pairs = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        clean = line.strip()
        if not clean or clean.startswith("#") or "=" not in clean:
            continue
        wrong, _, right = clean.partition("=")
        if wrong.strip() and right.strip():
            pairs[wrong.strip()] = right.strip()
    return pairs


def apply_glossary(text: str, glossary: dict[str, str]) -> str:
    for wrong, right in glossary.items():
        text = re.sub(rf"\b{re.escape(wrong)}\b", right, text, flags=re.IGNORECASE)
    return text


def language_code(value) -> str | None:
    """Normalises a requested language. Auto and unknown values return None,
    so recognisers that support it detect the language from the audio."""
    text = str(value or "").strip().lower().replace("_", "-")
    base = text.split("-")[0]
    if base in ("", "auto", "any", "und", "multi"):
        return None
    if len(base) == 2 and base.isalpha():
        return base
    return None


def resample(samples, from_rate: int, to_rate: int):
    import numpy as np

    values = np.asarray(samples, dtype="float32")
    if from_rate == to_rate or values.size == 0:
        return values
    count = max(int(round(values.size * to_rate / from_rate)), 1)
    positions = np.linspace(0, values.size - 1, count)
    return np.interp(positions, np.arange(values.size), values).astype("float32")


from .lifecycle import LifecycleMixin
from .streaming_methods import StreamingMixin
from .transcribe import TranscribeMixin
from .warmup import WarmupMixin


class CascadeEngine(WarmupMixin, LifecycleMixin, StreamingMixin, TranscribeMixin):
    id = "cascade"
    stream_mode = "reprocess"
    sample_rate = SAMPLE_RATE

    def __init__(self, source: str = "pt"):
        self.source = source
        self.min_segment = float(os.environ.get("DICTATE_CASCADE_SEGMENT", MIN_SEGMENT_SECONDS))
        self.model_name = os.environ.get("DICTATE_CASCADE_MODEL", "base")
        self.stt = os.environ.get("DICTATE_CASCADE_STT", "parakeet").lower()
        if self.stt not in STT_BACKENDS:
            raise ValueError(f"unknown recogniser {self.stt}, expected {STT_BACKENDS}")
        if self.stt == "whisper" and self.model_name not in WHISPER_SIZES:
            raise ValueError(
                f"unknown whisper model {self.model_name}, expected {WHISPER_SIZES}"
            )
        self.device_requested = os.environ.get("DICTATE_CASCADE_DEVICE", "cpu").strip().lower()
        if self.device_requested not in INFERENCE_BACKENDS:
            raise ValueError(
                f"unknown inference backend {self.device_requested}, expected {INFERENCE_BACKENDS}"
            )
        self.device = "cpu"
        self.device_note = ""
        threads = os.environ.get("DICTATE_CASCADE_THREADS")
        self.threads = int(threads) if threads else DEFAULT_THREADS
        self.clean_mode = os.environ.get("DICTATE_CASCADE_CLEAN", "light").lower()
        self.trim = os.environ.get("DICTATE_CASCADE_TRIM", "1") != "0"
        self.vad_mode = os.environ.get("DICTATE_CASCADE_VAD", "silero").strip().lower()
        self.vad_note = ""
        self._gate = None
        if self.clean_mode not in CLEAN_MODES:
            raise ValueError(
                f"unknown cleanup mode {self.clean_mode}, expected {CLEAN_MODES}"
            )
        self.last_original = ""
        self.last_engine = ""
        self.last_timings: dict[str, float] = {}
        self.touched: dict[str, float] = {}
        self.intelligence = Intelligence(settings_from_config(self.clean_mode), source)
        self.glossary = load_glossary(GLOSSARY_FILE)
        self._buffer = bytearray()
        self._ready = available()
        self._stt = None
        self._aligner = None
        self._stream: StreamingSession | None = None
        self._silent_seconds = 0.0

    def transcribe(self, pcm16: bytes, language: str | None = None) -> str:
        return self.transcribe_timed(pcm16, language)[0]

    def transcribe_timed(
        self, pcm16: bytes, language: str | None = None
    ) -> tuple[str, list[dict]]:
        if not self._ready:
            raise EngineUnavailable(
                "install the cascade requirements: pip install -r engines/cascade/requirements.txt"
            )
        samples = pcm16_to_float(pcm16)
        if len(samples) == 0:
            return "", []
        if language is None:
            return self._transcribe_timed(samples)
        return self._transcribe_timed(samples, language)

    def _cleanup_language(self, language: str | None, text: str) -> str:
        code = language_code(self.source if language is None else language)
        if code:
            return code
        # Do not guess a language for cleanup: a mixed sentence can contain a
        # word that is a filler in another language, such as "um" in English
        # and an article in Portuguese. "und" keeps every word and lets the
        # route clean with the languages it detected.
        return "und"

    def clean_text(
        self, text: str, mode: str | None = None, language: str | None = None
    ) -> str:
        spoken = text.strip()
        if not spoken:
            return ""
        settings = settings_from_config(self.clean_mode, "cleanup")
        if mode in CLEAN_MODES:
            settings = replace(settings, clean=mode)
        edit = Intelligence(settings, self._cleanup_language(language, spoken)).edit(spoken)
        self.last_original = edit.original
        self.last_engine = edit.engine
        return edit.text

    def _voice_gate(self):
        if self._gate is None:
            wanted = self.vad_mode if self.trim else "off"
            self._gate, self.vad_note = gate_from_environment(wanted)
            announce(self._gate, self.vad_note)
        return self._gate
