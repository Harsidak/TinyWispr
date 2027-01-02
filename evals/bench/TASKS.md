# Correction-free completion and paired gates (#21, #22)

Offline, standard-library Python. Synthetic demos need no person, network or paid service.
Nothing here records keystrokes globally, polls the clipboard or watches other apps.

```powershell
python -B evals/bench/tasks.py demo      # synthetic #21 session with hand-counted expectations
python -B evals/bench/compare.py demo    # synthetic #22 scenarios with expected verdicts
python -B -m unittest discover -s evals/bench
```

## #21 Task trial (`tasks.py`)

**Flow.** `plan` counterbalances which condition each participant meets first (dictation or typing, alternating over participant and task). `run` opens a small window with a consent prompt, the intended message and one editable box. The participant presses Start, dictates (or types) into the box and presses Done, Gave up or Insertion failed. The runner sees only its own box. It records the first settled insertion (700 ms after the first change) separately from the final text, using `time.monotonic`. Sessions are written to `.local/` only. Paths elsewhere are refused.

**Denominator.** Every started attempt, including failed insertions, abandoned and unreviewed ones. Nothing is dropped to improve a rate.

**Statuses.**

| status | meaning |
|---|---|
| `correction_free` | completed, every critical fact present, reviewer says meaning is kept, final equals first insertion (surrounding whitespace ignored) |
| `repaired` | as above but the participant edited the first insertion |
| `wrong_final` | a critical fact (name, number, negation...) is missing, or the reviewer rejected it. An unchanged wrong answer lands here |
| `unreviewed` | completed with all facts present but no reviewer verdict. Never counted as success |
| `insert_failed`, `abandoned` | reported separately |
| `typed_ok` | typing baseline succeeded |

Critical facts are per-task strings matched on tokens, case-insensitively. They are exact, so "15" does not match "fifteen".

**Reported per condition and engine code:** counts for each status, success rate, median total seconds over completed attempts, repaired count, word and character edit effort, median correction seconds (first insertion to end) and first-condition counts. Paired against typing: matched pairs, pairs where both completed, and the median typing-minus-dictation seconds over completed pairs. Failures are excluded only from that timing difference. They stay in every rate.

**Blind review.** `sheet` writes a review sheet with shuffled codes, the intended text and the final text only. It omits condition, engine, first insertion and timings. The key is kept separately, and the sheet carries the key digest. `score` and `observe` reject reviews that don't match that digest, so scoring is locked to the sheet the reviewer saw. Engine codes appear only in the scored output.

**Validation (invalid input is never scored):** consent missing, duplicate attempt IDs, a duplicate participant/task/condition/engine attempt, unknown task, non-finite or non-monotonic timestamps, dictation without a first insertion, typing with one, a failed insertion that has a first insertion, missing final text, and incomplete dictation/typing pairs (override with `--allow-incomplete`).

```powershell
python -B evals/bench/tasks.py run tasks.json .local/tasks/p01.json --participant P01 --engine E1
python -B evals/bench/tasks.py sheet .local/tasks/p01.json tasks.json .local/tasks/sheet.json .local/tasks/key.json
# the reviewer fills {"key_sha256": ..., "reviews": [{"code": "R001", "meaning_ok": true}, ...]}
python -B evals/bench/tasks.py score .local/tasks/p01.json tasks.json .local/tasks/key.json .local/tasks/reviews.json
python -B evals/bench/tasks.py observe .local/tasks/p01.json tasks.json .local/tasks/key.json .local/tasks/reviews.json E1 .local/tasks/arm-e1.json --arm candidate
```

Task file: `[{"id":"T1","intended":"...","facts":["Priya","3 pm"]}]`.

**Tested vs untested.** Tested: scoring, validation, blinding and counterbalancing in unit tests. The Tk runner is driven by a scripted smoke test (`test_runner_gui.py`) that inserts text into its own box. **Not tested: a real person dictating with TinyWispr into the box on Windows.** Real Windows pass: start the TinyWispr tray app, run the `run` command, click into the box, hold the hotkey to dictate, press Done. Check that the first insertion, final text and outcome in the session file match what you did. Repeat with Insertion failed and Gave up. Note that the box must have focus. Any real results belong in `.local/` and never in Git.

## #22 Paired comparison (`compare.py`)

Input is two arm files of matched rows, including `tasks.py observe` output. Freeze the config first: `freeze` stores its SHA-256 and `compare` refuses a config that differs from the lock. Never tune a config on confirmation data.

**Rejected as invalid (nothing is scored):** different denominator policy, different split seals, duplicate or unpaired cases, a case whose speaker, prompt, input hash, split or group differs between arms, a row outside the frozen split or scoring version, and negative or non-numeric counts.

**Method.** Speakers are resampled with replacement as clusters, and all takes of a speaker move together. Percentile interval at the frozen confidence level, frozen seed and resample count. Pooled WER is errors over words across all rows. It is not an average of per-line percentages. Correction-free is the share of all started cases. Latency uses medians and nearest-rank p95 over rows that have a time.

**Decision per metric** (harm is positive when the candidate is worse, with a frozen margin): `improved` if the whole interval is below 0. `non_inferior` if the upper bound is within the margin. `regressed` if the lower bound exceeds the margin. Otherwise `inconclusive`. Fewer speakers than `min_speakers` (or `min_subgroup_speakers` for a subgroup), an undefined metric (no speech or no latency) or a single speaker is always `inconclusive`.

**Critical failures.** Any increase in the candidate's count is `regressed` with no interval needed. With zero events in both arms the report states the upper bound on the per-speaker rate (exact, `1 - alpha^(1/speakers)`). It is `non_inferior` only if that bound is within the margin. Zero events never mean zero risk.

**Verdict.** `reject` if any metric or adequately sized subgroup regressed. `inconclusive` if any metric is inconclusive. Otherwise `pass`, which means non-inferior within margins and not improved unless a metric says `improved`. Tiny subgroups are listed as inconclusive and a pass does not cover them. Exit code: 0 pass, 3 reject or inconclusive, 2 invalid.

```powershell
python -B evals/bench/compare.py freeze config.json config.lock.json
python -B evals/bench/compare.py compare config.json config.lock.json baseline.json candidate.json --json .local/result.json
```

Config keys: `seed`, `confidence`, `resamples`, `min_speakers`, `min_subgroup_speakers`, `split`, `scoring_version`, `denominator`, `metrics` (any of `wer`, `correction_free`, `critical`, `median_ms`, `p95_ms`), `margins`. See `DEMO_CONFIG` in `compare.py`. Its margins are for demonstration only. Choose real ones before collecting data.

**Limits.** The percentile bootstrap is approximate for few speakers, so the minimum-speaker rule matters. Latency medians are not paired per case. Subgroup results are many tests on one dataset, and nothing is adjusted for that. Speaker independence is only as good as the speaker IDs in the seal (`SPLITS.md`). One person's repeated takes are one speaker. Synthetic demos show the gates work and say nothing about TinyWispr quality.
