import re
from html import unescape
from pathlib import Path

END_OF_WORD = "</w>"
SPACE_BEFORE_PUNCTUATION = re.compile(r"\s+([.,!?;:%)…])")
SPACE_AFTER_OPENING = re.compile(r"([(\[{])\s+")
SPACE_BEFORE_APOSTROPHE = re.compile(r"\s+(')")
SPACE_INSIDE_QUOTE = re.compile(r"\s+(\.\.\.|\u2026)")
SPACE_INSIDE_CLOCK = re.compile(r"(\d)\s*([:.])\s*(\d{2})\b")
SPACE_BEFORE_END = re.compile(r"\s+([?!])")
UNITS = re.compile(r"\d+(?:[.,:]\d+)*|\w+|[^\w\s]", re.UNICODE)
KEEP = re.compile(r"^\d+(?:[.,:]\d+)*$")


class Bpe:
    def __init__(self, merges, vocabulary=()):
        self.ranks = {}
        for rank, merge in enumerate(merges):
            self.ranks[merge] = rank
        self.vocabulary = set(vocabulary)

    @classmethod
    def load(cls, path):
        text = Path(path).read_text(encoding="utf-8")
        merges = []
        for line in text.splitlines():
            if not line.strip() or line.startswith("#version"):
                continue
            left, _, right = line.partition(" ")
            merges.append((left, right))
        return cls(merges)

    def word(self, word):
        if not word:
            return []
        characters = list(word)
        pieces = tuple(characters[:-1]) + (characters[-1] + END_OF_WORD,)
        while len(pieces) > 1:
            best = None
            for index in range(len(pieces) - 1):
                pair = (pieces[index], pieces[index + 1])
                rank = self.ranks.get(pair)
                if rank is not None and (best is None or rank < best[0]):
                    best = (rank, pair)
            if best is None:
                break
            pair = best[1]
            merged = []
            index = 0
            while index < len(pieces):
                if (
                    index < len(pieces) - 1
                    and pieces[index] == pair[0]
                    and pieces[index + 1] == pair[1]
                ):
                    merged.append(pair[0] + pair[1])
                    index += 2
                else:
                    merged.append(pieces[index])
                    index += 1
            pieces = tuple(merged)
        joined = [piece[: -len(END_OF_WORD)] if piece.endswith(END_OF_WORD) else piece + "@@" for piece in pieces]
        if not self.vocabulary:
            return joined
        return [piece if piece in self.vocabulary else "<unk>" for piece in joined]

    def encode(self, text):
        tokens = []
        for word in UNITS.findall(text):
            tokens.extend(self.word(word))
        return tokens


def decode(tokens):
    text = ""
    for token in tokens:
        if token.endswith("@@"):
            text += token[:-2]
        elif token.endswith(END_OF_WORD):
            text += token[: -len(END_OF_WORD)] + " "
        else:
            text += token + " "
    text = unescape(text)
    text = SPACE_BEFORE_PUNCTUATION.sub(r"\1", text)
    text = SPACE_AFTER_OPENING.sub(r"\1", text)
    text = SPACE_BEFORE_APOSTROPHE.sub(r"\1", text)
    text = SPACE_INSIDE_QUOTE.sub(r"\1", text)
    text = SPACE_INSIDE_CLOCK.sub(r"\1\2\3", text)
    text = SPACE_BEFORE_END.sub(r"\1", text)
    return text.strip()


def vocabulary_beside(folder):
    folder = Path(folder)
    for base in (folder, folder.parent):
        for name in ("shared_vocabulary.json", "vocabulary.json"):
            candidate = base / name
            if candidate.is_file():
                return candidate
    return None
