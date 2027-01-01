# Product opportunities and evaluation backlog

[Competitive review](competitive-research.md) · [Measurement protocol](evaluation-protocol.md) · [Study design](evaluation-study.md)

Ranking is a design judgment based on the possible harm, frequency in everyday dictation and cost of validation. It is not a user survey. Keep existing English Windows behavior as the baseline. A capability earns its place when it reduces repair effort without introducing unsafe actions, hidden data access or slower completion.

## Decisions in order

| Priority | Experiment | Positive and counterexample | Decision evidence |
|---|---|---|---|
| P0 | Deliver once to the intended editor | Replace selected text, then repeat with focus changing during release | Count missing, duplicate, partial and wrong-field insertions. A wrong field blocks release. |
| P0 | Recover the last result without touching the clipboard | Reject a paste, then explicitly recover. Change the target and selection before retry. | Recovery time and exact document state. Reject blind retries or stale undo. |
| P0 | Protect names, numbers and negation | “Send 15 to Mira” versus “Do not send 50 to Mira” | Exact matched facts, false name insertions, role swaps and edits per task. Never average away a reversed instruction. |
| P0 | Recognize fast and whispered speech | Same speaker, normal and whisper, natural fast and artificially accelerated, fan noise and silence | Stage-specific deletions, clipping and false actions at matched delay. Separate true whispers from low gain. |
| P0 | Distinguish content from action | Isolated “press enter” after a pause, embedded imperative and quoted phrase | Compare planner output and actual target events separately. No submission on a literal negative. |
| P1 | Format lists and natural self-repair | Three tasks in a spoken paragraph, a quoted request to list tasks, a corrected deadline | Count reordered or invented items and edits remaining. Preserve numbers and parallel structure. |
| P1 | Local learning with review | Correct a name once, encounter an ordinary homophone, undo the learned alias | Count useful suggestions accepted, overcorrections, persistence and deletion. Never silently learn from an unrelated app. |
| P1 | Literal and app-specific writing | A case-sensitive path in code and a greeting in email, then switch windows while speaking | Verify exact symbols, selected style, no accidental command and no cross-app context carryover. |
| P1 | Resource controls and accessible setup | Cold launch with constrained RAM, keyboard-only setup, changed microphone, screen reader | First success time, focus behavior, peak memory, idle CPU and next-dictation success after a fault. |
| P2 | Selection editing with local model | Shorten text with protected facts, then change the selection while it computes | Blind preference, preserved facts, undo, cancellation and safe refusal. Default off. |
| Deferred | Hosted sync, meetings, mobile, translation, autonomous actions | New data boundaries and a different primary audience | Revisit only with a separate product decision and consent model. |

## A defensible comparison

Start with the same task bundle across the current build and one candidate. Run text fixtures through production cleanup to isolate rules, then paired WAV through the decoder and planner. Re-run the largest observed failures in the live trial. Finally use an instrumented disposable editor under Windows. Each layer tests a different claim. A planned Enter is never evidence that a form received one.

- Use a separate development bank and unseen confirmation bank. Public examples lose their value as hidden tests once tuned against.
- Weight rare high-impact events with explicit stop conditions. Keep typical daily tasks and stress negatives in separate tables.
- For speed, log release-to-verified-target for live attempts and decoder finalization for replay. Do not equate those clocks.
- Add app features only after writing a positive task, a near-miss, a failure recovery and a privacy test. Keep all four when the feature changes.
- Prefer an empty default profile comparison and a separate seeded profile. Record bundled aliases even when the JSON dictionary is empty.
- Record feature absence separately from incorrect outputs. A comparison without permission to use a hosted app remains unmeasured.

## What success would look like

A person dictates an instruction in a noisy room, corrects the date, speaks a rare name and ends with a list. The correct field receives the right facts once. If delivery fails, recovery takes one deliberate action. No model or profile change sends private data away. The result is judged by the effort to finish the task, measured against the prior build and ordinary typing.
