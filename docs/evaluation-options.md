# What to change once the evidence is in

[Research overview](evaluation-research.md) · [Study design](evaluation-study.md) · [Test protocol](evaluation-protocol.md)

**My first bet is a controlled comparison of capture, gain and text cleanup.** The original two runs differ most in deletions. A failed insertion can produce the same deletion score as a missed utterance. Buying a larger recognizer before separating these causes risks spending the entire latency budget on the wrong problem.

The following experiments are alternatives for approval. No candidate has been benchmarked here. Treat published results as hypotheses. Preserve the English-only offline path and keep the current CPU build available for rollback.

## Choose an experiment based on the failure

| Evidence | Cheapest informative comparison | Reject or redirect if… |
|---|---|---|
| First or last words disappear before decoding | Record frame counts and alignment in a controlled fixture. Vary pre-roll, chunking, end flush and release timing independently. | Audio is intact, latency grows, cancellation leaks text or unwanted background speech enters the buffer. |
| Real whispers fail despite intact audio | Compare identity, existing gain, bounded gain with noise floor, then optional denoising. Match normal, quiet, whispered and noise-only samples by speaker. | Noise produces words or actions, consonants vanish or normal speech declines. Keep command detection on the original stream as a control. |
| Fast speech regresses | Stratify by measured rate. Replay the same clip with alternate chunk sizes and decoder search budgets. Diagnose sample loss and queue backlog before trying tempo changes. | Improvements only appear on artificially accelerated audio or release delay increases. |
| Rare names sound close | Compare exact aliases, contextual fuzzy rules, phonetic candidates with abstention, then contextual decoder bias if supported. Vary distractors and out-of-list names. | Correct common words become names or private entries leak into logs. [Context bias research](https://arxiv.org/abs/2608.05759) |
| Correct text becomes wrong after cleanup | Feed gold and real transcripts through one transform at a time. Add literal controls for repetitions, corrections, initials, units and snippets. | Net WER improves while meaning or exact casing gets worse. Roll back the offending transform. |
| Lists look wrong | Compare rules alone, rules plus a local candidate ranker and an optional constrained local formatter. Verify item count, ordering, factual spans and deadline fallback. | New content, changed numbers, reorderings, late edits or commands generated from formatted text appear. |
| Good transcript, wrong field | Isolate target identity, caret, selection, UI privilege and app-specific delivery. Use a controlled editor before external apps. | A proposed retry risks duplicating partial input or editing a new target. Prefer recovery with explicit user control. |
| Tail latency regresses | Profile cold loading, decode backlog, lock contention, formatter readiness and target commit. Compare stage distributions on the same hardware. | Faster median hides slow long utterances, battery cost or dropped work. |

Use single-variable comparisons for explanation and a small factorial study where interactions matter. For example, cross gain on/off with dictionary on/off and standard/experimental decoding on the same clips. Estimate the gain effect within each decoder setting. Select on development results, then compare one frozen candidate with the baseline on the sealed set.

## Local engine choices

Use the existing [engine boundary](../src/engine.rs). Validate equivalent input framing, timing metadata, reset, cancellation, streaming behavior and offline packaging for each adapter. Preserve a real-time CPU-only track. A recognizer with no reliable word timing may be useful for a text benchmark while remaining unsuitable for pause-gated commands.

| Approach | Why compare it | Cost or decisive unknown |
|---|---|---|
| Bundled [TinyASR](https://github.com/dkaraush/tinyasr) and [Telegram models](https://huggingface.co/TelegramMessenger/TinyASR) | Current reference. Test supported search settings and compare precision variants where compatible. | Check the vendored revision and model hashes. Availability of a checkpoint does not guarantee a compatible training recipe or runtime. |
| [Moonshine](https://github.com/moonshine-ai/moonshine) | Candidate for short utterances and streaming latency | Verify Windows integration, long dictations, timestamps, idle load and model-specific terms. |
| [whisper.cpp](https://github.com/ggml-org/whisper.cpp) with small English checkpoints | Independent CPU recognition baseline with several model sizes | Measure windowing, delayed finalization, context repetition, silence behavior and quantization loss. |
| [Parakeet TDT](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2/blob/main/README.md) | Larger English comparator to estimate headroom | Establish Windows runtime and memory feasibility. Test as an offline lab comparator first. GPU results cannot replace CPU results. |
| Two-pass or routed ensemble | Try an alternate decoder for uncertain spans or use a larger model only as a lab teacher | Calibrate routing on held-out errors. Measure missed routes, wasted work, memory pressure and p95. Never revise text after delivery. |
| Optional local language model | Rank candidate layouts or propose bounded edits. Keep editable rewriting in a distinct opt-in mode. | Measure factual fidelity, abstention, availability by release and fallback quality. Do not let model output trigger keyboard actions. |

Run all engines on a shared raw recognition track, then a second track with the same TinyWispr cleanup where interfaces allow. Separately report each engine's preferred configuration. Pin runtime, quantization, threads, vocabulary, language, model version, concurrency and acceleration. Measure install bytes, installed size, peak RAM/VRAM, cold start, real-time factor, recognition, exact entities, silence, action timing and end-to-end task success. Check redistribution rights for code, weights and dependencies individually.

If a candidate exposes confidence, plot predicted confidence against observed correctness by subgroup. Compare risk at the same coverage, including rejected attempts. A high confidence threshold can improve accepted-only scores merely by refusing difficult users. Validate a route on unseen hardware and a separate development split before treating confidence as a decision input.

## Training spectrum

| Investment | Prerequisite | Evidence that justifies the next step |
|---|---|---|
| No training | Paired evidence for capture, rules, timing or packaging | Exhaust cheap fixes and rerun realistic negatives. |
| Small learned ranker or adapter | Recurrent, labelable errors, explicit permission to train and compatible model access | Beat deterministic rules on unseen speakers and vocabulary without damaging ordinary words. |
| Fine-tune a speech model | Licensed training audio, genuine whispers and natural fast speech, reproducible training stack | Improved speech slices survive general-domain and ordinary-voice regression tests. Keep evaluation-only voices excluded. |
| Distill a stronger teacher | Offline teacher advantage on the same tasks, permissible labels, quality filtering | Student keeps enough of the gain at acceptable CPU cost. Audit inherited errors. [Distil-Whisper](https://arxiv.org/abs/2311.00430) |
| Train a compact streaming model from scratch | Persistent architecture or licensing limitation, large diverse lawful corpus and independent evaluation team | Pilot a small [Conformer](https://arxiv.org/abs/2005.08100) with CTC or transducer decoding. Compare against tuned existing engines at equal runtime budgets. |
| Build a large speech foundation model | Several successful scaling pilots, distributed systems capability, curated data and a research budget | Require a new capability that survives transfer into a deployable student. [Whisper training study](https://arxiv.org/abs/2212.04356) and [OWSM](https://arxiv.org/abs/2401.16658) provide reference approaches. |

### What a 100–300 billion parameter option actually implies

For dense weights alone, decimal storage is parameter count × bits per parameter / 8. At 100B parameters that is **200 GB at 16 bits, 100 GB at 8 bits or 50 GB at 4 bits**. At 300B it is **600, 300 or 150 GB** respectively. Add quantization metadata, activations, caches, runtime and training state. Sparse experts reduce active computation in some designs while leaving weights to store or load. These numbers are lower bounds, not a hardware quote.

A research program could compare a large audio-text teacher against specialized streaming students. First train several small pilots at different data and compute budgets. Record licensed hours, deduplication, accelerator-hours, energy, failed runs and evaluator cost. Fit empirical scaling curves on held-out dictation and report uncertainty. Validate a prediction at the next size before committing to a larger run. Text-model scaling studies motivate measuring data and compute jointly. Their token ratios cannot be applied directly to speech. [Hoffmann et al.](https://arxiv.org/abs/2203.15556)

I would decline that investment today. The largest unknown is whether recognition, capture or delivery causes each failure. No current result establishes a benefit from increasing model size. Even a perfect teacher is useful to this project only if it improves local outcomes under the agreed constraints. Keep all inference local. No private speech should leave the machine or become training data by default.

## Decision record for each candidate

Record the hypothesis, observed failure stage, strongest alternative explanation, baseline hash, single change, study population, allowed training data, expected gain, maximum cost and stop condition before testing. Afterward append results by slice, confidence intervals, critical incidents, newly discovered blind spots and one decision from keep, revise, abandon or confirm independently. Leave the default unchanged when the evidence is insufficient.
