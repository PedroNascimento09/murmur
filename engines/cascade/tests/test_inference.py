# SPDX-License-Identifier: AGPL-3.0-only
import os
import sys
import tempfile
import types
import unittest
from pathlib import Path
from unittest.mock import patch

from dictate_cascade import CascadeEngine


class FakeRecogniser:
    calls = []
    fail = ()

    @classmethod
    def reset(cls, fail=()):
        cls.calls = []
        cls.fail = fail

    @classmethod
    def from_transducer(cls, **kwargs):
        provider = kwargs.get("provider", "cpu")
        cls.calls.append(provider)
        if provider in cls.fail:
            raise RuntimeError(f"the {provider} provider is not in this build")
        return "parakeet recogniser"


class FakeWhisper:
    calls = []
    fail = ()

    @classmethod
    def reset(cls, fail=()):
        cls.calls = []
        cls.fail = fail

    def __init__(self, model, device="cpu", compute_type="int8", cpu_threads=4):
        FakeWhisper.calls.append((device, compute_type))
        if device in FakeWhisper.fail:
            raise RuntimeError(f"cuda is not available to this whisper build")


def engine(stt, requested, model="base"):
    instance = CascadeEngine.__new__(CascadeEngine)
    instance.stt = stt
    instance.model_name = model
    instance.threads = 2
    instance.device_requested = requested
    instance.device = "cpu"
    instance.device_note = ""
    instance._stt = None
    return instance


class InferenceBackendTest(unittest.TestCase):
    def setUp(self):
        FakeRecogniser.reset()
        FakeWhisper.reset()
        self.sherpa = types.SimpleNamespace(
            OfflineRecognizer=types.SimpleNamespace(from_transducer=FakeRecogniser.from_transducer)
        )
        self.whisper = types.SimpleNamespace(WhisperModel=FakeWhisper)
        self.models = tempfile.TemporaryDirectory()
        self.addCleanup(self.models.cleanup)
        for name in ("encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt"):
            Path(self.models.name, name).write_bytes(b"")

    def load(self, instance, sherpa=True):
        modules = {"faster_whisper": self.whisper}
        if sherpa:
            modules["sherpa_onnx"] = self.sherpa
        with patch.dict(sys.modules, modules):
            with patch("dictate_cascade.engine.PARAKEET_DIR", Path(self.models.name)), patch(
                "dictate_cascade.warmup.PARAKEET_DIR", Path(self.models.name)
            ):
                return instance._load_stt()

    def test_cuda_is_asked_for_when_the_setting_asks_for_it(self):
        instance = engine("whisper", "cuda")

        self.load(instance, sherpa=False)

        self.assertEqual(instance.device, "cuda")
        self.assertEqual(FakeWhisper.calls, [("cuda", "float16")])

    def test_parakeet_asks_sherpa_for_directml(self):
        instance = engine("parakeet", "directml")

        self.load(instance)

        self.assertEqual(instance.device, "directml")
        self.assertEqual(FakeRecogniser.calls, ["directml"])

    def test_a_backend_that_cannot_start_falls_back_to_the_processor(self):
        FakeWhisper.reset(fail=("cuda",))
        instance = engine("whisper", "cuda")

        self.load(instance, sherpa=False)

        self.assertEqual(instance.device, "cpu")
        self.assertIn("cuda", instance.device_note)
        self.assertEqual([call[0] for call in FakeWhisper.calls], ["cuda", "cpu"])
        self.assertEqual(FakeWhisper.calls[1][1], "int8")

    def test_sherpa_falling_back_keeps_the_words_coming(self):
        FakeRecogniser.reset(fail=("cuda",))
        instance = engine("parakeet", "cuda")

        loaded = self.load(instance)

        self.assertEqual(loaded, "parakeet recogniser")
        self.assertEqual(instance.device, "cpu")
        self.assertEqual(FakeRecogniser.calls, ["cuda", "cpu"])

    def test_a_recogniser_without_the_backend_never_opens_a_gpu(self):
        instance = engine("parakeet", "vulkan")

        self.load(instance)

        self.assertEqual(instance.device, "cpu")
        self.assertEqual(FakeRecogniser.calls, ["cpu"])
        self.assertIn("vulkan", instance.device_note)
        self.assertIn("processor", instance.device_note)

    def test_whisper_has_no_vulkan_backend(self):
        instance = engine("whisper", "vulkan")

        self.load(instance, sherpa=False)

        self.assertEqual(instance.device, "cpu")
        self.assertEqual(FakeWhisper.calls, [("cpu", "int8")])
        self.assertIn("vulkan", instance.device_note)

    def test_the_processor_is_not_a_fallback(self):
        instance = engine("whisper", "cpu")

        self.load(instance, sherpa=False)

        self.assertEqual(instance.device, "cpu")
        self.assertEqual(instance.device_note, "")
        self.assertEqual(FakeWhisper.calls, [("cpu", "int8")])

    def test_an_unknown_backend_is_refused_before_any_model(self):
        with patch.dict(os.environ, {"DICTATE_CASCADE_DEVICE": "rocm"}):
            with self.assertRaises(ValueError) as failure:
                CascadeEngine(source="pt")
        self.assertIn("rocm", str(failure.exception))


if __name__ == "__main__":
    unittest.main()
