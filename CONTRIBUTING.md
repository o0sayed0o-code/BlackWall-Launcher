# Contributing to Black Wall

Thank you for helping improve **Black Wall**! The most useful contribution is a reproducible bug report, an independent hardware test, or a focused, well-verified pull request.

## Before You Write Code

- Search existing [Issues](https://github.com/o0sayed0o-code/BlackWall-Launcher/issues) and Pull Requests to avoid duplicating work.
- Report bugs with your Black Wall version/build ID, GPU/driver/OS details, and minimal reproduction steps.
- **Privacy & Legal Rules:** Always redact personal usernames and local paths before attaching logs. Never upload copyrighted game files, save games, shader caches, or unredacted crash dumps.

## Pull Request Guidelines

- Keep each PR focused on one clear problem or feature (including tests, translations, and safe rollback/recovery paths where applicable).
- Preserve all **GPL-3.0-or-later** copyright notices and third-party attributions (`LICENSE`, `NOTICE.md`, `MODIFICATIONS.md`).
- **Zero-Touch Shader & Cache Invariant:** Do not alter shader translation, replacement shaders, or `SHADER_PACK_SHA256` unless the PR explicitly targets shader compilation and documents cache impact.
- **Offline AI Assistant Invariant:** Never grant local LLMs direct write authority over game settings; only the deterministic Rust Expert Engine (`engine.rs`) and strict Validator (`validator.rs`) may propose or apply changes. Never auto-download `.gguf` weights, `llama-server.exe`, or catalog mods.
- **Hardware Coverage:** Target Windows 10/11 x64 on NVIDIA RTX and AMD Radeon RX 6000+ / RDNA 2+ / 780M (`8 GB+` VRAM/UMA recommended). State which hardware you verified and which remained untested.

## Verification Checklist

Run targeted checks before opening a PR:

```powershell
# Launcher UI build & full test suite (14 locales incl. Arabic RTL)
pnpm --dir launcher test
pnpm --dir launcher build

# Launcher Rust tests (mods, offline AI assistant, contracts)
cargo test --manifest-path launcher/src-tauri/Cargo.toml --locked --offline mods::
cargo test --manifest-path launcher/src-tauri/Cargo.toml --locked --offline assistant::
cargo test --manifest-path launcher/src-tauri/Cargo.toml --locked --offline diagnostics::tests::
```

Use the [Pull Request template](.github/pull_request_template.md) and summarize what changed, how you verified it, and any known limitations.
