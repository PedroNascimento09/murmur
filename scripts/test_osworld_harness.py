# SPDX-License-Identifier: AGPL-3.0-only
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from osworld_harness import load_tasks, median, parse_sse, percentile, score, summarize


class ParseTest(unittest.TestCase):
    def test_step_and_done_are_found_with_offsets(self):
        import time

        started = time.perf_counter()
        events = parse_sse(
            [
                ": keep-alive",
                'data: {"preparing": "reading the window"}',
                'data: {"step": "Opening the app"}',
                'data: {"text": "done", "done": true}',
                'data: {"step": "never read"}',
            ],
            started,
        )
        self.assertEqual([event["kind"] for event in events], ["other", "step", "done"])
        self.assertTrue(all(event["at_ms"] >= 0 for event in events))

    def test_bad_lines_are_skipped(self):
        import time

        events = parse_sse(["data: not json", "", "data: [1, 2]"], time.perf_counter())
        self.assertEqual(events, [])


class ScoreTest(unittest.TestCase):
    def test_file_checks(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "notes.txt"
            path.write_text("hello murmur", encoding="utf-8")
            passed, _ = score({"kind": "file_contains", "path": str(path), "text": "murmur"}, "")
            self.assertTrue(passed)
            passed, _ = score({"kind": "file_contains", "path": str(path), "text": "absent"}, "")
            self.assertFalse(passed)
            passed, _ = score({"kind": "file_exists", "path": str(path)}, "")
            self.assertTrue(passed)
            passed, _ = score({"kind": "file_exists", "path": str(path) + ".missing"}, "")
            self.assertFalse(passed)

    def test_reply_check(self):
        passed, _ = score({"kind": "reply_contains", "text": "saved"}, "The file was saved")
        self.assertTrue(passed)
        passed, _ = score({"kind": "reply_contains", "text": "saved"}, "nothing happened")
        self.assertFalse(passed)


class TasksTest(unittest.TestCase):
    def test_load_validates_every_task(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "tasks.json"
            path.write_text(
                '[{"id": "a", "text": "save this", "check": {"kind": "reply_contains", "text": "saved"}}]',
                encoding="utf-8",
            )
            tasks = load_tasks(str(path))
            self.assertEqual(len(tasks), 1)
            path.write_text('[{"id": "a"}]', encoding="utf-8")
            with self.assertRaises(ValueError):
                load_tasks(str(path))


class SummaryTest(unittest.TestCase):
    def test_median_and_rate(self):
        self.assertEqual(median([30.0, 10.0, 20.0]), 20.0)
        self.assertEqual(median([]), 0.0)
        summary = summarize(
            [
                {"ok": True, "first_step_ms": 100.0, "total_ms": 500.0},
                {"ok": False, "first_step_ms": None, "total_ms": 900.0},
            ]
        )
        self.assertEqual(summary["passed"], 1)
        self.assertEqual(summary["success_rate"], 0.5)
        self.assertEqual(summary["median_first_step_ms"], 100.0)
        self.assertEqual(summary["median_total_ms"], 700.0)
        self.assertEqual(summary["p95_total_ms"], 880.0)

    def test_percentile(self):
        self.assertEqual(percentile([], 95), 0.0)
        self.assertEqual(percentile([10.0], 95), 10.0)
        self.assertAlmostEqual(percentile([0.0, 100.0], 95), 95.0)

    def test_folder_path_counts_as_existing(self):
        with tempfile.TemporaryDirectory() as folder:
            passed, _ = score({"kind": "file_exists", "path": folder}, "")
            self.assertTrue(passed)


if __name__ == "__main__":
    unittest.main()
