# SPDX-License-Identifier: AGPL-3.0-only
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import serve
from dictate_cascade.engine import EngineUnavailable


class FailingEngine:
    def transcribe(self, pcm16):
        raise EngineUnavailable("the speech model stopped without answering")


class QuietEngine:
    pass


class AnswerTest(unittest.TestCase):
    def test_a_failing_request_answers_with_an_error(self):
        answer = serve.answer(
            '{"op": "dictate", "seq": 7, "pcm16": "AAAAAA=="}', FailingEngine()
        )
        self.assertEqual(answer["op"], "error")
        self.assertEqual(answer["seq"], 7)
        self.assertIn("speech model", answer["error"])

    def test_a_normal_request_still_goes_through(self):
        answer = serve.answer('{"op": "unknown"}', QuietEngine())
        self.assertEqual(answer["error"], "unknown op: unknown")

    def test_a_hello_request_names_the_engine(self):
        from dictate_cascade.engine import CascadeEngine

        answer = serve.answer('{"op": "hello"}', CascadeEngine())
        self.assertEqual(answer["op"], "hello")
        self.assertEqual(answer["engine"], "cascade")


if __name__ == "__main__":
    unittest.main()
