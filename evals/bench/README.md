# Offline model comparison

The benchmark compares complete local text pipelines on a fixed acoustic input. No cloud transcription, API account, microphone or saved WAV files are required. This is a developer tool for Windows. It does not switch the dictation app's default engine.

## Setup

Build the [offline evaluator](../replay/README.md) with cached Rust dependencies. Use Python 3.11 or newer and two enabled English Windows desktop voices. Supply local files in an ignored directory, by default `.local/bench-kit` at the repository root.

| File | Purpose |
|---|---|
| runtime/llama-server.exe and companion DLLs | [llama.cpp Windows Vulkan build b13895](https://github.com/ggml-org/llama.cpp/releases/tag/b13895) |
| gemma-4-E2B-it-Q4_0.gguf | Quantized model from the [pinned ggml-org snapshot](https://huggingface.co/ggml-org/gemma-4-E2B-it-GGUF/tree/2a8538c2e2d4687953a86c422c7c623cfd022880) |
| mmproj-gemma-4-E2B-it-BF16.gguf | Matching audio projector from that same snapshot |

The script checks both model digests before inference. Verify the Windows runtime archive against the release SHA-256 before extraction. Review the model and runtime licenses separately. No weights or runtime binaries are distributed here.

From the repository root in PowerShell 7, set the model path to the folder with TinyASR and Silero.

```powershell
$models = Join-Path $env:LOCALAPPDATA 'Programs\TinyWispr\models'
cargo build --offline --locked --release --bin TinyWispr-Eval
python -B evals/bench/bench.py --models $models --modes Gemma TinyASR Hybrid
```

The printed run directory contains benchmark.json. Use the exact printed directory to render a report. The optional base can be a previously generated offline dashboard that does not yet include the model panel.

```powershell
python -B evals/bench/dashboard.py .local/benchmarks/RUN/benchmark.json
```

Add `--smoke` to the benchmark for an abbreviated functionality check. Partial runs and smoke runs cannot produce a three-system comparison.

## Measurement contract

- Windows desktop synthesis creates the English text bank once in memory. Use normal and faster synthesis plus a matched normal signal attenuated by 24 dB. These are volume controls, **not real whispers**. Technical words, names and literal phrases round out 60 speech clips. One separate silence control measures invented words. This is a diagnostic sample with repeated wording and synthetic pronunciation, not a representative benchmark of users.
- All systems receive the same shuffled buffers. The Rust worker confirms the input digest. Direct Gemma gets the same WAV through a local audio request. Hybrid passes only TinyASR's raw transcript to Gemma, without an audio projector. It skips a blank draft. TinyASR alone uses the production cleanup planner. No actions are executed. None of the models receive the reference answer or personal vocabulary. TinyASR uses its bundled starter words.
- The evaluator is a persistent stdin/stdout worker. Gemma uses a short-lived authenticated llama.cpp process in offline mode on a random IPv4 loopback port with the browser UI disabled. The harness uses direct loopback connections, no proxies, and no remote model services. Each system has one excluded warm-up. Temperature is zero. A 72-token cap bounds generation. Check truncation, especially on silence.
- Time is warm wall-clock time from a complete in-memory WAV to returned text including transport. It excludes synthesis, model initialization, metric calculation and insertion. Streaming recognition can overlap speech in the real app. These results cannot establish live release-to-text delay. Report median, nearest-rank p95 and summed time divided by audio duration. Compare cold load separately.
- CPU milliseconds sum user and kernel time across worker processes. CPU time can exceed wall time. Memory is the maximum sampled working set and private bytes after calls. This can miss transient peaks. GPU memory is a device-wide delta from pre-load, not a precise process attribution. A blank GPU metric means unavailable. Close unrelated heavy applications before a run. Re-run in rotated orders before attributing small differences to a model.
- Word errors use edit distance on lowercased words, keeping internal hyphens. Punctuation and case matter for exact text. Names are case-sensitive monitored tokens. WER and latency summaries exclude the silence control. A failed worker stops the run. Review unfinished data rather than comparing different case sets.
- Only IDs, hashes, voice identifiers, counters and per-case metrics are written to the local result file. Keep reports private. Repeated runs are useful for timing sensitivity. They do not increase the number of independent speakers.
- To compare rotated passes, append --repeat path/to/second/benchmark.json --repeat path/to/third/benchmark.json to the dashboard command. Open Run order and variability to inspect each pass. The headline p95 is the median of individual pass p95 values.

## Personal microphone comparison on Windows

With the same local kit, run the following in PowerShell from the repository root. Use a fresh directory for a new trial. Omit the base argument only if the earlier comparison exists in the default location.

```powershell
python -B evals/bench/live.py --models $models --base .local/benchmarks/dashboard.html --directory .local/live-paired-80
```

Click Record, wait for Listening, read the displayed prompt in the indicated style and click Stop. Use Accept and next or Enter for a correctly read line, including recognition failures. Use Record again only for a misread or capture problem. The 80 takes include the original 60 and two extra rounds of the ten name prompts spoken quickly and whispered. Escape cancels capture. Reopen with the same command to resume. The trial uses the Windows default microphone. No transcripts are saved. Audio stays in memory unless you check Save accepted recordings before accepting a take. This writes one 16 kHz mono WAV per accepted line under recordings in the local trial directory. The checkbox resets when you reopen the trial. Keep scores and generated dashboards local.

The same WAV goes to both engines concurrently. The hybrid reuses TinyASR raw text and the same GPU worker after direct transcription. Timing starts on Stop button release and ends when the trial updates its text label and includes queueing. It excludes editor paste. CPU times cover inference workers only. Memory samples are shared across pipelines. Keep model files, hardware and microphone unchanged during a trial.

## Speculative decoding experiment

Run `python -B evals/bench/speculation.py` using the same local kit to compare ordinary audio decoding and three-token lookup with a four-token draft. The default uses the synthetic speech controls. A private trial directory can be supplied with `--trial` when it contains a verified reference-v1/index.json and recordings directory. Each prompts entry needs id, expected, optional names, and either a null wav or the basename of a canonical mono 16 kHz PCM16 WAV and its sha256. Keep references and recordings outside version control.

The four runs use baseline, lookup, lookup and baseline order. Check per-case output differences, wall time, prompt and generation timings and missing telemetry in the ignored local folder. Output text is compared in memory only. These results apply to short audio transcription on this runtime. Dedicated model drafters and text editing require separate experiments.

## Scoring contract v1

Run `python -B -m unittest discover -s evals/bench` and `cargo test --offline --locked --release --test replay_score`. Windows replay checks exercise both. Python uses Unicode lowercase and keeps single internal hyphens. Rust replay compares ASCII case-insensitively and keeps runs of internal hyphens. Both split apostrophes and underscores and preserve numeric spelling. Keep these historical policies separate when comparing scores. Name matching is case-sensitive. Python counts exact name tokens. Rust replay counts named spans. Exact text preserves punctuation.

Pool edits over reference words. Speech-only summaries exclude silence insertions and retain them separately as silence_words. With no speech, the denominator is zero and rates, latency and CPU summaries are null. Never interpret these as perfect recognition. Empty speech predictions remain failures. Reject negative counts, impossible name counts, zero durations and invalid timing samples. A new scorer digest means a new live trial directory. Preserve prior reports.
