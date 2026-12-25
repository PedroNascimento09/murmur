# SPDX-License-Identifier: AGPL-3.0-only
import argparse
import json
import platform
import statistics
import time
import unicodedata
import wave
from datetime import datetime, timezone
from pathlib import Path

SAMPLE_RATE = 16_000


def load(path: Path):
    import numpy as np

    with wave.open(str(path)) as wav:
        rate, channels = wav.getframerate(), wav.getnchannels()
        raw = wav.readframes(wav.getnframes())
    audio = np.frombuffer(raw, dtype="<i2").astype("float32") / 32_768.0
    if channels > 1:
        audio = audio.reshape(-1, channels).mean(axis=1)
    if rate != SAMPLE_RATE:
        count = int(len(audio) * SAMPLE_RATE / rate)
        audio = np.interp(
            np.linspace(0, len(audio) - 1, count),
            np.arange(len(audio)),
            audio,
        ).astype("float32")
    return audio


def normalize_for_wer(text: str) -> str:
    folded = unicodedata.normalize("NFKC", text).lower()
    cleaned = "".join(ch if ch.isalnum() or ch == "'" else " " for ch in folded)
    return " ".join(cleaned.split())


def edits(reference: list[str], hypothesis: list[str]) -> tuple[int, int]:
    rows = len(reference) + 1
    columns = len(hypothesis) + 1
    distance = [[0] * columns for _ in range(rows)]
    for row in range(rows):
        distance[row][0] = row
    for column in range(columns):
        distance[0][column] = column
    for row in range(1, rows):
        for column in range(1, columns):
            cost = 0 if reference[row - 1] == hypothesis[column - 1] else 1
            distance[row][column] = min(
                distance[row - 1][column] + 1,
                distance[row][column - 1] + 1,
                distance[row - 1][column - 1] + cost,
            )
    return distance[rows - 1][columns - 1], len(reference)


def word_error_rate(reference: str, hypothesis: str) -> float | None:
    wanted = normalize_for_wer(reference).split()
    if not wanted:
        return None
    got = normalize_for_wer(hypothesis).split()
    errors, total = edits(wanted, got)
    return round(errors / total, 4)


def formatted_word_error_rate(reference: str, hypothesis: str) -> float | None:
    wanted = reference.split()
    if not wanted:
        return None
    got = hypothesis.split()
    errors, total = edits(wanted, got)
    return round(errors / total, 4)


def character_error_rate(reference: str, hypothesis: str) -> float | None:
    wanted = list(normalize_for_wer(reference).replace(" ", ""))
    if not wanted:
        return None
    got = list(normalize_for_wer(hypothesis).replace(" ", ""))
    errors, total = edits(wanted, got)
    return round(errors / total, 4)


def zero_edit(reference: str, hypothesis: str) -> bool:
    return normalize_for_wer(reference) == normalize_for_wer(hypothesis)


def score(reference: str, hypothesis: str) -> dict:
    return {
        "wer": word_error_rate(reference, hypothesis),
        "formatted_wer": formatted_word_error_rate(reference, hypothesis),
        "cer": character_error_rate(reference, hypothesis),
        "zero_edit": zero_edit(reference, hypothesis),
        "reference_words": len(normalize_for_wer(reference).split()),
        "hypothesis_words": len(normalize_for_wer(hypothesis).split()),
    }


def parakeet(directory: Path, threads: int):
    import sherpa_onnx

    return sherpa_onnx.OfflineRecognizer.from_transducer(
        encoder=str(directory / "encoder.int8.onnx"),
        decoder=str(directory / "decoder.int8.onnx"),
        joiner=str(directory / "joiner.int8.onnx"),
        tokens=str(directory / "tokens.txt"),
        num_threads=threads,
        model_type="nemo_transducer",
    )


def transcribe_parakeet(recognizer, audio) -> str:
    stream = recognizer.create_stream()
    stream.accept_waveform(SAMPLE_RATE, audio)
    recognizer.decode_stream(stream)
    return stream.result.text.strip()


def whisper(model: str, threads: int):
    from faster_whisper import WhisperModel

    return WhisperModel(
        model,
        device="cpu",
        compute_type="int8",
        cpu_threads=threads,
    )


def transcribe_whisper(model, audio, language: str) -> str:
    segments, _ = model.transcribe(
        audio,
        beam_size=1,
        vad_filter=False,
        language=language,
    )
    return " ".join(segment.text.strip() for segment in segments)


def percentiles(values: list[float], fraction: float) -> float:
    if not values:
        return 0.0
    ordered = sorted(values)
    position = min(max(fraction, 0.0), 1.0) * (len(ordered) - 1)
    lower = int(position)
    upper = min(lower + 1, len(ordered) - 1)
    return ordered[lower] + (ordered[upper] - ordered[lower]) * (position - lower)


def report(
    *,
    backend: str,
    model: str,
    language: str,
    threads: int,
    runs: list[float],
    duration: float,
    chunk: float,
    text: str,
    reference: str | None,
) -> dict:
    mean = statistics.mean(runs) if runs else 0.0
    document = {
        "schema": 1,
        "measured_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "machine": platform.platform(),
        "backend": backend,
        "model": model,
        "language": language,
        "threads": threads,
        "runs": len(runs),
        "run_seconds": [round(value, 3) for value in runs],
        "mean_seconds": round(mean, 3),
        "p50_seconds": round(percentiles(runs, 0.5), 3),
        "p95_seconds": round(percentiles(runs, 0.95), 3),
        "audio_seconds": round(duration, 3),
        "rtf": round(mean / duration, 4) if duration > 0 else None,
        "chunk_seconds": chunk,
        "text": text,
    }
    if reference is not None:
        document["reference"] = reference
        document["scores"] = score(reference, text)
    return document


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("wav")
    parser.add_argument("--backend", choices=["whisper", "parakeet"], required=True)
    parser.add_argument("--model", default="base")
    parser.add_argument("--dir", default="models/parakeet")
    parser.add_argument("--threads", type=int, default=4)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--language", default="pt")
    parser.add_argument("--chunk", type=float, default=0.0)
    parser.add_argument("--reference", default=None, help="text file with the true transcript")
    parser.add_argument("--out", default=None, help="write the full report as JSON")
    args = parser.parse_args()

    audio = load(Path(args.wav))
    duration = len(audio) / SAMPLE_RATE
    if args.chunk:
        step = int(args.chunk * SAMPLE_RATE)
        chunks = [audio[index : index + step] for index in range(0, len(audio), step)]
    else:
        chunks = [audio]

    if args.backend == "whisper":
        engine = whisper(args.model, args.threads)

        def run(chunk) -> str:
            return transcribe_whisper(engine, chunk, args.language)

        label = f"whisper {args.model}"
    else:
        engine = parakeet(Path(args.dir), args.threads)

        def run(chunk) -> str:
            return transcribe_parakeet(engine, chunk)

        label = "parakeet v3"

    def run_all() -> str:
        return " ".join(run(chunk) for chunk in chunks).strip()

    text = run_all()
    timings = []
    for _ in range(args.runs):
        started = time.perf_counter()
        text = run_all()
        timings.append(time.perf_counter() - started)

    mean = statistics.mean(timings)
    window = args.chunk or duration
    print(f"{label} | threads {args.threads} | window {window:.1f} s | audio {duration:.2f} s | chunks {len(chunks)}")
    print(f"  runs    {' '.join(f'{value:.2f}' for value in timings)}")
    print(f"  mean    {mean:.2f} s")
    print(f"  p50     {percentiles(timings, 0.5):.2f} s")
    print(f"  p95     {percentiles(timings, 0.95):.2f} s")
    print(f"  rtf     {mean / duration:.3f}")
    print(f"  text    {text}")

    reference = None
    if args.reference:
        reference = Path(args.reference).read_text(encoding="utf-8").strip()
        scores = score(reference, text)
        print(f"  wer     {scores['wer']} (normalized)")
        print(f"  wer_fmt {scores['formatted_wer']} (case and punctuation kept)")
        print(f"  cer     {scores['cer']}")
        print(f"  zero    {'exact' if scores['zero_edit'] else 'edited'}")

    if args.out:
        document = report(
            backend=args.backend,
            model=args.model if args.backend == "whisper" else args.dir,
            language=args.language,
            threads=args.threads,
            runs=timings,
            duration=duration,
            chunk=args.chunk,
            text=text,
            reference=reference,
        )
        Path(args.out).write_text(
            json.dumps(document, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
        )
        print(f"  saved   {args.out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
