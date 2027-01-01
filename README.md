<p align="center"><img src="assets/tinywispr.svg" alt="TinyWispr — offline voice dictation for Windows" width="100%"></p>

<p align="center">
  <a href="https://github.com/Harsidak/TinyWispr/releases/latest/download/TinyWispr-Setup.exe"><strong>Download for Windows x64 ↓</strong></a>
  &nbsp; · &nbsp; <a href="https://github.com/Harsidak/TinyWispr/releases/latest">Release notes</a>
  &nbsp; · &nbsp; <a href="evals/README.md">Evaluations</a>
  &nbsp; · &nbsp; <a href="docs/build.md">Build from source</a>
</p>

**Hold <kbd>F8</kbd>, speak, then release.** TinyWispr types English into the focused text field without replacing your clipboard. Speech recognition runs on your PC. No account, telemetry or saved recordings.

### First dictation

1. Run [TinyWispr-Setup.exe](https://github.com/Harsidak/TinyWispr/releases/latest/download/TinyWispr-Setup.exe). The speech models are included.
2. Open Notepad. Hold <kbd>F8</kbd> until **Listening** appears. Say *Meet me at five, no, at six* and release.
3. Double-tap for hands-free mode. Tap again to finish, or press <kbd>Esc</kbd> to cancel.

Requires Windows x64 and [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/). The installer is unsigned. [Verify the download](docs/usage.md#verify-the-download) before running it.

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

The **Rust** engine handles speech, pauses and insertion. The **Tauri** tray lets you choose your microphone and shortcut, add vocabulary and snippets, or recover text from the last 50 dictations.

### Measured on one PC

**203 ms** median release-to-text delay · **16.5%** final word error rate · **30/30** insertions in a personal prototype trial. Whispered speech had a **42.9%** error rate. [See the full comparison and limitations](evals/README.md).

[Commands and privacy](docs/usage.md) · [Architecture](docs/architecture.md) · [Contributing](CONTRIBUTING.md) · [MIT license](LICENSE) · [Third-party notices](licenses/NOTICE.md)
