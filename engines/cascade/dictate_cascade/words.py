# SPDX-License-Identifier: AGPL-3.0-only
"""Word times from the pieces a recogniser reports.

The transducer reports one piece per token with its start, and a piece that
begins with the SentencePiece marker opens a word. Faster Whisper reports whole
words already, so it only needs the fields renamed.
"""

PIECE = "\u2581"
FRAME = 0.04


def merge(tokens, starts, durations=None):
    merged = []
    for index, token in enumerate(tokens):
        start = float(starts[index]) if index < len(starts) else 0.0
        piece = str(token).replace(PIECE, "")
        if not piece.strip():
            continue
        begins = str(token).startswith((PIECE, " ")) or not merged
        if begins:
            merged.append([piece.strip(), start, index])
        else:
            merged[-1][0] += piece
            merged[-1][2] = index
    words = []
    for word, start, last in merged:
        end = None
        if durations is not None and last < len(durations):
            base = float(starts[last]) if last < len(starts) else start
            end = base + float(durations[last])
        elif last + 1 < len(starts):
            end = float(starts[last + 1])
        if end is None:
            end = start + FRAME
        words.append({"word": word, "start": round(start, 3), "end": round(max(end, start), 3)})
    return words


def from_aligned(segments):
    words = []
    for segment in segments:
        for word in segment.get("words") or []:
            text = str(word.get("word", "")).strip()
            if not text:
                continue
            start = float(word.get("start", 0.0) or 0.0)
            end = float(word.get("end", start) or start)
            words.append({"word": text, "start": round(start, 3), "end": round(max(end, start), 3)})
    return words


def from_chunks(chunks):
    words = []
    for chunk in chunks:
        text = str(chunk.get("text", "")).strip()
        if not text:
            continue
        stamp = chunk.get("timestamp") or (0.0, None)
        start = float(stamp[0] or 0.0)
        end = stamp[1]
        end = float(end) if end is not None else start + FRAME
        words.append({"word": text, "start": round(start, 3), "end": round(max(end, start), 3)})
    return words


def from_whisper(segments):
    words = []
    for segment in segments:
        for word in getattr(segment, "words", None) or []:
            text = str(getattr(word, "word", "")).strip()
            if not text:
                continue
            start = float(getattr(word, "start", 0.0) or 0.0)
            end = float(getattr(word, "end", start) or start)
            words.append({"word": text, "start": round(start, 3), "end": round(max(end, start), 3)})
    return words
