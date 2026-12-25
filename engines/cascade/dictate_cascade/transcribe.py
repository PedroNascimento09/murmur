import uuid

from .engine import *
from .vad import energy_span

HOTWORDS_LIMIT = 32
HOTWORD_CHARS = 48


def hotwords_from(profile: dict) -> str:
    """Short correct terms from the vocabulary, as faster-whisper hotwords."""
    if not isinstance(profile, dict):
        return ""
    terms: list[str] = []
    for kind in ("terms", "abbreviations"):
        pairs = profile.get(kind)
        if not isinstance(pairs, dict):
            continue
        for right in pairs.values():
            clean = " ".join(str(right).split())
            if clean and len(clean) <= HOTWORD_CHARS and clean not in terms:
                terms.append(clean)
    return ", ".join(terms[:HOTWORDS_LIMIT])


class TranscribeMixin:
    def _transcribe(self, samples, language: str | None = None) -> str:
        if language is None:
            return self._transcribe_timed(samples)[0]
        return self._transcribe_timed(samples, language)[0]

    def _transcribe_preview(self, samples) -> str:
        # The live preview re-reads the growing buffer every few hundred
        # milliseconds. Energy trimming keeps that cheap; the neural gate runs
        # once on the final recording.
        return self._transcribe_timed(samples, trim="energy")[0]

    def _transcribe_preview_timed(self, samples) -> tuple[str, list[dict]]:
        # Word times are relative to the samples handed in, so the live session
        # can drop the audio it already confirmed. The trim offset is added back.
        import numpy as np

        values = np.asarray(samples, dtype="float32")
        if values.size == 0:
            return "", []
        start, end = energy_span(values)
        offset = start / SAMPLE_RATE
        text, words = self._transcribe_timed(values[start:end], trim="off")
        shifted = []
        for word in words:
            item = dict(word)
            item["start"] = round(float(item.get("start", 0.0)) + offset, 3)
            item["end"] = round(float(item.get("end", 0.0)) + offset, 3)
            shifted.append(item)
        return text, shifted

    def _hotwords(self) -> str:
        try:
            from . import vocabulary

            return hotwords_from(vocabulary.load())
        except Exception:
            return ""

    def _transcribe_timed(
        self, samples, language: str | None = None, trim: str = "full"
    ) -> tuple[str, list[dict]]:
        import numpy as np

        from .words import from_aligned, from_chunks, from_whisper, merge

        samples = np.asarray(samples, dtype="float32")
        if trim == "full":
            samples = self._voice_gate().trim(samples)
        elif trim == "energy":
            samples = energy_trim(samples)
        if samples.size == 0 or float(np.max(np.abs(samples))) == 0.0:
            return "", []
        model = self._load_stt()
        self._touch("recognition")
        requested = self.source if language is None else language
        code = language_code(requested)
        if self.stt == "remote":
            return self._transcribe_remote(samples, model, code)
        if self.stt == "whispercpp":
            return self._transcribe_cpp(samples, model, code)
        if self.stt == "whisperx":
            import whisperx

            whisperx_options: dict[str, object] = {"batch_size": 8}
            if code:
                whisperx_options["language"] = code
            result = model.transcribe(samples, **whisperx_options)
            aligner = getattr(self, "_aligner", None)
            if aligner:
                aligned = whisperx.align(
                    result["segments"],
                    aligner[0],
                    aligner[1],
                    samples,
                    self.device,
                    return_char_alignments=False,
                )
                segments = aligned["segments"]
                words = from_aligned(segments)
            else:
                segments = result.get("segments") or []
                words = []
            text = " ".join(
                str(segment.get("text", "")).strip() for segment in segments
            ).strip()
            return apply_glossary(text, self.glossary), words
        if self.stt == "torch-whisper":
            torch_options: dict[str, object] = {"return_timestamps": "word"}
            if code:
                torch_options["generate_kwargs"] = {"language": code}
            result = model(samples, **torch_options)
            text = str(result.get("text", "")).strip()
            words = from_chunks(result.get("chunks") or [])
            return apply_glossary(text, self.glossary), words
        if self.stt in (
            "parakeet",
            "parakeet-v2",
            "moonshine",
            "sensevoice",
            "sherpa-whisper",
        ):
            stream = model.create_stream()
            stream.accept_waveform(SAMPLE_RATE, samples)
            model.decode_stream(stream)
            result = stream.result
            text = result.text.strip()
            tokens = list(getattr(result, "tokens", []) or [])
            starts = list(getattr(result, "timestamps", []) or [])
            durations = getattr(result, "durations", None)
            words = merge(tokens, starts, list(durations) if durations else None)
        else:
            whisper_options: dict[str, object] = {
                "vad_filter": False,
                "beam_size": 1,
                "condition_on_previous_text": False,
                "word_timestamps": True,
            }
            if code:
                whisper_options["language"] = code
            hotwords = self._hotwords()
            if hotwords:
                whisper_options["hotwords"] = hotwords
            segments, _ = model.transcribe(
                np.asarray(samples, dtype="float32"), **whisper_options
            )
            segments = list(segments)
            text = " ".join(segment.text.strip() for segment in segments).strip()
            words = from_whisper(segments)
        return apply_glossary(text, self.glossary), words

    def _transcribe_remote(
        self, samples, server: dict, language: str | None = None
    ) -> tuple[str, list[dict]]:
        import json
        import urllib.error
        import urllib.request

        boundary = "dictate" + uuid.uuid4().hex
        fields: list[tuple[str, str | None, bytes, str | None]] = [
            ("file", "audio.wav", wav_bytes(samples), "audio/wav")
        ]
        if server["model"]:
            fields.append(("model", None, server["model"].encode(), None))
        if language:
            fields.append(("language", None, language.encode(), None))
        body = bytearray()
        for name, filename, value, kind in fields:
            body.extend(f"--{boundary}\r\n".encode())
            if filename is None:
                body.extend(f'Content-Disposition: form-data; name="{name}"\r\n'.encode())
            else:
                body.extend(
                    f'Content-Disposition: form-data; name="{name}"; filename="{filename}"\r\n'.encode()
                )
                body.extend(f"Content-Type: {kind}\r\n".encode())
            body.extend(b"\r\n")
            body.extend(value)
            body.extend(b"\r\n")
        body.extend(f"--{boundary}--\r\n".encode())
        request = urllib.request.Request(
            server["url"].rstrip("/") + "/audio/transcriptions",
            data=bytes(body),
            method="POST",
            headers={"Content-Type": f"multipart/form-data; boundary={boundary}"},
        )
        if server["key"]:
            request.add_header("Authorization", "Bearer " + server["key"])
        try:
            with urllib.request.urlopen(request, timeout=180) as answer:
                report = json.loads(answer.read().decode("utf-8"))
        except urllib.error.HTTPError as error:
            detail = error.read().decode("utf-8", "replace").strip()
            raise EngineUnavailable(
                f"the remote server refused the audio: {error.code} {detail[-160:]}"
            ) from error
        except (urllib.error.URLError, OSError) as error:
            raise EngineUnavailable(f"the remote server did not answer: {error}") from error
        text = str(report.get("text", "")).strip()
        return apply_glossary(text, self.glossary), []

    def _transcribe_cpp(
        self, samples, binary: Path, language: str | None = None
    ) -> tuple[str, list[dict]]:
        import json
        import subprocess
        import tempfile
        import wave

        language = language or "auto"
        with tempfile.TemporaryDirectory() as folder:
            audio = Path(folder) / "audio.wav"
            with wave.open(str(audio), "wb") as handle:
                handle.setnchannels(1)
                handle.setsampwidth(2)
                handle.setframerate(SAMPLE_RATE)
                handle.writeframes(float_to_pcm16(samples))
            prefix = Path(folder) / "text"
            outcome = subprocess.run(
                [
                    str(binary),
                    "-m",
                    str(WHISPERCPP_DIR / "ggml-base.bin"),
                    "-f",
                    str(audio),
                    "-l",
                    language,
                    "-oj",
                    "-of",
                    str(prefix),
                    "-np",
                ],
                cwd=str(binary.parent),
                capture_output=True,
                timeout=600,
                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
            )
            if outcome.returncode != 0:
                message = outcome.stderr.decode("utf-8", "replace").strip()
                raise EngineUnavailable(f"whisper.cpp failed: {message[-200:]}")
            report = json.loads((prefix.with_suffix(".json")).read_text(encoding="utf-8"))
        text = " ".join(
            str(segment.get("text", "")).strip()
            for segment in report.get("transcription") or []
        ).strip()
        return apply_glossary(text, self.glossary), []
