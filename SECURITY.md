# Security & Privacy Policy

## Supported Versions

Only the latest release of **Black Wall** published on [GitHub Releases](https://github.com/o0sayed0o-code/BlackWall-Launcher/releases/latest) receives active security and stability updates.

## Binary Integrity & Authenticity

Every official Black Wall release includes a `SHA256SUMS.txt` file and embeds an immutable build stamp (`BLACKWALL-BUILD-ID:<commit12>-<timestamp>;`) into both `blackwall.exe` and `blackwall-launcher.exe`.

Before running any downloaded package, verify its SHA-256 digest:

```powershell
Get-FileHash -Algorithm SHA256 .\BlackWall-Setup.exe, .\blackwall-win64.zip
Get-Content .\SHA256SUMS.txt
```

Official release binaries are compiled with `--remap-path-prefix` and `/PDBALTPATH:%_PDB%` so local build directories never leak into distributed executables.

## Privacy & Zero-Telemetry Guarantees

- **100% Local Offline AI Assistant:** All telemetry analysis, rule evaluation, setting validation, and optional local Qwen3 inference run strictly on your own machine (`127.0.0.1` loopback only). Zero API keys, zero cloud calls, and zero prompt uploads exist in Black Wall.
- **Zero Automatic Downloads of Optional Components:** Neither `.gguf` AI models, `llama-server.exe`, `VISE`, nor any catalog mod is ever downloaded without an explicit user click.
- **Hardened Mod Catalog Installer:**
  - Enforces a strict HTTPS host allowlist (`github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com`, `git.gtahub.st`).
  - Rejects path traversal (`..`, absolute/drive paths, NUL bytes) and executable-only archives.
  - Safely skips bundled helper scripts/executables (`.cmd`, `.bat`, `.ps1`, `.exe`, `.sh`) inside mod archives without extracting or executing them.
  - Verifies pinned SHA-256 digests (`VISE v1.2.1`, `llama-server`, official runtimes) and preserves pre-existing user configuration files with rollback backups.
- **Diagnostic Redaction:** Built-in bug report generation stays local and redacts personal paths/usernames before you copy anything manually.

## Reporting a Vulnerability

If you discover a security issue (such as archive extraction bypass, updater verification bug, or privilege escalation), please **do not** open a public issue with exploit details. Instead:

1. Use **GitHub Private Vulnerability Reporting** under the **Security** tab of `o0sayed0o-code/BlackWall-Launcher`, or
2. Open a minimal issue requesting a private contact channel without posting sensitive details.

Include the affected Black Wall version, reproduction steps, and expected vs. observed behavior.
