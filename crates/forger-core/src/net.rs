//! Blocking HTTP fetching behind a `Fetcher` trait.
//!
//! Everything network-facing is created through [`HttpFetcher::new`], so the
//! timeouts and the body limit cannot drift apart per call site. ureq has no
//! timeout at all by default and truncates a body at 10 MiB (the Discord
//! catalog is ~13.4 MiB decompressed), hence the explicit global timeout and
//! the per-response limit applied in [`HttpFetcher`].

use std::time::Duration;

use ureq::tls::{RootCerts, TlsConfig};
use ureq::typestate::WithoutBody;
use ureq::{Agent, RequestBuilder};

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

/// Outcome of a conditional `GET`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// The server sent a body; `etag` is its `ETag` header, when present.
    Body { body: Vec<u8>, etag: Option<String> },
    /// The server answered `304 Not Modified`; the cached body is still current.
    NotModified,
}

/// Anything that can return a URL's bytes; tests substitute a fake.
pub trait Fetcher: Send + Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError>;

    /// `GET` with `If-None-Match: <etag>` when `etag` is set, reporting a `304`
    /// as [`Fetched::NotModified`]. The default implementation cannot send
    /// request headers, so it degrades to an unconditional body fetch.
    fn get_conditional(&self, url: &str, _etag: Option<&str>) -> Result<Fetched, NetError> {
        Ok(Fetched::Body {
            body: self.get(url)?,
            etag: None,
        })
    }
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

    /// Sends `request` and classifies the answer. ureq reports 4xx/5xx through
    /// `Error::StatusCode`; a 304 has no body, so it is returned as
    /// [`Fetched::NotModified`] before any body read.
    fn send(&self, request: RequestBuilder<WithoutBody>, url: &str) -> Result<Fetched, NetError> {
        let mut response = match request.call() {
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

        if response.status().as_u16() == 304 {
            return Ok(Fetched::NotModified);
        }

        let etag = response
            .headers()
            .get("etag")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);

        let body = response
            .body_mut()
            .with_config()
            .limit(MAX_BODY_BYTES)
            .read_to_vec()
            .map_err(|source| NetError::Body {
                url: url.to_owned(),
                source,
            })?;

        Ok(Fetched::Body { body, etag })
    }
}

impl Default for HttpFetcher {
    fn default() -> Self {
        Self::new()
    }
}

impl Fetcher for HttpFetcher {
    fn get(&self, url: &str) -> Result<Vec<u8>, NetError> {
        match self.send(self.agent.get(url), url)? {
            Fetched::Body { body, .. } => Ok(body),
            // No validator is sent here, so a 304 can only come from a proxy
            // answering on the origin's behalf.
            Fetched::NotModified => Err(NetError::Status {
                url: url.to_owned(),
                status: 304,
            }),
        }
    }

    fn get_conditional(&self, url: &str, etag: Option<&str>) -> Result<Fetched, NetError> {
        // ureq 3.5.2 returns a 304 as a normal bodyless response: ureq-proto
        // only treats a 3xx as a redirect when it carries a `Location`, which a
        // 304 never does. So `If-None-Match` needs no special agent config.
        let mut request = self.agent.get(url);
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        self.send(request, url)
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

    /// Live check that the real endpoint answers its own ETag with a 304, which
    /// is what `cache.rs` relies on. Network dependent; run explicitly with
    /// `cargo test -p forger-core -- --ignored live_`.
    #[test]
    #[ignore = "hits the live Discord endpoint"]
    fn live_conditional_get_returns_304() {
        let fetcher = HttpFetcher::new();
        let etag = match fetcher
            .get_conditional(config::DISCORD_DETECTABLE_URL, None)
            .unwrap()
        {
            Fetched::Body { etag, .. } => {
                etag.expect("the catalog response must carry an ETag header")
            }
            Fetched::NotModified => panic!("an unconditional GET cannot be not-modified"),
        };
        assert!(
            etag.len() > 2 && etag.contains('"'),
            "unexpected ETag {etag:?}"
        );

        let second = fetcher
            .get_conditional(config::DISCORD_DETECTABLE_URL, Some(&etag))
            .unwrap();

        assert_eq!(second, Fetched::NotModified, "expected a 304 for {etag}");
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
