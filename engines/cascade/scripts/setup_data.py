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
VOICE_REPO = "rhasspy/piper-voices"
VOICES = {
    "pt_BR-faber-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/pt/pt_BR/faber/medium/pt_BR-faber-medium.onnx",
        "pt/pt_BR/faber/medium/pt_BR-faber-medium.onnx",
    ),
    "en_US-lessac-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/en/en_US/lessac/medium/en_US-lessac-medium.onnx",
        "en/en_US/lessac/medium/en_US-lessac-medium.onnx",
    ),
    "pt_PT-tugão-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/pt/pt_PT/tug%C3%A3o/medium/pt_PT-tug%C3%A3o-medium.onnx",
        "pt/pt_PT/tugão/medium/pt_PT-tugão-medium.onnx",
    ),
    "de_DE-thorsten-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/de/de_DE/thorsten/medium/de_DE-thorsten-medium.onnx",
        "de/de_DE/thorsten/medium/de_DE-thorsten-medium.onnx",
    ),
    "fr_FR-siwis-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/fr/fr_FR/siwis/medium/fr_FR-siwis-medium.onnx",
        "fr/fr_FR/siwis/medium/fr_FR-siwis-medium.onnx",
    ),
    "es_ES-davefx-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/es/es_ES/davefx/medium/es_ES-davefx-medium.onnx",
        "es/es_ES/davefx/medium/es_ES-davefx-medium.onnx",
    ),
    "it_IT-paola-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/it/it_IT/paola/medium/it_IT-paola-medium.onnx",
        "it/it_IT/paola/medium/it_IT-paola-medium.onnx",
    ),
    "nl_NL-mls-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/nl/nl_NL/mls/medium/nl_NL-mls-medium.onnx",
        "nl/nl_NL/mls/medium/nl_NL-mls-medium.onnx",
    ),
    "ru_RU-irina-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/ru/ru_RU/irina/medium/ru_RU-irina-medium.onnx",
        "ru/ru_RU/irina/medium/ru_RU-irina-medium.onnx",
    ),
    "pl_PL-gosia-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/pl/pl_PL/gosia/medium/pl_PL-gosia-medium.onnx",
        "pl/pl_PL/gosia/medium/pl_PL-gosia-medium.onnx",
    ),
    "sv_SE-lisa-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/sv/sv_SE/lisa/medium/sv_SE-lisa-medium.onnx",
        "sv/sv_SE/lisa/medium/sv_SE-lisa-medium.onnx",
    ),
    "cs_CZ-jirka-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/cs/cs_CZ/jirka/medium/cs_CZ-jirka-medium.onnx",
        "cs/cs_CZ/jirka/medium/cs_CZ-jirka-medium.onnx",
    ),
    "da_DK-talesyntese-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/da/da_DK/talesyntese/medium/da_DK-talesyntese-medium.onnx",
        "da/da_DK/talesyntese/medium/da_DK-talesyntese-medium.onnx",
    ),
    "fi_FI-harri-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/fi/fi_FI/harri/medium/fi_FI-harri-medium.onnx",
        "fi/fi_FI/harri/medium/fi_FI-harri-medium.onnx",
    ),
    "el_GR-joy-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/el/el_GR/joy/medium/el_GR-joy-medium.onnx",
        "el/el_GR/joy/medium/el_GR-joy-medium.onnx",
    ),
    "ro_RO-mihai-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/ro/ro_RO/mihai/medium/ro_RO-mihai-medium.onnx",
        "ro/ro_RO/mihai/medium/ro_RO-mihai-medium.onnx",
    ),
    "hu_HU-anna-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/hu/hu_HU/anna/medium/hu_HU-anna-medium.onnx",
        "hu/hu_HU/anna/medium/hu_HU-anna-medium.onnx",
    ),
    "tr_TR-dfki-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/tr/tr_TR/dfki/medium/tr_TR-dfki-medium.onnx",
        "tr/tr_TR/dfki/medium/tr_TR-dfki-medium.onnx",
    ),
    "uk_UA-tetiana-high": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/uk/uk_UA/tetiana/high/uk_UA-tetiana-high.onnx",
        "uk/uk_UA/tetiana/high/uk_UA-tetiana-high.onnx",
    ),
    "ca_ES-upc_ona-medium": (
        "https://huggingface.co/rhasspy/piper-voices/resolve/main/ca/ca_ES/upc_ona/medium/ca_ES-upc_ona-medium.onnx",
        "ca/ca_ES/upc_ona/medium/ca_ES-upc_ona-medium.onnx",
    ),
}

DEFAULT_VOICES = ("pt_PT-tugão-medium", "en_US-lessac-medium")
OPTIONAL_VOICES = {"pt_br": ("pt_BR-faber-medium",)}
PAIR_UNITS = (
    ("mt-pt-en", "pt", "en"),
    ("mt-en-pt", "en", "pt"),
    ("mt-pt-es", "pt", "es"),
    ("mt-es-pt", "es", "pt"),
    ("mt-pt-fr", "pt", "fr"),
    ("mt-fr-pt", "fr", "pt"),
    ("mt-pt-it", "pt", "it"),
    ("mt-pt-nl", "pt", "nl"),
    ("mt-pt-ru", "pt", "ru"),
    ("mt-en-es", "en", "es"),
    ("mt-en-fr", "en", "fr"),
    ("mt-en-it", "en", "it"),
    ("mt-de-en", "de", "en"),
    ("mt-fr-de", "fr", "de"),
    ("mt-es-en", "es", "en"),
    ("mt-en-pl", "en", "pl"),
    ("mt-en-sv", "en", "sv"),
    ("mt-en-cs", "en", "cs"),
    ("mt-en-da", "en", "da"),
    ("mt-en-fi", "en", "fi"),
    ("mt-en-el", "en", "el"),
    ("mt-en-ro", "en", "ro"),
    ("mt-en-hu", "en", "hu"),
    ("mt-en-tr", "en", "tr"),
    ("mt-en-uk", "en", "uk"),
    ("mt-en-ca", "en", "ca"),
    ("mt-pl-en", "pl", "en"),
    ("mt-sv-en", "sv", "en"),
    ("mt-cs-en", "cs", "en"),
    ("mt-da-en", "da", "en"),
    ("mt-fi-en", "fi", "en"),
    ("mt-el-en", "el", "en"),
    ("mt-ro-en", "ro", "en"),
    ("mt-hu-en", "hu", "en"),
    ("mt-tr-en", "tr", "en"),
    ("mt-uk-en", "uk", "en"),
    ("mt-ca-en", "ca", "en"),
    ("mt-it-en", "it", "en"),
    ("mt-nl-en", "nl", "en"),
    ("mt-ru-en", "ru", "en"),
)

DIRECTIONS = (
    ("pt", "en"),
    ("en", "pt"),
    ("pt", "es"),
    ("es", "pt"),
    ("pt", "fr"),
    ("fr", "pt"),
    ("pt", "it"),
    ("pt", "nl"),
    ("pt", "ru"),
    ("en", "es"),
    ("en", "fr"),
    ("en", "it"),
    ("de", "en"),
    ("fr", "de"),
    ("es", "en"),
    ("en", "pl"),
    ("en", "sv"),
    ("en", "cs"),
    ("en", "da"),
    ("en", "fi"),
    ("en", "el"),
    ("en", "ro"),
    ("en", "hu"),
    ("en", "tr"),
    ("en", "uk"),
    ("en", "ca"),
    ("pl", "en"),
    ("sv", "en"),
    ("cs", "en"),
    ("da", "en"),
    ("fi", "en"),
    ("el", "en"),
    ("ro", "en"),
    ("hu", "en"),
    ("tr", "en"),
    ("uk", "en"),
    ("ca", "en"),
    ("it", "en"),
    ("nl", "en"),
    ("ru", "en"),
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
SPEAKER_FILE = "3dspeaker_speech_campplus_sv_en_voxceleb_16k.onnx"
SPEAKER_URL = (
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/"
    "speaker-recongition-models/" + SPEAKER_FILE
)
PYANNOTE_REPO = "pyannote/speaker-diarization-3.1"
PYANNOTE_SEGMENTATION_REPO = "pyannote/segmentation-3.0"
PYANNOTE_EMBEDDING_REPO = "pyannote/wespeaker-voxceleb-resnet34-LM"
PYANNOTE_TERMS = f"https://huggingface.co/{PYANNOTE_REPO}"
PYANNOTE_FILES = (
    (PYANNOTE_REPO, "config.yaml", "config.yaml", None, 469),
    (PYANNOTE_SEGMENTATION_REPO, "config.yaml", "segmentation/config.yaml", None, 399),
    (
        PYANNOTE_SEGMENTATION_REPO,
        "pytorch_model.bin",
        "segmentation/pytorch_model.bin",
        "da85c29829d4002daedd676e012936488234d9255e65e86dfab9bec6b1729298",
        5905440,
    ),
    (PYANNOTE_EMBEDDING_REPO, "config.yaml", "embedding/config.yaml", None, 221),
    (
        PYANNOTE_EMBEDDING_REPO,
        "pytorch_model.bin",
        "embedding/pytorch_model.bin",
        "366edf44f4c80889a3eb7a9d7bdf02c4aede3127f7dd15e274dcdb826b143c56",
        26645418,
    ),
)
SHERPA_BASE = "https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models"
SHERPA_BUNDLES = {
    "voice-sherpa-pt": (
        "vits-piper-pt_PT-tugao-medium-int8",
        "8f4c5e4a5994d0d1a2c10fb3035631add0460ea5c776f5ea40d3d6051140dbc3",
        21253211,
    ),
    "voice-sherpa-en": (
        "vits-piper-en_US-amy-low-int8",
        "93070ac9fadf512e56c46bdd0c5d2ce96b424fdc4e683d560167410bd2c4df7d",
        21099246,
    ),
}
KOKORO_BASE = "https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0"
KOKORO_FILES = (
    ("kokoro-v1.0.onnx", "7d5df8ecf7d4b1878015a32686053fd0eebe2bc377234608764cc0ef3636a6c5", 325532387),
    ("voices-v1.0.bin", "bca610b8308e8d99f32e6fe4197e7ec01679264efed0cac9140fe9c29f1fbf7d", 28214398),
)
XTTS_REPO = "coqui/XTTS-v2"
XTTS_BASE = f"https://huggingface.co/{XTTS_REPO}/resolve/main"
XTTS_FILES = (
    ("config.json", "ef262b1454dd2a77e1461b0b2cd53e19b8a7624cc131b837d36df67356bc75e8", 4368),
    ("hash.md5", "ef2e25fc4639bb81c6c5048740c1ee8268606a160548abaa2e2fe03b12278c54", 32),
    (
        "vocab.json",
        "928260878a59da8a72a2a5b7687fea29d5106137669d90945430fe17e415304a",
        361219,
    ),
    (
        "dvae.pth",
        "b29bc227d410d4991e0a8c09b858f77415013eeb9fba9650258e96095557d97a",
        210514388,
    ),
    (
        "mel_stats.pth",
        "1f69422a8a8f344c4fca2f0c6b8d41d2151d6615b7321e48e6bb15ae949b119c",
        1067,
    ),
    (
        "speakers_xtts.pth",
        "f0f6137c19a4eab0cbbe4c99b5babacf68b1746e50da90807708c10e645b943b",
        7754818,
    ),
    (
        "model.pth",
        "c7ea20001c6a0a841c77e252d8409f6a74fb423e79b3206a0771ba5989776187",
        1867929118,
    ),
)
CHATTERBOX_REPO = "ResembleAI/chatterbox"
CHATTERBOX_BASE = f"https://huggingface.co/{CHATTERBOX_REPO}/resolve/main"
CHATTERBOX_FILES = (
    ("conds.pt", "6552d70568833628ba019c6b03459e77fe71ca197d5c560cef9411bee9d87f4e", 107374),
    (
        "t3_cfg.safetensors",
        "914cb1696f47527fe8852ca8f1fe1fa63cb34f76f9c715e84e067b744dd0da81",
        2129653744,
    ),
    (
        "s3gen.safetensors",
        "2b78103c654207393955e4900aac14a12de8ef25f4b09424f1ef91941f161d4e",
        1056484620,
    ),
    ("ve.safetensors", "f0921cab452fa278bc25cd23ffd59d36f816d7dc5181dd1bef9751a7fb61f63c", 5695784),
    (
        "tokenizer.json",
        "d71e3a44eabb1784df9a68e9f95b251ecbf1a7af6a9f50835856b2ca9d8c14a5",
        25470,
    ),
)


QWEN_REPOS = (
    ("Qwen/Qwen3-TTS-12Hz-0.6B-Base", "qwen3/base"),
    ("Qwen/Qwen3-TTS-12Hz-0.6B-CustomVoice", "qwen3/custom"),
)
OMNIVOICE_REPO = "k2-fsa/OmniVoice"
OMNIVOICE_TERMS = "https://huggingface.co/k2-fsa/OmniVoice"
NLLB_REPO = "facebook/nllb-200-distilled-600M"
NLLB_TERMS = "https://huggingface.co/facebook/nllb-200-distilled-600M"
M2M100_REPO = "facebook/m2m100_418M"
OPUS_MUL_EN_REPO = "Helsinki-NLP/opus-mt-mul-en"
FISH_REPO = "fishaudio/s2-pro"
FISH_TERMS = "https://huggingface.co/fishaudio/s2-pro"
INDEXTTS_TERMS = "https://huggingface.co/IndexTeam/IndexTTS-2/blob/main/LICENSE.txt"
CSM_REPO = "sesame/csm-1b"
MELOTTS_REPOS = (
    ("myshell-ai/MeloTTS-English", "en"),
    ("myshell-ai/MeloTTS-Spanish", "es"),
    ("myshell-ai/MeloTTS-French", "fr"),
    ("myshell-ai/MeloTTS-Chinese", "zh"),
    ("myshell-ai/MeloTTS-Japanese", "ja"),
    ("myshell-ai/MeloTTS-Korean", "ko"),
)
OUTETTS_REPO = "OuteAI/Llama-OuteTTS-1.0-1B"
OUTETTS_TERMS = "https://huggingface.co/OuteAI/Llama-OuteTTS-1.0-1B"
ZONOS3_REPO = "Zyphra/ZONOS3-Mini"
ZONOS3_BASE = f"https://huggingface.co/{ZONOS3_REPO}/resolve/main/gguf"
ZONOS3_FILES = (
    (
        "backbone-ptq.gguf",
        "66fceb6d73a8c30bde80249e4112bb308380ab7f3384fa11c8e4048115e4ceec",
        663150624,
    ),
    (
        "zac-keep2.gguf",
        "834e5b70b88294afc3c702a478487e0664dcc6b574c16fc6167d72444aabeafd",
        452325440,
    ),
    (
        "spk-encoder.gguf",
        "9539f340b70be246005403b9c254732e180e85e0b3c57fb1973f0d6bc6c59bdc",
        45385728,
    ),
    (
        "steer.gguf",
        "6e8e3f86e89a09801ce083b9286f43263ec696acfaff72e25aca537aa9efa90c",
        204960,
    ),
)
ZONOS3_VOICES = (
    ("English", "Imogen_en-British_F_1"),
    ("English", "Rupert_en-British_M_1"),
    ("English", "Cillian_en-Irish_M_1"),
    ("English", "Jett_en-energetic_M_1"),
    ("English", "Sakura_en-anime_F_1"),
    ("English", "Willow_en-asrm_F_1"),
    ("Portuguese", "Leonor_pt_F_1"),
    ("Portuguese", "Thiago_pt_M_1"),
)
VOXCPM_REPO = "openbmb/VoxCPM2"
CONFUCIUS_FILES = (
    "config/inference_config.yaml",
    "example.py",
)
INDEXTTS_FILES = (
    "config.yaml",
    "bpe.model",
    "gpt.pth",
    "s2mel.pth",
    "wav2vec2bert_stats.pt",
)


STREAM_BASE = "https://huggingface.co/csukuangfj/sherpa-onnx-streaming-zipformer"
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

STREAM_FILES = {
    "stream-en": (
        "en",
        f"{STREAM_BASE}-en-2023-06-26/resolve/main",
        (
            (
                "encoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
                "encoder.int8.onnx",
                "563fde436d16cf7607cf408cd6b30909819d03162652ef389c2450ced3f45ac1",
                71083163,
            ),
            (
                "decoder-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
                "decoder.int8.onnx",
                "98da299f471e38bb4e1a8df579b8cc9122d6039576a77e357b3c60f17dd83b02",
                1307236,
            ),
            (
                "joiner-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
                "joiner.int8.onnx",
                "d944208d660d67c8d72cd2acaeac971fa5ceb8c80e76c1968148846fedd6e297",
                259335,
            ),
            (
                "tokens.txt",
                "tokens.txt",
                "49e3c2646595fd907228b3c6787069658f67b17377c60aeb8619c4551b2316fb",
                5048,
            ),
        ),
    ),
    "stream-paraformer": (
        "paraformer",
        "https://huggingface.co/csukuangfj/sherpa-onnx-streaming-paraformer-bilingual-zh-en/resolve/main",
        (
            (
                "encoder.int8.onnx",
                "encoder.int8.onnx",
                "81a70226a8934e6ed92aa1d4fc486b428b5398e2f2619ed4897b7294cab90e9a",
                165462184,
            ),
            (
                "decoder.int8.onnx",
                "decoder.int8.onnx",
                "f3cca9f77bb9d93c8fcbfb63ae617b6b1ee96818df3aa3b151c40658fe38594f",
                71664561,
            ),
            (
                "tokens.txt",
                "tokens.txt",
                "59aba8873a2ed1e122c25fee421e25f283b63290efbde85c1f01a853d83cb6e6",
                75756,
            ),
        ),
    ),
    "stream-zh": (
        "zh",
        f"{STREAM_BASE}-zh-14M-2023-02-23/resolve/main",
        (
            (
                "encoder-epoch-99-avg-1.int8.onnx",
                "encoder.int8.onnx",
                "1c556ea57cec304e55ec4b72e52c1cc098bb01476ed7d90f3de939fe126487b1",
                21621684,
            ),
            (
                "decoder-epoch-99-avg-1.int8.onnx",
                "decoder.int8.onnx",
                "22f123bb8cba9b38974b3df18a3f45e7081f4985ebb2e075d9f21f618c468bbf",
                1888682,
            ),
            (
                "joiner-epoch-99-avg-1.int8.onnx",
                "joiner.int8.onnx",
                "a7cf9d82757bdcf786059454495a9ca95e4bd7347f72473fc08d794475c36169",
                1795562,
            ),
            (
                "tokens.txt",
                "tokens.txt",
                "8b294db9045d6e5f94647f4c1eec1af4da143a75053c399611444b378ff966ac",
                48697,
            ),
        ),
    ),
    "stream-zh-en": (
        "zh-en",
        f"{STREAM_BASE}-bilingual-zh-en-2023-02-20/resolve/main",
        (
            (
                "encoder-epoch-99-avg-1.int8.onnx",
                "encoder.int8.onnx",
                "8fa764187a261844f859d7143ebaa563af5d10adfece4c18a8f414c88cba2a9b",
                181895032,
            ),
            (
                "decoder-epoch-99-avg-1.int8.onnx",
                "decoder.int8.onnx",
                "1a70c593d71e53f023f5f55b0b4cfff5055abb786ee3992e5f63dc2e273cc4fa",
                13091040,
            ),
            (
                "joiner-epoch-99-avg-1.int8.onnx",
                "joiner.int8.onnx",
                "1ed689c5ed19dbaa725d9d191bb4822b5f4855a39e1ffd28cbc1f340d25b2ee0",
                3228404,
            ),
            (
                "tokens.txt",
                "tokens.txt",
                "a8e0e4ec53810e433789b54a5c0134a7eaa2ffca595a6334d54c00da858841d3",
                56317,
            ),
        ),
    ),
}
