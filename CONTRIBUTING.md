# Contributing to ADI Code

Thanks for your interest in improving **ADI Code**! Contributions of all sizes are welcome.

## Development Setup

```bash
git clone https://github.com/PhaNtoM-GHosT-11101/adi-code.git
cd adi-code
cargo check
cargo run
```

## Guidelines
- Keep dependencies minimal — low RAM and fast startup are core goals.
- Never block the UI thread (`eframe::App::update`); run network calls, image decoding, and local subprocesses on background threads via `mpsc` channels.
- Never commit personal cookies, `config.json`, or cached LeetCode data.
- Keep `cargo check` and `cargo build --release` warning-free before opening a PR.

## Good First Ideas
- Additional syntax highlighters (Rust, C++, Go, Java, TypeScript)
- Vim keybinding mode inside the editor
- Submission diff viewer (compare past accepted vs failed runs)
- Offline local test runner with custom expected output
- GitHub Actions workflow for prebuilt Linux / macOS / Windows release binaries
