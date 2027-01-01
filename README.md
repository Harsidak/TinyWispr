<p align="center"><img src="assets/tinywispr.svg" alt="TinyWispr — offline voice dictation for Windows" width="100%"></p>

<p align="center">
  <a href="https://github.com/Harsidak/TinyWispr/releases/latest/download/TinyWispr-Setup.exe"><strong>Download for Windows x64 ↓</strong></a>
  &nbsp; · &nbsp; <a href="https://github.com/Harsidak/TinyWispr/releases/latest">Release notes</a>
  &nbsp; · &nbsp; <a href="evals/README.md">Evaluations</a>
  &nbsp; · &nbsp; <a href="docs/build.md">Build from source</a>
</p>

**Turn a thought into an email, a search or an AI prompt.** Hold <kbd>F8</kbd>, speak English and release to type where your cursor is. TinyWispr runs on your Windows PC, even in airplane mode. No account, telemetry or saved audio.

### Try it in Notepad

1. [Download the installer](https://github.com/Harsidak/TinyWispr/releases/latest/download/TinyWispr-Setup.exe) and [check its hash](docs/usage.md#verify-the-download). Models are included. Requires Windows x64 and [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/). The installer is unsigned.
2. Click in Notepad, hold <kbd>F8</kbd> until **Listening**, then say *Meet me at five, no, at six* and release. Look for the corrected time.
3. For longer thoughts, double-tap <kbd>F8</kbd> and tap once to finish. Press <kbd>Esc</kbd> to cancel.

| Want to… | Try this |
|---|---|
| Start a fresh paragraph | Pause for half a second, say *new paragraph* alone, then pause again. |
| Get a product name right | In **Words & snippets**, add `RiverStone \| river stone`. |
| Reuse a reply | Add `weekly update => This week I finished the following tasks.` |
| Recover missing text | Check the field first, then open **History** in the tray. Explicit Copy replaces the clipboard. |

Click the tray icon to change your mic or shortcut. Normal insertion preserves your clipboard. Some elevated or custom fields may reject text. The last 50 dictations stay in encrypted local history. [See all six commands and local data settings](docs/usage.md).

### How it works

```mermaid
flowchart LR
  A[Microphone] --> B[16 kHz audio]
  B --> C[TinyASR]
  B --> D[Silero VAD]
  C --> E[Words and commands]
  D --> E
  E --> F[Local cleanup]
  F --> G[Focused field]
  F --> H[Encrypted history]
```

### What we measured

One speaker read the same 30 prompts twice on one PC using a personalized prototype. Lower is better except for insertions.

| Measure | First run | Retest |
|---|---:|---:|
| Final word error rate · 231 words | 23.4% | 16.5% |
| Whispered errors · 35 words | 28 | 15 |
| Fast speech errors · 66 words | 8 | 12 |
| Missed or misspelled names · 14 mentions | 8 | 6 |
| Successful insertions | 28/30 | 30/30 |
| Release to trial repaint · median / p95 | 203 / 313 ms | 203 / 375 ms |

Whispering improved on these takes. Fast speech and tail latency got worse. These results describe the prototype with a personal dictionary. A fresh install starts empty.

[Run the voice trial](evals/README.md) · [Explore the evaluation plan](docs/evaluation-research.md)

[Commands and privacy](docs/usage.md) · [Architecture](docs/architecture.md) · [Contributing](CONTRIBUTING.md) · [MIT license](LICENSE) · [Third-party notices](licenses/NOTICE.md)
