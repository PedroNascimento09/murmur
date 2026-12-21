import sys

from .engine import *

class WarmupMixin:
    @property
    def available(self) -> bool:
        return self._ready

    def warmup_stages(self) -> tuple[str, ...]:
        if not self._ready:
            return ()
        return ("recognition",)

    def warmup(self) -> None:
        for label in self.warmup_stages():
            self.warmup_stage(label)

    def warmup_stage(self, label: str) -> None:
        stages = {"recognition": self._load_stt}
        stage = stages.get(label)
        if stage is None:
            raise ValueError(f"unknown warmup stage {label}")
        try:
            stage()
        except Exception as error:
            print(f"warmup deferred for {label}: {error}", file=sys.stderr)

    def _load_stt(self):
        if self._stt is not None:
            return self._stt
        backend = self._stt_backend()
        try:
            self._stt = self._open_stt(backend)
        except Exception as error:
            if backend == "cpu":
                raise
            self.device_note = (
                f"{backend} could not start: {error}, so the words are read on the processor"
            )
            print(
                f"inference: {self.stt} fell back to cpu because {backend} could not start: {error}",
                file=sys.stderr,
                flush=True,
            )
            self._stt = self._open_stt("cpu")
            self.device = "cpu"
        else:
            self.device = backend
            print(f"inference: {self.stt} reads on {backend}", file=sys.stderr, flush=True)
        return self._stt

    def _stt_backend(self) -> str:
        requested = self.device_requested
        if requested == "cpu":
            return "cpu"
        if requested not in STT_DEVICES.get(self.stt, ()):
            self.device_note = (
                f"{self.stt} has no {requested} backend, so the words are read on the processor"
            )
            print(
                f"inference: {self.stt} has no {requested} backend, so it reads on cpu",
                file=sys.stderr,
                flush=True,
            )
            return "cpu"
        return requested

    def _open_stt(self, backend: str):
        if self.stt in ("parakeet", "parakeet-v2"):
            import sherpa_onnx

            folder = PARAKEET_DIR if self.stt == "parakeet" else PARAKEET_V2_DIR
            missing = [name for name in PARAKEET_FILES if not (folder / name).is_file()]
            if missing:
                raise EngineUnavailable(
                    f"missing {self.stt} files {missing}; run engines/cascade/scripts/setup_models.py"
                )
            return sherpa_onnx.OfflineRecognizer.from_transducer(
                encoder=str(folder / "encoder.int8.onnx"),
                decoder=str(folder / "decoder.int8.onnx"),
                joiner=str(folder / "joiner.int8.onnx"),
                tokens=str(folder / "tokens.txt"),
                num_threads=self.threads,
                model_type="nemo_transducer",
                provider=backend,
            )
        if self.stt == "moonshine":
            import sherpa_onnx

            folder = MOONSHINE_DIR / self.model_name
            missing = [name for name in MOONSHINE_FILES if not (folder / name).is_file()]
            if missing:
                raise EngineUnavailable(
                    f"missing moonshine files {missing}; run engines/cascade/scripts/setup_models.py"
                )
            return sherpa_onnx.OfflineRecognizer.from_moonshine(
                preprocessor=str(folder / "preprocess.onnx"),
                encoder=str(folder / "encode.int8.onnx"),
                uncached_decoder=str(folder / "uncached_decode.int8.onnx"),
                cached_decoder=str(folder / "cached_decode.int8.onnx"),
                tokens=str(folder / "tokens.txt"),
                num_threads=self.threads,
                provider=backend,
            )
        if self.stt == "sensevoice":
            import sherpa_onnx

            missing = [
                name for name in SENSEVOICE_FILES if not (SENSEVOICE_DIR / name).is_file()
            ]
            if missing:
                raise EngineUnavailable(
                    f"missing sensevoice files {missing}; run engines/cascade/scripts/setup_models.py"
                )
            return sherpa_onnx.OfflineRecognizer.from_sense_voice(
                model=str(SENSEVOICE_DIR / "model.int8.onnx"),
                tokens=str(SENSEVOICE_DIR / "tokens.txt"),
                num_threads=self.threads,
                language="auto",
                use_itn=True,
                provider=backend,
            )
        if self.stt == "sherpa-whisper":
            import sherpa_onnx

            missing = [
                name
                for name in SHERPA_WHISPER_FILES
                if not (SHERPA_WHISPER_DIR / name).is_file()
            ]
            if missing:
                raise EngineUnavailable(
                    f"missing whisper files {missing}; run engines/cascade/scripts/setup_models.py"
                )
            return sherpa_onnx.OfflineRecognizer.from_whisper(
                encoder=str(SHERPA_WHISPER_DIR / "tiny-encoder.int8.onnx"),
                decoder=str(SHERPA_WHISPER_DIR / "tiny-decoder.int8.onnx"),
                tokens=str(SHERPA_WHISPER_DIR / "tokens.txt"),
                language=language_code(self.source) or "en",
                task="transcribe",
                num_threads=self.threads,
                decoding_method="greedy_search",
                provider=backend,
            )
        if self.stt == "whispercpp":
            import shutil

            folder = WHISPERCPP_DIR / "bin" / "Release"
            binary = folder / "whisper-cli.exe"
            if not binary.is_file():
                binary = folder / "main.exe"
            if not binary.is_file():
                found = shutil.which("whisper-cli")
                if found is None:
                    raise EngineUnavailable(
                        "whisper.cpp is not installed; run engines/cascade/scripts/setup_models.py"
                    )
                binary = Path(found)
            if not (WHISPERCPP_DIR / "ggml-base.bin").is_file():
                raise EngineUnavailable(
                    "missing whisper.cpp model ggml-base.bin; run engines/cascade/scripts/setup_models.py"
                )
            return binary
        if self.stt == "whisperx":
            try:
                import whisperx
            except ImportError as error:
                raise EngineUnavailable(
                    "whisperx is not installed; run pip install whisperx"
                ) from error
            code = language_code(self.source)
            device = "cuda" if backend != "cpu" else "cpu"
            if code:
                align = WHISPERX_ALIGN_DIR / code
                missing = [
                    name for name in WHISPERX_ALIGN_FILES if not (align / name).is_file()
                ]
                if missing:
                    raise EngineUnavailable(
                        f"missing whisperx alignment files {missing}; run engines/cascade/scripts/setup_models.py"
                    )
                self._aligner = whisperx.load_align_model(
                    language_code=code,
                    device=device,
                    model_name=str(align),
                )
            else:
                self._aligner = None
            return whisperx.load_model(
                self.model_name,
                device,
                compute_type="int8" if device == "cpu" else "float16",
            )
        if self.stt == "torch-whisper":
            import torch
            from transformers import pipeline

            folder = TORCH_WHISPER_DIR / self.model_name
            missing = [
                name for name in TORCH_WHISPER_FILES if not (folder / name).is_file()
            ]
            if missing:
                raise EngineUnavailable(
                    f"missing torch-whisper files {missing}; run engines/cascade/scripts/setup_models.py"
                )
            return pipeline(
                "automatic-speech-recognition",
                model=str(folder),
                device=0 if backend != "cpu" else -1,
                torch_dtype=torch.float16 if backend != "cpu" else torch.float32,
            )
        from faster_whisper import WhisperModel

        return WhisperModel(
            self.model_name,
            device=backend,
            compute_type="int8" if backend == "cpu" else "float16",
            cpu_threads=self.threads,
        )

