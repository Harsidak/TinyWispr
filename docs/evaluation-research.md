# How do we know TinyWispr got better?

[Measured trial](../evals/README.md) · [Study design](evaluation-study.md) · [Test protocol](evaluation-protocol.md) · [Engineering options](evaluation-options.md)

**Recommendation** — Keep TinyASR as the reference. Build a repeatable, offline comparison on identical audio, then verify the winner in real Windows fields with new speakers. Decide using the fraction of intended tasks completed correctly without repair, subject to safety, speed and subgroup checks. Use word errors to locate the cause.

Only the two prototype runs below have been measured here. Everything about a future study, thresholds or model comparisons is a proposal. No new voice collection, model training or app changes are required to read this plan.

## What the existing results actually say

I recomputed these counts from the two saved per-prompt score sets. The 30 prompts match by position. The recordings were separate takes. Both passes have 231 reference words. The [trial scorer](../evals/trial/main.rs) ignores most punctuation and ASCII case for words, checks exact name tokens separately and times the trial editor.

| Observation | First → second | What I would investigate |
|---|---:|---|
| Final substitution / deletion / insertion errors | 29 / 19 / 6 → 31 / 2 / 5 | Almost all the net gain came from fewer deletions. Inspect missing audio, skipped delivery and endpoint loss before tuning vocabulary. |
| Total final errors | 54 → 38 | 16 fewer errors, a 6.9 percentage point drop in WER or 29.6% relative, computed before rounding. |
| Raw errors → final errors within each run | 58 → 54 and 45 → 38 | A net improvement can hide harmful rewrites. Save per-stage counts in the harness. |
| Whisper / other speech errors | 28 → 15 / 26 → 23 | Whispering accounts for 13 of the 16 fewer errors. Fast speech got worse by four. |
| Prompts with zero final word errors | 11/30 → 10/30 | Fewer large failures can coexist with more lines needing small edits. Punctuation and layout could still be wrong on a zero-error line. |
| Per-prompt word error counts | 12 improved, 10 tied, 8 worsened | Review both directions. Repeating a prompt can change how it is spoken. |
| Exact name misses | 8 → 6 of 14 | Two mentions moved the headline by 14.3 points. No credible population estimate yet. |
| Insertions / median / p95 | 28 → 30 / 203 → 203 ms / 313 → 375 ms | Two baseline non-insertions account for 10 baseline errors. The delayed tail matters even when the median holds. |

There are only 28 common successful prompt positions. On those, median delay went from 203 to 195.5 ms. This sensitivity check changes the story again. It conditions on success and excludes failures. Retain all eligible attempts in the user-facing success denominator. Neither run establishes a causal effect, general Windows speed, actual correction effort or fresh-install performance. The public prompts and configuration differ. The saved scores cannot recover audio or adjudicate why a particular word failed.

## Research conclusions and ways to disprove them

| Attractive shortcut | Where it breaks | Decisive experiment |
|---|---|---|
| Pick the lowest WER | Losing “not” costs one word. Correctly removing a filler can cost one too. | Score a verbatim reference and a separate intended document. Compare rankings against blinded repair time and critical errors. |
| Normalize everything | Number handling, contractions and punctuation can erase a meaningful distinction. | Freeze strict and normalized scores. Publish examples where rankings reverse. [Whisper normalizer](https://github.com/openai/whisper/blob/main/whisper/normalizers/english.py) |
| Use a semantic or LLM judge | Similar sentences can reverse a payment direction. A fluent rewrite may invent facts. | Seed polarity, amount, name and order changes. Reject a judge that misses a critical mutation. Keep it diagnostic. [SemDist](https://arxiv.org/abs/2104.02138) |
| Win a public ASR leaderboard | Read books, meetings and dictation have different distributions. Vendors may have trained on public audio. | Use public slices for comparison and a sealed, newly collected Windows task set for decisions. [ESB](https://arxiv.org/abs/2210.13352) |
| Lower the volume to test whispers | Real whispering changes acoustic structure. | Compare normal, attenuated, soft and truly whispered readings of matched content. Score real whispers separately. [Whisper augmentation study](https://arxiv.org/abs/2311.05179) |
| Reward every dictionary hit | A common phrase can become an unwanted brand. | Pair each positive with literal near-matches and test a large distractor list. Require precision as well as recall. |
| Measure only inference time | Capture, finalization, focus checks and target rendering add delay. A truncated utterance may look fast. | Time through verified field commit, count deadline failures and check the last word. [Endpoint study](https://arxiv.org/abs/2505.17070) |
| Assume rare failures do not matter | One unintended Enter can submit a message. No events in a small test says little about risk. | Use adversarial negatives, representative exposure hours and explicit statistical bounds. |
| Accept an overall win | One device, accent or microphone can absorb the losses. | Report per-speaker, group and worst supported condition results with uncertainty. Prior evidence motivates checking our own system. [Koenecke et al.](https://www.pnas.org/content/pnas/117/14/7684.full.pdf) |

## What to fund first

| Option | What it buys | What it leaves uncertain |
|---|---|---|
| A · Maintain the 30-line trial | Quick smoke test for an individual and early failure reproduction | Attribution, diversity, rare events and real app interaction |
| B · Add paired replay and a controlled Windows target | Repeatable changes in recognition, formatting, command decisions, insertion and latency | Real microphones, natural behavior, individual preferences |
| C · Add a diverse live crossover and sealed tasks | Tests whether people actually finish faster with fewer repairs | Long-term drift and rare events need continuing measurement |
| D · Add a consented longitudinal panel and independent replication | Finds habituation, changing vocabulary, new device and OS failures | Highest recruitment, privacy and review cost |

**Choose B, pilot C, retain A for users.** Add D before broad reliability claims. First reproduce the deletion gain and fast-speech regression on the same waveform. If absent, investigate capture and trial variability. If present, isolate gain, decoding and cleanup one at a time. A larger model becomes a useful experiment once we know which layer is losing words.

## Order of work after approval

1. Freeze the public build, a configuration manifest and scorer fixtures. Cross-check edit distance, mutation tests and failed-attempt accounting. Exit when the same bundle gives matching counts twice.
2. Run paired WAV replay and deterministic command/action tests offline. Exit with a stage-by-stage error ledger and an explicitly empty default dictionary.
3. Run randomized Windows tests under load on separate hardware. Stop on any unsafe action. Report cold start, tail delays and recovery.
4. Pilot new live tasks, estimate variance and lock the sample plan. Reserve confirmation speakers and prompts before tuning.
5. Compare candidates blind once on the locked set. Publish aggregate results including regressions, uncertainty, skipped cases and exact configuration. Rotate exposed cases into development and recruit fresh confirmation cases.

[Plan the sample and decide whether to ship](evaluation-study.md) · [Define the measurements](evaluation-protocol.md) · [Choose what to change](evaluation-options.md)
