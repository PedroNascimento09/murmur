# SPDX-License-Identifier: AGPL-3.0-only
import unittest
from types import SimpleNamespace

from dictate_cascade.words import FRAME, from_whisper, merge


class MergeTest(unittest.TestCase):
    def test_pieces_join_into_one_word_that_starts_at_the_first_piece(self):
        words = merge(["\u2581Hel", "lo"], [0.0, 0.08], [0.16, 0.08])
        self.assertEqual(words, [{"word": "Hello", "start": 0.0, "end": 0.16}])

    def test_every_marked_piece_opens_a_word(self):
        words = merge(["\u2581Good", "\u2581morning"], [0.0, 0.4], [0.4, 0.5])
        self.assertEqual([word["word"] for word in words], ["Good", "morning"])
        self.assertEqual(words[0]["end"], 0.4)

    def test_without_durations_a_word_ends_where_the_next_begins(self):
        words = merge(["\u2581one", "\u2581two"], [0.0, 0.5])
        self.assertEqual(words[0]["end"], 0.5)
        self.assertEqual(words[1]["start"], 0.5)

    def test_a_last_piece_without_a_time_still_has_a_length(self):
        words = merge(["\u2581last"], [])
        self.assertEqual(words[0]["end"] - words[0]["start"], FRAME)

    def test_nothing_readable_gives_no_words(self):
        self.assertEqual(merge([], []), [])
        self.assertEqual(merge(["\u2581"], [0.0]), [])


class WhisperTest(unittest.TestCase):
    def test_whisper_words_keep_their_own_times(self):
        segments = [
            SimpleNamespace(
                words=[
                    SimpleNamespace(word=" Hello", start=0.0, end=0.32),
                    SimpleNamespace(word=" there", start=0.32, end=0.7),
                    SimpleNamespace(word="  ", start=0.7, end=0.7),
                ]
            )
        ]
        words = from_whisper(segments)
        self.assertEqual([word["word"] for word in words], ["Hello", "there"])
        self.assertEqual(words[1]["end"], 0.7)

    def test_a_segment_without_words_adds_nothing(self):
        self.assertEqual(from_whisper([SimpleNamespace()]), [])


if __name__ == "__main__":
    unittest.main()
