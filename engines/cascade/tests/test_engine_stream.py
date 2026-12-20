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
        engine._transcribe_timed = lambda samples: ("whole buffer", [])

        events = engine.stream_window(CHUNK, 2.0)

        self.assertIsInstance(engine._stream, StreamingSession)
        self.assertEqual(engine.stream_mode, "reprocess")
        self.assertEqual([(event.state, event.text) for event in events], [("partial", "whole buffer")])

    def test_a_closed_stream_answers_with_the_finished_phrase(self):
        engine = self.engine("parakeet")
        engine._transcribe_timed = lambda samples: ("one two three", [])

        engine.stream(CHUNK)
        events = engine.close_stream()

        self.assertEqual(events[-1].state, "final")
        self.assertEqual(events[-1].text, "one two three")

    def test_the_removed_stream_recogniser_is_refused(self):
        with self.assertRaises(ValueError):
            self.engine("stream")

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
