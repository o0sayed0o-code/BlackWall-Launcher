# Black Wall Launcher v1.5.0 — Breaking the Shader Startup Barrier, ★ Favorite Anchor AI & Mod Hotkey Editor

> **Zero Shader/Pipeline Diff (`SHADER_PACK_SHA256` unchanged)** · **2.4× Faster Boot (`37.4s` vs `87.6–92.1s`)** · **`167 ms` Render Phases Hold (`74×` Faster)** · **Zero Personal Data or Auto-Downloads**

Upgrading from **Black Wall v1.4.2**? Click **Update v1.5.0** inside the launcher's bottom-left version menu (or the dismissible top update banner) — Black Wall verifies `SHA256SUMS.txt`, backs up your saves, keeps all mods & shader caches intact, restarts automatically, and opens the new **"What's New in v1.5.0"** guide! You can also switch back to **v1.4.2** anytime under **Other versions**.

---

## Real-World Shader Startup Benchmarks (`v1.4.2` → `v1.5.0`)

Measured on real `16 GB` shared-memory hardware (AMD Ryzen Z1 Extreme · Radeon 780M · Warm Cache · `0` shader misses · `0` visual compromises):

| Metric | `v1.4.2` Baseline | **`v1.5.0` Release** | Gain |
| :--- | :---: | :---: | :---: |
| **`render phases` Pipeline Hold** | `12.4 – 12.8 s` (`1,054–1,174` queued) | **`0.167 s` (`167 ms` · `9` queued)** | **`74× – 76×` faster** |
| **Total Boot → `render phases` Ready** | `87.6 – 92.1 s` | **`37.41 – 38.85 s`** | **`2.4×` faster** |
| **Startup Pipeline Workers Queue** | `56.2 – 61.3 s` | **`22.30 – 23.78 s`** (`0` skipped) | **`-63%` faster** |
| **Mid-Play Pipeline Stalls** | `116 – 399` stalls | **`8 – 12` stalls** (`211 ms` peak) | **`-95%` fewer stalls** |
| **`Prepare Shaders` Re-Scan (BLAKE3 Index)** | Full multi-GB re-scan | **`1.8 s`** (`25,985` shaders, `0` misses) | **Near-instant** |
| **Pre-Launch Free RAM (with Game Boost)** | `3,897 – 4,411 MB` (`2→1` workers) | **`6,030 MB`** (`3` unthrottled workers) | **`+1.6–2.1 GB` free** |
| **Shader & Cache Compatibility** | Baseline | **`0` bytes changed** | **100% compatible** |

---

## Highlights & New Features (`NEW`)

### ⚡ 5+1 Safe Shader & Pipeline Speedups
- **Incremental BLAKE3 Archive Scan Index (`< 2 s` re-scans)** + bounded (`<= 4` thread) parallel container header pre-scan.
- **Smart Default `Balanced` Prepare Mode** (`3–5×` faster initial prep; `Fast` & `Full` still available).
- **Silent Background Shader Pre-Warming** (`BELOW_NORMAL_PRIORITY_CLASS`, yields instantly on `Play`).
- **Quick Launch (`preloadNoDepthMode = drawn`)** available in Settings → Advanced and directly inside the AI Boost card.
- **Windows Defender Shader Cache Exclusion** in **System → PC Setup** (opt-in UAC action) + automatic pre-launch launcher/WebView2 working-set trimming (`K32EmptyWorkingSet`).

### 🧹 Safe Opt-In Background App Cleaner (Game Boost)
- Reclaims gigabytes of RAM before Play with **both** a fast 1-click preview popup (`Confirm`) and silent `WM_CLOSE` auto-clean (`Auto`), a strict respawn guard watching **only** apps you closed, and crash-safe post-game auto-restore.
- **Immutable Protection Allowlist:** Windows services, GPU drivers, audio, controllers/handheld tools, **OneDrive & Cloud Files (`OneDrive.exe`, `GoogleDriveFS.exe`, `FileCoAuth.exe`)**, and Black Wall itself can never be closed.

### ✦ Offline AI Assistant — `★ Favorite Anchor`, `🧪 Experimental Trials` & Preference Learning
- **Pin `★ Favorite` Locally:** Save your best-feeling setup in your own local config (`assistant/favorite.json`, never bundled). Future suggestions carry a **`🧪 Experimental Trial`** badge + an inline **`⇄ Compare ★ Favorite vs AI`** table (`Keep ★ Favorite` vs `Try AI Proposal`).
- **Post-Trial Verdict & 1-Click Restore/Promote:** Automatically compares trial sessions against your `★ Favorite` and offers 1-click **Restore ★ Favorite** or **Promote ★**.
- **Smart Preference Learning + Active Hazard Wakeup:** Learns declined trials from `Undo`, `Restore ★ Favorite`, and `Dismiss`, prevents back-to-back stale-session cascades (`Wait-for-New-Session`), filters zero-FPS-cost tweaks from false regression alerts, locks settings after early crashes, and wakes up immediately on any real VRAM (`>= 92%`), GPU hang, or severe FPS collapse.
- **UMA & ★ Favorite-Aware `System → Health` VRAM Check:** Uses real observed DXGI/UMA VRAM budget and respects pinned `★ Favorite` setups (zero false `6 GB` warnings on Legion Go / ROG Ally, full protection retained for true `6 GB` discrete cards).

### 🎯 Classic Engine Precision Upgrades (AMD + NVIDIA · `0`-Byte Shader Diff)
- **Series S `-1.5 manual_mip_bias` auto-suppression** under DLSS/FSR/XeSS (`LARP_TITLE_MIP_BIAS=1` reverts).
- **NVIDIA Ray Reconstruction `>= 32` Jitter Phases** + **Model E default from Balanced up** (`15–75%` less dark shimmer) + **Profile-Aware NVIDIA DXCache tracking** (`0x198F_FFCA`).
- **Frame Generation `< 20 FPS` artifact warning** (`fg_low_base_fps`).

### ⌨ Auto-Refreshing Mods, In-Launcher Hotkey Editor & One-Time What's New Modal
- Newly installed mods auto-refresh across Installed, Catalog, and Hotkeys with instant On/Off toggles.
- Safe `.bak`-backed keyboard & controller combo editor for config-backed mods (`Kerosene`, `ViceHook`, `.ini`/`.cfg`) with live cross-mod & Black Wall `F5–F10` conflict badges and a bilingual `?` guide.
- Bilingual **What's New in v1.5.0** modal opens automatically once after updating, paired with a smooth fading dismissible update banner (`✕`) and full in-app version rollback (`Other versions`).

---

## Downloads & Integrity Verification

| Asset | Purpose |
| :--- | :--- |
| **`BlackWall-Setup.exe`** | Recommended per-user Windows installer (`%LOCALAPPDATA%\BlackWall`, no admin required) |
| **`blackwall-win64.zip`** | Portable Windows x64 package (used by the built-in self-updater & version rollback) |
| **`SHA256SUMS.txt`** | Official SHA-256 verification checksums |

```powershell
Get-FileHash -Algorithm SHA256 .\BlackWall-Setup.exe, .\blackwall-win64.zip
Get-Content .\SHA256SUMS.txt
```
