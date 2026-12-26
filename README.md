<p align="center">
  <img src="assets/blackwall-icon.png" alt="Black Wall" width="128" height="128" />
</p>

<h1 align="center">BLACK WALL</h1>

<p align="center">
  Native Direct3D 12 runtime &amp; desktop launcher for Windows (and Linux via Proton/Wine).<br />
  Monolith design · Isolated user data · Verified SHA-256 updates · 14 languages (including RTL Arabic).
</p>

---

## Highlights

- **Bespoke Desktop Launcher (`blackwall-launcher.exe`)**: Built with Tauri v2 + TypeScript, featuring the **Black Wall** matte-obsidian theme, Palette Studio (7 presets + 14 live CSS tokens), guided first-run setup, VRAM fit estimator, mod manager, save backup & import, live log diagnostics, and full localization across 14 languages.
- **Native Runtime Core (`blackwall.exe`)**: High-performance Direct3D 12 compatibility runtime with offline/lazy shader preparation, DXIL replacement packs, DLSS / FSR / XeSS / Streamline support, DualSense & mouse/keyboard remapping, and ultrawide scaling.
- **Clean Isolated Footprint**: Stores its configuration and default data in `%APPDATA%\app.blackwall.launcher` (Windows) or `~/.config/blackwall` (Linux), or alongside the binaries when `blackwall-portable.txt` is present.
- **Verified Releases**: Both `blackwall.exe` and `blackwall-launcher.exe` embed a matching `BLACKWALL-BUILD-ID` verified before and after packaging into `blackwall-win64.zip`, `BlackWall-Setup.exe`, and `SHA256SUMS.txt`.

## Building from Source (Windows)

### Prerequisites
- Rust toolchain pinned in `rust-toolchain.toml` (`1.98.1-x86_64-pc-windows-msvc`) + Visual Studio Build Tools (C++ workload)
- Windows 10/11 SDK (`dxc.exe` for HLSL replacement shader compilation)
- Node.js 22+ and `pnpm` (`11.x`)
- NSIS 3.x (`makensis.exe` on `PATH` or via `$env:MAKENSIS`, optional with `-SkipInstaller`)

### Verify & Test

```powershell
# Run launcher frontend + Tauri Rust tests
.\scripts\check.ps1 -Scope Launcher

# Run core Rust workspace + shader cache compatibility tests
.\scripts\check.ps1 -Scope Runtime

# Run full check suite
.\scripts\check.ps1 -Scope Full
```

### Build Release Package & Installer

```powershell
.\scripts\build-release.ps1
```

Outputs are written to `dist/`:
- `dist\blackwall-win64.zip` — portable archive
- `dist\BlackWall-Setup.exe` — per-user NSIS installer (`%LOCALAPPDATA%\BlackWall`, no UAC)
- `dist\SHA256SUMS.txt` — SHA-256 checksums for every artifact

## Configuring Your Release Repository

All repository URLs and release identifiers are centralized in:
- [`launcher/src-tauri/src/brand.rs`](launcher/src-tauri/src/brand.rs)
- [`launcher/src/brand.ts`](launcher/src/brand.ts)

Update `REPO`, `REPO_URL`, `RELEASES_URL`, and `GITHUB_API_RELEASES` to point the built-in updater and issue reporter at your own GitHub repository.

## License & Attribution

Black Wall is licensed under the **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)).  
See [NOTICE.md](NOTICE.md), [UPSTREAM.md](UPSTREAM.md), and [MODIFICATIONS.md](MODIFICATIONS.md) for upstream attribution, third-party licenses, and a summary of changes.
