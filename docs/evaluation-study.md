# Study design and release decisions

[Research overview](evaluation-research.md) · [Measurement protocol](evaluation-protocol.md) · [Engineering options](evaluation-options.md)

## Decide which question the study answers

- **Public default** — Can a new English-speaking Windows user finish a task correctly, without editing, on the bundled CPU build with no personal words? This is the primary product comparison.
- **Personalization** — How much does a fixed, fictional vocabulary learned before the test help on unseen sentences? Cross empty and seeded dictionaries with both builds. Repeat with unrelated distractors. Analyze personal opt-in runs separately on the participant's machine.
- **Mechanism** — Which component changed, given identical input and settings? Feed the same PCM to both builds in memory. For an audio front-end change, branch before gain and resampling. Also compare identical 16 kHz PCM downstream.
- **Experience** — Does it save time after repairs, relative to the previous build and the person's usual keyboard? Measure a live crossover. Keep spoken and typed tasks equally difficult and balance order. A mobile transcription study offers a design precedent. Its speed estimates cannot establish a Windows result. [Ruan et al.](https://hci.stanford.edu/research/speech/paper.html)

## Evidence portfolio

| Source | Best use | Limitation and decision |
|---|---|---|
| [LibriSpeech](https://www.openslr.org/12/) | Pin test-clean and test-other as reproducible read English controls | Audiobooks lack hotkeys, corrections and mic interruptions. Never optimize on the test split. |
| [Common Voice English](https://mozilladatacollective.com/datasets/cmxnwz1m800fr07o0djeiyo91) | Read speech across recording setups, where metadata permits | Pin release, account for missing labels and repeated readers. Respect platform access and voice-use restrictions. |
| [Svarah](https://www.isca-archive.org/interspeech_2023/javed23_interspeech.html) | External Indian English check. The paper reports 117 speakers and 9.6 hours. | Verify access before sampling. Supplement with volunteered English tasks containing Hindi and Punjabi names. Performance here cannot certify every region. |
| [AMI](https://groups.inf.ed.ac.uk/ami/corpus/) | Distant microphones, spontaneous turns and competing talkers | Mark intended talker and overlap. A single-user dictation product needs its own target selection policy. |
| [Speech Accessibility Project](https://speechaccessibilityproject.beckman.illinois.edu/conduct-research-through-the-project) | Consented evaluation of varied speech patterns if approved | Requires a data agreement and proposal. If unavailable, co-design accessible tasks with paid volunteers and state the gap. |
| [DNS Challenge](https://github.com/microsoft/DNS-Challenge) and [Speech Robust Bench](https://arxiv.org/abs/2403.07937) | Noise controls, distortion sweeps and paired stress curves | Check each source license. Simulated rooms and codecs cannot stand in for worn headsets or actual Bluetooth changes. |
| [Speech Commands](https://arxiv.org/abs/1804.03209) | Design precedent for unknown words and silence | Collect all six real phrases and near misses in context. Isolated keyword accuracy cannot validate action safety. |
| Original opt-in tasks | Pauses, real whispers, corrections, spontaneous lists, exact spelling, mixed app workflows | Most relevant and expensive. Keep a fresh, sealed reserve and an audit trail of permissions. |
| Synthetic voices and text mutations | Deterministic boundary tests at high volume with licensed voices | Treat as a separate stress report. Never count generated variations as independent speakers or clone participants. |

Keep a per-source register with URL, version, checksum, license, consent, allowed uses, redistribution, deletion date and split. Check model and data terms independently before use. A paper alone grants no data rights. Use manifests and local fetch instructions where allowed. Do not bundle restricted audio into GitHub, the installer or CI caches. No data downloads or participation are assumed here.

## Build the panel

1. Use **12 pilot speakers × 2 sessions × 24 attempts = 576 attempts** to debug logistics and estimate variance. Each session has six everyday messages/searches, four difficult or technical phrases, four entities, three fast, three true whispers, two command positives and two negative or silent controls. Counterbalance assignments across sessions. Keep the safety stress bank separate. This pilot cannot establish population performance.
2. Recruit across Indian English including self-reported Hindi and Punjabi language backgrounds, other South Asian, African, UK/Irish, North American, Australasian and other English varieties relevant to adoption. Include first and additional-language speakers. Cover age ranges, speech variation, quiet and noisy rooms, built-in and headset mics, and varied Windows hardware. Use optional self-description and skip options. Never infer identity from audio. Report gaps and avoid publishing identifiable small cells.
3. Separate speaker, household, session, utterance family, source recording and generated variants across development and confirmation. Hold out unfamiliar names and entire command paraphrase families. Keep an additional unseen-device set. A known seeded term may recur in an explicitly labeled personalization test. Do not leak test sentences into aliases.
4. For each pair of builds, randomize AB/BA within hardware blocks. Rotate matched prompt lists across speakers. A live speaker should not immediately repeat the same target on the other build. Replay identical audio separately for mechanistic comparisons. Balance session order, fatigue, warm-up and technician assistance. Include an unprompted task block with a written intent and required facts, scored blind.
5. For a confirmatory study, simulate paired speaker-level changes using pilot variance and plausible effect sizes. Vary speaker counts, devices and sessions until the locked primary comparison has at least 80% estimated power at two-sided 5% and adequate precision in each claimed slice. For a rough planning check, if the SD of speaker-level paired differences is 10 points, a 3-point effect needs roughly (2.8 × 10 / 3)² ≈ 88 independent speakers before attrition. This is an illustration. Estimate the actual SD, account for multiplicity and re-plan before opening the holdout.

### Test conditions worth crossing

| Axis | Levels and paired controls |
|---|---|
| Voice and pace | Comfortable, naturally fast, careful, quiet voiced, real whisper, loud and disfluent. Measure reference words per voiced minute and per elapsed minute. Compare within person. Separate speed-up simulations from natural fast delivery. |
| Language and intent | Short searches, long instructions, casual messages, deadlines, code-like identifiers, acronyms, currency, decimals, mixed casing, names, negatives, nested corrections and lists. Label mixed-language stretches separately. English surrounding text and requested proper nouns are in scope. |
| Signal | Near/far mic, fan, road, typing, music-free environmental noise, competing speech, clipping, gain control, echo, packet gaps, 8/16/44.1/48 kHz and stereo channel cancellation. Pair clean samples with measured active-speech SNR at 20/10/5/0 dB. Record clipping and level after mixing. |
| Device and load | Low-end and mainstream CPU, optional GPU, AC/battery, idle and CPU/disk contention, first launch after restart and warm repeat. Record Windows build, audio driver, RAM, core count, power setting and app version. |
| Timing | Tap, hold, double-tap, very short utterance, mid-sentence pause, immediate release on final consonant, long hands-free, limit ± one frame, sleep and resume. |

Use pairwise combination coverage for breadth. Force intersections with plausible compounding harm, especially fast names on Bluetooth, quiet speech with fan noise, command-like phrases during a focus switch, and long sessions under load. Weight normal-use and stress reports separately. Publish the fixed workload weights, including a sensitivity analysis with equal group weights. Without measured usage, call them design choices.

## Reference quality and privacy

Keep four independent labels where applicable. Transcribe what was spoken including hesitations, specify the intended text with accepted alternatives, mark exact entity spans and critical facts, and record intended UI actions and target state. Give ambiguous examples an explicit uncertainty label. Double-label the entire pilot and all critical cases, plus a random 20% of routine confirmation items. Reviewers see neither build identity nor predictions. Report raw agreement, disagreement by class and adjudication counts. Use chance-adjusted agreement for categorical labels alongside raw counts, span agreement for entities and edit distance for transcripts. Freeze references before unblinding.

Default to in-memory paired processing with no saved audio. For actual recordings require a separate opt-in, purpose, limited retention, withdrawal route, access controls and deletion verification. Use artificial contacts and tasks. Never collect unrelated keystrokes, clipboard contents, production documents or window titles. Keep pseudonymous IDs and any consent key apart. Store only approved derived metrics locally. Publish aggregates after a privacy review. A failed recording consent check blocks recording. A declined recording must still allow live evaluation.

## Analysis rules to lock before collecting results

- Primary outcome is the **mean of per-speaker proportions of eligible tasks correct without repair**, by build. A success requires the intended target, exact action sequence, acceptable text, preserved critical facts and no recovery. Score open dictation with a blinded rubric. Publish separate text and command rates. Report the raw numerator, denominator, number of speakers and attempts by condition.
- Count failed insertions, spurious actions, timeouts and accidental cancellations as failures. Deliberate cancellation is a separate task with an expected empty effect. Mark genuine reader mistakes before inspecting output, retain their count and reason, cap retries and show a sensitivity result counting exclusions as failures. Keep dropouts visible and check whether the conclusion changes under optimistic and pessimistic missing-result assumptions.
- For replay, pair by speaker and clip. For live tests, pair by speaker and balanced task block. Resample speakers with replacement, retaining both builds, all their sessions and within-block dependence. Recompute the complete difference 10,000 times using a published seed and report the 2.5th and 97.5th percentiles. Recompute pooled WER from summed counts in each replicate. Check shared prompt effects with a crossed speaker/prompt model or two-way resampling. Tiny groups stay descriptive. [Bisani and Ney](https://www-i6.informatik.rwth-aachen.de/PostScript/InterneArbeiten/Bisani_BootstrapEstimatesForConfidenceIntervalsInASRPerformanceEvaluation_ICASSP_2004.pdf) and [blockwise ASR bootstrap](https://arxiv.org/abs/1912.09508)
- Predeclare one primary contrast and all safety checks. Adjust confirmatory subgroup comparisons with Holm's procedure, show unadjusted effects and intervals for exploration and validate discoveries on fresh data. Avoid choosing the best of many variants on the confirmation set. A wide interval means unresolved. Do not repeatedly peek until a result passes.
- Zero false actions in 30 independent negatives still allows a one-sided 95% upper probability of about 9.5%. With zero events the bound is 1 − 0.05^(1/n). It takes 2,995 independent negatives to bring that below 0.1%. Replays of one voice are correlated. Use cluster-aware analyses and report exposure hours separately. [NIST exact binomial limits](https://itl.nist.gov/div898/software/dataplot/refman2/auxillar/exacbici.htm)

## Proposed decision policy

These are starting tolerances for approval before confirmation. They are not measured capabilities.

| Decision | Proposed rule |
|---|---|
| Stop and investigate | Any unintended Enter, unsafe undo, wrong-target insertion, clipboard corruption, unauthorized recording, privacy leak or unrecoverable lost dictation in the tested matrix. Reproduce and add a permanent regression case. |
| Claim improved usability | Primary gain at least 3 percentage points with a paired 95% lower bound above zero. Require no observed new critical fact error on the fixed challenge set. |
| Guard important slices | For each declared priority group, upper confidence bound on WER increase at most 2 points. Check entity precision and recall losses separately with the same 2-point margin. Insufficient precision means more evidence required. |
| Protect responsiveness | On each supported hardware tier, upper bound on increase in warm median at most 10 ms and p95 at most 25 ms. Require success by 500 ms to fall by no more than 1 point. Report cold behavior separately. |
| Keep the current engine | If candidates trade an uncertain improvement for a clear regression, hold the default. A faster or smaller build can have its own predeclared noninferiority study. |

For the user’s strict speed goal, also display the difference against **zero** slowdown. The proposed tolerances allow small regressions. Tighten them to zero before confirmation if even those are unacceptable. Do not call a statistically inconclusive slowdown a speed win.
