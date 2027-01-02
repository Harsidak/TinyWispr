# Voice trial

[Run offline replay and regression checks](replay/README.md) · [Competitive research](../docs/competitive-research.md) · [Product priorities](../docs/product-opportunities.md)

Run **TinyWispr Voice Trial** from Start. Hold the displayed key for **one** sentence, wait for Listening, speak, release immediately and press Enter. Accept recognition mistakes, including blank output. Use Retry only for a misread. The trial saves scores after each accepted line. It does not write audio, recognized text or ordinary dictation history.

## Personal prototype results

One English speaker read the same 30 prompts twice, on separate takes. Six prompts per group. Each run included 231 reference words, 14 exact name mentions, one discarded misread and no unintended commands. The prototype had a personal dictionary and an optional GPU formatter. The public prompts substitute fictional names. **These are not accuracy guarantees or measurements of a fresh public install.**

| Final word errors | Words | Baseline | Retest |
|---|---:|---:|---:|
| Everyday | 46 | 5 | 4 |
| Names in sentences | 38 | 10 | 7 |
| Difficult English | 46 | 3 | 0 |
| Fast speech | 66 | 8 | 12 |
| Whispering | 35 | 28 | 15 |
| **All** | **231** | **54 (23.4%)** | **38 (16.5%)** |

| Metric | Baseline | Retest |
|---|---:|---:|
| Raw word errors | 58 | 45 |
| Misspelled or missing names | 8/14 | 6/14 |
| Successful insertions | 28 | 30 |
| Median delay | 203 ms | 203 ms |
| p95 delay | 313 ms | 375 ms |
| Worst delay | 438 ms | 422 ms |

The retest had fewer whisper errors and more fast-speech errors. The p95 delay also increased. Reading speed, microphone placement and background load can change results. Use held-out prompts and more speakers before drawing broader conclusions.

## Scoring

- Word error rate divides substitutions, deletions and insertions by reference word count. Word alignment ignores capitalization and most punctuation. A missing insertion counts as deleted words.
- Name scoring counts exact case-sensitive tokens, including hyphens. Extra name occurrences are reported separately.
- Delay runs from the Windows key-up timestamp to the trial editor repaint. Missing insertions have no latency sample. The p95 uses the nearest rank. This measures the trial editor, not arbitrary apps.
- To compare two runs, close the trial and rename `trial-current.json` to `trial-baseline.json` in the installation folder. Preserve a copy of any previous baseline and text report first. The next complete run adds a comparison to `Voice-trial-current-results.txt`.

[Trial source and prompts](trial/main.rs) · [Dictionary example](dictionary.example.json)
