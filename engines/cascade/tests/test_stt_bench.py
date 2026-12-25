# SPDX-License-Identifier: AGPL-3.0-only
import sys
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent.parent / "scripts"
sys.path.insert(0, str(SCRIPTS))

import stt_bench


class NormalizeTest(unittest.TestCase):
    def test_case_punctuation_and_spaces_are_folded(self):
        self.assertEqual(stt_bench.normalize_for_wer("Olá,  Mundo!"), "olá mundo")
        self.assertEqual(stt_bench.normalize_for_wer("  a\tb\nc "), "a b c")

    def test_accented_words_stay_distinct(self):
        self.assertNotEqual(
            stt_bench.normalize_for_wer("avó"), stt_bench.normalize_for_wer("avô")
        )


class ScoreTest(unittest.TestCase):
    def test_identical_normalized_text_has_no_errors(self):
        self.assertEqual(stt_bench.word_error_rate("Bom dia, Anna.", "bom dia anna"), 0.0)
        self.assertEqual(stt_bench.character_error_rate("Bom dia", "bom dia"), 0.0)

    def test_one_wrong_word_in_four_is_a_quarter(self):
        self.assertEqual(stt_bench.word_error_rate("a b c d", "a x c d"), 0.25)
        self.assertEqual(stt_bench.word_error_rate("a b c d", "a b c"), 0.25)
        self.assertEqual(stt_bench.word_error_rate("a b c d", "a b c d e"), 0.25)

    def test_formatted_error_rate_keeps_case_and_punctuation(self):
        self.assertEqual(stt_bench.formatted_word_error_rate("Bom dia.", "bom dia"), 1.0)
        self.assertEqual(stt_bench.formatted_word_error_rate("Bom dia.", "Bom dia."), 0.0)

    def test_an_empty_reference_scores_none(self):
        self.assertIsNone(stt_bench.word_error_rate("", "bom dia"))
        self.assertIsNone(stt_bench.character_error_rate("...", "bom"))

    def test_score_names_its_sample_size(self):
        scores = stt_bench.score("Bom dia, Anna.", "bom dia anna")
        self.assertEqual(scores["reference_words"], 3)
        self.assertEqual(scores["hypothesis_words"], 3)
        self.assertEqual(scores["wer"], 0.0)

    def test_zero_edit_needs_the_same_normalized_words(self):
        self.assertTrue(stt_bench.zero_edit("Bom dia, Anna.", "bom dia anna"))
        self.assertFalse(stt_bench.zero_edit("bom dia", "boa dia"))
        self.assertTrue(stt_bench.score("bom dia", "Bom, dia!")["zero_edit"])


class ReportTest(unittest.TestCase):
    def test_report_carries_the_machine_and_scores(self):
        document = stt_bench.report(
            backend="parakeet",
            model="models/parakeet",
            language="pt",
            threads=4,
            runs=[0.2, 0.4],
            duration=2.0,
            chunk=0.0,
            text="bom dia",
            reference="Bom dia.",
        )
        self.assertEqual(document["runs"], 2)
        self.assertEqual(document["mean_seconds"], 0.3)
        self.assertEqual(document["p50_seconds"], 0.3)
        self.assertAlmostEqual(document["p95_seconds"], 0.39, places=2)
        self.assertEqual(document["rtf"], 0.15)
        self.assertIn("machine", document)
        self.assertEqual(document["scores"]["wer"], 0.0)
        self.assertTrue(document["scores"]["zero_edit"])

    def test_percentiles_cover_empty_and_single_runs(self):
        self.assertEqual(stt_bench.percentiles([], 0.5), 0.0)
        self.assertEqual(stt_bench.percentiles([0.7], 0.95), 0.7)


if __name__ == "__main__":
    unittest.main()
