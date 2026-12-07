//! Product identity and endpoints. Renaming the product is a one-line change here.

use std::time::Duration;

pub const PRODUCT_NAME: &str = "Discord Game Forger";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Folder name used under `%LOCALAPPDATA%` when the exe folder is not writable.
pub const DATA_DIR_NAME: &str = "DiscordGameForger";

pub const DISCORD_DETECTABLE_URL: &str = "https://discord.com/api/v10/applications/detectable";
pub const VERSION_CHECK_URL: &str =
    "https://api.github.com/repos/Veeok/DiscordGameForger/releases/latest";
pub const GITHUB_URL: &str = "https://github.com/Veeok/DiscordGameForger";
pub const GITHUB_ISSUES_URL: &str = "https://github.com/Veeok/DiscordGameForger/issues";
pub const RELEASES_URL: &str = "https://github.com/Veeok/DiscordGameForger/releases";

/// The version as people read it. A snapshot build is stored as semver build
/// metadata (`0.1.0+3`, which Cargo accepts and update checks ignore) and shown as
/// a fourth version part (`0.1.0.3`); any other version is shown unchanged.
pub fn display_version(raw: &str) -> String {
    match raw.split_once('+') {
        Some((base, build)) if !build.is_empty() && build.bytes().all(|b| b.is_ascii_digit()) => {
            format!("{base}.{build}")
        }
        _ => raw.to_owned(),
    }
}

/// GitHub answers 403 to requests without a User-Agent.
pub fn user_agent() -> String {
    format!("DiscordGameForger/{VERSION}")
}

/// Delay used by the "Auto Stop after 20min" checkbox.
pub const AUTO_STOP_AFTER: Duration = Duration::from_secs(20 * 60);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_point_at_the_fork() {
        for url in [
            VERSION_CHECK_URL,
            GITHUB_URL,
            GITHUB_ISSUES_URL,
            RELEASES_URL,
        ] {
            assert!(url.contains("Veeok/DiscordGameForger"), "{url}");
        }
    }

    #[test]
    fn snapshot_builds_read_as_a_fourth_version_part() {
        assert_eq!(display_version("0.1.0+1"), "0.1.0.1");
        assert_eq!(display_version("0.1.0+12"), "0.1.0.12");
        assert_eq!(display_version("0.2.0"), "0.2.0");
        assert_eq!(display_version("1.0.0-beta.1"), "1.0.0-beta.1");
        assert_eq!(display_version("0.1.0+local"), "0.1.0+local");
    }
}
