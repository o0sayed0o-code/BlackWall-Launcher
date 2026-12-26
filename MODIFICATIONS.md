# Black Wall Modifications Log

Pursuant to Section 5(a) of the GNU General Public License v3.0, this document summarizes the prominent changes made in **Black Wall** relative to upstream `v0.9.2` (`upstream-v0.9.2`, previously `upstream-v0.7.6`):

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
