# Third-party notices

TinyWispr uses [TinyASR for Rust](https://github.com/dkaraush/tinyasr/tree/c2e03f26442ab2e4b9e14c3919a85eede2f86d84) by dkaraush, licensed under Apache-2.0. The source tree includes the Rust library, README and license. Examples and other upstream build targets are omitted.

[Telegram Messenger TinyASR](https://huggingface.co/TelegramMessenger/TinyASR/tree/0b8ad96c026b90e3d47e20fa2b3d7b0c87a68239) provides the en-ru-uk speech pack. The installer includes the uncompressed model from this revision under Apache-2.0. Recognition is set to English.

[Silero VAD](https://github.com/snakers4/silero-vad) is provided by the Silero Team under the MIT license. The detector is from the same pinned model distribution. See Silero-VAD.txt and Apache-2.0.txt alongside this notice.

The optional formatter source includes llama.cpp interfaces under the MIT license in formatter/LICENSE-llama. The standard Windows installer does not bundle llama.cpp or a generative model.

Rust dependencies are pinned in Cargo.lock. Windows, WebView2 and the microphone driver are system prerequisites and are not redistributed.
