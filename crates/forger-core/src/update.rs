//! GitHub latest-release update check.
//!
//! The C# original flagged any tag that merely differed from the local version,
//! which offers a "downgrade" when the local build is ahead of the release. The
//! predicate here is `latest > local` on semver, and non-semver tags fall back
//! to a trimmed string comparison so a hand-made tag still produces something
//! sensible.

use semver::Version;

use crate::net::{Fetcher, NetError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    UpToDate,
    Available { latest: String },
}

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error(transparent)]
    Net(#[from] NetError),
    #[error("invalid release JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("response has no tag_name")]
    MissingTag,
}

/// True when `latest` is a later version than `local`.
pub fn is_newer(latest: &str, local: &str) -> bool {
    match (parse_version(latest), parse_version(local)) {
        (Some(latest), Some(local)) => latest > local,
        _ => latest.trim() != local.trim(),
    }
}

pub fn check(fetcher: &dyn Fetcher, url: &str, local: &str) -> Result<UpdateStatus, UpdateError> {
    let body = fetcher.get(url)?;
    let release: serde_json::Value = serde_json::from_slice(&body)?;
    let tag = release
        .get("tag_name")
        .and_then(|tag| tag.as_str())
        .ok_or(UpdateError::MissingTag)?;

    if is_newer(tag, local) {
        Ok(UpdateStatus::Available {
            latest: tag.trim().to_owned(),
        })
    } else {
        Ok(UpdateStatus::UpToDate)
    }
}

/// A release's ordering key: its semver precedence, then its snapshot number. A
/// snapshot is tagged with a fourth part (`v0.1.0.1`) and built with numeric
/// build metadata (`0.1.0+1`); both read as snapshot 1 of 0.1.0.
///
/// One leading `v`/`V` is stripped; anything else semver cannot parse returns
/// `None` so the caller falls back to a plain string comparison.
fn parse_version(raw: &str) -> Option<(Version, u64)> {
    let trimmed = raw.trim();
    let without_prefix = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    if let Some((base, snapshot)) = without_prefix.rsplit_once('.')
        && base.matches('.').count() == 2
        && !snapshot.is_empty()
        && snapshot.bytes().all(|b| b.is_ascii_digit())
        && let Ok(version) = Version::parse(base)
    {
        return Some((version, snapshot.parse().ok()?));
    }
    let mut version = Version::parse(without_prefix).ok()?;
    let snapshot = version.build.as_str().parse().unwrap_or(0);
    version.build = semver::BuildMetadata::EMPTY;
    Some((version, snapshot))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(Vec<u8>);

    impl Fetcher for Fake {
        fn get(&self, _url: &str) -> Result<Vec<u8>, NetError> {
            Ok(self.0.clone())
        }
    }

    struct Offline;

    impl Fetcher for Offline {
        fn get(&self, url: &str) -> Result<Vec<u8>, NetError> {
            Err(NetError::Request {
                url: url.to_owned(),
                source: ureq::Error::HostNotFound,
            })
        }
    }

    fn release(body: &str) -> Result<UpdateStatus, UpdateError> {
        check(
            &Fake(body.as_bytes().to_vec()),
            "https://example.invalid",
            "0.1.0",
        )
    }

    #[test]
    fn newer_versions_compare_semantically() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("v1.2.3", "1.2.2"));
        assert!(is_newer("V2.0.0", "1.9.9"));
        assert!(is_newer("1.10.0", "1.9.0"));
        assert!(is_newer("1.0.0", "1.0.0-rc.1"));
        assert!(is_newer(" 1.0.1 ", "1.0.0"));
    }

    #[test]
    fn equal_and_older_versions_are_up_to_date() {
        assert!(!is_newer("1.2.3", "1.2.3"));
        assert!(!is_newer("v1.2.3", "1.2.3"));
        assert!(!is_newer("1.0.0-rc.1", "1.0.0"));
        assert!(!is_newer("0.0.1", "0.2.0"));
    }

    #[test]
    fn snapshot_tags_compare_with_the_cargo_build_number() {
        // Snapshots are tagged `v0.1.0.1` and built as `0.1.0+1`.
        assert!(!is_newer("v0.1.0.1", "0.1.0+1"));
        assert!(is_newer("v0.1.0.2", "0.1.0+1"));
        assert!(is_newer("v0.2.0", "0.1.0+1"));
        assert!(!is_newer("0.1.0", "0.1.0+1"));
        assert!(!is_newer("0.0.1", "0.1.0+1"));
        assert!(is_newer("v0.1.0.1", "0.1.0"));
    }

    #[test]
    fn unparseable_tags_fall_back_to_trimmed_equality() {
        assert!(is_newer("abc", "abd"));
        assert!(!is_newer("abc", " abc "));
        // "v1.0" is not semver, so the fallback string comparison sees a change.
        assert!(is_newer("v1.0", "1.0"));
        assert!(is_newer("v1.0", "1.0.0"));
    }

    #[test]
    fn check_reports_an_available_release() {
        assert_eq!(
            release(r#"{"tag_name":"v0.2.0","draft":false}"#).unwrap(),
            UpdateStatus::Available {
                latest: "v0.2.0".to_owned()
            }
        );
    }

    #[test]
    fn check_reports_up_to_date() {
        assert_eq!(
            release(r#"{"tag_name":"0.1.0"}"#).unwrap(),
            UpdateStatus::UpToDate
        );
        assert_eq!(
            release(r#"{"tag_name":"0.0.1"}"#).unwrap(),
            UpdateStatus::UpToDate
        );
    }

    #[test]
    fn check_rejects_missing_or_non_string_tags() {
        assert!(matches!(
            release(r#"{"name":"release"}"#),
            Err(UpdateError::MissingTag)
        ));
        assert!(matches!(
            release(r#"{"tag_name":null}"#),
            Err(UpdateError::MissingTag)
        ));
        assert!(matches!(
            release(r#"{"tag_name":1}"#),
            Err(UpdateError::MissingTag)
        ));
        assert!(matches!(release("[]"), Err(UpdateError::MissingTag)));
    }

    #[test]
    fn check_reports_json_and_network_failures() {
        assert!(matches!(release("{"), Err(UpdateError::Json(_))));
        assert!(matches!(
            check(&Offline, "https://example.invalid", "0.1.0"),
            Err(UpdateError::Net(NetError::Request { .. }))
        ));
    }

    /// Live release lookup. Network dependent; run explicitly with
    /// `cargo test -p forger-core -- --ignored live_`.
    #[test]
    #[ignore = "hits the live GitHub release endpoint"]
    fn live_check_against_github() {
        let status = check(
            &crate::net::HttpFetcher::new(),
            crate::config::VERSION_CHECK_URL,
            crate::config::VERSION,
        )
        .unwrap();
        match status {
            UpdateStatus::UpToDate => {}
            UpdateStatus::Available { latest } => assert!(!latest.is_empty()),
        }
    }
}
