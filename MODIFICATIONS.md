# Black Wall Modifications Log

Pursuant to Section 5(a) of the GNU General Public License v3.0, this document summarizes the prominent changes made in **Black Wall** relative to upstream `v0.9.2` (`upstream-v0.9.2`, previously `upstream-v0.7.6`):

## v1.6.0 (2027-01-01)

1. **Exclusive Native Pre-UI Direct3D 12 Optical Clarity Engine (`crates/larp-gpu/src/{vision.rs, planes.rs, color_filter.rs, planes/tests.rs}`)**
   - Built **Black Wall Vision v2** (`< 0.35 ms`, 6 presets) and **Black Wall Vision ULTRA v2** (`~0.4 ms` fast 9-tap optical pyramid, 4 cinema presets: `Paradise Crystal`, `Cinema IMAX`, `Hyper Photoreal`, `Vice Nightlife`) running natively pre-UI and pre-FrameGen in SDR BT.709 and HDR10 BT.2020 PQ with **0 bytes diff** in game shaders/pipelines (`SHADER_PACK_SHA256` unchanged), zero night black-crush, variance-aware foliage softening, 90% cinema skin-tone lock, and 3-mode live Split-Screen (`Off` / `Original | Active` / `Vision | ULTRA`) verified on D3D12 WARP GPU.

2. **Launcher UI, In-Game `F10` Menu, 14-Locale Parity & Night Stutter Relief (`crates/larp-game/src/settings.rs`, `crates/larp-hle/src/settings/**`, `launcher/src/{v16-vision.ts, actionbar.ts, whats-new.ts, main.ts, style.css, locales/*.ts}`)**
   - Wired two independent ON/OFF switches, all 10 Vision presets, 3-mode live Split-Screen, opt-in `Night Stutter Relief` (`lighting_quality → low`, OFF by default), clickable actionbar Vision status pill, and one-time bilingual `v1.6.0` What's New modal across all 14 languages (including Arabic RTL) while keeping Vision keys outside `in_profiles()` for safe version rollback.

3. **Offline AI Assistant Thermal Drift & Night Draw-Spike Intelligence (`launcher/src-tauri/src/assistant/{contracts,kb,validator,observer,engine,llm}.rs`)**
   - Added draw-normalized `thermal_drift` detection (STAPM heat-soak advisory without blind quality downgrades), `night_draw_spike` detection proposing `lighting_quality → low` ahead of texture/draw downgrades, and full Qwen3 + KB sync with zero build warnings.

## v1.5.0 (2026-12-31)

1. **5+1 Shader Pipeline Acceleration & Safe Opt-In Background App Cleaner (`apps/larp/src/translate/{discovery,prepare}.rs`, `launcher/src-tauri/src/{background_cleaner.rs, process/prewarm.rs, platform/windows/checks.rs}`, `launcher/src/{v15-boost.ts, whats-new.ts}`)**
   - Added BLAKE3 incremental archive scan index (`scan-index-v1.bin`), balanced default prepare mode, Drawn quick-launch preload (`LARP_PRELOAD_NO_DEPTH=drawn`), silent background pre-warm, opt-in Windows Defender cache folder exclusion, pre-launch launcher/WebView2 RAM trim, and hybrid confirm/auto Background App Cleaner with immutable system/driver/OneDrive protection and user-closed-only respawn guard — achieving `2.4×` faster boot and `74×` faster `render phases` holds with `0 bytes` shader/pipeline diff.

2. **Classic Engine Upgrades, ★ Favorite AI Anchor & In-Launcher Mod Hotkey Editor (`crates/larp-gpu/src/{dlss,rr,nvprofile,drivercache}.rs`, `launcher/src-tauri/src/{pcsetup.rs, mods/hotkeys.rs, assistant/*.rs}`, `launcher/src/{mods-hotkeys.ts, assistant/*.ts}`)**
   - Suppressed Series S `-1.5` mip bias under external upscalers, upgraded NVIDIA Ray Reconstruction (`>= 32` jitter phases, Model E default from Balanced+, profile-aware DXCache), added UMA/Favorite-aware VRAM health check, ★ Favorite AI anchor with inline comparison and Undo/Restore/Dismiss learning, auto-refreshing Mods UI, and visual keyboard/gamepad hotkey editor with conflict detection.

## v1.4.2 (2026-12-29)

1. **Official GitHub Repository Binding & Showcase Documentation (`brand.rs`, `brand.ts`, `diagnostics.rs`, `README.md`, `SECURITY.md`, `docs/RELEASE_NOTES_v1.4.2.md`)**
   - Bound all launcher GitHub links, self-updater feeds, diagnostic issue links, and NSIS installer metadata to `https://github.com/o0sayed0o-code/BlackWall-Launcher`.
   - Published a full showcase `README.md`, `SECURITY.md`, and `v1.4.2` release notes highlighting the Offline Hybrid AI Assistant, 49-Mod Catalog + VISE v1.2.1, and NVIDIA/VRAM/AMD stability suite.

2. **UI Polish & Binary Privacy Sanitization (`presets.ts`, `graphics-top.ts`, `redesign.css`, `palette.ts`, `scripts/build-release.ps1`)**
   - Removed Quality preset `<canvas>` watermark artwork (`Max FPS`, `Performance`, `Balanced`, `Quality`) and centered button labels cleanly.
   - Moved orange+black `Ember` and `Leonida` presets into `LEGACY_PRESETS` (keeping 5 curated default themes: `Black Wall`, `Obsidian`, `Paper`, `Vice`, `Ocean`).
   - Added `--remap-path-prefix` and `/PDBALTPATH:%_PDB%` to `scripts/build-release.ps1` so zero personal/user build paths leak into distributed `.exe` binaries, while keeping **0 bytes diff** across all shader and cache files.

## v1.4.1 (2026-12-29)

1. **Bulletproof VISE v1.2.1 Pure-Rust Installer & Per-Mod `ExtractRule` Engine (`launcher/src-tauri/src/mods/{catalog,catalog_data}.rs`, `mods.rs`)**
   - Fixed the VISE v1.2.1 installation failure caused by bundled `Install-VISE.cmd` by safely skipping helper scripts/executables while keeping strict zip-slip and zero-payload rejection.
   - Added dedicated `ExtractRule::ViseBundle` (binary-marker verification, `.vise-install-manifest.json` generation, `ViceHook.ini` Scroll Lock default, user config & `mods/` preservation) plus `Subdir`, `KeepDirs`, `OnlyFiles`, and `AutoStrip` rules verified end-to-end against real upstream mod archives.
   - Upgraded downloads to streamed `NamedTempFile` (64 KiB buffer, 750 MiB cap) and added `git.gtahub.st` Forgejo release + `SHA256SUMS.txt` support alongside GitHub web releases.

2. **Full 49-Mod AmericasLauncher-Grade Catalog & Click-to-Inspect Details Panel (`launcher/src/{mods-catalog.ts,pages/mods.ts,mods.css}`, `launcher/src-tauri/src/assistant/{llm,mod}.rs`)**
   - Expanded the curated catalog from 19 to **49 live-verified mods** (all 43 AmericasLauncher built-ins + 6 verified community mods across 6 categories: 36 one-click auto-installs + 13 external official releases).
   - Redesigned **Mods → Mods Catalog** into an AmericasLauncher-style category-grouped browser with a sticky click-to-inspect **Mod Details Inspector** (bilingual About, What's Included checklist, specs grid, 1-click missing-loader installer, conflict alerts, progress bar, and Rollback).
   - Synced Offline AI Assistant (`explain_mod` / `check_mod_conflicts`) dynamically with all 49 mods and preserved **0 bytes diff** across all shader & cache files.

## v1.4.0 (2026-12-29)

1. **Safe NVIDIA, VRAM Stability, Opt-In XeMFG & Prepare Shaders RAM Guard (Adapted from `recompdev/tequila v0.8.2`, GPL-3.0-or-later)**
   - Ported Ray Reconstruction 9.5 GiB VRAM deferral + `Force On` (`crates/larp-gpu/src/rr.rs`), Streamline DLSS-G explicit `slFreeResources` cleanup + opt-in `LARP_FG_AHEAD=1` pre-allocation (`crates/larp-gpu/src/{slfg,dlssfg}.rs`), dedicated-card WDDM `MOVED OUT` eviction tracking + opt-in `LARP_REFUSAL_PARK=1` / `LARP_CARD_HEAPS_FIT=1` (`crates/larp-gpu/src/{cardmem,heaps}.rs`), and XeSS FG positive SDK warning tolerance (`crates/larp-gpu/src/xefg.rs`).
   - Added `LARP_PREPARE_RAM_GUARD=1` worker-thread RAM capping in `apps/larp/src/translate/prepare.rs` and surfaced all 5 v1.4.0 switches in Settings → Advanced with bilingual `NEW` / `جديد` badges (`launcher/src/v14-stability-rows.ts`).
   - Excluded Tequila's experimental AMD changes completely and preserved **0 bytes diff** across `crates/larp-shader/**`, `crates/larp-gpu/src/shader_cache.rs`, `crates/larp-gpu/src/pipeline/**`, `shaders/replace/**`, and `apps/larp/build.rs`.

2. **Built-In Curated 19-Mod Catalog & Opt-In VISE v1.2.1 Switch (`launcher/src-tauri/src/mods/catalog.rs`, `launcher/src/{mods-catalog.ts,pages/mods.ts,mods.css}`)**
   - Added 19 live-verified GitHub mods across 6 categories plus one-click SHA-256-verified VISE v1.2.1 opt-in installation, zip-slip & executable rejection, dependency/conflict checks, and transactional rollback manifests.

3. **Offline AI Assistant v1.4.0 Intelligence Sync (`launcher/src-tauri/src/assistant/{contracts,kb,validator,observer,engine,llm,mod}.rs`, `launcher/src/assistant/{copy,panel}.ts`)**
   - Indexed all 5 new v1.4.0 launch options (`281` KB entries), added `vram_eviction_thrash` WDDM log detection, and added grounded `explain_mod` and `check_mod_conflicts` chat tools synced with the 19-mod catalog.

## v1.3.2 (2026-12-29)

1. **Engine Escalation Fix (`launcher/src-tauri/src/assistant/{validator,engine}.rs`)**
   - Extracted `effective_setting_value` and `is_effective_noop` in `validator.rs` and applied effective no-op filtering in `engine.rs` before `run_escalation_pass`, preventing omitted layer-default keys from masking empty diffs and skipping performance escalation or `at_safe_floor` reporting.

2. **Deterministic Profile Comparison & Smart Hybrid Merge (`launcher/src-tauri/src/assistant/{compare,session_store,observer,llm,mod}.rs`, `launcher/src/assistant/{compare,panel,index,api,store,copy,recommend,assistant.css}`)**
   - Added `compare.rs` and Tauri command `assistant_compare_profiles` comparing any two saved/active profiles, aligning per-profile gameplay telemetry (`activeProfile` on `SessionRecord` + audit-log fallback for legacy sessions), and generating a strictly validated Smart Hybrid proposal.
   - Added **Compare with My Profile** modal in the Assistant UI with individual checkboxes and 3 clear actions (Apply Selected Hybrid to `AI Tuned`, Keep Current Settings, or Switch Back to User Profile / Undo), plus bilingual `compare_profiles` chat tool integration.
   - Preserved **0 edits** to `crates/larp-shader/**`, `crates/larp-gpu/src/shader_cache.rs`, `crates/larp-gpu/src/pipeline/**`, `shaders/replace/**`, and `apps/larp/build.rs`.

## v1.3.1 (2026-12-29)

1. **Closed-Loop AI Engine & Accurate Telemetry Observer (`launcher/src-tauri/src/assistant/{contracts,kb,observer,engine,validator,mod}.rs`)**
   - Rewrote `observer.rs` to eliminate double-counted frame windows, filter menu/loading frames (`draws < 500`), parse true `p99_ms` / `hitch:` / `pipeline: stall` / `PC memory:` / `card memory summary`, respect active `frame_rate` caps, gate `thermal_throttle` on sustained post-warmup gameplay, and scan full `ViceHook.log` distinguishing startup-only (`heavy_mod_startup`) vs gameplay (`heavy_mod`) mod spikes.
   - Upgraded `engine.rs` with Monotonic Do-No-Harm clamping, real observed VRAM peak calibration (`88% / 92% / 98%`), anti-oscillation hysteresis over `audit-log.json`, dead-end escalation + honest `at_safe_floor` advisory, post-apply regression detector advisory, and direction-aware `EffectVector` signs.

2. **Opt-In Verified `llama-server` Downloader & Chat Improvements (`launcher/src-tauri/src/assistant/llm.rs`, `launcher/src/assistant/`)**
   - Added strictly opt-in `assistant_download_sidecar` command + Local AI tab Download button fetching official `ggml-org/llama.cpp` release with HTTPS host allowlist, fail-closed SHA-256 verification, zip-slip rejection, and PE header check (zero automatic downloads).
   - Fixed Arabic/English session-summary & stutter chat routing, added Qwen3 `enable_thinking: false`, surfaced real observed VRAM peak and honest floor warnings in the recommendation UI.
   - Preserved **0 edits** to `crates/larp-shader/**`, `crates/larp-gpu/src/shader_cache.rs`, `crates/larp-gpu/src/pipeline/**`, `shaders/replace/**`, and `apps/larp/build.rs`.

## v1.3.0 (2026-12-28)

1. **Offline Hybrid AI Assistant Backend (`launcher/src-tauri/src/assistant/`)**
   - Added complete 9-module deterministic assistant backend (`contracts.rs`, `kb.rs`, `profile.rs`, `validator.rs`, `engine.rs`, `apply.rs`, `session_store.rs`, `observer.rs`, `llm.rs`, `mod.rs`) with 12 Tauri IPC commands and zero new Cargo dependencies (`--locked --offline`).
   - Enforced strict separation of powers: only the deterministic Expert Engine and Fail-Closed Validator can propose or approve settings changes; optional local `llama-server` sidecar (`Qwen3-4B` / `Qwen3-1.7B`) is restricted to grammar-constrained tool calls and claim-verified explanations, and automatically unloads from RAM before gameplay starts.
   - Added `LiveObserver` gated by `config.assistant.live_monitoring`, `ViceHook.log` heavy-mod frame-time parser, last-20 session retention (`sessions.json`), `AI Tuned` profile snapshots (`undo-stack.json`), and local audit logging (`audit-log.json`).

2. **Draggable FAB, Slide-Out Assistant Drawer, `✦` Setting Explainer & Post-Session Recommendations Window (`launcher/src/assistant/`)**
   - Added draggable FAB (`Alt+A`), 4-tab slide-out drawer (`Optimize`, `Monitor`, `Chat`, `Local AI`) with prominent Live Monitoring ON/OFF switch, inline `✦` setting explainer popovers, and the themed Post-Session Recommendations modal with per-item checkboxes, Apply Selected/All, `AI Tuned` profile toggle, and one-click Undo.
   - Full Black Wall design-token theming across all light/dark presets and first-class bilingual Arabic (RTL) + English UI support.
   - Preserved **0 edits** to `crates/larp-shader/**`, `crates/larp-gpu/src/shader_cache.rs`, `crates/larp-gpu/src/pipeline/**`, `shaders/replace/**`, and `apps/larp/build.rs`.

## v1.2.0 (2026-12-26)

1. **GPU Stability, NVIDIA & Frame Generation Enhancements (Adapted from `recompdev/tequila v0.7.1`, GPL-3.0-or-later)**
   - Added `crates/larp-gpu/src/cardawake.rs` (`LARP_CARD_AWAKE`, default on for NVIDIA, off on AMD/Intel APUs), `crates/larp-gpu/src/dlss/sanitize.rs` (`LARP_DLSS_SANITIZE` pre-upscaler NaN/Inf compute sanitizer), `crates/larp-gpu/src/hudless.rs` (`LARP_FG_HUDLESS` SDR & HDR10 pre-composite capture for DLSS-G / FSR FG / XeFG), and `crates/larp-gpu/src/slfg.rs` (`LARP_MENU_FG_PAUSE`, `slfg::Recovery` watchdog, Ada 3×/4× Streamline sleep pacing).
   - Added VRAM-aware dynamic texture upgrade budgeting (`crates/larp-hle/src/settings/tex_upgrades.rs`, `cardmem::card_room()`, `cardmem::dedicated_bytes()`) and 48 MiB/frame mip upload pacing (`crates/larp-gpu/src/mips.rs`).
   - Preserved **0 edits** to `crates/larp-shader/**`, `crates/larp-gpu/src/shader_cache.rs`, `crates/larp-gpu/src/pipeline/**`, `shaders/replace/**`, and `apps/larp/build.rs` (zero shader cache invalidation).

2. **Title 1.0.2.1 Crash Guards, Hybrid CPU Thread Policy & Extended FPS Caps**
   - Added `crates/larp-hle/src/{crashguard,recguard,repairguard}.rs` and `apps/larp/src/hooks/node_lock.rs`.
   - Added `crates/larp-core/src/thread_policy.rs` (`LARP_SMT_POLICY`, default `hybrid-auto`) and wired critical tick/render and DirectStorage background thread hints.
   - Added **80**, **100**, **144**, and **240** FPS caps in `crates/larp-game/src/settings.rs`, `crates/larp-gpu/src/overlay/advisor.rs` (`HIGHEST_CAP = 240`), and the launcher UI.

3. **Opt-In Features (Default Off / Default Untouched)**
   - Ported `crates/larp-hle/src/modules/gameinput/{xbox_led,padlights}.rs` (adapted from `WaterFB/PadLights` and `recompdev/tequila`, defaulting to `OFF` so DualSense behavior and idle thread count stay unchanged unless enabled via `LARP_CONTROLLER_LED`).
   - Added pure-Rust optional Discord Rich Presence (`launcher/src-tauri/src/discord_rpc.rs`, default `false`) and launcher toggles for `LARP_DEFER_LISTS` and `LARP_PRELUDE_UPLOADS` (default unset).

4. **Obsidian Monolith Wall Visual Identity & Preset Watermark Fix**
   - Updated the Black Wall icon set (`assets/blackwall-icon.png`, `launcher/src-tauri/icons/*`), inline SVG marks, and boot splash to the staggered-masonry Obsidian Monolith Wall design (Option 1).
   - Added the adaptive Geometric Fortress Relief interior wallpaper (`launcher/src/assets/wall-bg.jpg`) and replaced the leftover winged `V` preset canvas path in `launcher/src/pages/settings/graphics-top.ts` with Black Wall's monolith masonry vector art.
   - Updated all 14 launcher locale catalogs (`ar`, `de`, `es`, `fr`, `it`, `ja`, `ko`, `pl`, `pt-BR`, `ru`, `tr`, `vi`, `zh-CN`, `zh-TW`).

## v1.1.0 (2026-12-26)

1. **Full Rebase onto Upstream `v0.9.2` Engine & Launcher**
   - Merged the complete upstream `v0.9.2` runtime (`upstream-v0.9.2`): flat present-gated frame pacing (`LARP_PRESENT_GATE`), DualSense USB/Bluetooth adaptive triggers, haptics & controller speaker, per-device button remapping & Keyboard Gas Ramp, Raw reflections (`LARP_RR_RAW`) + separate DLSS SR/RR presets, XeSS Frame Generation, DLSS 5 Neural Rendering (`dlss-nr`), faster FIFO DirectStorage texture streaming & low-RAM protection, road headlight & 8x8 local-shadow shader fixes, mod profiles & mod update checks, VIrage benchmark integration, playtime counter, Game display & window placement memory, and Tiếng Việt (`vi`, 14th language).
   - Preserved all core engine, shader translator, pipeline cache, `shaders/replace/**`, and `LARP_*` runtime invariants intact.

2. **In-Game Overlay (`crates/larp-overlay`) & Monolith Theme Parity**
   - Ported Black Wall branding, version stamps, and the default matte-obsidian / platinum-ice **Black Wall** (`blackwall`) palette to the new in-game F9/F10 overlay crate (`crates/larp-overlay`) with exact theme-table parity verified against `launcher/src/styles/themes.css`.
   - Rebuilt launcher boot splash and header chrome around the 3-slab architectural monolith emblem on the redesigned v0.9.2 single-window layout.

3. **Clean Identity, Registry Isolation & Release Channels**
   - Re-applied 100% clean Black Wall identity across `apps/larp`, `crates/larp-overlay`, `crates/larp-game`, `launcher/src`, `launcher/src-tauri`, all 14 locale catalogs (`ar`, `de`, `es`, `fr`, `it`, `ja`, `ko`, `pl`, `pt-BR`, `ru`, `tr`, `vi`, `zh-CN`, `zh-TW`), Linux helpers, and NSIS installer (`BlackWall-Setup.exe`).
   - Isolated Windows PC Setup registry keys (`HKCU\Software\BlackWall\PcSetup`, `HKLM\SOFTWARE\BlackWall\PcSetup`), helper mutex (`Global\BlackWall-PcSetup-Helper`), and single-instance locks from any other installation.
   - Switched self-updates, rollback history, mod update host allowlist (`github.com` / `codeberg.org`), and benchmark downloads away from legacy third-party domains (`git.gtahub.st`, `git.vodka.build`, `vodka.build`, `fluxer.gg`, `ko-fi.com`) to centralized `brand.rs` / `brand.ts` GitHub Releases endpoints with SHA-256 verification.
   - Restored strict `SHADER_PACK_SHA256` verification in `scripts/build-release.ps1` and aligned `SHADER_PACK_SHA256` with the compiled v0.9.2 184-file replacement shader pack.

## v1.0.0 (2026-12-26)

1. **Clean Identity & Binary Isolation**
   - Renamed core executable to `blackwall.exe` and desktop launcher to `blackwall-launcher.exe`.
   - Changed Tauri application identifier to `app.blackwall.launcher` so Black Wall stores configuration, logs, saves, and shader caches in its own isolated directory.
   - Updated build identity stamps (`BLACKWALL-BUILD-ID:`, `BLACKWALL-SOURCE:`, `BLACKWALL-CPU:x86-64-v3;`), lock files (`.blackwall-install.lock`), portable marker (`blackwall-portable.txt`), shortcuts (`Black Wall.lnk`), and NSIS installer (`scripts/blackwall-setup.nsi` -> `BlackWall-Setup.exe`, `%LOCALAPPDATA%\BlackWall`).
   - Removed legacy third-party community/donation links (Fluxer, Ko-fi) and legacy third-party mirror hardcodes; centralized repository and release configuration in `brand.rs` / `brand.ts`.
   - Updated all 13 UI locale catalogs (`ar`, `de`, `es`, `fr`, `it`, `ja`, `ko`, `pl`, `pt-BR`, `ru`, `tr`, `zh-CN`, `zh-TW`) and full test suites to reflect Black Wall branding.

2. **Visual Design & UX Upgrades**
   - Designed bespoke geometric obsidian/platinum **Black Wall** emblem and multi-resolution Windows `.ico` / `.png` icons.
   - Added **Black Wall** (`blackwall`) as the new default matte-obsidian / platinum-ice theme preset in Palette Studio and backend config validation, meeting WCAG AA >= 4.5:1 contrast on every surface and status token.
   - Added a crisp architectural monolith startup splash transition (non-blocking, respecting `prefers-reduced-motion`).
   - Refined sidebar branding, top hairline polish, active navigation indicator, and rail footer repository links while preserving every setting, tool, and workflow layout.

3. **Engine & Shader Cache Compatibility**
   - Preserved all core D3D12, shader translator, pipeline cache, HLE, and `LARP_*` runtime contracts verbatim; all `v072_cache_compat` source & DXIL hashes remain intact.
   - Fixed host-locale numeric formatting assumption in `launcher/tests/shaderStats.test.mjs` so launcher tests pass reliably on Arabic and non-English Windows systems.
