# Repeatable test protocol

[Research overview](evaluation-research.md) · [Study design](evaluation-study.md) · [Engineering options](evaluation-options.md)

The [existing trial](../evals/trial/main.rs) covers a narrow live path. This document specifies a proposed test harness. Run it separately from the production app. Keep instrumentation and adjudication off the interactive path.

## Four ways to isolate a failure

| Test | Hold fixed | Observe |
|---|---|---|
| Scorer and component fixtures | Synthetic samples, timestamped words, expected edits and actions | Resampler, VAD, aligner, dictionary, formatter and action planner independently |
| Paired real-time replay | Same audio, channel mapping, chunk sizes, simulated key events and session boundary | Raw decoder, planned text, action stream and stage timing. Also run unpaced replay for throughput only. |
| Instrumented Windows editor | Real hotkeys and delivered events into a disposable editor | Document before/after, caret, selection, edit count, clipboard, first and final target update |
| External apps and live people | Matched tasks across builds on the same device | App compatibility, effort, perceived delay, abandonment and real microphone faults |

Log a random session ID, attempt ID, build and model hashes, scorer and normalization versions, dataset split and fixture IDs, configured profile, device tier, input format, timing milestones, expected and observed action codes, stage counts, success state, failure class and exclusion reason. Keep reference text in the approved fixture set. Do not log personal text, raw audio, clipboard payload, file paths, account names or secrets. With private speech compute comparisons in memory and retain aggregate counts only.

Trace failures forward from capture through speech boundaries, raw recognition, command decision, text transforms, delivery, target state and recovery. For example, a correct raw phrase and wrong final name implicate a later stage. Replay once with a gold transcript, then with gold boundaries, then a known-good action plan. This localizes the first divergence. Record concurrent secondary faults too.

## Score what changes

| Measure | Calculation and trap |
|---|---|
| Recognition | Align raw tokens to verbatim speech with unit-cost Levenshtein distance. Pool substitutions + deletions + insertions over reference words. Show counts, WER, per-speaker mean and whole-utterance exact match. WER can exceed 100%. Avoid calling 100 − WER accuracy. |
| Final document | Compare actual inserted span to intended output, separately for lexical and strict Unicode text. Compare the entire surrounding document and selection for side effects. A missing insertion deletes all expected words. Mark command-only trials separately. |
| Spelling | Character error rate uses the same edit formula over a declared unit such as Unicode grapheme clusters. Publish NFC policy, line-ending conversion, punctuation, case, hyphen, apostrophe and numeric rules. Retain a strict comparison for identifiers. |
| Names | Require one-to-one matching of the right span, spelling, case and intended role. Precision = correct / predicted mentions, recall = correct / expected mentions. Report F1, extras, confusable substitutions, false replacements per 1,000 ordinary words and per-name macro recall. Mark undefined ratios as unavailable. |
| Meaning | Hand-label actor, recipient, verb, negation, degree, units, amount, date and identifier slots. Report exact slot accuracy and tasks with any critical change. Count invented facts separately. Keep ambiguous dates literal unless a policy was specified. |
| Cleanup | Compare before and after to intended output. Count errors fixed, correct spans damaged and misses per transformation. For punctuation use per-mark precision/recall/F1 at aligned token boundaries. Score casing over aligned words and count unalignable boundaries. |
| Formatting | Parse paragraphs, list item count, order and nesting. Score list detection, exact structure, missed items, merged items and unsupported additions. Require all critical content preserved. Allow blinded reviewers to accept several valid layouts. |
| Commands | Match ordered effects one-to-one at the expected segment. Publish six classes plus literal/no action, a confusion matrix, precision, recall, omissions, duplicates, false actions per 1,000 negatives and per listening hour. An attempted unsafe action blocked downstream still counts as a planning failure. |
| Silence | Count unexpected text, hallucinated words per hour and actions on empty or noise-only input. Keep this outside ordinary WER. Test background speech separately with an explicit policy about intended users. |
| Human effort | Time from first deliberate interaction through accepted content including edits, retries and recovery. Report correct completed tasks per minute, repair seconds, edits per 100 characters, abandonment, subjective effort and trust. Collect counts only in a controlled test field. |

Use [NIST SCTK](https://github.com/usnistgov/SCTK/blob/master/doc/sctk.htm) or [JiWER](https://github.com/jitsi/jiwer) as a second implementation. Reconcile tokenization and alignment tie breaks before comparing S/D/I. Keep the legacy scorer for historical comparison. It splits around most punctuation, keeps internal hyphens and counts exact name tokens independent of role. Pair text quality with effort because users can repair a poor transcription before submitting. [Character-level text entry analysis](https://www.yorku.ca/mack/nordichi2002-shortpaper.pdf) Test hallucinated phrases explicitly. Published results for another model motivate the test and cannot estimate TinyWispr incidence. [Careless Whisper](https://arxiv.org/abs/2402.08021)

### Minimum adversarial fixtures

| Stimulus | Required outcome |
|---|---|
| “send to Mira from Paul” with the names exchanged in output | Fail both role assignments even if the name inventory matches. |
| “at five, no, at six” vs “five and six” | Correct the former. Preserve both values in the latter. |
| “very very good”, “uh”, “um”, “the U M team” | Preserve intentional emphasis and spelled letters. Label true filler removal separately. |
| “do not transfer 0.15”, “15”, “15%”, hyphenated IDs | Flag negation, decimal and unit mutations even if a semantic judge approves. |
| Fictional brand alias surrounded by brand context vs similar common words | Check positive replacement and literal negative. Cross 0, 10, 100, 1,000 and 10,000 entries with near collisions. |
| Snippet trigger inside a longer word, two overlapping triggers, recursive expansion, multiline Unicode | Enforce documented precedence, no recursion, exactly one intended expansion and no executable action from expanded text. |
| “create bullet points” followed by three tasks vs a quotation discussing bullet points | Score intended structure separately. Neither sentence should fire an isolated command. Include a fictional three-task review, research and evaluation example. |
| Silence, breath, keyboard, fan, other speakers, long pauses | Identify invented text, false actions and retained stale content from the previous session. |

## Pause and action safety

Inspect [the command planner](../src/commands.rs) at the benchmark commit. It uses 15 quiet frames of 32 ms, checks initial alignment and checks word timing. Test 0, 9, 14, 15, 16 and 30 quiet frames on each side independently, plus utterance start/end, key-up truncation, leading word onset just around 450 ms, timestamp jitter, invalid spans and absent VAD. Compare synthetic frame decisions against live acoustic pauses. Silence detected by VAD can differ from elapsed time. Decide explicitly whether session end substitutes for trailing silence.

| Phrase said alone after a valid pause | Expected controlled effect |
|---|---|
| New line | One line break |
| New paragraph | A blank line |
| Bullet point | One bullet at the intended location |
| Scratch that | Remove only the previous eligible segment or guarded insertion |
| Undo that | Reverse exactly the eligible edit. Refuse stale or unrelated edits. |
| Press enter | Exactly one Enter event in a dummy form with no real submission |

For every phrase include an embedded sentence, homophone, wrongly segmented tail, partial utterance, double command, quotation, dictation of the command's name and a user edit between sessions. An acoustically identical isolated quote and intended command may be indistinguishable. Mark such cases as ambiguous and consider an explicit literal mode or opt-in for high-impact actions. Never test submissions against live services or run dictated terminal commands.

## Timing people can feel

Record key-down, capture ready, first and last voiced samples, physical or simulated key-up, event handler receipt, ASR final, cleanup complete, insertion requested, target mutation, completed target update and recovery visible. Keep same-clock monotonic timestamps. Record mapping and uncertainty when bridging capture frames, Windows message times and high-resolution counters. Never subtract different time bases directly. [QueryPerformanceCounter](https://learn.microsoft.com/windows/desktop/api/profileapi/nf-profileapi-queryperformancecounter)

- Headline **release to complete target text** is final verified target change minus key-up. Report first character, last speech to completion, press to ready and streaming stability separately. Distinguish event receipt, field mutation, repaint and visible pixels. [UI Automation](https://learn.microsoft.com/windows/win32/winauto/uiauto-uiautomationoverview) can confirm accessible field state. Validate a subset with synthetic text and external high-frame-rate capture if a visible-pixel claim matters.
- Report n, p50, nearest-rank p95, p99 when supported, maximum, failures and uncertainty per hardware tier, utterance length and cold/warm state. With 30 observations p95 is the 29th value. Do not market a p99 from that sample. Plan hundreds of repeats per important latency cell and thousands for tail analysis. Retain trial runs under contention.
- Show the fraction of all eligible attempts with correct completion by 250/500/1,000 ms, including failures as misses. Separately report latency on successes and common successful pairs. A timeout has no invented finite latency.
- Measure real-time factor as decode wall time divided by audio duration. Report backlog at release, CPU time, peak private bytes, working set, disk reads, GPU memory, idle utilization and energy per accepted task where measurable. Use [Windows Performance Recorder](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/introduction-to-wpr) on synthetic workloads. Compare instrumented and clean runs.

## Windows release matrix

| Area | Test cases and pass evidence |
|---|---|
| Input and state | Busy shortcut, key repeat, modifiers, rapid double-tap boundaries, focus loss, Esc during capture and processing, stuck key, simultaneous stop and new session. Exactly one terminal state and no late paste after cancel. |
| Capture | Permission denied, unplug, default mic swap, duplicate names, Bluetooth profile switch, sleep, device invalidation, buffer overflow and dropped callbacks. Count lost frames, clipping, start/end word loss, actionable error and successful next attempt. [Device recovery](https://learn.microsoft.com/en-us/windows/desktop/coreaudio/recovering-from-an-invalid-device-error) |
| Delivery | Notepad, browser input and rich editor, Word, VS Code, Electron, remote session and elevated dummy field. Test selection replacement, emoji, IME, long text, read-only and protected controls. Verify exact target identity and no duplicate partial retries. [Windows input restrictions](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput) |
| Clipboard | Seed controlled text, rich text, HTML, bitmap, file list and delayed data. Compare formats and bytes where stable, sequence and owner before/after. Simulate a competing copy. Preserve the newer clipboard. Check explicit History Copy separately. [Sequence number semantics](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-getclipboardsequencenumber) |
| Recovery | Fault before and during insertion, history full, disk full, corrupted state, failed decryption, crash and restart. Require an accurate warning, recoverable text when permitted, no silent data loss and no blind retry. Test 49/50/51 entries, ordering, Clear and restart. |
| Tray and accessibility | Keyboard-only settings, Narrator, high contrast, non-color state cues, several displays and DPI scales, taskbar restart and startup toggle. Verify the overlay never steals focus. Measure time to first successful dictation and independent error recovery. Use [WCAG 2.2](https://www.w3.org/TR/WCAG22/) for web UI checks alongside native testing. |
| Install and lifecycle | Fresh standard user, offline with and without WebView2, wrong architecture, missing/corrupt model, interrupted upgrade, rollback, paths with spaces and Unicode, uninstall and reinstall. Time download, installation, dependency setup and first correct field separately. Document retained data. |
| Endurance | Repeated hotkey cycles and a full workday soak, repeated cancellation, long utterances at the configured limit, constrained memory and thermal throttling. Track handles, threads, memory slope, duplicate instances, crash-free sessions and recovery time. |

## Verify offline operation and privacy

Use a clean VM and only synthetic canaries. Compare disconnected operation with a monitored, outbound-blocked run covering setup, cold start, model load, tray, history, errors, optional formatter, updates and uninstall. Inspect process-attributed connection attempts, DNS and child processes including WebView2 against an idle OS control. Packet capture alone misses blocked attempts. Correlate firewall logs and process traces with [Pktmon](https://learn.microsoft.com/windows-server/networking/technologies/pktmon/pktmon). Report unexpected attempts separately from successful traffic.

Inventory file and registry changes, logs, temp directories, recovery files, WebView profiles, installer payload, build archives and diagnostic dumps. Check canary text and audio persistence, same-account access, cross-account isolation, crash handling and clear/restart. Separate plaintext JSON from Windows-protected history. [DPAPI](https://learn.microsoft.com/en-us/windows/win32/SecCrypto/example-c-program-using-cryptprotectdata) is an account-level control. Clearing history does not establish forensic erasure. Keep diagnostics local, restrict access and expire them. Test clean builds from an allowlist with a synthetic private file placed outside the allowed inputs.

## Test the tests

1. Hand-calculate empty/empty, empty/nonempty, repeated words, reversed names, punctuation-only, all deleted and more insertions than words. Verify denominator policy, S/D/I ties and percentiles. Cross-check the independent implementation.
2. Deliberately inject a lost last word, duplicated action, 100 ms wait, wrong-target event, invented fact, stale clipboard restore and plaintext canary into test doubles. Require every corresponding check to fail. Log missed mutations.
3. Replay identical fixtures twice. Quantify nondeterminism, timestamp jitter and flaky app checks. Run A/A before A/B. Shuffle candidate labels to test the analysis path and ensure reports preserve failures.
4. Review a random sample of automatic passes, all severe disagreements and every human-reported miss. Track false passes and false failures. A newly found error gets a small public fictional regression fixture and a different sealed confirmation example.
5. Publish a run card containing version, configuration, corpus provenance, counts by slice, failures and retries, paired differences and intervals, latency curves, harms, untested conditions, decision and rerun instructions. Keep examples fictional. Mark skipped checks as untested.
