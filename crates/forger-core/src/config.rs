//! Product identity and endpoints. Renaming the product is a one-line change here.

use std::time::Duration;

pub const PRODUCT_NAME: &str = "Discord Game Forger";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Folder name used under `%LOCALAPPDATA%` when the exe folder is not writable.
pub const DATA_DIR_NAME: &str = "DiscordGameForger";

pub const DISCORD_DETECTABLE_URL: &str = "https://discord.com/api/v10/applications/detectable";
/// Upstream releases until the fork has its own repository (plan D6).
pub const VERSION_CHECK_URL: &str =
    "https://api.github.com/repos/devAxri/Discord-Game-Spoofer/releases/latest";
pub const GITHUB_URL: &str = "https://github.com/devAxri/Discord-Game-Spoofer";
pub const GITHUB_ISSUES_URL: &str = "https://github.com/devAxri/Discord-Game-Spoofer/issues";
pub const RELEASES_URL: &str = "https://github.com/devAxri/Discord-Game-Spoofer/releases";

/// GitHub answers 403 to requests without a User-Agent.
pub fn user_agent() -> String {
    format!("DiscordGameForger/{VERSION}")
}

/// Delay used by the "Auto Stop after 20min" checkbox.
pub const AUTO_STOP_AFTER: Duration = Duration::from_secs(20 * 60);
