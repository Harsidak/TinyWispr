# Offline replay lab

[Why these cases](../../docs/competitive-research.md) · [What to test next](../../docs/product-opportunities.md) · [Live trial](../README.md) · [Full proposed protocol](../../docs/evaluation-protocol.md)

This developer tool runs the same Rust command planner, text cleanup, bundled aliases and rule-based formatter as TinyWispr. For WAV cases it also uses the production TinyASR decoder, gain and VAD. It does not start the tray, record audio, synthesize keypresses, write history or read your personal dictionary. It never executes planned actions. It is separate from the user installer.

## Run on Windows

From the repository root in PowerShell 7 with the [build prerequisites](../../docs/build.md) and cached dependencies, run

```powershell
cargo build --locked --offline --release --bin TinyWispr-Eval
./evals/replay/check.ps1
$exe = '.\target\release\TinyWispr-Eval.exe'
New-Item -ItemType Directory -Force .local | Out-Null
& $exe evals/replay/core.json > .local/before.json
(Get-Content .local/before.json -Raw | ConvertFrom-Json).overall
```

The compiled executable runs disconnected. The checked-in suite needs no model files. A clean build machine may need dependencies provisioned before going offline. The Windows workflow runs the checks after building. Keep reports outside source control in the ignored .local directory.

**Exit codes** — 0 means all expected plans matched or the comparison detected no guarded regression. 1 means at least one mismatch or regression, with usable JSON on stdout. 2 means invalid input or setup failure. In that case discard the incomplete run. Check $LASTEXITCODE immediately after running. Use PowerShell 7 so redirected JSON is UTF-8.

## Replay your own approved files

Use existing, consented, mono 16 kHz signed PCM16 WAVs of at most 180 seconds each. Put them inside a local suite directory. Write .local/speech.json as UTF-8 without BOM and use opaque IDs. Example with one file named line01.wav in .local

```json
[
  {
    "id": "s01",
    "group": "fast",
    "wav": "line01.wav",
    "spoken": "Please call Mira.",
    "expected": "Please call Mira.",
    "names": ["Mira", "Paul"]
  }
]
```

```powershell
$models = Join-Path $env:LOCALAPPDATA 'Programs\TinyWispr\models'
& $exe .local/speech.json $models > .local/speech-report.json
```

Use the actual local directory containing en-ru-uk.tzf and silero_vad.onnx if installed elsewhere. Model checksums are enforced by the engine. The suite itself contains references and may be sensitive. Keep inputs, models and reports on trusted local disks. Never put names in case IDs or group labels. Reports contain labels, fingerprints and scores. They are pseudonymous and can link repeated runs.

## Fixture contract

- The suite is a nonempty JSON array. Each object needs a unique id, a group, verbatim spoken text and intended expected text. IDs and groups allow ASCII letters, digits, hyphen and underscore up to 64 bytes. Up to 10,000 cases and 16 MB per manifest. No unknown fields.
- Without wav, spoken is a simulated ASR result. Optional segments are pairs of preceding quiet frames and text, e.g. `[[15,"press enter"]]`. One frame is 32 ms. Each segment has 20 synthetic voice frames. Join the strings with single spaces to obtain spoken. No segments means no timing evidence. These tests isolate the planner. They cannot establish acoustic recognition.
- enter, edited, undo_previous and blocked default to false. Expected line breaks use Windows CRLF. The check compares the full planned string and all four flags. Some commands have indistinguishable final effects. Use multi-segment tests to distinguish edits. For example, the suite exercises scratch followed by undo.
- names lists specific monitored spellings, including distractors. Count exact case-sensitive token occurrences in expected and predicted strings. A misplaced name may still match the count. Exact text checks catch that change. Unlisted names are invisible to this metric.
- WAVs resolve under the manifest directory. Each case gets a fresh decoder with the bundled starter words. Replay sends 320-sample chunks as fast as possible. No real-time pacing, preview worker, microphone capture, OS insertion or external editor is involved.

## Interpret a report

Every case has word alignment counts, exact document match, plan flags summarized as action_ok and unexpected_enter, monitored name errors and optional timings. terminal_mark_or_case_only narrows a strict mismatch to ASCII case or trailing periods, exclamation marks and question marks. It never forgives it.

Group and overall WER pool edit counts over nonempty references. Raw WER includes WAVs only. Output WER spans both input types, so separate them by group. Raw values on text rows just compare a fixture with itself. Hyphens inside tokens survive, other punctuation generally splits tokens and ASCII case is ignored for WER. Empty intended spans contribute separately to empty_reference_insertions. A zero WER can coexist with the wrong paragraph or an unsafe action.

finish_us measures decoder finalization only. decode_us includes session setup, feeding and finalization. decode_rtf is cumulative decode time divided by audio duration. These exclude model loading and target insertion. Never compare them directly to live key-up latency. The median averages the central pair and p95 uses nearest rank. Tiny samples do not support tail claims.

## Compare two builds

```powershell
# After rebuilding the candidate, rerun the exact same input.
& $exe evals/replay/core.json > .local/after.json
& $exe compare .local/before.json .local/after.json
```

Suite fingerprints cover the original manifest bytes and ordered WAV digests. Reformatting JSON changes the fingerprint. Compare requires matching IDs, reference sizes, groups and timings availability. It reports fixed and regressed IDs, action and name regressions, cases gaining or losing words, and median paired finish-time difference in microseconds. Positive time means slower. Any newly failing case, extra final word errors on a case, new action failure or increased name misses/extras returns 1. A stable failure remains a failure in each individual report. Compare does not gate latency, raw-only changes or statistical significance.

## First local verification

The 39 public cases passed. The smoke script separately checks duplicate rejection, a missing name, a deliberately broken action, privacy of report text, A/A pairing and a mismatched fingerprint. Three existing local WAV fixtures yielded zero word edits across 14 reference words, two strict matches and one case or sentence-ending mismatch. No unexpected Enter was planned. Those private files are excluded. This is a harness check only.

Next work includes a consented speaker panel, sealed prompts, live target verification, clipboard races, randomized repeated timing, confidence intervals and a native result viewer. The existing Voice Trial remains the live check. Neither test alone validates the entire Windows workflow.
