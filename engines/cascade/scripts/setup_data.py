# SPDX-License-Identifier: AGPL-3.0-only

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

from dictate_cascade.models import models_dir

MODELS = models_dir()
API = "https://huggingface.co/api/models"
CHUNK = 1024 * 1024
PARAKEET_REPO = "csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"
PARAKEET_V2_REPO = "csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8"
MOONSHINE_REPOS = {
    "base": "csukuangfj/sherpa-onnx-moonshine-base-en-int8",
    "tiny": "csukuangfj/sherpa-onnx-moonshine-tiny-en-int8",
}
SENSEVOICE_REPO = "csukuangfj/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-2024-07-17"
TORCH_WHISPER_REPOS = {
    "large-v3-turbo": "openai/whisper-large-v3-turbo",
    "large-v3": "openai/whisper-large-v3",
}
WHISPERCPP_ZIP = (
    "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip"
)
WHISPERCPP_ZIP_SHA = "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b"
WHISPERCPP_ZIP_SIZE = 9168428
WHISPERCPP_MODEL = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin"
WHISPERCPP_MODEL_SHA = "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe"
WHISPERCPP_MODEL_SIZE = 147951465
WHISPERX_ALIGN_REPO = "jonatasgrosman/wav2vec2-large-xlsr-53-english"
WHISPERX_ALIGN_FILES = (
    "config.json",
    "preprocessor_config.json",
    "model.safetensors",
    "vocab.json",
    "special_tokens_map.json",
)
PARAKEET_BASE = f"https://huggingface.co/{PARAKEET_REPO}/resolve/main"
PARAKEET_V2_BASE = f"https://huggingface.co/{PARAKEET_V2_REPO}/resolve/main"
MOONSHINE_FILES = (
    "preprocess.onnx",
    "encode.int8.onnx",
    "uncached_decode.int8.onnx",
    "cached_decode.int8.onnx",
    "tokens.txt",
)
SENSEVOICE_BASE = f"https://huggingface.co/{SENSEVOICE_REPO}/resolve/main"
SENSEVOICE_FILES = ("model.int8.onnx", "tokens.txt")
TORCH_WHISPER_FILES = (
    "config.json",
    "preprocessor_config.json",
    "tokenizer.json",
    "tokenizer_config.json",
    "vocab.json",
    "merges.txt",
    "normalizer.json",
    "added_tokens.json",
    "special_tokens_map.json",
    "generation_config.json",
    "model.safetensors",
)
PARAKEET_FILES = ("encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt")
SHERPA_WHISPER_REPO = "csukuangfj/sherpa-onnx-whisper-tiny"
SHERPA_WHISPER_FILES = (
    (
        "tiny-encoder.int8.onnx",
        "tiny-encoder.int8.onnx",
        "d24fb083ae3b1041fc24e97971d60e280c9342201fbb67b0ab428a8b4a51a434",
        12937772,
    ),
    (
        "tiny-decoder.int8.onnx",
        "tiny-decoder.int8.onnx",
        "d2fece8dd42771f1df975c6c0445770d0c292bf7547c2cae04a6c0cc57540925",
        89855401,
    ),
    (
        "tiny-tokens.txt",
        "tokens.txt",
        "b34b360dbb493e781e479794586d661700670d65564001f23024971d1f2fa126",
        816730,
    ),
)
