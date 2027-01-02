# TinyWispr engineering decisions

[Roadmap #15](https://github.com/Harsidak/TinyWispr/issues/15) · [Reproducible experiment](../training/README.md) · [Evaluation protocol](evaluation-protocol.md) · [Dataset review](speech-data.md)

**Keep TinyASR as the shipping engine while testing alternatives.** A narrow cleanup win is insufficient evidence to require a resident language model. The key question is where the correct information disappears. Once the transcript is blank, a text refiner cannot hear the missing sounds.

## First decide what failed

| Observation | Counterfactual test on one fixed input | Action if confirmed |
|---|---|---|
| Whisper produces no words | Compare capture, VAD boundaries and complete uncropped audio. Use silence, fan and keyboard controls. | Change endpointing or input gain before touching model weights. Preserve a bounded pre-roll and final consonants. |
| Clean recording still fails | Compare full-context and streaming transcripts before cleanup. Label errors against what was actually spoken. | Prioritize acoustic adaptation for recurring deletions, substitutions and accent errors. |
| Name appears in a candidate but loses | Check whether the runtime exposes alternate hypotheses. Otherwise measure capitalization and substitutions in raw versus final text. | Start with user-confirmed aliases. Explore contextual biasing only if decoding exposes a suitable interface. |
| Correct raw text changes | Replay cleanup alone with frozen input. Include code, acronyms, dates and corrections. | Fix formatting, normalization or dictionary collisions. Retraining ASR would obscure the bug. |
| Text appears late | Compare capture end, VAD, decoding, finalization, cleanup, clipboard and editor acknowledgement timestamps. | Optimize the slowest measured stage. Isolated WAV throughput cannot stand in for release latency. |

## Track 1 · Model engineering

### The actual pack matters

The [English runtime config](https://huggingface.co/TelegramMessenger/TinyASR/blob/92e3cd22052e233b2eec70f91f5fafb6ceda338b/checkpoints/float32/en-ru-uk/config.json) describes TZF3 Zipformer with 32 shared symbols and three 1,024-token blocks. Keep **en,ru,uk** in order even for English-only transcripts. The [recipe](https://huggingface.co/TelegramMessenger/TinyASR/blob/92e3cd22052e233b2eec70f91f5fafb6ceda338b/train/recipes/zipformer_tdt.json) uses a causal transducer, context size 2, LSTM width 512, durations 0–4 and no CTC loss. This matches the checkpoint's decoder, joiner and duration tensors. [TDT](https://arxiv.org/abs/2304.06795) learns how many acoustic frames to advance alongside a label. Removing the duration head would change decoding.

The [official guide](https://huggingface.co/TelegramMessenger/TinyASR/blob/92e3cd22052e233b2eec70f91f5fafb6ceda338b/train/README.md) covers multiple architectures. The example shell script defaults to Zapformer. Explicitly select Zipformer. Use the original float32 master and its tokenizer. The dequantized EOU head is a separate asset. Verify endpoint behavior independently. No reason to reconstruct the encoder from the shipping pack.

### Experiment ladder

1. **Input and training check (#65–66).** Verify provenance, speaker splits, strict loading and finite training on a small character CTC head. This measures whether frozen features can support a supervised task. Its random head, targets and decoding differ from production. A falling objective only establishes that the pipeline trains.
2. **Supervised TDT adaptation (#67–68).** Prepare 16 kHz mono, punctuation-preserving English via upstream prepare_cuts.py. Reuse tokenizer, duration set and causal contexts. Build the upstream Linux environment with matching [k2](https://k2-fsa.github.io/k2/installation/from_source.html), [Icefall](https://github.com/k2-fsa/icefall), torch, torchaudio and CUDA. Record immutable versions and detected device capabilities. Run one forward/backward, inspect every loaded and missing key, then overfit a tiny training batch as a wiring test. Require a clean reset before the real run.
3. **Compare trainable regions.** Start with a frozen encoder and trainable decoder/joiner for lexical problems. For whispers try upper encoder blocks with lower layers frozen, then vary how much is unfrozen. Compare matched audio hours and optimizer updates. Preserve general speech through replay. Test 10%, 30% and 50% target sampling as experimental choices. Keep an unchanged baseline and identical normalization. Stop if ordinary speech drifts.
4. **Parameter-efficient adaptation.** Test LoRA on selected encoder projections versus direct updates of the same blocks. Merge deltas into a float checkpoint before quantization. [LoRA](https://arxiv.org/abs/2106.09685) reduces trainable state. It does not guarantee lower decoding latency. Small transducers can make adapter maintenance more costly than direct updates.
5. **Quantization and deployment.** Compare best dev checkpoint with cooldown averaging. Reapply the matching Zipformer QAT path only after float gains, inspect the frozen modules and export with the upstream support/export_tzf2.py. Test 4-bit group-64 and 8-bit joiner, decoder and embeddings against a higher precision control. Measure lost gains, model load, real-time factor, peak RAM, first partial, finalization, EOU, long utterances and both inference paths in [Rust](https://github.com/dkaraush/tinyasr). Keep an atomic model manifest and rollback to stock weights.

### When to try more expensive objectives (#69)

| Option | Evidence needed first | Main risk and decision |
|---|---|---|
| Knowledge distillation | A teacher that wins on the target slices. Check a stratified human sample including silence, accents and names. | [Distil-Whisper](https://arxiv.org/abs/2311.00430) shows an approach to filtering pseudo-labels. A different teacher and student tokenizer require sequence labels or an explicit alignment. Do not train on teacher guesses simply because they sound fluent. |
| Minimum word error training | Measure oracle WER among top candidates after supervised convergence. | [RNN-T MWER](https://arxiv.org/abs/2007.13802) optimizes expected edit risk. It cannot select missing candidates. Mix with the native loss and verify duration treatment for TDT. |
| Preference learning or RL | Reliable preferences, reproducible ranking, a meaningful held-out reward and an existing supervised baseline. | Optimize exact preservation of names, numbers and negation alongside edit cost. Penalize fabricated words and unsafe actions. Test length bias and reward gaming. No online weight updates from pasted text. |
| Training from scratch | Repeated architecture or tokenizer failures after adaptation, licensed multi-speaker coverage, a compute estimate and an export path. | First train a small streaming student with the production latency budget. A huge teacher is an optional offline labeling tool. Hundreds of billions of parameters would require about 50 GB per 100B just for ideal 4-bit weights before runtime memory. |

### Mixture of experts (#70)

Separate **sparse layers** inside one recognizer from **choosing a pipeline** for an utterance. [Switch Transformers](https://arxiv.org/abs/2101.03961) motivates conditional compute. [Streaming MoE Conformer](https://arxiv.org/abs/2305.15663) and [U2++ MoE](https://arxiv.org/abs/2404.16407) study speech tasks. Their hardware, scale and training distribution cannot predict one Windows microphone.

* Model experiment: dense baseline versus top-1 and top-2 routing in selected feed-forward blocks. Hold active compute or total weights constant in separate comparisons. Measure per-expert occupancy, entropy, overflow, dropped frames, routing changes across chunks, expert load stalls and tail latency. Reject any design that drops speech frames.
* Memory test: [Gemma 4](https://ai.google.dev/gemma/docs/core/model_card_4) 26B A4B is an MoE without native audio. Ideal 4-bit storage is about 13 GB even when only part of the network runs. Offloading adds traffic. E2B uses per-layer embeddings and supports audio. Keep it as a baseline without assuming it is the best multilingual ASR.
* Product experiment: measure an oracle selector on paired development data first. If the maximum gain is negligible, stop. Otherwise calibrate a cheap gate using available signals such as voiced duration, input level, empty output and disagreement between partial and final text. Never invent confidence scores. Route suspect acoustics to an **audio** model while consented input is still in RAM. Route purely editorial changes to deterministic rules first. Track false routes, routing fraction, cold-start cost, residual WER, exact names and p95 at several thresholds. Never execute commands from generated text.

## Track 2 · Application engineering

### Decompose the delay (#48, #50, #71, #72)

Instrument a monotonic event timeline from physical release through final PCM, recognizer result, optional edit, clipboard swap, target insertion and restoration. Report p50, p95, worst case, timeouts and cancellations. Compare cold launch, warm idle and sustained use on battery and mains. Record process priority, power mode, model checksum, backend, GPU, driver, threads and peak worker memory. Log counters without dictated text.

| Candidate | Experiment | Reject when |
|---|---|---|
| Streaming TinyASR | Decode stable chunks while the key is held. Keep a bounded ring and trailing context, flush at release and compare final context against the one-shot control. | Dropped consonants, unstable words, leaked text on cancel or high idle cost. |
| Adaptive input | Cross gain, VAD threshold, pre-roll and hangover using raw, quiet, whispered, fan and silent fixtures. Apply gain before clipping checks only in a separate processing branch. | More false commands or silence hallucinations, worse normal WER or clipped peaks. |
| Local Gemma server | Compare llama.cpp Vulkan, CUDA and CPU with identical weights, context, projector, one slot, deterministic decoding and disabled prompt reuse. Evaluate cold and warm lifecycles separately. | Higher tail delay, memory pressure that disrupts foreground apps, stale transcripts or a required online dependency. |
| Serving alternatives | Evaluate LiteRT-LM and Transformers first for feature support, then ONNX Runtime or TensorRT only with validated audio preprocessing. vLLM is a throughput comparator on Linux. | Assumed Windows support, incompatible audio projector, different quantization hidden inside timing comparisons, or a background service that survives exit. |

### Speculative decoding

[Leviathan et al.](https://proceedings.mlr.press/v202/leviathan23a) verify proposed tokens against a target. The benefit depends on accepted tokens per verification and relative draft cost. [Google’s MTP report](https://blog.google/innovation-and-ai/technology/developers-tools/multi-token-prediction-gemma-4/) concerns token generation. Audio encoding, prompt processing, queueing and pasting still take time. If generation occupies 30% of end-to-end time, even 3× faster generation yields only 1.25× total speedup before overhead.

1. Measure prompt and generation milliseconds, generated tokens, first-token latency and complete wall time. A short dictation may finish before drafting pays off.
2. Start with the existing [llama.cpp](https://github.com/ggml-org/llama.cpp/blob/master/docs/speculative.md) n-gram path. A/B/B/A sequence, same seed, WAV order and warmup. Set lookup length 3 and proposed span 4, one prior hit. Save numeric counters only. Report equal-output checks and uncertainty. No draft telemetry means acceptance is unknown.
3. Test prompt copying on longer cleanup inputs separately. Repetition can help lookup when raw text is present. Direct audio has no source transcript to copy.
4. Before downloading an assistant, verify exact E2B target, tokenizer, quantization, target hidden-state interface, KV ownership, projector support and backend compatibility. A generic draft-mtp flag alone does not establish Gemma compatibility. Evaluate supported MTP and an independent small drafter separately. Do not substitute a text-only benchmark.
5. For greedy decoding, check text and action equality. For sampling compare distributions over seeds. Report rejection overhead and memory along with accepted tokens. A speed win must survive a matched device trial with identical speech and user-visible finalization.

## Track 3 · Workflow intelligence

The [feature review](competitive-research.md) tracks behavior and public evidence. Adapt the interaction, never depend on a competitor service.

| Sequence | Scope | Verification |
|---|---|---|
| #39, #40, #42, #73 | User explicitly marks a correction in local history. Preview proposed alias and canonical spelling. Offer accept, reject and undo. Separate names from snippets. | No background keystroke collection. Reject empty, ambiguous, command-like or conflicting aliases. Delete and restore without reviving rejected suggestions. |
| #41, #43, #44, #74 | Per-app style and approved context limited to the active field. First prototype with manually supplied sample text. | Disable context on password fields, unsupported controls and focus changes. Clearing history must remove retained examples. |
| #45–47 | Preserve code and literal spans, then selected-text edits using a second explicit hotkey, local preview and undo. | No hidden reading of other windows. Cancel on changed selection. Test fabricated names, changed amounts, altered negation and accidental submission. |
| #21, #23, #53–56 | Evaluate correction-free use, task success and insertion reliability. | Measure rework, paste failures, lost clipboard formats, duplicate output, cancellation and recovery. Never infer acceptance merely from inactivity. |

## Promotion gates

Proposals for pre-registration, subject to measured variability. Select candidates on development data and freeze one configuration before final testing.

* Compare paired edits with a speaker and prompt clustered bootstrap. Publish denominators, empty outputs, distributions and effect sizes. Count name insertions separately. Keep repeated device runs together. Reject any claimed improvement based only on recycled tuning clips.
* Target a 10% relative reduction on the affected error slice with no more than 0.5 percentage points of ordinary WER regression. Require evidence across speakers and new prompt families. Report inconclusive when uncertainty spans material harm.
* Aim for at least 15% lower p95 for speed work with unchanged safety and no unexplained scoring drift. Predefine a memory ceiling for each device class. A local model remains optional if it exceeds the base footprint.
* Block release for accidental commands, cross-app insertion, private data leaving the device, failed rollback or an export that changes the tokenizer. Test the installed Windows artifact offline.

**Order of work.** Verify the data and training loop first. In parallel as separate experiments, characterize release latency and a cheap draft strategy. Then build target speech coverage and supervised adaptation. Only evaluate routing, MoE or reinforcement learning against those controls. Workflow learning can ship independently after explicit consent and deletion tests.
