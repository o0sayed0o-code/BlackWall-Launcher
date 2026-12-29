//! Centralized Black Wall brand constants.
//!
//! Updating the repository slug or release host here updates links,
//! diagnostics URLs, and the built-in self-updater consistently.
#![allow(dead_code)]

pub const APP_NAME: &str = "Black Wall";
pub const CORE_EXE: &str = "blackwall.exe";
pub const LAUNCHER_EXE: &str = "blackwall-launcher.exe";
pub const PORTABLE_MARKER: &str = "blackwall-portable.txt";
pub const INSTALL_LOCK: &str = ".blackwall-install.lock";
pub const BUILD_MARKER_DIR: &str = ".blackwall-build";
pub const BUILD_ID_PREFIX: &[u8] = b"BLACKWALL-BUILD-ID:";
pub const CPU_V3_MARKER: &[u8] = b"BLACKWALL-CPU:x86-64-v3;";

pub const REPO: &str = "o0sayed0o-code/BlackWall-Launcher";
pub const RELEASE_HOST: &str = "github.com";
pub const REPO_URL: &str = "https://github.com/o0sayed0o-code/BlackWall-Launcher";
pub const RELEASES_URL: &str = "https://github.com/o0sayed0o-code/BlackWall-Launcher/releases";
pub const GITHUB_API_RELEASES: &str = "https://api.github.com/repos/o0sayed0o-code/BlackWall-Launcher/releases";
pub const BENCHMARK_PACKAGE_URL: &str =
    "https://github.com/o0sayed0o-code/BlackWall-Launcher/releases/download/v1.4.2/virage-v0.7.3.post1-win-x64.zip";
pub const RUNTIMES_LATEWARP_BASE: &str =
    "https://github.com/o0sayed0o-code/BlackWall-Launcher/releases/download/latewarp-310.7";

pub const ASSET_WIN64: &str = "blackwall-win64.zip";
pub const ASSET_LINUX: &str = "blackwall-linux-x86_64.tar.gz";
pub const CHECKSUMS_NAME: &str = "SHA256SUMS.txt";
pub const USER_AGENT_PREFIX: &str = "BlackWall-Launcher";
