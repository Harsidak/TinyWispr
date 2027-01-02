# Offline evaluation lab

[Open the dashboard](dashboard/index.html) · [Case banks](replay/DATASETS.md) · [Scoring guide](replay/README.md)

From the repository root, use PowerShell 7 with the [Windows build prerequisites](../docs/build.md) and cached dependencies.

```powershell
cargo build --release --offline --locked --bin TinyWispr-Eval
./evals/run.ps1 -Windows -Notepad -Open
```

Omit **-Windows** and **-Notepad** for the two text suites alone. Omit **-Open** to generate the report without launching a browser. Reports stay in the ignored **.local/evals** directory. Open the timestamped dashboard.html directly for a portable snapshot. The source HTML accepts local JSON files via Open reports or drag and drop. Download it before opening if browsing GitHub.

### Reading results

Select a run, click a group bar, then search case IDs or filter failures. For a before/after comparison, load the newer run first and select **Compare baseline** with an earlier JSON report from the same suite. Fixed and regressed mean a change in exact pass status. The [command line comparison](replay/README.md#compare-two-builds) also checks individual word, action and entity regressions.

- **Text** runs 39 core and 129 extended cases through real cleanup and action planning. They do not listen to the microphone.
- **Speech** requires a separate WAV replay. Add an existing report via `-Report .local/speech-report.json` or open it in the dashboard. Imported results are for inspection and do not affect the runner exit code. The optional 60-prompt template contains no recordings.
- **Windows** runs twenty tests on disposable Edit and RichEdit controls using production delivery. It checks Unicode, selection, line breaks, read-only and password fields, lost focus, invalid input and clipboard sequence changes. Other programs copying during a test can also change the sequence number. Clipboard contents are never read.
- **Notepad** opens a temporary marker in the system editor, validates the focused native control, replaces the selection, verifies text, undoes and checks restoration. The launcher skips an already running Notepad. Use an unlocked desktop and leave the test windows alone. If Windows withholds focus, click the test window within 25 seconds. A timeout may leave a scratch tab to close. Windows may keep recent-file metadata. Unsupported editors, background sessions or a focus change can prevent the check.
- The runner returns 0 for a passing run, 1 for failed cases and 2 for incomplete desktop probes. On setup errors review the emitted error. These probes time field operations only. They do not exercise the global shortcut, microphone, external browser editors, Office or a full release-to-paint cycle.

Keep real data out of Git. The generated HTML embeds scores, labels, hashes and IDs. Share only reviewed, anonymized reports. The dashboard uses no network assets, server or analytics.

## Matched audio and live trials

[Compare three local pipelines on identical audio](bench/README.md). This synthetic benchmark is separate from the live microphone trial.

For a 60-prompt live run with the new alignment checks, build the release trial and run the following in PowerShell 7.

```powershell
cargo build --offline --locked --release --bin TinyWispr-Trial
./evals/live.ps1 -Assets "$env:LOCALAPPDATA\Programs\TinyWispr" -Directory .local/live60-v2
```

Use the same directory to resume. Use a fresh directory for a new run. The assets directory must contain the installed models and dictionary. Optional First and Previous arguments accept earlier 30-line score files. No user recordings are saved. The report refreshes on disk and opens at completion.

Read only the sentence on the active trial screen. A strong match to another prompt or a very poor match pauses normal Enter acceptance. If you read the correct line, click to count the recognition mistake. Retry only when you actually misread. Repeated sentences in three speaking styles have different IDs but the recognizer cannot infer which style you intended. Legacy 60-line scores remain viewable and cannot be resumed in this version. Their original audio cannot be reconstructed.

## Voice trial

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
