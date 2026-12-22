# SPDX-License-Identifier: AGPL-3.0-only
import os
import unittest
from unittest import mock

CHUNK = b"\x99\x19" * 8_000 + b"\x66\xe6" * 8_000


class StreamTest(unittest.TestCase):
    def engine(self, stt="parakeet"):
        from dictate_cascade.engine import CascadeEngine

        with mock.patch.dict(os.environ, {"DICTATE_CASCADE_STT": stt}):
            engine = CascadeEngine()
        engine._ready = True
        return engine

    def test_a_windowed_recogniser_keeps_reading_whole_buffers(self):
        from dictate_cascade.streaming import StreamingSession

        engine = self.engine("parakeet")
        engine._transcribe_timed = lambda samples, **kwargs: ("whole buffer", [])

        events = engine.stream_window(CHUNK, 2.0)

        self.assertIsInstance(engine._stream, StreamingSession)
        self.assertEqual(engine.stream_mode, "reprocess")
        self.assertEqual([(event.state, event.text) for event in events], [("partial", "whole buffer")])

    def test_a_closed_stream_answers_with_the_finished_phrase(self):
        engine = self.engine("parakeet")
        engine._transcribe_timed = lambda samples, **kwargs: ("one two three", [])

        engine.stream(CHUNK)
        events = engine.close_stream()

        self.assertEqual(events[-1].state, "final")
        self.assertEqual(events[-1].text, "one two three")

    def test_the_removed_stream_recogniser_is_refused(self):
        with self.assertRaises(ValueError):
            self.engine("stream")

    def test_the_live_preview_skips_the_neural_gate(self):
        engine = self.engine("parakeet")
        seen = []

        def timed(samples, language=None, trim="full"):
            seen.append(trim)
            return "live text", []

        engine._transcribe_timed = timed
        engine.stream_window(CHUNK, 2.0)

        self.assertEqual(seen, ["off"])

    def test_the_final_pass_keeps_the_neural_gate(self):
        engine = self.engine("parakeet")
        seen = []

        def timed(samples, language=None, trim="full"):
            seen.append(trim)
            return "final text", []

        engine._transcribe_timed = timed
        engine.transcribe(CHUNK)

        self.assertEqual(seen, ["full"])

    def test_the_live_preview_adds_the_trim_offset_back_to_word_times(self):
        engine = self.engine("parakeet")
        seen = []

        def timed(samples, language=None, trim="full"):
            seen.append((trim, len(samples)))
            return "bom dia", [
                {"word": "bom", "start": 0.0, "end": 0.2},
                {"word": "dia", "start": 0.2, "end": 0.4},
            ]

        engine._transcribe_timed = timed
        silence = [0.0] * 8_000
        speech = [0.2] * 16_000
        _text, words = engine._transcribe_preview_timed(silence + speech)

        self.assertEqual(seen[0][0], "off")
        self.assertLess(seen[0][1], len(silence + speech))
        self.assertGreaterEqual(words[0]["start"], 0.25)
        self.assertGreater(words[1]["end"], words[0]["end"])

    def test_streaming_reports_partials_without_any_weights(self):
        from dictate_cascade.streaming import StabilityPolicy, TextEvent

        policy = StabilityPolicy(rounds=2)
        events = policy.observe(["one", "two"], 800, 120)

        self.assertIsInstance(events[0], TextEvent)
        self.assertEqual(events[0].state, "partial")
        self.assertEqual(events[0].text, "one two")
        again = policy.observe(["one", "two"], 1200, 120)
        self.assertIn(("stable", "one two"), [(event.state, event.text) for event in again])


if __name__ == "__main__":
    unittest.main()
