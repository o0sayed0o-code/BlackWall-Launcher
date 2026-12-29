# Black Wall v1.4.2 — Official GitHub Launch, Polished UI & Zero-Leak Builds

**Official Repository:** [`o0sayed0o-code/BlackWall-Launcher`](https://github.com/o0sayed0o-code/BlackWall-Launcher)

Upgrading from `v1.4.1`? Your saves, mods, profiles, and shader cache (`%APPDATA%\app.blackwall.launcher`) stay completely untouched. This release keeps **0 shader/cache changes** (`SHADER_PACK_SHA256` unchanged) and preserves Black Wall's stable AMD Radeon path intact.

---

## Highlights in v1.4.2

### Official GitHub Integration & Open-Source Polish
- Connected all built-in GitHub links, self-updater (`Check for updates`), issue templates, and NSIS installer metadata directly to **`o0sayed0o-code/BlackWall-Launcher`**.
- Published a redesigned flagship **`README.md`** and **`SECURITY.md`** showcasing Black Wall's **100% Offline Hybrid AI Assistant**, **49-Mod Catalog + VISE v1.2.1**, **NVIDIA/VRAM & AMD stability suite**, and **14-language (Arabic RTL) UI**.

### Cleaner Obsidian UI
- **Watermark-Free Quality Presets:** Removed the background canvas watermarks from `Max FPS`, `Performance`, `Balanced`, and `Quality` preset buttons for a sharper, symmetrically centered header strip.
- **Refined Default Theme Palette:** Removed the two orange+black themes (`Ember` and `Leonida`) from the default Theme swatches and Palette Studio, leaving 5 cohesive themes (`Black Wall`, `Obsidian`, `Paper`, `Vice`, `Ocean`) while preserving backwards compatibility for existing saved configs.

### Privacy-Hardened Release Binaries
- Added `--remap-path-prefix` and `/PDBALTPATH:%_PDB%` sanitization to `scripts/build-release.ps1` so **zero** local machine/user paths appear anywhere inside `blackwall.exe`, `blackwall-launcher.exe`, `blackwall-win64.zip`, or `BlackWall-Setup.exe`.

---

## Included Platform Highlights (v1.3.0 – v1.4.2)

- **Exclusive 100% Offline Hybrid AI Assistant (`✦ AI` / `Alt+A`):** Always-on frametime & VRAM observer, deterministic zero-hallucination Rust Expert Engine + strict Hardware Validator, Profile Comparison & Smart Hybrid Merge, grounded 49-mod conflict checks, and opt-in local `Qwen3-4B / 1.7B` sidecar (unloads automatically before gameplay).
- **49-Mod Curated Catalog + Pure-Rust VISE v1.2.1:** 36 one-click SHA-256-verified auto-installs (GitHub + `git.gtahub.st`) + 13 official releases, AmericasLauncher-style category browser, sticky Click-to-Inspect Details Panel, 1-click missing-loader helper, config preservation, and transactional Rollback.
- **NVIDIA, VRAM & RAM Guard Stability:** 9.5 GiB Ray Reconstruction deferral, explicit Streamline `slFreeResources` cleanup + opt-in pre-allocation, dedicated-GPU WDDM eviction telemetry + spill guard, Intel XeMFG positive SDK warning support, and default-on Prepare Shaders RAM Guard.

---

## Verification

Always verify your download against `SHA256SUMS.txt`:

```powershell
Get-FileHash -Algorithm SHA256 .\BlackWall-Setup.exe, .\blackwall-win64.zip
Get-Content .\SHA256SUMS.txt
```
