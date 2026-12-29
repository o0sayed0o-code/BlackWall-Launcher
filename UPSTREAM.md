# Upstream Tracking & Sync Guide

## Baseline

- **Upstream Project:** VODKA (GPL-3.0-or-later)
- **Imported Version:** `v0.9.2` (clean local source snapshot)
- **Git Baseline Tag:** `upstream-v0.9.2` (previous baseline: `upstream-v0.7.6`)
- **Black Wall Current Release:** `v1.4.2`
- **Official GitHub Repository:** `https://github.com/o0sayed0o-code/BlackWall-Launcher`

## Architectural Isolation Rules

To keep future upstream merges clean and conflict-free while maintaining a 100% clean Black Wall identity:

1. **Centralized Brand Configuration:**
   - Backend constants live in `launcher/src-tauri/src/brand.rs`.
   - Frontend constants live in `launcher/src/brand.ts`.
   - When connecting your own GitHub repository or release mirror, update `REPO`, `REPO_URL`, `RELEASES_URL`, and `GITHUB_API_RELEASES` in `brand.rs` (plus `brand.ts` and `.github/`).
2. **Untouched Engine Internals:**
   - Internal crate names (`larp-*`) and `LARP_*` runtime environment variables are intentionally preserved verbatim so upstream GPU, shader-translator, and HLE improvements merge cleanly without breaking cache compatibility (`crates/larp-gpu/tests/v072_cache_compat.rs`).
3. **Isolated User Data:**
   - Application identifier: `app.blackwall.launcher` (`%APPDATA%\app.blackwall.launcher` on Windows, `~/.config/blackwall` on Linux).
   - Portable mode marker: `blackwall-portable.txt`.
   - Installer directory: `%LOCALAPPDATA%\BlackWall`.
   - PC Setup Windows registry isolation: `HKCU\Software\BlackWall\PcSetup` and `HKLM\SOFTWARE\BlackWall\PcSetup`.
   - Never reads from or writes to legacy VODKA directories or registry keys.

## Syncing a Future Upstream Repository

Once you have a new upstream Git URL:

```powershell
git remote add upstream <UPSTREAM_REPO_URL>
git fetch upstream
git checkout -b sync/upstream-update
git merge upstream/main --no-commit
# Keep Black Wall branding files (brand.rs, brand.ts, tauri.conf.json, icons, scripts/blackwall-setup.nsi)
.\scripts\check.ps1 -Scope Full
```
