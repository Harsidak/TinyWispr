# Build for Windows x64

Use the stable Rust MSVC toolchain, Visual Studio C++ Build Tools, the Windows SDK, PowerShell 7 and WebView2. The Tauri frontend is static and needs no JavaScript build step.

```powershell
cargo fmt --package TinyWispr -- --check
cargo test --locked --release --bin TinyWispr -- --test-threads=1
cargo build --locked --release --bins
./scripts/package.ps1
```

Run from the repository root. The first build fetches locked dependencies. Packaging downloads checksum-pinned model archives and NSIS. The app itself works offline. For offline packaging, cache Rust dependencies, use Cargo's `--offline` flag, then supply `-ModelDir` with the two uncompressed models and `-NsisZip` with the pinned NSIS archive. Checksums are enforced in both modes.

Run `dist/TinyWispr-Setup.exe` to install. Running the bare binary without its adjacent models and dictionary is unsupported. The optional `scripts/smoke.ps1` exercises a silent install, upgrade and uninstall on a **clean Windows profile**. It exits if TinyWispr is already installed.

## Release

From Actions → Windows → Run workflow, choose main and check Publish. First update the version in Cargo.toml, Cargo.lock, tauri.conf.json and packaging/setup.nsi. A successful build attaches the installer and SHA-256 to a new release. Only the explicit publishing job has repository write permission. Do not retag a published version.

CI runs the Rust suite and installer smoke check. Hardware checks require a microphone. Recorded fixture tests require separate local data. They are not evidence of universal recognition accuracy.
