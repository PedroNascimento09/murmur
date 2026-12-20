import uuid

from .engine import *

class TranscribeMixin:
    def _transcribe(self, samples) -> str:
        return self._transcribe_timed(samples)[0]

    def _transcribe_timed(self, samples) -> tuple[str, list[dict]]:
        import numpy as np

        from .words import from_aligned, from_chunks, from_whisper, merge

        samples = np.asarray(samples, dtype="float32")
        samples = self._voice_gate().trim(samples)
        if samples.size == 0 or float(np.max(np.abs(samples))) == 0.0:
            return "", []
        model = self._load_stt()
        self._touch("recognition")
        if self.stt == "remote":
            return self._transcribe_remote(samples, model)
        if self.stt == "whispercpp":
            return self._transcribe_cpp(samples, model)
        if self.stt == "whisperx":
            import whisperx

            result = model.transcribe(samples, batch_size=8, language=self.source)
            aligned = whisperx.align(
                result["segments"],
                self._aligner[0],
                self._aligner[1],
                samples,
                self.device,
                return_char_alignments=False,
            )
            text = " ".join(
                str(segment.get("text", "")).strip()
                for segment in aligned["segments"]
            ).strip()
            words = from_aligned(aligned["segments"])
            return apply_glossary(text, self.glossary), words
        if self.stt == "torch-whisper":
            result = model(
                samples,
                return_timestamps="word",
                generate_kwargs={"language": self.source},
            )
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
            segments, _ = model.transcribe(
                np.asarray(samples, dtype="float32"),
                language=self.source,
                vad_filter=False,
                beam_size=1,
                condition_on_previous_text=False,
                word_timestamps=True,
            )
            segments = list(segments)
            text = " ".join(segment.text.strip() for segment in segments).strip()
            words = from_whisper(segments)
        return apply_glossary(text, self.glossary), words

    def _transcribe_remote(self, samples, server: dict) -> tuple[str, list[dict]]:
        import json
        import urllib.error
        import urllib.request

        boundary = "dictate" + uuid.uuid4().hex
        fields: list[tuple[str, str | None, bytes, str | None]] = [
            ("file", "audio.wav", wav_bytes(samples), "audio/wav")
        ]
        if server["model"]:
            fields.append(("model", None, server["model"].encode(), None))
        if self.source:
            fields.append(("language", None, self.source.encode(), None))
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

    def _transcribe_cpp(self, samples, binary: Path) -> tuple[str, list[dict]]:
        import json
        import subprocess
        import tempfile
        import wave

        language = self.source if self.source else "auto"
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

