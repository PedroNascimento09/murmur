# Benchmarks

Every claim about a language is limited to the models installed on the machine under test. Each claim names the languages and the measured result for each.

## How results are measured

- Recorded speech, one file per language, transcribed with the exact model build shipped in `catalog/models.json`.
- Metric: word error rate (WER) against a human transcript. Lower is better.
- Speed: real-time factor (RTF) on the test machine. Lower is better.

## Current results (local machine, recorded Portuguese speech)

| Model | WER | RTF | Languages measured |
| ----- | --- | --- | ------------------ |
| Parakeet TDT 0.6B v3 | 0.243 | 0.21 | pt |
| Whisper base | 0.377 | 0.24 | pt |

Do not claim results for languages that were not measured. Add a row only after running the model on that language's test file and publishing the result here.
