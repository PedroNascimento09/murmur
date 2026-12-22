# SPDX-License-Identifier: AGPL-3.0-only
import sys
from pathlib import Path

SAMPLE_RATE = 16_000
FRAME = 512
CONTEXT = 64
THRESHOLD = 0.5
SPEECH_FRAMES = 3
SILENCE_FRAMES = 10
PAD_FRAMES = 4
TRIM_FRAME = 320
TRIM_FLOOR = 10 ** (-50 / 20)
TRIM_RELATIVE = 10 ** (-30 / 20)
TRIM_MARGIN_SECONDS = 0.25
MODES = ("silero", "energy", "off")
MODEL_FILE = "silero_vad.onnx"


def energy_span(samples) -> tuple[int, int]:
    import numpy as np

    values = np.asarray(samples, dtype="float32")
    count = values.size // TRIM_FRAME
    if count < 8:
        return 0, values.size
    frames = values[: count * TRIM_FRAME].reshape(count, TRIM_FRAME)
    energy = np.sqrt(np.mean(frames * frames, axis=1))
    peak = float(energy.max())
    if peak <= 0.0:
        return 0, values.size
    floor = max(TRIM_FLOOR, peak * TRIM_RELATIVE)
    voiced = np.nonzero(energy > floor)[0]
    if voiced.size == 0:
        return 0, values.size
    margin = max(int(TRIM_MARGIN_SECONDS * SAMPLE_RATE / TRIM_FRAME), 1)
    start = max(int(voiced[0]) - margin, 0) * TRIM_FRAME
    end = min((int(voiced[-1]) + 1 + margin) * TRIM_FRAME, values.size)
    return start, end


def energy_trim(samples):
    import numpy as np

    values = np.asarray(samples, dtype="float32")
    start, end = energy_span(values)
    if start == 0 and end >= values.size:
        return values
    return values[start:end]


class EnergyGate:
    mode = "energy"

    def trim(self, samples):
        return energy_trim(samples)


class OffGate:
    mode = "off"

    def trim(self, samples):
        return samples


class SileroGate:
    mode = "silero"

    def __init__(self, model: Path, create_session=None, threshold=THRESHOLD):
        self.model = Path(model)
        self.threshold = threshold
        self._session = (
            create_session(self.model) if create_session else _open_session(self.model)
        )

    def probabilities(self, samples):
        import numpy as np

        values = np.asarray(samples, dtype="float32")
        state = np.zeros((1, 1, 128), dtype="float32")
        cell = np.zeros((1, 1, 128), dtype="float32")
        context = np.zeros(CONTEXT, dtype="float32")
        speech = []
        count = values.size // FRAME
        for index in range(count):
            frame = values[index * FRAME : (index + 1) * FRAME]
            window = np.concatenate([context, frame])[None, :].astype("float32")
            scores, state, cell = self._session.run(
                None, {"input": window, "h": state, "c": cell}
            )
            context = frame[-CONTEXT:]
            speech.append(float(np.asarray(scores).reshape(-1)[0]))
        return speech

    def span(self, samples):
        scores = self.probabilities(samples)
        voiced = [index for index, score in enumerate(scores) if score > self.threshold]
        if not voiced:
            return None
        runs = []
        start = voiced[0]
        previous = voiced[0]
        for index in voiced[1:]:
            if index - previous > SILENCE_FRAMES:
                runs.append((start, previous))
                start = index
            previous = index
        runs.append((start, previous))
        longest = max(runs, key=lambda run: run[1] - run[0])
        if longest[1] - longest[0] + 1 < SPEECH_FRAMES:
            return None
        begin = max(longest[0] - PAD_FRAMES, 0)
        end = min(longest[1] + 1 + PAD_FRAMES, len(scores))
        return begin * FRAME, end * FRAME

    def trim(self, samples):
        import numpy as np

        values = np.asarray(samples, dtype="float32")
        found = self.span(values)
        if found is None:
            return values
        start, end = found
        if start == 0 and end >= values.size:
            return values
        return values[start:end]


def _open_session(model: Path):
    import onnxruntime

    return onnxruntime.InferenceSession(
        str(model), providers=["CPUExecutionProvider"]
    )


def model_path() -> Path | None:
    import importlib.util
    import os

    explicit = os.environ.get("DICTATE_VAD_MODEL")
    if explicit:
        return Path(explicit)
    from .models import models_dir

    shipped = models_dir() / MODEL_FILE
    if shipped.is_file():
        return shipped
    spec = importlib.util.find_spec("faster_whisper")
    if spec is None or not spec.submodule_search_locations:
        return None
    asset = Path(list(spec.submodule_search_locations)[0]) / "assets" / "silero_vad_v6.onnx"
    return asset if asset.is_file() else None


def gate_from_environment(mode: str | None = None):
    wanted = (mode or "silero").strip().lower()
    if wanted == "off":
        return OffGate(), ""
    if wanted not in MODES:
        return EnergyGate(), (
            f"vad: energy, because {wanted} is not a speech detector; the words are read as before"
        )
    if wanted == "energy":
        return EnergyGate(), "vad: energy"
    model = model_path()
    if model is None:
        return EnergyGate(), (
            "vad: energy, because no silero model was found; the words are read as before"
        )
    try:
        gate = SileroGate(model)
    except Exception as error:
        return EnergyGate(), (
            f"vad: energy, because the silero model {model.name} did not load: {error}"
        )
    return gate, f"vad: silero, reading {model.name}"


def announce(gate, note: str) -> None:
    if note:
        print(note, file=sys.stderr, flush=True)
