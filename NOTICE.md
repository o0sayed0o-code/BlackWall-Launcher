# Legal & Third-Party Notices

**Black Wall** is free software distributed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). See [LICENSE](LICENSE) for the full license text.

## Upstream Attribution

Black Wall is an independent rebranded distribution derived from the open-source **VODKA** (`v0.9.2`, baseline tag `upstream-v0.9.2`, commit `c05bbbe`; previously `v0.7.6`, `0f331e08`) runtime and launcher project created by **skuza** and contributors, which itself builds upon **LarpCity** (`larp`) and numerous community patches licensed under `GPL-3.0-or-later`.

- Black Wall is **not** affiliated with, endorsed by, or maintained by the original VODKA or LarpCity authors.
- All original copyright notices, per-file contributor attributions, and `GPL-3.0-or-later` license obligations are preserved intact throughout this repository.
- No copyrighted game binaries, assets, shaders, or user save data are distributed with Black Wall.

## Bundled Third-Party Components

| Component | License | Location |
| --- | --- | --- |
| D3D12 Memory Allocator (AMD) | MIT | `crates/larp-gpu/d3d12ma/LICENSE.txt`, `NOTICES.txt` |
| VI-Ultrawide (by outcome) | See credits | `crates/larp-ultrawide/CREDITS.txt` |
| DualSense PS5 Parity (by Chris346logo) | GPL-3.0-or-later | `crates/larp-game/` |
| Selected GPU, crash-guard & CPU-policy modules adapted from `recompdev/tequila` (`v0.7.1`) and `larp-more-better` | GPL-3.0-or-later | `crates/larp-core/`, `crates/larp-gpu/`, `crates/larp-hle/`, `apps/larp/src/hooks/node_lock.rs` |
| PadLights third-party controller RGB lighting (adapted from `WaterFB/PadLights` via `recompdev/tequila`) | GPL-3.0-or-later | `crates/larp-hle/src/modules/gameinput/padlights.rs` |
| NVIDIA Image Scaling (NIS) | MIT | `shaders/` / `crates/larp-gpu/` |
| Microsoft mimalloc | MIT | Workspace dependency |
| fast-bcpack | MIT OR Apache-2.0 | Workspace dependency |
| ab_glyph / ttf-parser | Apache-2.0 / MIT | Workspace dependency (`crates/larp-overlay`) |
| Archivo Variable Font | SIL Open Font License 1.1 | `launcher/src/fonts/`, `crates/larp-overlay/` |
| Tauri / Rust / TypeScript ecosystem | MIT / Apache-2.0 | `Cargo.lock`, `launcher/pnpm-lock.yaml` |
| llama.cpp (optional local `llama-server` sidecar) | MIT | Optional user-installed sidecar (`launcher/src-tauri/src/assistant/llm.rs`) |
| Qwen3-4B / Qwen3-1.7B GGUF (optional user-downloaded offline LLM weights) | Apache-2.0 | User-downloaded on demand into `%APPDATA%\app.blackwall.launcher\assistant\models\` |
