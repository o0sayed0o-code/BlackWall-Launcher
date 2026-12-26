# Black Wall Modifications Log

Pursuant to Section 5(a) of the GNU General Public License v3.0, this document summarizes the prominent changes made in **Black Wall** relative to upstream `v0.7.6` (`upstream-v0.7.6`):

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
