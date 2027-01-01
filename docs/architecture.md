# Architecture

| Boundary | Responsibility |
|---|---|
| [Tauri shell](../src/desktop.rs) and [local UI](../ui) | Tray menus, settings, input selection and history actions. Requests go to the native loop over a channel. |
| [Controller](../src/main.rs) | Shortcut gestures, cancellation, focused target identity and session state. |
| [Capture](../src/audio.rs) | CPAL microphone stream, bounded buffers and mono conversion. [Resampling](../src/resample.rs) produces 16 kHz audio. |
| [Speech engine](../src/engine.rs) | The SpeechEngine and Decoder traits isolate TinyASR. English decoding uses a beam width of four. Model files are checked by SHA-256. |
| [Level adjustment](../src/level.rs) and [commands](../src/commands.rs) | Quiet audio gets adaptive gain. The separate command detector uses the original samples and aligns word timestamps with Silero pauses. |
| [Cleanup](../src/personal.rs) and [dictionary](../src/dictionary.rs) | Context checks, aliases, conservative fuzzy matching, self-corrections and snippets. |
| [Formatting](../src/smart.rs) | Rules produce candidate lists. If installed, an optional local worker can rank them. The controller takes an available response or uses the first layout immediately. |
| [Delivery](../src/delivery.rs) and [actions](../src/actions.rs) | Recheck focus, replace native selections or emit Unicode input. Undo is guarded by target and selection checks. |
| [History](../src/history.rs) | Encrypted recovery and explicit clipboard copy. |

The installer includes speech recognition, pause detection and rule-based formatting. The [experimental GPU worker](../formatter) is a separate process and is not required for dictation. The [trial](../evals) shares the engine and cleanup modules, writes aggregate scores and measures an actual Windows edit control.
