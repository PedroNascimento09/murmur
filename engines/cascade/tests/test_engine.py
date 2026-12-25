# SPDX-License-Identifier: AGPL-3.0-only
import importlib.util
import os
import unittest
from unittest.mock import patch

from dictate_cascade.intelligence import Settings
from dictate_cascade import (
    CascadeEngine,
    apply_glossary,
    float_to_pcm16,
    load_glossary,
    pcm16_to_float,
    resample,
    rms,
    trim_silence,
)

HAS_NUMPY = importlib.util.find_spec("numpy") is not None


class CleanTextTest(unittest.TestCase):
    def engine(self):
        engine = CascadeEngine.__new__(CascadeEngine)
        engine.source = "pt"
        engine.clean_mode = "light"
        engine.last_original = ""
        engine.last_engine = ""
        return engine

    def test_cleaning_keeps_the_sentence_words(self):
        engine = self.engine()

        self.assertEqual(engine.clean_text("   "), "")

        cleaned = engine.clean_text("Bom dia, isto é uma prova.")

        self.assertIn("prova", cleaned)
        self.assertTrue(cleaned[0].isupper())

    def test_explicit_cleanup_mode_overrides_saved_mode(self):
        engine = self.engine()
        saved = Settings(mode="off", clean="original")
        with patch("dictate_cascade.engine.settings_from_config", return_value=saved):
            self.assertEqual(engine.clean_text("um hello hello", "original"), "um hello hello")
            engine.source = "en"
            self.assertEqual(engine.clean_text("um hello hello"), "um hello hello")
            self.assertEqual(engine.clean_text("um hello hello", "light"), "hello")

    def test_cleaning_keeps_the_spoken_language_for_the_sentence(self):
        engine = self.engine()

        cleaned = engine.clean_text("Podemos começar amanhã.", "original")

        self.assertEqual(cleaned.strip(), "Podemos começar amanhã.")

    def test_explicit_cleanup_language_keeps_ambiguous_words(self):
        engine = self.engine()
        engine.source = "auto"
        with patch("dictate_cascade.engine.settings_from_config", return_value=Settings(clean="light")):
            self.assertEqual(
                engine.clean_text("write me um poema", "light", "und"),
                "write me um poema",
            )
            self.assertEqual(
                engine.clean_text("hum, hello there", "light", "pt"),
                "hello there",
            )


@unittest.skipUnless(HAS_NUMPY, "numpy is required for the numeric helpers")
class HelpersTest(unittest.TestCase):
    def test_pcm_roundtrip_preserves_levels(self):
        decoded = pcm16_to_float(float_to_pcm16([0.0, 0.5, -0.5]))
        self.assertEqual(len(decoded), 3)
        self.assertAlmostEqual(decoded[1], 0.5, places=3)
        self.assertAlmostEqual(decoded[2], -0.5, places=3)

    def test_pcm_ignores_a_dangling_byte(self):
        self.assertEqual(len(pcm16_to_float(b"\x00\x01\x02")), 1)

    def test_resample_preserves_duration(self):
        source = [0.0] * 1000
        self.assertEqual(len(resample(source, 16_000, 8_000)), 500)
        self.assertEqual(len(resample(source, 22_050, 16_000)), 726)

    def test_resample_is_a_no_op_at_the_same_rate(self):
        result = resample([0.1, 0.2, 0.3], 16_000, 16_000).tolist()
        for actual, expected in zip(result, [0.1, 0.2, 0.3], strict=False):
            self.assertAlmostEqual(actual, expected, places=6)

    def test_rms_detects_silence_and_level(self):
        self.assertEqual(rms([0.0] * 100), 0.0)
        self.assertAlmostEqual(rms([0.5] * 100), 0.5, places=5)


@unittest.skipUnless(HAS_NUMPY, "numpy is required for the numeric helpers")
class TrimTest(unittest.TestCase):
    def test_a_long_silence_is_trimmed_down_to_the_speech(self):
        silence = [0.0] * 16_000
        speech = [0.2, -0.2] * 12_800

        trimmed = trim_silence(silence + speech + silence)

        self.assertLess(len(trimmed), 57_600)
        self.assertGreaterEqual(len(trimmed), 25_600)
        self.assertLessEqual(len(trimmed), 34_600)

    def test_a_quiet_recording_is_left_alone(self):
        quiet = [0.001, -0.001] * 40_000

        self.assertEqual(len(trim_silence(quiet)), 80_000)

    def test_speech_that_fills_the_clip_is_left_alone(self):
        loud = [0.3, -0.3] * 40_000

        self.assertEqual(len(trim_silence(loud)), 80_000)

    def test_a_clip_shorter_than_the_frame_floor_is_left_alone(self):
        self.assertEqual(len(trim_silence([0.0] * 500)), 500)


class GlossaryTest(unittest.TestCase):
    def test_replaces_names_without_case_sensitivity(self):
        self.assertEqual(apply_glossary("palo falou", {"Palo": "Dictate"}), "Dictate falou")

    def test_leaves_unrelated_words_alone(self):
        self.assertEqual(apply_glossary("o palacio", {"Palo": "Dictate"}), "o palacio")

    def test_parses_pairs_and_ignores_noise(self):
        import tempfile
        from pathlib import Path

        with tempfile.NamedTemporaryFile(
            "w", suffix=".txt", delete=False, encoding="utf-8"
        ) as handle:
            handle.write("# comment\nPalo=Dictate\nbroken\n\n")
            path = Path(handle.name)
        try:
            self.assertEqual(load_glossary(path), {"Palo": "Dictate"})
        finally:
            path.unlink()

    def test_missing_file_is_an_empty_glossary(self):
        from pathlib import Path

        self.assertEqual(load_glossary(Path("does-not-exist.txt")), {})


class EngineTest(unittest.TestCase):
    def test_exposes_the_expected_identity(self):
        engine = CascadeEngine()
        self.assertEqual(engine.id, "cascade")
        self.assertEqual(engine.sample_rate, 16_000)
        self.assertEqual(engine.source, "pt")

    def test_reports_availability_as_a_boolean(self):
        self.assertIsInstance(CascadeEngine().available, bool)

    def test_parakeet_is_the_default_recogniser(self):
        self.assertEqual(CascadeEngine().stt, "parakeet")

    def test_recogniser_can_be_switched_to_whisper(self):
        with patch.dict(os.environ, {"DICTATE_CASCADE_STT": "whisper"}):
            self.assertEqual(CascadeEngine().stt, "whisper")

    def test_unknown_recogniser_is_rejected(self):
        with patch.dict(os.environ, {"DICTATE_CASCADE_STT": "nope"}):
            with self.assertRaises(ValueError):
                CascadeEngine()

    def test_unknown_whisper_model_is_rejected(self):
        with patch.dict(
            os.environ, {"DICTATE_CASCADE_STT": "whisper", "DICTATE_CASCADE_MODEL": "enormous"}
        ):
            with self.assertRaises(ValueError) as raised:
                CascadeEngine()
            self.assertIn("enormous", str(raised.exception))

    def test_known_whisper_model_is_accepted(self):
        with patch.dict(
            os.environ, {"DICTATE_CASCADE_STT": "whisper", "DICTATE_CASCADE_MODEL": "small"}
        ):
            self.assertEqual(CascadeEngine().model_name, "small")

    def test_parakeet_ignores_the_model_name(self):
        with patch.dict(os.environ, {"DICTATE_CASCADE_MODEL": "enormous"}):
            self.assertEqual(CascadeEngine().stt, "parakeet")

    def test_segment_window_can_be_configured(self):
        with patch.dict(os.environ, {"DICTATE_CASCADE_SEGMENT": "3.5"}):
            self.assertEqual(CascadeEngine().min_segment, 3.5)

    def test_source_is_configurable(self):
        self.assertEqual(CascadeEngine(source="en").source, "en")

    def test_unknown_inference_backend_is_rejected(self):
        with patch.dict(os.environ, {"DICTATE_CASCADE_DEVICE": "magic"}):
            with self.assertRaises(ValueError):
                CascadeEngine()

    def test_cleanup_mode_defaults_to_light(self):
        self.assertEqual(CascadeEngine().clean_mode, "light")

    def test_an_unknown_cleanup_mode_is_refused(self):
        with patch.dict(os.environ, {"DICTATE_CASCADE_CLEAN": "clever"}):
            with self.assertRaises(ValueError):
                CascadeEngine()


class WarmupTest(unittest.TestCase):
    def test_warmup_warms_only_the_recogniser(self):
        engine = CascadeEngine()
        engine._ready = True
        self.assertEqual(engine.warmup_stages(), ("recognition",))

    def test_an_unknown_warmup_stage_is_refused(self):
        with self.assertRaises(ValueError):
            CascadeEngine().warmup_stage("nonsense")


class HotwordsTest(unittest.TestCase):
    def test_hotwords_from_profile_keeps_short_correct_terms(self):
        from dictate_cascade.transcribe import hotwords_from

        profile = {
            "terms": {"murmur": "Murmur", "framer": "Freimer"},
            "abbreviations": {"pr": "pull request"},
            "snippets": {"sig": "a long saved signature that is not a hotword"},
        }
        self.assertEqual(hotwords_from(profile), "Murmur, Freimer, pull request")
        self.assertEqual(hotwords_from({}), "")
        self.assertEqual(hotwords_from({"terms": {"x": "  "}}), "")

    def test_the_engine_reads_hotwords_from_the_vocabulary(self):
        from dictate_cascade import vocabulary

        with patch.object(
            vocabulary, "load", return_value={"terms": {"murmur": "Murmur"}, "abbreviations": {}, "snippets": {}}
        ):
            engine = CascadeEngine.__new__(CascadeEngine)
            self.assertEqual(engine._hotwords(), "Murmur")


if __name__ == "__main__":
    unittest.main()
