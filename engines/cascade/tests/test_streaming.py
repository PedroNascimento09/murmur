# SPDX-License-Identifier: AGPL-3.0-only
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from dictate_cascade import streaming
from dictate_cascade.streaming import (
    StabilityPolicy,
    StreamingSession,
    TextEvent,
    agreement,
    common_prefix,
)


class FakeClock:
    def __init__(self):
        self.now = 0.0

    def __call__(self):
        self.now += 0.01
        return self.now


class Scripted:
    def __init__(self, replies):
        self.replies = list(replies)

    def __call__(self, samples):
        if not self.replies:
            return ""
        return self.replies.pop(0)


class AgreementTest(unittest.TestCase):
    def test_counts_the_shared_start(self):
        self.assertEqual(common_prefix(["a", "b", "c"], ["a", "b", "d"]), 2)
        self.assertEqual(agreement([["a", "b"], ["a", "b", "c"]]), 2)

    def test_a_single_hypothesis_agrees_with_itself(self):
        self.assertEqual(agreement([["a", "b"]]), 2)

    def test_disagreement_stops_the_count(self):
        self.assertEqual(agreement([["a", "b"], ["a", "c"]]), 1)
        self.assertEqual(agreement([["a"], ["b"]]), 0)

    def test_no_hypotheses(self):
        self.assertEqual(agreement([]), 0)


class TextEventTest(unittest.TestCase):
    def test_rejects_an_unknown_state(self):
        with self.assertRaises(ValueError):
            TextEvent("guess", "text", 0, 0)

    def test_serialises(self):
        event = TextEvent("partial", "bom dia", 1200, 310)
        self.assertEqual(
            event.as_dict(),
            {"state": "partial", "text": "bom dia", "audio_ms": 1200, "latency_ms": 310},
        )


class StabilityPolicyTest(unittest.TestCase):
    def test_rejects_a_window_of_one(self):
        with self.assertRaises(ValueError):
            StabilityPolicy(rounds=1)

    def test_names_the_policy(self):
        self.assertEqual(StabilityPolicy().policy, "local-agreement")

    def test_reports_every_changed_hypothesis_as_partial(self):
        policy = StabilityPolicy()
        events = policy.observe(["bom"], 500, 40)
        self.assertEqual([event.state for event in events], ["partial"])

    def test_repeats_the_same_text_without_a_new_partial(self):
        policy = StabilityPolicy()
        policy.observe(["bom"], 500, 40)
        partials = [
            event for event in policy.observe(["bom"], 900, 40) if event.state == "partial"
        ]
        self.assertEqual(partials, [])

    def test_two_agreeing_hypotheses_confirm_the_prefix(self):
        policy = StabilityPolicy(rounds=2)
        self.assertEqual(
            policy.observe(["bom", "dia"], 500, 40),
            [TextEvent("partial", "bom dia", 500, 40)],
        )
        events = policy.observe(["bom", "dia"], 900, 40)
        self.assertEqual([event.text for event in events if event.state == "stable"], ["bom dia"])
        self.assertEqual(policy.confirmed, 2)

    def test_stable_text_is_emitted_once(self):
        policy = StabilityPolicy()
        policy.observe(["bom"], 500, 40)
        policy.observe(["bom"], 900, 40)
        self.assertEqual(policy.observe(["bom"], 1300, 40), [])

    def test_a_three_window_needs_three_hypotheses(self):
        policy = StabilityPolicy(rounds=3)
        policy.observe(["bom", "dia"], 500, 40)
        self.assertEqual([event.state for event in policy.observe(["bom", "dia"], 900, 40)], [])
        events = policy.observe(["bom", "dia"], 1300, 40)
        self.assertEqual([event.text for event in events if event.state == "stable"], ["bom dia"])

    def test_a_revision_does_not_confirm_new_words(self):
        policy = StabilityPolicy(rounds=2)
        policy.observe(["bom", "dia"], 500, 40)
        policy.observe(["bom", "dia"], 900, 40)
        events = policy.observe(["bom", "noite"], 1300, 40)
        self.assertEqual([event.state for event in events], ["partial"])
        self.assertEqual(policy.confirmed, 2)

    def test_growth_confirms_one_step_at_a_time(self):
        policy = StabilityPolicy(rounds=2)
        policy.observe(["bom"], 500, 40)
        first = policy.observe(["bom", "dia"], 900, 40)
        second = policy.observe(["bom", "dia"], 1300, 40)
        self.assertEqual([event.text for event in first if event.state == "stable"], ["bom"])
        self.assertEqual([event.text for event in second if event.state == "stable"], ["dia"])

    def test_final_is_always_reported(self):
        policy = StabilityPolicy()
        events = policy.finalize(["bom", "dia"], 2000, 60)
        self.assertEqual([event.state for event in events], ["final"])
        self.assertEqual(events[0].text, "bom dia")

    def test_final_reports_a_correction_when_confirmed_text_changed(self):
        policy = StabilityPolicy()
        policy.observe(["bom", "dia"], 500, 40)
        policy.observe(["bom", "dia"], 900, 40)
        events = policy.finalize(["boa", "noite"], 2000, 60)
        self.assertEqual([event.state for event in events], ["corrected", "final"])

    def test_a_final_matching_the_confirmed_text_is_not_a_correction(self):
        policy = StabilityPolicy()
        policy.observe(["bom", "dia"], 500, 40)
        policy.observe(["bom", "dia"], 900, 40)
        events = policy.finalize(["bom", "dia"], 2000, 60)
        self.assertEqual([event.state for event in events], ["final"])

    def test_silent_segment_produces_no_event(self):
        self.assertEqual(StabilityPolicy().finalize([], 2000, 60), [])

    def test_reset_clears_the_state(self):
        policy = StabilityPolicy()
        policy.observe(["bom"], 500, 40)
        policy.observe(["bom"], 900, 40)
        policy.reset()
        self.assertEqual(policy.confirmed, 0)
        self.assertEqual([event.state for event in policy.observe(["bom"], 500, 40)], ["partial"])


class StreamingSessionTest(unittest.TestCase):
    def session(self, replies, **kwargs):
        kwargs.setdefault("sample_rate", 1000)
        kwargs.setdefault("decode_every", 0.5)
        kwargs.setdefault("min_audio_seconds", 0.5)
        kwargs.setdefault("segment_seconds", 5.0)
        return StreamingSession(Scripted(replies), clock=FakeClock(), **kwargs)

    def test_waits_for_the_minimum_audio(self):
        session = self.session(["bom dia"])
        self.assertEqual(session.feed([0.0] * 300), [])

    def test_decodes_once_the_cadence_is_reached(self):
        session = self.session(["bom dia"])
        events = session.feed([0.3] * 500)
        self.assertEqual([event.state for event in events], ["partial"])

    def test_does_not_decode_twice_within_the_same_cadence(self):
        session = self.session(["bom dia", "bom dia"])
        session.feed([0.3] * 500)
        self.assertEqual(session.feed([0.3] * 400), [])
        self.assertEqual(session.audio_ms, 900)

    def test_silence_alone_does_not_decode(self):
        session = self.session(["bom dia", "bom dia"])
        self.assertEqual(session.feed([0.0] * 900), [])
        self.assertEqual(session.feed([0.0] * 900), [])
        self.assertEqual(session.audio_ms, 1800)

    def test_one_decode_covers_speech_followed_by_silence(self):
        session = self.session(["bom dia", "second reply"])
        session.feed([0.3] * 500)
        self.assertEqual(session.feed([0.0] * 400), [])
        self.assertEqual(session.audio_ms, 900)

    def test_close_returns_a_final_and_clears_the_segment(self):
        session = self.session(["bom dia", "bom dia"])
        session.feed([0.0] * 500)
        events = session.close()
        self.assertEqual([event.state for event in events], ["final"])
        self.assertEqual(session.audio_seconds, 0.0)

    def test_close_before_the_minimum_audio_returns_nothing(self):
        session = self.session(["bom dia"])
        session.feed([0.0] * 200)
        self.assertEqual(session.close(), [])
        self.assertEqual(session.audio_seconds, 0.2)

    def test_a_long_segment_closes_itself(self):
        session = self.session(["bom dia", "bom dia", "bom dia"], segment_seconds=1.0)
        events = session.feed([0.0] * 500)
        events += session.feed([0.0] * 500)
        self.assertIn("final", [event.state for event in events])
        self.assertEqual(session.audio_seconds, 0.0)

    def test_silence_closes_the_sentence_before_the_cap(self):
        session = self.session(["bom dia", "bom dia", "bom dia"], silence_seconds=0.2)
        session.feed([0.3] * 500)
        events = session.feed([0.0] * 500)
        self.assertIn("final", [event.state for event in events])
        self.assertEqual(session.audio_seconds, 0.0)

    def test_closing_on_silence_reuses_the_last_hypothesis(self):
        session = self.session(["bom dia", "bom dia"], silence_seconds=0.2)
        session.feed([0.3] * 500)
        events = session.feed([0.0] * 500)
        self.assertEqual([event.text for event in events if event.state == "final"], ["bom dia"])

    def test_close_after_new_speech_listens_again(self):
        session = self.session(["bom dia", "bom dia, tudo bem"], silence_seconds=0.9)
        session.feed([0.3] * 500)
        session.feed([0.3] * 100)
        events = session.close()
        self.assertEqual(
            [event.text for event in events if event.state == "final"], ["bom dia, tudo bem"]
        )

    def test_silence_before_any_speech_does_not_close_anything(self):
        session = self.session([], silence_seconds=0.2)
        self.assertEqual(session.feed([0.0] * 500), [])

    def test_declares_reprocessing_and_the_policy(self):
        session = self.session(["bom dia"])
        self.assertEqual(session.mode, "stream")
        self.assertEqual(session.policy, "local-agreement")

    def test_a_finished_sentence_closes_sooner(self):
        session = self.session(
            ["bom dia.", "bom dia.", "bom dia."],
            silence_seconds=0.4,
            segment_seconds=30.0,
        )
        session.feed([0.3] * 500)
        events = session.feed([0.0] * 300)
        self.assertIn("final", [event.state for event in events])

    def test_a_mid_sentence_pause_does_not_cut_the_speaker_off(self):
        session = self.session(
            ["bom dia,", "bom dia,", "bom dia,"],
            silence_seconds=0.2,
            segment_seconds=30.0,
        )
        session.feed([0.3] * 500)
        events = session.feed([0.0] * 250)
        self.assertNotIn("final", [event.state for event in events])

    def test_a_joining_word_keeps_the_microphone_open(self):
        session = self.session(
            ["bom dia e", "bom dia e", "bom dia e"],
            silence_seconds=0.2,
            segment_seconds=30.0,
        )
        session.feed([0.3] * 500)
        events = session.feed([0.0] * 250)
        self.assertNotIn("final", [event.state for event in events])

    def test_end_silence_never_drops_below_the_floor_or_above_the_cap(self):
        self.assertEqual(streaming.end_silence_seconds(0.45, []), 0.45)
        self.assertEqual(streaming.end_silence_seconds(0.45, ["fim?"]), 0.27)
        self.assertEqual(streaming.end_silence_seconds(0.2, ["fim."]), 0.2)
        self.assertEqual(streaming.end_silence_seconds(1.4, ["fim,"]), 1.5)
        self.assertEqual(streaming.end_silence_seconds(0.4, ["e"]), 0.6)


class TimedScripted:
    def __init__(self, replies):
        self.replies = list(replies)
        self.sizes = []

    def __call__(self, samples):
        self.sizes.append(len(samples))
        if not self.replies:
            return "", []
        return self.replies.pop(0)


def words(*pairs):
    return [{"word": word, "start": start, "end": end} for word, start, end in pairs]


class StreamingCommitTest(unittest.TestCase):
    def session(self, replies, **kwargs):
        script = TimedScripted(replies)
        kwargs.setdefault("sample_rate", 1000)
        kwargs.setdefault("decode_every", 0.5)
        kwargs.setdefault("min_audio_seconds", 0.5)
        kwargs.setdefault("segment_seconds", 5.0)
        session = StreamingSession(
            lambda samples: "",
            transcribe_timed=script,
            clock=FakeClock(),
            **kwargs,
        )
        return session, script

    def test_agreed_words_drop_their_audio_from_the_next_decode(self):
        session, script = self.session(
            [
                ("bom dia", words(("bom", 0.0, 0.2), ("dia", 0.25, 0.45))),
                ("bom dia", words(("bom", 0.0, 0.2), ("dia", 0.25, 0.45))),
                ("tudo bem", words(("tudo", 0.1, 0.3), ("bem", 0.4, 0.8))),
            ]
        )
        session.feed([0.3] * 500)
        session.feed([0.3] * 500)
        events = session.feed([0.3] * 500)

        self.assertEqual(script.sizes[0], 500)
        self.assertEqual(script.sizes[1], 1000)
        self.assertEqual(script.sizes[2], 970)
        self.assertEqual([(event.state, event.text) for event in events], [("partial", "bom dia tudo bem")])

    def test_the_final_text_keeps_the_committed_words(self):
        session, _script = self.session(
            [
                ("bom dia", words(("bom", 0.0, 0.2), ("dia", 0.25, 0.45))),
                ("bom dia", words(("bom", 0.0, 0.2), ("dia", 0.25, 0.45))),
                ("tudo bem", words(("tudo", 0.1, 0.3), ("bem", 0.4, 0.8))),
                ("tudo bem", words(("tudo", 0.1, 0.3), ("bem", 0.4, 0.8))),
            ]
        )
        session.feed([0.3] * 500)
        session.feed([0.3] * 500)
        session.feed([0.3] * 500)
        events = session.close()

        self.assertEqual([(event.state, event.text) for event in events], [("final", "bom dia tudo bem")])

    def test_without_word_times_the_whole_window_is_kept(self):
        session, script = self.session(
            [
                ("bom dia", []),
                ("bom dia", []),
            ]
        )
        session.feed([0.3] * 500)
        session.feed([0.3] * 500)

        self.assertEqual(script.sizes, [500, 1000])

    def test_silence_closes_with_the_committed_words(self):
        session, _script = self.session(
            [
                ("bom dia", words(("bom", 0.0, 0.2), ("dia", 0.25, 0.45))),
                ("bom dia", words(("bom", 0.0, 0.2), ("dia", 0.25, 0.45))),
            ],
            silence_seconds=0.2,
        )
        session.feed([0.3] * 500)
        session.feed([0.3] * 500)
        events = session.feed([0.0] * 500)

        self.assertEqual([(event.state, event.text) for event in events], [("final", "bom dia")])


if __name__ == "__main__":
    unittest.main()
