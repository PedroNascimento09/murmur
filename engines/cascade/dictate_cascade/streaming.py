# SPDX-License-Identifier: AGPL-3.0-only
import time
from dataclasses import dataclass

SAMPLE_RATE = 16_000
TEXT_STATES = ("partial", "stable", "final", "corrected")
POLICY = "local-agreement"

FRAME_MS = 20
FRAME_SAMPLES = SAMPLE_RATE * FRAME_MS // 1000
SILENCE_RMS = 0.01


def rms(samples) -> float:
    if not samples:
        return 0.0
    total = 0.0
    for value in samples:
        total += value * value
    return (total / len(samples)) ** 0.5


def common_prefix(left, right) -> int:
    count = 0
    for first, second in zip(left, right, strict=False):
        if first != second:
            break
        count += 1
    return count


def agreement(hypotheses: list[list[str]]) -> int:
    if not hypotheses:
        return 0
    count = 0
    for words in zip(*hypotheses, strict=False):
        if len(set(words)) != 1:
            break
        count += 1
    return count


@dataclass(frozen=True)
class TextEvent:
    state: str
    text: str
    audio_ms: int
    latency_ms: int

    def __post_init__(self):
        if self.state not in TEXT_STATES:
            raise ValueError(f"unknown text state {self.state}, expected {TEXT_STATES}")

    def as_dict(self) -> dict:
        return {
            "state": self.state,
            "text": self.text,
            "audio_ms": self.audio_ms,
            "latency_ms": self.latency_ms,
        }


class StabilityPolicy:
    policy = POLICY

    def __init__(self, rounds: int = 2):
        if rounds < 2:
            raise ValueError("local agreement needs at least two hypotheses")
        self.rounds = rounds
        self.confirmed = 0
        self._confirmed_words: list[str] = []
        self._history: list[list[str]] = []

    def reset(self) -> None:
        self.confirmed = 0
        self._confirmed_words = []
        self._history = []

    @property
    def confirmed_words(self) -> list[str]:
        return list(self._confirmed_words)

    def observe(self, words: list[str], audio_ms: int, latency_ms: int) -> list[TextEvent]:
        events = []
        previous = self._history[-1] if self._history else []
        text = " ".join(words)
        if text and text != " ".join(previous):
            events.append(TextEvent("partial", text, audio_ms, latency_ms))

        self._history.append(list(words))
        if len(self._history) > self.rounds:
            self._history.pop(0)

        shared = agreement(self._history)
        if len(self._history) == self.rounds and shared > self.confirmed:
            fresh = " ".join(self._history[-1][self.confirmed : shared])
            self.confirmed = shared
            self._confirmed_words = list(self._history[-1][:shared])
            events.append(TextEvent("stable", fresh, audio_ms, latency_ms))
        return events

    def finalize(self, words: list[str], audio_ms: int, latency_ms: int) -> list[TextEvent]:
        text = " ".join(words).strip()
        if not text:
            return []
        events = []
        if self.confirmed and words[: self.confirmed] != self._confirmed_words:
            events.append(TextEvent("corrected", text, audio_ms, latency_ms))
        events.append(TextEvent("final", text, audio_ms, latency_ms))
        return events


class VoiceActivity:
    """Deteta segmentos de fala por nível RMS com histerese."""

    def __init__(
        self,
        sample_rate: int = SAMPLE_RATE,
        threshold: float = 0.01,
        hangover_seconds: float = 0.4,
        pre_roll_seconds: float = 0.25,
        silence_seconds: float = 0.45,
    ):
        self.sample_rate = sample_rate
        self.threshold = threshold
        self.hangover_frames = int(hangover_seconds * 1000 / FRAME_MS)
        self.pre_roll_frames = int(pre_roll_seconds * 1000 / FRAME_MS)
        self.silence_seconds = silence_seconds
        self._ring: list[float] = []
        self._remaining = 0
        self._voiced = False

    def feed(self, samples) -> tuple[bool, list[float]]:
        """Devolve (is_voiced_now, pre_roll_samples) quando o segmento fecha."""
        self._ring.extend(samples)
        if len(self._ring) > FRAME_SAMPLES * (self.hangover_frames + self.pre_roll_frames):
            self._ring = self._ring[-FRAME_SAMPLES * (self.hangover_frames + self.pre_roll_frames) :]

        level = rms(samples)
        is_voiced = level >= self.threshold

        if is_voiced:
            self._remaining = self.hangover_frames
            self._voiced = True
        elif self._remaining > 0:
            self._remaining -= 1
        else:
            self._voiced = False

        return self._voiced, list(self._ring[: self.pre_roll_frames * FRAME_SAMPLES])


class OnlineSession:
    """A recogniser that decodes as audio arrives, so a partial is the words it
    holds now rather than a second reading of the whole buffer."""

    mode = "online"

    def __init__(
        self,
        transcriber,
        sample_rate: int = SAMPLE_RATE,
        segment_seconds: float = 6.0,
        min_audio_seconds: float = 0.4,
        silence_seconds: float = 0.45,
        rounds: int = 2,
        clock=time.perf_counter,
    ):
        if segment_seconds <= 0:
            raise ValueError("segment_seconds must be positive")
        self.transcriber = transcriber
        self.sample_rate = sample_rate
        self.segment_seconds = segment_seconds
        self.min_audio_seconds = min_audio_seconds
        self.silence_seconds = silence_seconds
        self._clock = clock
        self._policy = StabilityPolicy(rounds)
        self._samples = 0
        self._tail: list[float] = []
        self._silence = 0.0
        self._speech = False

    @property
    def policy(self) -> str:
        return self._policy.policy

    @property
    def audio_seconds(self) -> float:
        return self._samples / self.sample_rate

    @property
    def audio_ms(self) -> int:
        return int(round(self.audio_seconds * 1000))

    def feed(self, samples) -> list[TextEvent]:
        samples = list(samples)
        if not samples:
            return []
        self._samples += len(samples)
        self._track(samples)
        started = self._clock()
        text = self.transcriber.accept(samples)
        latency = int((self._clock() - started) * 1000)
        words = text.split()
        events = self._policy.observe(words, self.audio_ms, latency)
        if self._closing():
            events.extend(self._take_final(latency))
        return events

    def close(self) -> list[TextEvent]:
        if self._samples == 0:
            return []
        return self._take_final(0)

    def reset(self) -> None:
        self.transcriber.reset()
        self._samples = 0
        self._tail = []
        self._silence = 0.0
        self._speech = False
        self._policy.reset()

    def _closing(self) -> bool:
        if self.audio_seconds >= self.segment_seconds:
            return True
        return (
            self._speech
            and self.audio_seconds >= self.min_audio_seconds
            and self._silence >= self.silence_seconds
        )

    def _take_final(self, latency: int) -> list[TextEvent]:
        finish = getattr(self.transcriber, "finish", None)
        text = finish() if callable(finish) else ""
        events = self._policy.finalize(text.split(), self.audio_ms, latency)
        self.reset()
        return events

    def _track(self, samples) -> None:
        frame_samples = self.sample_rate * FRAME_MS // 1000
        self._tail.extend(samples)
        frames = len(self._tail) // frame_samples
        for index in range(frames):
            frame = self._tail[index * frame_samples : (index + 1) * frame_samples]
            if rms(frame) >= SILENCE_RMS:
                self._speech = True
                self._silence = 0.0
            else:
                self._silence += FRAME_MS / 1000
        if frames:
            del self._tail[: frames * frame_samples]


COMMIT_MARGIN_SECONDS = 0.08


class StreamingSession:
    mode = "stream"

    def __init__(
        self,
        transcribe,
        transcribe_timed=None,
        sample_rate: int = SAMPLE_RATE,
        decode_every: float = 0.4,
        segment_seconds: float = 6.0,
        min_audio_seconds: float = 0.4,
        silence_seconds: float = 0.45,
        rounds: int = 2,
        clock=time.perf_counter,
    ):
        if decode_every <= 0:
            raise ValueError("decode_every must be positive")
        if segment_seconds <= 0:
            raise ValueError("segment_seconds must be positive")
        self.transcribe = transcribe
        self.transcribe_timed = transcribe_timed
        self.sample_rate = sample_rate
        self.decode_every = decode_every
        self.segment_seconds = segment_seconds
        self.min_audio_seconds = min_audio_seconds
        self._policy = StabilityPolicy(rounds)
        self._samples: list[float] = []
        self._total = 0
        self._undecoded = 0.0
        self.silence_seconds = silence_seconds
        self._silence_seconds = 0.0
        self._tail: list[float] = []
        self._speech = False
        self._fresh_speech = False
        self._committed: list[str] = []
        self._last_words: list[str] = []
        self._clock = clock

    @property
    def policy(self) -> str:
        return self._policy.policy

    @property
    def audio_seconds(self) -> float:
        return self._total / self.sample_rate

    @property
    def audio_ms(self) -> int:
        return int(round(self.audio_seconds * 1000))

    def feed(self, samples) -> list[TextEvent]:
        samples = list(samples)
        if not samples:
            return []
        self._samples.extend(samples)
        self._total += len(samples)
        self._undecoded += len(samples) / self.sample_rate
        self._track(samples)
        events = []

        if self._fresh_speech and self._undecoded >= self.decode_every:
            events.extend(self._decode())
        if self.audio_seconds >= self.segment_seconds or (
            self._speech
            and self.audio_seconds >= self.min_audio_seconds
            and self._silence_seconds >= self.silence_seconds
        ):
            events.extend(self._finalize())
        return events

    def _track(self, samples) -> None:
        frame_samples = self.sample_rate * FRAME_MS // 1000
        self._tail.extend(samples)
        frames = len(self._tail) // frame_samples
        for index in range(frames):
            frame = self._tail[index * frame_samples : (index + 1) * frame_samples]
            if rms(frame) >= SILENCE_RMS:
                self._speech = True
                self._fresh_speech = True
                self._silence_seconds = 0.0
            else:
                self._silence_seconds += FRAME_MS / 1000
        if frames:
            del self._tail[: frames * frame_samples]

    def close(self) -> list[TextEvent]:
        if self.audio_seconds < self.min_audio_seconds:
            return []
        return self._finalize()

    def reset(self) -> None:
        self._samples = []
        self._total = 0
        self._undecoded = 0.0
        self._silence_seconds = 0.0
        self._tail = []
        self._speech = False
        self._fresh_speech = False
        self._committed = []
        self._last_words = []
        self._policy.reset()

    def _segment_text(self, words: list[str]) -> str:
        return " ".join(self._committed + list(words)).strip()

    def _decode(self) -> list[TextEvent]:
        words, ends, latency = self._decode_window()
        events: list[TextEvent] = []
        for event in self._policy.observe(words, self.audio_ms, latency):
            if event.state == "partial":
                events.append(
                    TextEvent("partial", self._segment_text(words), self.audio_ms, latency)
                )
            else:
                events.append(event)
        self._commit(words, ends)
        return events

    def _commit(self, words: list[str], ends: list[float]) -> None:
        # The agreed prefix sets the next decode window: drop its audio so each
        # tick reads only the words that are still open.
        confirmed = self._policy.confirmed
        if not ends or len(ends) != len(words) or confirmed <= 0 or confirmed > len(words):
            return
        boundary = ends[confirmed - 1] + COMMIT_MARGIN_SECONDS
        drop = min(int(round(boundary * self.sample_rate)), len(self._samples))
        if drop <= 0:
            return
        self._committed.extend(words[:confirmed])
        self._samples = self._samples[drop:]
        self._policy.reset()
        self._last_words = []

    def _finalize(self) -> list[TextEvent]:
        if self._last_words and not self._fresh_speech:
            words = self._last_words
            latency = 0
        else:
            words, _ends, latency = self._decode_window()
        full = self._committed + words
        stable = self._committed + self._policy.confirmed_words
        text = " ".join(full).strip()
        events: list[TextEvent] = []
        if text:
            if stable and full[: len(stable)] != stable:
                events.append(TextEvent("corrected", text, self.audio_ms, latency))
            events.append(TextEvent("final", text, self.audio_ms, latency))
        self.reset()
        return events

    def _decode_window(self) -> tuple[list[str], list[float], int]:
        started = self._clock()
        ends: list[float] = []
        if self.transcribe_timed is None:
            words = self.transcribe(list(self._samples)).split()
        else:
            text, pieces = self.transcribe_timed(list(self._samples))
            words = text.split()
            if len(pieces) == len(words):
                ends = [float(piece.get("end", 0.0)) for piece in pieces]
        latency = int((self._clock() - started) * 1000)
        self._undecoded = 0.0
        self._fresh_speech = False
        self._last_words = words
        return words, ends, latency
