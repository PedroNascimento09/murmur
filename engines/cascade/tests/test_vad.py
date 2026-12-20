# SPDX-License-Identifier: AGPL-3.0-only
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import numpy as np

from dictate_cascade import vad


class FakeSession:
    def __init__(self, scores):
        self.scores = scores
        self.calls = 0

    def run(self, _outputs, feeds):
        index = self.calls
        self.calls += 1
        score = self.scores[index] if index < len(self.scores) else 0.0
        return (
            np.array([[score]], dtype="float32"),
            feeds["h"],
            feeds["c"],
        )


def fake(model, scores):
    return lambda _path: FakeSession(scores)


class SileroSpanTest(unittest.TestCase):
    def gate(self, scores):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder, "silero_vad.onnx")
            path.write_bytes(b"")
            return vad.SileroGate(path, create_session=fake(path, scores))

    def test_speech_is_bounded_by_its_first_and_last_voiced_frames(self):
        scores = [0.0] * 5 + [0.9] * 20 + [0.0] * 30
        found = self.gate(scores).span(np.zeros(len(scores) * vad.FRAME, dtype="float32"))

        self.assertIsNotNone(found)
        start, end = found
        self.assertEqual(start, (5 - vad.PAD_FRAMES) * vad.FRAME)
        self.assertEqual(end, (24 + 1 + vad.PAD_FRAMES) * vad.FRAME)

    def test_a_short_gap_keeps_one_utterance(self):
        scores = [0.0] * 4 + [0.9] * 10 + [0.0] * 3 + [0.8] * 10 + [0.0] * 4
        found = self.gate(scores).span(np.zeros(len(scores) * vad.FRAME, dtype="float32"))

        start, end = found
        self.assertEqual(start, (4 - vad.PAD_FRAMES) * vad.FRAME)
        self.assertEqual(end, (26 + 1 + vad.PAD_FRAMES) * vad.FRAME)

    def test_a_long_gap_leaves_only_the_longest_utterance(self):
        scores = [0.9] * 4 + [0.0] * 40 + [0.9] * 30 + [0.0] * 4
        found = self.gate(scores).span(np.zeros(len(scores) * vad.FRAME, dtype="float32"))

        start, end = found
        self.assertEqual(start, (44 - vad.PAD_FRAMES) * vad.FRAME)
        self.assertEqual(end, (73 + 1 + vad.PAD_FRAMES) * vad.FRAME)

    def test_silence_has_no_span(self):
        scores = [0.0] * 20

        self.assertIsNone(
            self.gate(scores).span(np.zeros(len(scores) * vad.FRAME, dtype="float32"))
        )

    def test_a_trim_keeps_the_voiced_samples(self):
        scores = [0.0] * 10 + [0.9] * 20 + [0.0] * 10
        samples = np.ones(len(scores) * vad.FRAME, dtype="float32")

        trimmed = self.gate(scores).trim(samples)

        self.assertLess(trimmed.size, samples.size)
        self.assertEqual(trimmed.size, (20 + 2 * vad.PAD_FRAMES) * vad.FRAME)


class GateChoiceTest(unittest.TestCase):
    def test_the_setting_off_leaves_the_audio_alone(self):
        samples = np.ones(1600, dtype="float32")

        gate, note = vad.gate_from_environment("off")

        self.assertEqual(gate.mode, "off")
        self.assertEqual(note, "")
        self.assertEqual(gate.trim(samples).size, samples.size)

    def test_the_volume_gate_needs_no_model(self):
        gate, note = vad.gate_from_environment("energy")

        self.assertEqual(gate.mode, "energy")
        self.assertEqual(note, "vad: energy")

    def test_a_missing_model_falls_back_to_the_volume_gate(self):
        with patch.object(vad, "model_path", return_value=None):
            gate, note = vad.gate_from_environment("silero")

        self.assertEqual(gate.mode, "energy")
        self.assertIn("no silero model", note)
        self.assertIn("read as before", note)

    def test_a_model_that_does_not_load_falls_back_with_the_error(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder, "silero_vad.onnx")
            path.write_bytes(b"")
            with patch.object(vad, "model_path", return_value=path):
                with patch.object(vad, "_open_session", side_effect=RuntimeError("damaged")):
                    gate, note = vad.gate_from_environment("silero")

        self.assertEqual(gate.mode, "energy")
        self.assertIn("did not load", note)
        self.assertIn("damaged", note)

    def test_a_mode_nobody_knows_falls_back_to_the_volume_gate(self):
        gate, note = vad.gate_from_environment("webrtc")

        self.assertEqual(gate.mode, "energy")
        self.assertIn("webrtc", note)
        self.assertIn("read as before", note)

    def test_a_model_that_loads_is_used(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder, "silero_vad.onnx")
            path.write_bytes(b"")
            with patch.object(vad, "model_path", return_value=path):
                with patch.object(vad, "_open_session", return_value=FakeSession([0.9, 0.9])):
                    gate, note = vad.gate_from_environment("silero")

        self.assertEqual(gate.mode, "silero")
        self.assertIn("vad: silero", note)

    def test_the_environment_names_the_model_when_it_does(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder, "silero_vad.onnx")
            path.write_bytes(b"")
            with patch.dict(os.environ, {"DICTATE_VAD_MODEL": str(path)}):
                self.assertEqual(vad.model_path(), path)


class EnergyTrimTest(unittest.TestCase):
    def test_leading_and_trailing_silence_leave_the_tone(self):
        silence = np.zeros(16_000, dtype="float32")
        tone = (np.sin(np.arange(16_000) * 0.05) * 0.3).astype("float32")

        trimmed = vad.energy_trim(np.concatenate([silence, tone, silence]))

        self.assertLess(trimmed.size, 48_000)
        self.assertGreater(trimmed.size, 8_000)
        self.assertGreater(float(np.abs(trimmed).max()), 0.2)

    def test_a_silent_recording_is_returned_untouched(self):
        silence = np.zeros(32_000, dtype="float32")

        self.assertEqual(vad.energy_trim(silence).size, 32_000)


class RealModelTest(unittest.TestCase):
    def test_the_installed_model_scores_silence_below_its_threshold(self):
        model = vad.model_path()
        if model is None:
            self.skipTest("no silero model is installed")
        gate = vad.SileroGate(model)

        scores = gate.probabilities(np.zeros(vad.FRAME * 20, dtype="float32"))

        self.assertEqual(len(scores), 20)
        self.assertTrue(all(score < gate.threshold for score in scores), scores)
        self.assertIsNone(gate.span(np.zeros(vad.FRAME * 20, dtype="float32")))


if __name__ == "__main__":
    unittest.main()
