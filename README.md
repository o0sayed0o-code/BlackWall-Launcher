<p align="center">
  <img src="assets/social-preview.png" alt="Black Wall Launcher — Direct3D 12 Runtime, 100% Offline AI Assistant &amp; 49-Mod Catalog" width="100%" />
</p>

<h1 align="center">Black Wall Launcher</h1>

<p align="center">
  <strong>High-Stability Direct3D 12 Runtime, Desktop Launcher, 49-Mod Catalog &amp; 100% Offline Hybrid AI Assistant</strong><br />
  Obsidian Monolith UI · Zero-Hallucination Local AI Tuning · Verified SHA-256 Releases · 14 Languages (Full Arabic RTL)
</p>

<p align="center">
  <a href="https://github.com/o0sayed0o-code/BlackWall-Launcher/releases/latest">
    <img src="https://img.shields.io/badge/Release-v1.4.2-e8edf5?style=for-the-badge&logo=github&logoColor=070709&labelColor=0e0e12" alt="Release v1.4.2" />
  </a>
  <a href="https://o0sayed0o-code.github.io/BlackWall-Launcher/">
    <img src="https://img.shields.io/badge/Website-GitHub%20Pages-6366F1?style=for-the-badge&logo=googlechrome&logoColor=white" alt="Official Website" />
  </a>
  <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11%20x64-0078D6?style=for-the-badge&logo=windows11&logoColor=white" alt="Windows x64" />
  <img src="https://img.shields.io/badge/Graphics-Direct3D%2012%20%7C%20NVIDIA%20%26%20AMD-76B900?style=for-the-badge&logo=nvidia&logoColor=white" alt="Direct3D 12 NVIDIA and AMD" />
  <img src="https://img.shields.io/badge/AI%20Assistant-100%25%20Offline%20%7C%20Zero%20Hallucination-8B5CF6?style=for-the-badge" alt="Offline Hybrid AI Assistant" />
  <img src="https://img.shields.io/badge/Mod%20Catalog-49%20Verified%20Mods%20%2B%20VISE%201.2.1-0EA5E9?style=for-the-badge" alt="49 Verified Mods" />
  <img src="https://img.shields.io/badge/Languages-14%20(Incl.%20Arabic%20RTL)-10B981?style=for-the-badge" alt="14 Languages" />
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-GPL--3.0--or--later-25252f?style=for-the-badge" alt="GPL-3.0" />
  </a>
</p>

<p align="center">
  <a href="https://o0sayed0o-code.github.io/BlackWall-Launcher/"><strong>Official Website</strong></a> ·
  <a href="https://github.com/o0sayed0o-code/BlackWall-Launcher/releases/latest"><strong>Download v1.4.2</strong></a> ·
  <a href="#offline-hybrid-ai-assistant-exclusive"><strong>Offline AI Assistant</strong></a> ·
  <a href="#built-in-49-mod-catalog--vise-v121"><strong>49-Mod Catalog</strong></a> ·
  <a href="#quick-start"><strong>Quick Start</strong></a> ·
  <a href="https://github.com/o0sayed0o-code/BlackWall-Launcher/discussions"><strong>Discussions</strong></a> ·
  <a href="SECURITY.md"><strong>Security</strong></a>
</p>

> [!IMPORTANT]
> **Security & Verification First:** Always verify downloaded packages against `SHA256SUMS.txt` from the matching GitHub Release before running them. Black Wall ships **zero copyrighted game files**, **zero pre-bundled mods**, **zero API keys**, and **never downloads `.gguf` AI models, `llama-server.exe`, or catalog mods without your explicit click**.

---

## Why Black Wall?

Black Wall combines a rock-solid Direct3D 12 runtime with a sleek Obsidian Monolith desktop launcher—and introduces capabilities you will not find in standard launchers:

| Capability | Black Wall `v1.4.2` | Standard Launchers |
| :--- | :---: | :---: |
| **Built-In 100% Offline Hybrid AI Assistant** (Telemetry Observer + Deterministic Engine + Strict Validator + Optional Local Qwen3) | **Yes (Exclusive)** | No |
| **Profile Comparison & Smart Hybrid Merge** (Custom vs. AI Tuned with instant Undo) | **Yes** | No |
| **Built-In 49-Mod Catalog** (`36` 1-Click SHA-256 Auto-Installs + `13` Official Releases + Details Inspector + Rollback) | **Yes** | Partial / Manual |
| **Pure-Rust VISE v1.2.1 Installer** (Binary marker check, config preservation, instant ON/OFF toggle) | **Yes** | External Scripts |
| **NVIDIA & VRAM Stability Suite** (9.5 GiB RR Deferral, Streamline `slFreeResources`, WDDM Eviction Telemetry, RAM Guard, XeMFG) | **Yes** | Partial |
| **Stable AMD Radeon Path** (Preserves stable RDNA 2/3/APU baseline without experimental regressions) | **Yes** | Varies |
| **Isolated User Data & Zero Telemetry** (`%APPDATA%\app.blackwall.launcher`, Portable Mode, Path-Sanitized Binaries) | **Yes** | Varies |
| **Full 14-Language UI Including Native Arabic RTL** | **Yes** | Limited |

---

## Offline Hybrid AI Assistant (Exclusive)

Black Wall is engineered with a **100% local, privacy-first Hybrid AI Assistant** (`✦ AI` floating button or `Alt+A`) built specifically to eliminate stutter, VRAM spillover, and trial-and-error tuning without risking invalid settings:

- **Strict Separation of Powers (Zero Hallucination):** The optional local LLM **never** writes or decides raw settings directly. **Only** the deterministic Rust **Expert Engine (`engine.rs`)** and fail-closed **Hardware Validator (`validator.rs`)**—backed by an indexed Knowledge Base of **281 verified settings & runtime options**—can propose, validate, and apply changes.
- **Always-On Gameplay Telemetry Observer:** Passively analyzes frametime pacing (`times between presents`), FPS/draw counts, pipeline stalls, PC RAM pressure, WDDM VRAM evictions (`card memory: MOVED OUT`), and full `ViceHook.log` mod spikes—with zero runtime overhead.
- **Closed-Loop Post-Session Recommendations:** After a play session, review concrete evidence-backed fixes with individual checkboxes, save safely to an isolated **`AI Tuned`** profile (never overwriting your custom profile), and revert any time with 1-click **Undo**.
- **Profile Comparison & Smart Hybrid Merge:** Compare your custom profile side-by-side against `AI Tuned` with real session FPS/stutter telemetry and pick the best setting from either profile.
- **Grounded Mod & Conflict Intelligence:** Ask the assistant in English or Arabic about any of the **49 catalog mods** or run instant conflict & loader checks directly from the chat drawer.
- **100% Opt-In Local Qwen3 Sidecar (`Qwen3-4B` / `Qwen3-1.7B`):** The deterministic Expert Engine works out-of-the-box with **0 MB downloaded**. If you want natural Arabic/English conversational explanations, you can optionally install `llama-server` (SHA-256 verified) and Qwen3 GGUF from the **Local AI** tab—**automatically unloaded from RAM before gameplay starts** so your game keeps every megabyte of memory.

---

## Built-In 49-Mod Catalog & VISE v1.2.1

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
- **1-Click Dependency Helper & Transactional Rollback:** Automatically offers to install a missing loader (`VISE` / `ViceHook`), safely skips bundled helper `.cmd`/`.ps1`/`.exe` scripts, blocks zip-slip traversal, preserves your existing config files (`Kerosene/settings.ini`, `vise.ini`, `pandamart.ini`, `*.toml`), and creates rollback backups for clean 1-click uninstall.

---

## Stability & Performance Architecture

- **NVIDIA RTX & VRAM Protection (`Settings → Advanced`):**
  - Automatic **9.5 GiB DLSS Ray Reconstruction deferral** with 15 s hysteresis hold (plus opt-in `Force On` override).
  - Explicit **Streamline `slFreeResources`** VRAM cleanup when switching or disabling DLSS Frame Generation + opt-in **Pre-Allocate Frame Gen** (`LARP_FG_AHEAD=1`) to remove first-frame menu hitches.
  - Dedicated-GPU **WDDM VRAM eviction tracking** (`card memory: MOVED OUT`) + opt-in **VRAM Spill Guard** (`LARP_REFUSAL_PARK=1`) & **Compact 32 MiB Heaps** (`LARP_CARD_HEAPS_FIT=1`) for 8–12 GB cards.
  - **Intel XeSS Frame Generation (XeMFG)** positive SDK warning tolerance for reliable non-Intel GPU operation.
- **Prepare Shaders RAM Guard (On by Default):** Caps shader-preparation worker threads safely on `<= 24 GB` RAM systems (`4` on `<= 12 GB`, `6` on `<= 16 GB`, `8` on `<= 24 GB`) to prevent Windows commit OOM without touching shader output or cache compatibility.
- **Stable AMD Radeon Support:** Keeps Black Wall's verified RDNA 2/3 & Ryzen Z1 Extreme / Radeon 780M path clean and untouched (experimental AMD regressions excluded).
- **Zero-Touch Shader & Cache Compatibility:** Preserves exact cache formats and replacement shader integrity (`SHADER_PACK_SHA256` verified on every release build).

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
