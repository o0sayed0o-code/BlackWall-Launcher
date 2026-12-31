<p align="center">
  <img src="assets/social-preview.png" alt="Black Wall Launcher — Direct3D 12 Runtime, 100% Offline AI Assistant &amp; 49-Mod Catalog" width="100%" />
</p>

<h1 align="center">Black Wall Launcher</h1>

<p align="center">
  <strong>High-Stability Direct3D 12 Runtime, 2.4× Faster Shader Startup, Desktop Launcher, 49-Mod Catalog &amp; 100% Offline Hybrid AI Assistant</strong><br />
  Obsidian Monolith UI · ★ Favorite AI Baseline · Background App Cleaner · Mod Hotkey Editor · Verified SHA-256 Releases · 14 Languages (Full Arabic RTL)
</p>

<p align="center">
  <a href="https://github.com/o0sayed0o-code/BlackWall-Launcher/releases/latest">
    <img src="https://img.shields.io/badge/Release-v1.5.0-e8edf5?style=for-the-badge&logo=github&logoColor=070709&labelColor=0e0e12" alt="Release v1.5.0" />
  </a>
  <a href="https://o0sayed0o-code.github.io/BlackWall-Launcher/">
    <img src="https://img.shields.io/badge/Website-GitHub%20Pages-6366F1?style=for-the-badge&logo=googlechrome&logoColor=white" alt="Official Website" />
  </a>
  <img src="https://img.shields.io/badge/Shader%20Startup-2.4x%20Faster%20%7C%200B%20Shader%20Diff-10B981?style=for-the-badge&logo=speedtest&logoColor=white" alt="2.4x Faster Shader Startup" />
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6?style=for-the-badge&logo=windows11&logoColor=white" alt="Windows x64" />
  <img src="https://img.shields.io/badge/Graphics-Direct3D%2012%20%7C%20NVIDIA%20%26%20AMD-76B900?style=for-the-badge&logo=nvidia&logoColor=white" alt="Direct3D 12 NVIDIA and AMD" />
  <img src="https://img.shields.io/badge/AI%20Assistant-100%25%20Offline%20%7C%20%E2%98%85%20Favorite%20Anchor-8B5CF6?style=for-the-badge" alt="Offline Hybrid AI Assistant" />
  <img src="https://img.shields.io/badge/Mod%20Catalog-49%20Mods%20%2B%20Hotkey%20Editor-0EA5E9?style=for-the-badge" alt="49 Verified Mods" />
  <img src="https://img.shields.io/badge/Languages-14%20(Incl.%20Arabic%20RTL)-10B981?style=for-the-badge" alt="14 Languages" />
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-GPL--3.0--or--later-25252f?style=for-the-badge" alt="GPL-3.0" />
  </a>
</p>

<p align="center">
  <a href="https://o0sayed0o-code.github.io/BlackWall-Launcher/"><strong>Official Website</strong></a> ·
  <a href="https://github.com/o0sayed0o-code/BlackWall-Launcher/releases/latest"><strong>Download v1.5.0</strong></a> ·
  <a href="#whats-new-in-v150-record-breaking-shader-startup"><strong>What's New &amp; Benchmarks</strong></a> ·
  <a href="#offline-hybrid-ai-assistant-exclusive"><strong>Offline AI Assistant</strong></a> ·
  <a href="#built-in-49-mod-catalog-hotkey-editor--vise-v121"><strong>49-Mod Catalog</strong></a> ·
  <a href="#quick-start"><strong>Quick Start</strong></a> ·
  <a href="https://github.com/o0sayed0o-code/BlackWall-Launcher/discussions"><strong>Discussions</strong></a> ·
  <a href="SECURITY.md"><strong>Security</strong></a>
</p>

> [!IMPORTANT]
> **Security & Verification First:** Always verify downloaded packages against `SHA256SUMS.txt` from the matching GitHub Release before running them. Black Wall ships **zero copyrighted game files**, **zero pre-bundled mods**, **zero personal configs**, **zero API keys**, and **never downloads `.gguf` AI models, `llama-server.exe`, or catalog mods without your explicit click**.

---

## What's New in `v1.5.0` — Record-Breaking Shader Startup

![NEW](https://img.shields.io/badge/NEW-v1.5.0%20Release-10B981?style=flat-square)

Black Wall `v1.5.0` shatters the shader pipeline startup bottleneck while keeping **100% identical visual quality, `0 bytes` shader/pipeline diff, and full cache compatibility** (`SHADER_PACK_SHA256` unchanged).

### Real-World Benchmark: `v1.4.2` vs `v1.5.0` (Same Hardware, Same Visual Quality)

Measured end-to-end on real hardware (**Lenovo Legion Go — Ryzen Z1 Extreme / Radeon 780M, 16 GB shared UMA**) across identical sessions with zero visual compromise:

| Metric | `v1.4.2` (Before) | `v1.5.0` (After) | Improvement |
| :--- | :---: | :---: | :---: |
| **`render phases` Main-Thread Hold** | `12.4 – 12.8 s` (`405` queued) | **`0.167 s`** (`9` queued) | **`74× faster`** |
| **Total Boot → `render phases` Ready** | `87.6 – 92.1 s` | **`37.41 – 38.85 s`** | **`2.4× faster` (`−54 s`)** |
| **Startup Pipeline Queue Workers** | `56.2 – 61.3 s` | **`22.30 – 23.78 s`** | **`−63%` faster** |
| **Gameplay Pipeline Stalls** | `116 – 399 stalls` | **`8 – 12 stalls`** | **`−95%` fewer stalls** |
| **BLAKE3 Warm Cache Re-Scan** | Full rescan every run | **`1.8 s`** (smart skip) | **Instant warm check** |
| **Free System RAM Before Play** | `~2.4 – 3.5 GB` | **`6,030 MB`** (`0` RAM skips) | **Zero preload skips** |
| **Shader & Pipeline Diff** | Baseline (`v1.2.0`) | **`0 bytes`** | **100% identical visuals** |

### Highlights Included in `v1.5.0`

- ![NEW](https://img.shields.io/badge/NEW-10B981?style=flat-square) **5+1 Shader Pipeline Acceleration Engine:** Smart BLAKE3 cache skip (`1.8 s`), `Drawn`-only Quick Launch (`preloadNoDepthMode = drawn`), background OS page-cache pre-warming before launch, parallel D3D12 PSO deserialization (`22.30 s`), Windows Defender exclusion one-click helper, and safe `prepareMode` tuning (`Balanced` / `Fast` / `Full`).
- ![NEW](https://img.shields.io/badge/NEW-10B981?style=flat-square) **Opt-In Background App Cleaner:** Free gigabytes of RAM before launch (silent auto-clean or quick confirmation modal + auto-relaunch on exit) with immutable protection for Windows system services, controllers, and **OneDrive / Cloud Files** (preventing `0xC0000006` in-page I/O crashes) plus a user-closed-only **Respawn Guard**.
- ![NEW](https://img.shields.io/badge/NEW-10B981?style=flat-square) **★ Favorite Baseline Anchor & Inline AI Comparison:** Pin your best real-world tuning as **★ Favorite** (`%APPDATA%\app.blackwall.launcher\assistant\favorite.json` — strictly local to each user). Future AI proposals clearly carry a **`🧪 Experimental Trial`** badge, offer an inline **`⇄ Compare ★ Favorite vs AI`** table, learn from both **Restore ★ Favorite** and **Dismiss** (zero nagging while staying alert for real hazards like VRAM ≥ 92% or crashes), and protect against false cascading downgrades.
- ![NEW](https://img.shields.io/badge/NEW-10B981?style=flat-square) **In-Launcher Mod Hotkey Editor & Instant Auto-Refresh:** Newly installed mods immediately appear in **Mods → Installed** with instant ON/OFF toggles, live conflict warnings (`⚠`), and a visual **Keyboard + Controller Hotkey Editor** for `.ini` / `.json` / `.cfg` mods.
- ![NEW](https://img.shields.io/badge/NEW-10B981?style=flat-square) **Classic AMD & NVIDIA Runtime Upgrades:** Preserves crisp AMD Series S textures by suppressing over-aggressive negative mip bias (`-1.5`), upgrades NVIDIA DLSS Ray Reconstruction (`>= 32` jitter phases + Model E from `Balanced` up), and enables **Profile-Aware DXCache** (`dx_cache_<console>_<graphics>`).
- ![NEW](https://img.shields.io/badge/NEW-10B981?style=flat-square) **UMA / ★ Favorite-Aware VRAM Check & Polished Self-Updater:** Effective observed UMA VRAM budget recognition (no false `6 GB` downgrade warnings on Legion Go / ROG Ally handhelds), smooth fade-out update banner with `✕` dismiss, verified forward updates (`v1.4.2 → v1.5.0`) and 1-click version rollback (`v1.5.0 → v1.4.2`), automatic restart, and an automatic **"What's New"** modal on first launch after updating.

---

## Why Black Wall?

Black Wall combines a rock-solid Direct3D 12 runtime with a sleek Obsidian Monolith desktop launcher—and introduces capabilities you will not find in standard launchers:

| Capability | Black Wall `v1.5.0` | Standard Launchers |
| :--- | :---: | :---: |
| **5+1 Shader Pipeline Acceleration** (`2.4×` faster boot, `74×` faster `render phases`, `0 B` shader diff) ![NEW](https://img.shields.io/badge/NEW-10B981?style=flat-square) | **Yes (Exclusive)** | No |
| **Built-In 100% Offline Hybrid AI Assistant + ★ Favorite Anchor** (Telemetry Observer + Deterministic Engine + Inline Comparison + Optional Local Qwen3) ![NEW](https://img.shields.io/badge/NEW-10B981?style=flat-square) | **Yes (Exclusive)** | No |
| **Opt-In Background App Cleaner + OneDrive Guard** (Up to `6,030 MB` free RAM + auto-relaunch on exit) ![NEW](https://img.shields.io/badge/NEW-10B981?style=flat-square) | **Yes** | No |
| **Built-In 49-Mod Catalog + Visual Hotkey Editor & Conflict Detector** (`36` 1-Click SHA-256 Auto-Installs + Instant Auto-Refresh) ![NEW](https://img.shields.io/badge/NEW-10B981?style=flat-square) | **Yes** | Partial / Manual |
| **Pure-Rust VISE v1.2.1 Installer** (Binary marker check, config preservation, instant ON/OFF toggle) | **Yes** | External Scripts |
| **NVIDIA & VRAM Stability Suite** (9.5 GiB RR Deferral, Model E + `>= 32` Jitter, `slFreeResources`, Profile-Aware DXCache, WDDM Telemetry, XeMFG) | **Yes** | Partial |
| **Stable AMD Radeon & Handheld UMA Path** (Preserves crisp RDNA 2/3/780M baseline + real UMA budget detection) | **Yes** | Varies |
| **SHA-256 Self-Updater, 1-Click Rollback & Zero Telemetry** (`%APPDATA%\app.blackwall.launcher`, Portable Mode, Path-Sanitized Binaries) | **Yes** | Varies |
| **Full 14-Language UI Including Native Arabic RTL** | **Yes** | Limited |

---

## Offline Hybrid AI Assistant (Exclusive)

Black Wall is engineered with a **100% local, privacy-first Hybrid AI Assistant** (`✦ AI` floating button or `Alt+A`) built specifically to eliminate stutter, VRAM spillover, and trial-and-error tuning without risking invalid settings:

- **Strict Separation of Powers (Zero Hallucination):** The optional local LLM **never** writes or decides raw settings directly. **Only** the deterministic Rust **Expert Engine (`engine.rs`)** and fail-closed **Hardware Validator (`validator.rs`)**—backed by an indexed Knowledge Base of **281 verified settings & runtime options**—can propose, validate, and apply changes.
- **Always-On Gameplay Telemetry Observer:** Passively analyzes frametime pacing (`times between presents`), FPS/draw counts, pipeline stalls, PC RAM pressure, WDDM VRAM evictions (`card memory: MOVED OUT`), and full `ViceHook.log` mod spikes—with zero runtime overhead.
- **Closed-Loop Post-Session Recommendations:** After a play session, review concrete evidence-backed fixes with individual checkboxes, save safely to an isolated **`AI Tuned`** profile (never overwriting your custom profile), and revert any time with 1-click **Undo**.
- **★ Favorite Baseline Anchor & Trial Mode (`v1.5.0`):** Pin your best real-world config as **★ Favorite** (`assistant/favorite.json`, local-only). New AI proposals are labeled **`🧪 Experimental Trial`**, show an inline **`⇄ Compare ★ Favorite vs AI`** 3-column table, learn from **Restore ★ Favorite** and **Dismiss** so they never nag you on a healthy setup, and still wake up immediately for genuine hazards (VRAM ≥ 92%, OOM, crashes, or severe FPS collapse).
- **Profile Comparison & Smart Hybrid Merge:** Compare your custom profile side-by-side against `AI Tuned` with real session FPS/stutter telemetry and pick the best setting from either profile.
- **Zero-Cost Guardrails & Persistent Undo:** Wait-for-New-Session anti-cascade guard prevents stacked downgrades on stale telemetry, zero-FPS-cost tweaks (`sharpening`, `prepareMode`) are excluded from regression blame, and 0-window crash runs lock out destructive quality drops.
- **Grounded Mod, Shader & Cleaner Intelligence:** Ask the assistant in English or Arabic about any of the **49 catalog mods**, shader Quick Launch (`Auto`/`Drawn`), `prepareMode`, or the Background App Cleaner directly from the chat drawer.
- **100% Opt-In Local Qwen3 Sidecar (`Qwen3-4B` / `Qwen3-1.7B`):** The deterministic Expert Engine works out-of-the-box with **0 MB downloaded**. If you want natural Arabic/English conversational explanations, you can optionally install `llama-server` (SHA-256 verified) and Qwen3 GGUF from the **Local AI** tab—**automatically unloaded from RAM before gameplay starts** so your game keeps every megabyte of memory.

---

## Built-In 49-Mod Catalog, Hotkey Editor & VISE v1.2.1

Open **Mods → Mods Catalog (`49`)** for an AmericasLauncher-style category browser paired with a sticky **Click-to-Inspect Details Panel**:

| Category | Count | Highlights |
| :--- | :---: | :--- |
| **Loaders & Frameworks** | **3** | `VISE v1.2.1` (SHA-256 pinned pure-Rust installer + toggle), `ViceHook`, `VIper Framework` |
| **Trainers & Menus** | **9** | `Kerosene`, `World Smith Trainer VI` (1-click `git.gtahub.st` + `SHA256SUMS`), `Menyoo DX12`, `ViceX`, `SunsetX`, `cpVICE`, `GTA6Master`, `Modmee`, `M0 Mod Menu` |
| **PC Fixes & QoL** | **16** | `JF PC Native Controls`, `TrueKeys`, `Auto Indicator`, `auxVI`, `VI VR Mod`, `Custom Radio`, `Radio Volume`, `Realistic Damage`, `Immersive Lights`, `SuperGTA`, `x3GPS`, `x3Inferno`, `VI Emotes`, and more |
| **Phone Apps** | **11** | `PandaMart`, `More App Slots`, `Phone Hub`, `VC Network`, `Discord Phone`, `HelpMe-911`, `Leonida Exchange`, `Ober Driver`, `Real iPhone`, `ViceNET`, `VICEHUSTLING` |
| **World & Fun** | **8** | `ExtendedShops`, `Superhero Mod`, `Real Brands VI`, `Real Car Logos`, `Welcome to Miami`, `VarIable Weather`, `Vice City Taxi`, `Leonida Police Backup` |
| **Multiplayer** | **2** | `VI:MP`, `Sawgrass` |

**Built-In Mod Safety Guarantees:**
- **36 one-click SHA-256-verified auto-installs** (GitHub web releases + `git.gtahub.st` Forgejo—zero `api.github.com` 403 rate limits) + **13 external official release links**.
- **Click-to-Inspect Details Panel:** Inspect the full description, **What's Included** checklist, target folder, approximate size, hotkeys, requirements, and conflicts *before* downloading.
- **Instant Auto-Refresh & Visual Hotkey Editor (`v1.5.0`):** Installed mods appear immediately in **Mods → Installed** with instant ON/OFF toggles, a conflict awareness banner & live duplicate-key badges (`⚠`), and a visual Keyboard + Controller hotkey editor for `.ini` / `.json` / `.cfg` mods.
- **1-Click Dependency Helper & Transactional Rollback:** Automatically offers to install a missing loader (`VISE` / `ViceHook`), safely skips bundled helper `.cmd`/`.ps1`/`.exe` scripts, blocks zip-slip traversal, preserves your existing config files (`Kerosene/settings.ini`, `vise.ini`, `pandamart.ini`, `*.toml`), and creates rollback backups for clean 1-click uninstall.

---

## Stability & Performance Architecture

- **5+1 Shader Pipeline Acceleration (`v1.5.0`):**
  - **Smart BLAKE3 Cache Skip (`1.8 s`):** Skips redundant re-preparation when game shaders and cache fingerprints are already up to date.
  - **Quick Launch (`Drawn` mode):** Preloads only drawn pipelines (`preloadNoDepthMode = drawn`) and defers rarely seen depth-only pipelines cleanly.
  - **Background OS Page-Cache Pre-Warming & Parallel PSO Deserialization:** Warms pipeline blobs asynchronously before launch and deserializes across threads (`22.30 s` workers / `0.167 s` `render phases` hold).
  - **Profile-Aware DXCache (`dx_cache_<console>_<graphics>`):** Prevents driver PSO cache invalidations when switching console or quality presets.
- **NVIDIA RTX & VRAM Protection (`Settings → Advanced`):**
  - Automatic **9.5 GiB DLSS Ray Reconstruction deferral** with 15 s hysteresis hold, **`>= 32` jitter phases**, and **Model E from `Balanced` up** (plus opt-in `Force On` override).
  - Explicit **Streamline `slFreeResources`** VRAM cleanup when switching or disabling DLSS Frame Generation + opt-in **Pre-Allocate Frame Gen** (`LARP_FG_AHEAD=1`) to remove first-frame menu hitches.
  - Dedicated-GPU **WDDM VRAM eviction tracking** (`card memory: MOVED OUT`) + opt-in **VRAM Spill Guard** (`LARP_REFUSAL_PARK=1`) & **Compact 32 MiB Heaps** (`LARP_CARD_HEAPS_FIT=1`) for 8–12 GB cards.
  - **Intel XeSS Frame Generation (XeMFG)** positive SDK warning tolerance for reliable non-Intel GPU operation.
- **Prepare Shaders RAM Guard (On by Default):** Caps shader-preparation worker threads safely on `<= 24 GB` RAM systems (`4` on `<= 12 GB`, `6` on `<= 16 GB`, `8` on `<= 24 GB`) to prevent Windows commit OOM without touching shader output or cache compatibility.
- **Stable AMD Radeon & Handheld UMA Support:** Keeps Black Wall's verified RDNA 2/3 & Ryzen Z1 Extreme / Radeon 780M path clean (suppressing over-aggressive Series S `-1.5` negative mip bias while recognizing real observed UMA VRAM budgets).
- **Zero-Touch Shader & Cache Compatibility:** Preserves exact cache formats and replacement shader integrity (`SHADER_PACK_SHA256` verified on every release build, `0 bytes` shader/pipeline diff).

---

## Master Release Packages

Download directly from [**GitHub Releases**](https://github.com/o0sayed0o-code/BlackWall-Launcher/releases/latest):

| Package | Target Use Case | Highlights |
| :--- | :--- | :--- |
| **`BlackWall-Setup.exe`** | **Recommended Windows Installer** | Per-user NSIS installer into `%LOCALAPPDATA%\BlackWall` (no UAC/admin required), Desktop & Start Menu shortcuts, in-place self-updater ready. |
| **`blackwall-win64.zip`** | **Portable Windows x64 Archive** | Extract anywhere outside your game directory. Drop an empty `blackwall-portable.txt` next to `blackwall-launcher.exe` to keep all config beside the executable. |
| **`SHA256SUMS.txt`** | **Integrity Verification** | Official SHA-256 checksums for every artifact in the release. |

### Verify Package Integrity (PowerShell)

```powershell
Get-FileHash -Algorithm SHA256 .\BlackWall-Setup.exe, .\blackwall-win64.zip
Get-Content .\SHA256SUMS.txt
```

---

## Requirements

| Component | Minimum / Tested Specification |
| :--- | :--- |
| **OS** | Windows 10 / 11 64-bit (experimental Linux via Proton/Wine: see [linux/README.md](linux/README.md)) |
| **CPU** | x86-64-v3 CPU with AVX2 support |
| **GPU** | Direct3D 12 GPU with Enhanced Barriers, Shader Model 6.6, Resource Binding Tier 3, 32-lane waves — **NVIDIA RTX** (recommended) or **AMD Radeon RX 6000+ / RDNA 2+ / 780M** (`8 GB+` VRAM / UMA budget recommended; DXR 1.1 for ray tracing) |
| **Runtime** | Microsoft Edge WebView2 Evergreen Runtime (for GUI launcher; `blackwall.exe` CLI works standalone) |
| **Game Files** | Your own legally obtained game installation (never distributed with Black Wall) |

---

## Quick Start

1. **Install & Verify:** Download `BlackWall-Setup.exe` (or `blackwall-win64.zip`) and `SHA256SUMS.txt` from [**Releases**](https://github.com/o0sayed0o-code/BlackWall-Launcher/releases/latest), verify the SHA-256 hash, and launch **Black Wall**.
2. **Select Game Folder & Runtimes:** Open **Settings → Launcher → Folders** and select your game directory. Black Wall automatically verifies and fetches official GPU runtimes (`D3D12 Agility SDK`, `DLSS`, `FSR`, `Streamline`, `SDL3`) under **System → Runtimes** (or disable auto-install to manage them manually).
3. **Configure, Tune & Play:**
   - Choose a **Console profile** (`Series S` / `Series X` / `PS5 Pro`) and **Quality preset** (`Max FPS`, `Performance`, `Balanced`, `Quality`, or `Custom`) under **Settings → Graphics**.
   - Optionally install community mods from **Mods → Mods Catalog (`49`)** or open **✦ AI (`Alt+A`)** for live session diagnostics and zero-hallucination tuning.
   - Click **Play** (shaders compile once on first launch; subsequent launches start immediately).

---

## In-Game Hotkeys & Controls

| Key | Action |
| :---: | :--- |
| **`F10`** | Open / close in-game **Settings Overlay** (Graphics, Display, Controls, DualSense, Advanced) |
| **`F9`** | Cycle **Performance Overlay** (Compact → Full frame-time graph with hitch markers → Off) |
| **`F11`** | Dismiss / toggle **Performance Alerts** bar |
| **`F7`** | Toggle **First-Person Camera** (when enabled in Settings → Game → Camera) |
| **`Alt + A`** | Open / close **Offline Hybrid AI Assistant** drawer inside the launcher |

- **DualSense & Controller Support:** Native Xbox/PlayStation input with optional **SDL3** mode (**Settings → Controls → PlayStation controller input**), full key remapping, and `LARP_HIDE_PAD_CURSOR=1` support.
- **HDR & Ultrawide:** Full HDR10 calibration (`Peak brightness`, `Black level`, `Picture brightness`, `HUD paper white`) and per-display window memory.
- **Built-In Version Rollback:** Switch to previous stable releases anytime under **Settings → Launcher → Version → Other versions** without touching saves, mods, or shader caches.

---

## Building from Source

Requires Windows 10/11 x64, Visual Studio 2022/2026 C++ Build Tools (`x64`), Windows SDK (`dxc.exe`), Rust (`rust-toolchain.toml`), Node.js + `pnpm`, and optional NSIS 3.x (`makensis.exe`):

```powershell
# 1. Run launcher frontend tests & build
pnpm --dir launcher install --frozen-lockfile
pnpm --dir launcher test
pnpm --dir launcher build

# 2. Run Rust verification suites
cargo test --manifest-path launcher/src-tauri/Cargo.toml --locked --offline mods::
cargo test --manifest-path launcher/src-tauri/Cargo.toml --locked --offline assistant::
cargo test -p larp-gpu --lib --locked --offline rr::tests

# 3. Build clean, path-sanitized Windows release packages (ZIP + optional NSIS Setup.exe)
.\scripts\build-release.ps1 -SkipInstaller
```

> Release builds automatically strip local machine/user paths via `--remap-path-prefix` and `/PDBALTPATH:%_PDB%`, verify `blackwall.exe shader-key`, check `SHADER_PACK_SHA256`, and generate `dist/SHA256SUMS.txt`.

---

## Documentation & Legal

- **[CHANGELOG.md](CHANGELOG.md)** — Full version history and release notes.
- **[MODIFICATIONS.md](MODIFICATIONS.md)** — Prominent modifications log (GPL-3.0 Section 5(a)).
- **[NOTICE.md](NOTICE.md)** — Upstream attribution (VODKA, LarpCity, Tequila) and third-party licenses.
- **[SECURITY.md](SECURITY.md)** — Binary verification, privacy guarantees, and security reporting.
- **[linux/README.md](linux/README.md)** — Experimental Linux / Proton / Wine setup guide.
- **[UPSTREAM.md](UPSTREAM.md)** — Architectural isolation and upstream sync guidelines.

**License:** Black Wall is free and open-source software distributed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). See [LICENSE](LICENSE) for full terms. Black Wall is an independent community project and is not affiliated with or endorsed by any game publisher or upstream maintainer.
