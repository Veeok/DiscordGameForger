//! Blocking HTTP fetching behind a `Fetcher` trait.
//!
//! Everything network-facing is created through [`HttpFetcher::new`], so the
//! timeouts and the body limit cannot drift apart per call site. ureq has no
//! timeout at all by default and truncates a body at 10 MiB (the Discord
//! catalog is ~13.4 MiB decompressed), hence the explicit global timeout and
//! the per-response limit applied in [`Fetcher::get`].

use std::time::Duration;

use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig};

use crate::config;

/// Response bodies are capped here instead of ureq's 10 MiB default. The live
/// catalog is ~13.4 MiB and is expected to keep growing.
pub const MAX_BODY_BYTES: u64 = 64 * 1024 * 1024;

// The limit only exists because ureq's 10 MiB default truncates the catalog.
const _: () = assert!(MAX_BODY_BYTES > 10 * 1024 * 1024);

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const TOTAL_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("could not fetch {url}: {source}")]
    Request { url: String, source: ureq::Error },
    #[error("{url} returned HTTP status {status}")]
    Status { url: String, status: u16 },
    #[error("could not read the response from {url}: {source}")]
    Body { url: String, source: ureq::Error },
}

/// Anything that can return a URL's bytes; tests substitute a fake.
pub trait Fetcher: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError>;
}

pub struct HttpFetcher {
    agent: Agent,
}

impl HttpFetcher {
    pub fn new() -> HttpFetcher {
        // The Windows certificate store, so TLS-inspecting corporate proxies work.
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = Agent::config_builder()
            .tls_config(tls)
            .user_agent(config::user_agent())
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .timeout_global(Some(TOTAL_TIMEOUT))
            .build();
        HttpFetcher {
            agent: Agent::from(config),
        }
    }
}

impl Default for HttpFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl Fetcher for HttpFetcher {
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError> {
        let mut response = match self.agent.get(url).call() {
            Ok(response) => response,
            Err(ureq::Error::StatusCode(status)) => {
                return Err(NetError::Status {
                    url: url.to_owned(),
                    status,
                });
            }
            Err(source) => {
                return Err(NetError::Request {
                    url: url.to_owned(),
                    source,
                });
            }
        };

        response
            .body_mut()
            .with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_vec()
            .map_err(|source| NetError::Body {
                url: url.to_owned(),
                source,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_configures_timeouts_and_is_reusable() {
        let fetcher = HttpFetcher::new();
        let timeouts = fetcher.agent.config().timeouts();
        assert_eq!(timeouts.connect, Some(CONNECT_TIMEOUT));
        assert_eq!(timeouts.global, Some(TOTAL_TIMEOUT));
        assert!(timeouts.per_call.is_none());
    }

    #[test]
    fn invalid_url_is_a_transport_error_not_a_panic() {
        let error = HttpFetcher::new().get("not a url").unwrap_err();
        assert!(matches!(error, NetError::Request { .. }), "{error}");
    }

    /// Live check of the two endpoints the app actually uses. Network dependent;
    /// run explicitly with `cargo test -p forger-core -- --ignored live_`.
    #[test]
    #[ignore = "hits the live Discord and GitHub endpoints"]
    fn live_fetch_catalog_and_release() {
        let fetcher = HttpFetcher::new();

        let catalog = fetcher.get(config::DISCORD_DETECTABLE_URL).unwrap();
        assert!(
            catalog.len() as u64 > 10 * 1024 * 1024,
            "catalog is {} bytes, ureq's default limit would have truncated it",
            catalog.len()
        );
        let apps: serde_json::Value = serde_json::from_slice(&catalog).unwrap();
        assert!(apps.as_array().is_some_and(|apps| apps.len() > 1000));

        let release = fetcher.get(config::VERSION_CHECK_URL).unwrap();
        let release: serde_json::Value = serde_json::from_slice(&release).unwrap();
        assert!(
            release
                .get("tag_name")
                .and_then(|tag| tag.as_str())
                .is_some()
        );
    }
}
