//! On-disk catalog cache with conditional refresh and offline fallback.
//!
//! Discord serves `GET /applications/detectable` with an `ETag` and
//! `Cache-Control: max-age=3600`. The load order mirrors that contract:
//!
//! 1. a cache younger than [`MAX_AGE`] is parsed without any request;
//! 2. otherwise a conditional `GET` with the stored ETag either replaces the
//!    cache (`200`), or only re-validates it (`304`); a `200` body that parses
//!    but contains no usable games is never cached — it keeps an existing good
//!    cache instead, and is otherwise reported as a retryable failure;
//! 3. a network failure falls back to the cache, and only a failure without a
//!    cache is an error.
//!
//! Bodies are written with a temp file + rename so a crash cannot leave a
//! half-written cache behind, and a cache that no longer parses is deleted
//! rather than repaired.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::catalog::{Catalog, CatalogError};
use crate::net::{Fetched, Fetcher, NetError};

pub const CACHE_FILE: &str = "detectable.json";
pub const ETAG_FILE: &str = "detectable.etag";
/// Discord's `Cache-Control: max-age` for the catalog.
pub const MAX_AGE: Duration = Duration::from_secs(3600);

/// Where the returned catalog came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogSource {
    /// Read from a cache younger than [`MAX_AGE`]; no request was made.
    Fresh,
    /// Downloaded; the cache and its ETag were replaced.
    Downloaded,
    /// The server answered `304`: the cache was still current and re-validated.
    NotModified,
    /// The request failed and the cache was used instead.
    Offline { error: String },
}

/// A parsed catalog plus where it came from.
#[derive(Debug, Clone)]
pub struct LoadedCatalog {
    pub catalog: Catalog,
    pub source: CatalogSource,
    /// Age of the cached copy that was used; `None` for a downloaded body.
    pub cache_age: Option<Duration>,
}

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("could not download the game catalog: {0}")]
    Network(#[from] NetError),
    #[error("the game catalog is not valid JSON: {0}")]
    Invalid(#[from] CatalogError),
    /// The server answered with valid JSON that contains no games with
    /// executables. Nothing is cached, so the next attempt asks again.
    #[error("the downloaded game catalog contained no games with executables")]
    Empty,
}

impl LoadError {
    /// True when retrying may help: the fetch failed, or the server sent a body
    /// with no usable games (as opposed to a body that does not parse). The
    /// caller may offer a retry instead of a fatal error.
    pub fn is_network(&self) -> bool {
        matches!(self, LoadError::Network(_) | LoadError::Empty)
    }
}

struct CacheEntry {
    bytes: Vec<u8>,
    age: Duration,
}

/// Loads the catalog from `cache_dir`, refreshing it from `url` when the cached
/// copy is older than [`MAX_AGE`].
pub fn load_catalog(
    fetcher: &dyn Fetcher,
    url: &str,
    cache_dir: &Path,
) -> Result<LoadedCatalog, LoadError> {
    load(fetcher, url, cache_dir, false)
}

/// Revalidate an explicitly requested catalog refresh, even when the cache is fresh.
pub fn refresh_catalog(
    fetcher: &dyn Fetcher,
    url: &str,
    cache_dir: &Path,
) -> Result<LoadedCatalog, LoadError> {
    load(fetcher, url, cache_dir, true)
}

fn load(
    fetcher: &dyn Fetcher,
    url: &str,
    cache_dir: &Path,
    refresh: bool,
) -> Result<LoadedCatalog, LoadError> {
    let cache_path = cache_dir.join(CACHE_FILE);
    let etag_path = cache_dir.join(ETAG_FILE);

    let cached = read_cache(&cache_path);

    if !refresh
        && let Some(entry) = &cached
        && entry.age < MAX_AGE
    {
        match Catalog::from_json(&entry.bytes) {
            Ok(catalog) if !catalog.is_empty() => {
                log::debug!(
                    "Using the catalog cache at {} ({} s old).",
                    cache_path.display(),
                    entry.age.as_secs()
                );
                return Ok(LoadedCatalog {
                    catalog,
                    source: CatalogSource::Fresh,
                    cache_age: Some(entry.age),
                });
            }
            // An empty catalog is never usable, not even as a fresh cache: it
            // would hide the list until it aged out.
            Ok(_) => {
                log::warn!(
                    "Discarding the empty catalog cache at {}; downloading the list again.",
                    cache_path.display()
                );
                discard(&cache_path, &etag_path);
                return download(fetcher, url, &cache_path, &etag_path);
            }
            Err(error) => {
                log::warn!(
                    "Discarding the unreadable catalog cache at {}: {error}",
                    cache_path.display()
                );
                discard(&cache_path, &etag_path);
                return download(fetcher, url, &cache_path, &etag_path);
            }
        }
    }

    let etag = read_etag(&etag_path);
    match fetcher.get_conditional(url, etag.as_deref()) {
        Ok(Fetched::Body { body, etag }) => {
            let catalog = match Catalog::from_json(&body) {
                Ok(catalog) => catalog,
                // A proxy or captive portal can answer 200 with a page instead
                // of the list; a usable cache still wins over that.
                Err(invalid) => {
                    return match usable_cached(&cached) {
                        Some((good, age)) => {
                            log::warn!(
                                "The downloaded game catalog is not valid JSON ({invalid}); \
                                 keeping the cached copy ({} s old).",
                                age.as_secs()
                            );
                            Ok(LoadedCatalog {
                                catalog: good,
                                source: CatalogSource::Offline {
                                    error: invalid.to_string(),
                                },
                                cache_age: Some(age),
                            })
                        }
                        None => Err(LoadError::Invalid(invalid)),
                    };
                }
            };
            // A proxy stub or an API change can answer with valid JSON that
            // contains no usable games. That must never be cached: as a
            // "fresh" cache it would hide the list for up to MAX_AGE, and as a
            // replacement it would destroy a good cache.
            if catalog.is_empty() {
                return match usable_cached(&cached) {
                    Some((good, age)) => {
                        log::warn!(
                            "The downloaded game catalog contained no games with executables; \
                             keeping the cached copy ({} s old).",
                            age.as_secs()
                        );
                        Ok(LoadedCatalog {
                            catalog: good,
                            source: CatalogSource::Offline {
                                error: String::from(
                                    "the downloaded game catalog contained no games with \
                                     executables",
                                ),
                            },
                            cache_age: Some(age),
                        })
                    }
                    None => {
                        log::warn!(
                            "The downloaded game catalog contained no games with executables; \
                             it was not cached, so the next load asks again."
                        );
                        // Nothing is written, so a retry starts from scratch
                        // instead of serving the empty body as fresh.
                        Err(LoadError::Empty)
                    }
                };
            }
            save(&cache_path, &etag_path, &body, etag.as_deref());
            Ok(LoadedCatalog {
                catalog,
                source: CatalogSource::Downloaded,
                cache_age: None,
            })
        }
        Ok(Fetched::NotModified) => match cached {
            Some(entry) => match Catalog::from_json(&entry.bytes) {
                Ok(catalog) if !catalog.is_empty() => {
                    // The 304 validates the cache, so it can be served without a
                    // request for another MAX_AGE.
                    touch(&cache_path);
                    Ok(LoadedCatalog {
                        catalog,
                        source: CatalogSource::NotModified,
                        cache_age: Some(entry.age),
                    })
                }
                // An empty list is never usable, even when the server vouches for it.
                parsed => {
                    log::warn!(
                        "Discarding the unusable catalog cache at {} ({}); downloading the list again.",
                        cache_path.display(),
                        parsed
                            .err()
                            .map_or_else(|| "no games".to_owned(), |e| e.to_string())
                    );
                    discard(&cache_path, &etag_path);
                    download(fetcher, url, &cache_path, &etag_path)
                }
            },
            // A 304 without a cache means a validator we do not have was
            // accepted; ask for the body unconditionally.
            None => download(fetcher, url, &cache_path, &etag_path),
        },
        Err(error) => match cached {
            Some(entry) => match Catalog::from_json(&entry.bytes) {
                Ok(catalog) if !catalog.is_empty() => {
                    log::warn!(
                        "Cannot refresh the game catalog ({error}); using the cached copy ({} s old).",
                        entry.age.as_secs()
                    );
                    Ok(LoadedCatalog {
                        catalog,
                        source: CatalogSource::Offline {
                            error: error.to_string(),
                        },
                        cache_age: Some(entry.age),
                    })
                }
                parsed => {
                    log::warn!(
                        "Discarding the unusable catalog cache at {} ({})",
                        cache_path.display(),
                        parsed
                            .err()
                            .map_or_else(|| "no games".to_owned(), |e| e.to_string())
                    );
                    discard(&cache_path, &etag_path);
                    Err(LoadError::Network(error))
                }
            },
            None => Err(LoadError::Network(error)),
        },
    }
}

/// The cached copy as a catalog with at least one usable game, if it parses.
/// Used to protect a working cache from a degenerate download.
fn usable_cached(cached: &Option<CacheEntry>) -> Option<(Catalog, Duration)> {
    let entry = cached.as_ref()?;
    match Catalog::from_json(&entry.bytes) {
        Ok(catalog) if !catalog.is_empty() => Some((catalog, entry.age)),
        _ => None,
    }
}

/// Unconditional refresh, used when a 304 arrives but no usable cache is left.
fn download(
    fetcher: &dyn Fetcher,
    url: &str,
    cache_path: &Path,
    etag_path: &Path,
) -> Result<LoadedCatalog, LoadError> {
    let (body, etag) = match fetcher.get_conditional(url, None)? {
        Fetched::Body { body, etag } => (body, etag),
        // A 304 to a request without a validator is unusable; take the body.
        Fetched::NotModified => (fetcher.get(url)?, None),
    };
    let catalog = Catalog::from_json(&body)?;
    // The same guard as the conditional path: an empty body is never cached,
    // even when there is no older cache to fall back to.
    if catalog.is_empty() {
        log::warn!(
            "The downloaded game catalog contained no games with executables; \
             it was not cached, so the next load asks again."
        );
        return Err(LoadError::Empty);
    }
    save(cache_path, etag_path, &body, etag.as_deref());
    Ok(LoadedCatalog {
        catalog,
        source: CatalogSource::Downloaded,
        cache_age: None,
    })
}

/// Reads the cache file and how long ago it was written. Missing or unreadable
/// files are reported as absent: a broken cache must never block a refresh.
fn read_cache(path: &Path) -> Option<CacheEntry> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(error) => {
            log::warn!(
                "Cannot read the game catalog cache at {}: {error}",
                path.display()
            );
            return None;
        }
    };
    let age = age_of(fs::metadata(path).and_then(|metadata| metadata.modified()));
    Some(CacheEntry { bytes, age })
}

/// How old the cache is by its modification time. An unknown time counts as
/// stale, so a cache that cannot be dated is still revalidated.
fn age_of(modified: io::Result<SystemTime>) -> Duration {
    modified.map_or(MAX_AGE, |modified| {
        // A future mtime (clock rollback, restored timestamps, a
        // hand-edited file) counts as maximally stale, never as fresh
        // forever; clamping to `MAX_AGE` also keeps the reported age
        // readable.
        SystemTime::now()
            .duration_since(modified)
            .unwrap_or(MAX_AGE)
    })
}

/// The stored ETag, or `None` when absent, blank, or not valid UTF-8.
fn read_etag(path: &Path) -> Option<String> {
    let etag = fs::read_to_string(path).ok()?;
    let etag = etag.trim();
    (!etag.is_empty()).then(|| etag.to_owned())
}

/// Drops the old ETag, writes the body and then the new ETag, so a failure or a
/// crash at any point leaves no ETag paired with the wrong body (the next load is
/// then an unconditional request). A cache write failure only costs a re-download
/// on the next start, so it is logged instead of failing the load.
fn save(cache_path: &Path, etag_path: &Path, body: &[u8], etag: Option<&str>) {
    discard_file(etag_path);
    if let Err(error) = write_atomically(cache_path, body) {
        log::warn!(
            "Cannot save the game catalog cache at {}: {error}",
            cache_path.display()
        );
        // The old body is still on disk. Remove its ETag rather than storing
        // the new one: an old body paired with a new ETag would be answered
        // with a 304 (and touched fresh) for as long as that ETag lives.
        discard_file(etag_path);
        return;
    }
    match etag {
        Some(etag) => {
            if let Err(error) = write_atomically(etag_path, etag.as_bytes()) {
                log::warn!(
                    "Cannot save the catalog ETag at {}: {error}",
                    etag_path.display()
                );
            }
        }
        // Without an ETag a stored one would only cause a wrong 304 later.
        None => discard_file(etag_path),
    }
}

/// Temp file + rename, so readers never observe a partially written file.
fn write_atomically(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    if let Err(error) = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, path)) {
        discard_file(&temp);
        return Err(error);
    }
    Ok(())
}

/// Marks a revalidated cache as fresh so the next start reads it without a
/// request. A failure only costs one conditional request.
fn touch(path: &Path) {
    let result = File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(SystemTime::now()));
    if let Err(error) = result {
        log::warn!(
            "Cannot update the timestamp of the catalog cache at {}: {error}",
            path.display()
        );
    }
}

/// Deletes a cache that can no longer be used, together with its ETag: an ETag
/// without a body would produce a 304 the next load cannot satisfy.
fn discard(cache_path: &Path, etag_path: &Path) {
    discard_file(cache_path);
    discard_file(etag_path);
}

fn discard_file(path: &Path) {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => log::warn!("Cannot remove {}: {error}", path.display()),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;

    use tempfile::tempdir;

    use super::*;

    const BODY: &[u8] = br#"[{"id":"1","name":"Alpha","executables":[{"name":"a.exe","os":"win32"}],"aliases":["alfa"]}]"#;
    const OTHER_BODY: &[u8] = br#"[{"id":"2","name":"Beta","executables":[{"name":"b.exe","os":"win32"}]},
                                  {"id":"3","name":"Gamma","executables":[{"name":"c.exe","os":"win32"}]}]"#;

    /// Records every request so the tests can assert the cache logic without a
    /// network, and answers from a scripted queue.
    #[derive(Default)]
    struct Fake {
        responses: Mutex<VecDeque<Result<Fetched, NetError>>>,
        conditionals: Mutex<Vec<Option<String>>>,
        gets: Mutex<usize>,
    }

    impl Fake {
        fn new(responses: Vec<Result<Fetched, NetError>>) -> Fake {
            Fake {
                responses: Mutex::new(responses.into()),
                ..Fake::default()
            }
        }

        fn body(body: &[u8], etag: Option<&str>) -> Result<Fetched, NetError> {
            Ok(Fetched::Body {
                body: body.to_vec(),
                etag: etag.map(str::to_owned),
            })
        }

        fn offline() -> Result<Fetched, NetError> {
            Err(NetError::Request {
                url: "https://example.invalid".to_owned(),
                source: ureq::Error::HostNotFound,
            })
        }

        fn next(&self) -> Result<Fetched, NetError> {
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .expect("the cache made an unexpected request")
        }

        fn etags_sent(&self) -> Vec<Option<String>> {
            self.conditionals.lock().unwrap().clone()
        }

        fn get_count(&self) -> usize {
            *self.gets.lock().unwrap()
        }
    }

    impl Fetcher for Fake {
        fn get(&self, _url: &str) -> Result<Vec<u8>, NetError> {
            *self.gets.lock().unwrap() += 1;
            match self.next()? {
                Fetched::Body { body, .. } => Ok(body),
                Fetched::NotModified => Err(NetError::Status {
                    url: "https://example.invalid".to_owned(),
                    status: 304,
                }),
            }
        }

        fn get_conditional(&self, _url: &str, etag: Option<&str>) -> Result<Fetched, NetError> {
            self.conditionals
                .lock()
                .unwrap()
                .push(etag.map(str::to_owned));
            self.next()
        }
    }

    const URL: &str = "https://example.invalid/detectable";

    fn write_cache(dir: &Path, body: &[u8], age: Duration) {
        let path = dir.join(CACHE_FILE);
        fs::write(&path, body).unwrap();
        let modified = SystemTime::now()
            .checked_sub(age)
            .expect("clock supports the test age");
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
    }

    fn write_etag(dir: &Path, etag: &str) {
        fs::write(dir.join(ETAG_FILE), etag).unwrap();
    }

    fn names(loaded: &LoadedCatalog) -> Vec<&str> {
        loaded
            .catalog
            .games()
            .iter()
            .map(|g| g.name.as_str())
            .collect()
    }

    #[test]
    fn fresh_cache_is_used_without_a_request() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), BODY, Duration::from_secs(60));
        let fake = Fake::default();

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::Fresh);
        assert_eq!(names(&loaded), ["Alpha"]);
        let age = loaded.cache_age.expect("a cache age");
        assert!(age >= Duration::from_secs(59) && age < MAX_AGE, "{age:?}");
        assert!(fake.etags_sent().is_empty());
    }

    #[test]
    fn a_future_cache_mtime_is_not_fresh_forever() {
        let temp = tempdir().unwrap();
        let path = temp.path().join(CACHE_FILE);
        fs::write(&path, BODY).unwrap();
        let future = SystemTime::now()
            .checked_add(Duration::from_secs(3600))
            .expect("clock supports the test offset");
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(future)
            .unwrap();
        write_etag(temp.path(), "\"v1\"");
        let fake = Fake::new(vec![Ok(Fetched::NotModified)]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        // A future mtime must trigger the conditional request instead of
        // serving the cache without one for good.
        assert_eq!(loaded.source, CatalogSource::NotModified);
        assert_eq!(fake.etags_sent(), [Some("\"v1\"".to_owned())]);
    }

    #[test]
    fn explicit_refresh_checks_a_fresh_cache_and_keeps_it_offline() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), BODY, Duration::from_secs(60));
        write_etag(temp.path(), "\"v1\"");
        let fake = Fake::new(vec![
            Fake::body(OTHER_BODY, Some("\"v2\"")),
            Fake::offline(),
        ]);

        let refreshed = refresh_catalog(&fake, URL, temp.path()).unwrap();
        assert_eq!(refreshed.source, CatalogSource::Downloaded);
        assert_eq!(refreshed.catalog.len(), 2);
        let offline = refresh_catalog(&fake, URL, temp.path()).unwrap();
        assert!(matches!(offline.source, CatalogSource::Offline { .. }));
        assert_eq!(offline.catalog.len(), 2);
        assert_eq!(
            fake.etags_sent(),
            [Some("\"v1\"".to_owned()), Some("\"v2\"".to_owned())]
        );
    }

    #[test]
    fn stale_cache_is_revalidated_with_its_etag_and_touched() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), BODY, MAX_AGE + Duration::from_secs(60));
        write_etag(temp.path(), "\"v1\"");
        let fake = Fake::new(vec![Ok(Fetched::NotModified)]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::NotModified);
        assert_eq!(names(&loaded), ["Alpha"]);
        assert_eq!(fake.etags_sent(), [Some("\"v1\"".to_owned())]);
        assert_eq!(
            fs::read(temp.path().join(CACHE_FILE)).unwrap(),
            BODY,
            "a 304 must not rewrite the body"
        );

        // The touch made it fresh again, so the next load needs no request.
        let second = load_catalog(&Fake::default(), URL, temp.path()).unwrap();
        assert_eq!(second.source, CatalogSource::Fresh);
    }

    #[test]
    fn downloaded_body_replaces_the_cache_and_etag() {
        let temp = tempdir().unwrap();
        let fake = Fake::new(vec![Fake::body(OTHER_BODY, Some("\"v2\""))]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert_eq!(loaded.cache_age, None);
        assert_eq!(names(&loaded), ["Beta", "Gamma"]);
        assert_eq!(fake.etags_sent(), [None]);
        assert_eq!(fs::read(temp.path().join(CACHE_FILE)).unwrap(), OTHER_BODY);
        assert_eq!(
            fs::read_to_string(temp.path().join(ETAG_FILE)).unwrap(),
            "\"v2\""
        );
        // Only the two real files: the temp file was renamed away.
        let mut files: Vec<String> = fs::read_dir(temp.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        files.sort();
        assert_eq!(files, [ETAG_FILE, CACHE_FILE]);
    }

    #[test]
    fn download_creates_a_missing_cache_folder() {
        let temp = tempdir().unwrap();
        let dir = temp.path().join("data").join("cache");
        let fake = Fake::new(vec![Fake::body(BODY, Some("\"v1\""))]);

        let loaded = load_catalog(&fake, URL, &dir).unwrap();

        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert!(dir.join(CACHE_FILE).is_file());
    }

    #[test]
    fn a_missing_etag_is_replaced_by_the_new_one_and_a_lost_one_is_removed() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), OTHER_BODY, MAX_AGE + Duration::from_secs(1));
        write_etag(temp.path(), "\"stale\"");
        let fake = Fake::new(vec![Fake::body(BODY, None)]);

        load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(fake.etags_sent(), [Some("\"stale\"".to_owned())]);
        assert!(
            !temp.path().join(ETAG_FILE).exists(),
            "an ETag the server no longer sends must not be reused"
        );
    }

    #[test]
    fn a_network_error_with_a_cache_is_offline_and_readable() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), BODY, MAX_AGE + Duration::from_secs(60));
        let fake = Fake::new(vec![Fake::offline()]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        match &loaded.source {
            CatalogSource::Offline { error } => {
                assert!(error.contains("could not fetch"), "{error}");
            }
            other => panic!("expected Offline, got {other:?}"),
        }
        assert_eq!(names(&loaded), ["Alpha"]);
        assert!(loaded.cache_age.is_some());
    }

    #[test]
    fn a_network_error_without_a_cache_is_an_error() {
        let temp = tempdir().unwrap();
        let fake = Fake::new(vec![Fake::offline()]);

        let error = load_catalog(&fake, URL, temp.path()).unwrap_err();

        assert!(error.is_network());
        assert!(
            error
                .to_string()
                .contains("could not download the game catalog"),
            "{error}"
        );
    }

    #[test]
    fn an_unknown_cache_age_is_stale_not_fresh() {
        // A cache whose timestamp cannot be read must still be revalidated.
        assert_eq!(age_of(Err(io::Error::other("no metadata"))), MAX_AGE);
        let hour = SystemTime::now() - Duration::from_secs(3600);
        assert!(age_of(Ok(hour)) >= Duration::from_secs(3600));
        let future = SystemTime::now() + Duration::from_secs(3600);
        assert_eq!(age_of(Ok(future)), MAX_AGE);
    }

    #[test]
    fn invalid_json_from_the_server_keeps_the_old_cache() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), BODY, MAX_AGE + Duration::from_secs(60));
        let fake = Fake::new(vec![Fake::body(b"{not json", Some("\"v2\""))]);

        // Only a failure without a cache is an error (module docs): a proxy that
        // answers with a page instead of the list leaves the saved list usable.
        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert!(
            matches!(loaded.source, CatalogSource::Offline { .. }),
            "{:?}",
            loaded.source
        );
        assert_eq!(loaded.catalog.len(), 1);
        assert_eq!(
            fs::read(temp.path().join(CACHE_FILE)).unwrap(),
            BODY,
            "a bad download must not destroy a usable cache"
        );
    }

    #[test]
    fn a_garbage_200_without_a_cache_is_invalid() {
        let temp = tempdir().unwrap();
        let fake = Fake::new(vec![Fake::body(b"<html>proxy</html>", None)]);

        let error = load_catalog(&fake, URL, temp.path()).unwrap_err();

        assert!(matches!(error, LoadError::Invalid(_)), "{error}");
    }

    #[test]
    fn a_stale_empty_cache_with_304_is_refetched() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), b"[]", MAX_AGE + Duration::from_secs(60));
        write_etag(temp.path(), "\"v1\"");
        let fake = Fake::new(vec![
            Ok(Fetched::NotModified),
            Fake::body(BODY, Some("\"v2\"")),
        ]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert_eq!(loaded.catalog.len(), 1);
        assert_eq!(
            fake.etags_sent(),
            [Some("\"v1\"".to_owned()), None],
            "the refetch is unconditional"
        );
    }

    #[test]
    fn an_empty_cache_is_not_served_offline() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), b"[]", MAX_AGE + Duration::from_secs(60));
        let fake = Fake::new(vec![Fake::offline()]);

        assert!(load_catalog(&fake, URL, temp.path()).is_err());
    }

    #[test]
    fn an_etag_write_failure_leaves_no_stale_etag() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), BODY, MAX_AGE + Duration::from_secs(60));
        write_etag(temp.path(), "\"v1\"");
        // A directory where the ETag temp file goes makes its write fail.
        fs::create_dir(temp.path().join(format!("{ETAG_FILE}.tmp"))).unwrap();
        let fake = Fake::new(vec![Fake::body(OTHER_BODY, Some("\"v2\""))]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert_eq!(fs::read(temp.path().join(CACHE_FILE)).unwrap(), OTHER_BODY);
        assert!(
            !temp.path().join(ETAG_FILE).exists(),
            "the old ETag must not stay paired with the new body"
        );
    }

    #[test]
    fn an_empty_downloaded_catalog_keeps_a_good_cache() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), BODY, MAX_AGE + Duration::from_secs(60));
        write_etag(temp.path(), "\"v1\"");
        let fake = Fake::new(vec![Fake::body(b"[]", Some("\"v2\""))]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        match &loaded.source {
            CatalogSource::Offline { error } => {
                assert!(
                    error.contains("no games with executables"),
                    "the reason must be readable: {error}"
                );
            }
            other => panic!("expected Offline, got {other:?}"),
        }
        assert_eq!(names(&loaded), ["Alpha"]);
        assert!(loaded.cache_age.is_some());
        assert_eq!(
            fs::read(temp.path().join(CACHE_FILE)).unwrap(),
            BODY,
            "a degenerate download must not replace the cached body"
        );
        assert_eq!(
            fs::read_to_string(temp.path().join(ETAG_FILE)).unwrap(),
            "\"v1\"",
            "a degenerate download must not replace the stored ETag"
        );
    }

    #[test]
    fn an_empty_first_download_is_not_cached_and_can_be_retried() {
        let temp = tempdir().unwrap();
        let fake = Fake::new(vec![Fake::body(b"[]", Some("\"v2\""))]);

        let error = load_catalog(&fake, URL, temp.path()).unwrap_err();

        assert!(
            error.is_network(),
            "an empty download must be offered as retryable: {error}"
        );
        assert!(
            error.to_string().contains("no games with executables"),
            "the reason must be readable: {error}"
        );
        assert!(
            !temp.path().join(CACHE_FILE).exists(),
            "an empty download must not be cached"
        );
        assert!(
            !temp.path().join(ETAG_FILE).exists(),
            "the ETag of an uncached body must not be stored"
        );

        // The retry finds no cache, so it asks again instead of serving the
        // empty body back as a fresh cache for the next hour.
        let retry = Fake::new(vec![Fake::body(BODY, Some("\"v3\""))]);
        let loaded = load_catalog(&retry, URL, temp.path()).unwrap();
        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert_eq!(names(&loaded), ["Alpha"]);
    }

    #[test]
    fn a_download_without_executables_is_not_cached() {
        let temp = tempdir().unwrap();
        // Valid JSON, one game, but it has nothing to launch: the catalog
        // filters it out, so the body is as unusable as an empty array.
        let fake = Fake::new(vec![Fake::body(
            br#"[{"id":"9","name":"No exe","executables":[]}]"#,
            Some("\"v2\""),
        )]);

        let error = load_catalog(&fake, URL, temp.path()).unwrap_err();

        assert!(error.is_network(), "{error}");
        assert!(
            !temp.path().join(CACHE_FILE).exists(),
            "a catalog without executables must not become the cache"
        );
    }

    #[test]
    fn a_fresh_but_empty_cache_is_not_served() {
        let temp = tempdir().unwrap();
        // A cache written by an older build (or a proxy) can be valid JSON with
        // no usable games; serving it as fresh would hide the list for an hour.
        write_cache(temp.path(), b"[]", Duration::from_secs(10));
        write_etag(temp.path(), "\"v1\"");
        let fake = Fake::new(vec![Fake::body(BODY, Some("\"v2\""))]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert_eq!(names(&loaded), ["Alpha"]);
        assert_eq!(
            fake.etags_sent(),
            [None],
            "the ETag of the discarded empty cache must not be sent"
        );
        assert_eq!(fs::read(temp.path().join(CACHE_FILE)).unwrap(), BODY);
    }

    #[test]
    fn a_failed_body_write_never_pairs_the_old_body_with_the_new_etag() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), BODY, MAX_AGE + Duration::from_secs(60));
        write_etag(temp.path(), "\"old\"");
        // A directory at the body's temp path makes the body write fail while
        // the ETag write would still succeed.
        fs::create_dir(temp.path().join(format!("{CACHE_FILE}.tmp"))).unwrap();
        let fake = Fake::new(vec![Fake::body(OTHER_BODY, Some("\"v2\""))]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert_eq!(
            fs::read(temp.path().join(CACHE_FILE)).unwrap(),
            BODY,
            "the failed body write must leave the old body in place"
        );
        assert!(
            !temp.path().join(ETAG_FILE).exists(),
            "the old ETag must be removed instead of being paired with the new one"
        );
    }

    #[test]
    fn a_corrupt_fresh_cache_is_deleted_and_refetched() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), b"{not json", Duration::from_secs(10));
        write_etag(temp.path(), "\"broken\"");
        let fake = Fake::new(vec![Fake::body(BODY, Some("\"v1\""))]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert_eq!(fs::read(temp.path().join(CACHE_FILE)).unwrap(), BODY);
        assert_eq!(
            fake.etags_sent(),
            [None],
            "the ETag of the discarded body must not be sent"
        );
    }

    #[test]
    fn a_corrupt_cache_with_a_network_error_is_an_error_and_is_deleted() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), b"{not json", MAX_AGE + Duration::from_secs(60));
        let fake = Fake::new(vec![Fake::offline()]);

        let error = load_catalog(&fake, URL, temp.path()).unwrap_err();

        assert!(error.is_network());
        assert!(!temp.path().join(CACHE_FILE).exists());
        assert!(!temp.path().join(ETAG_FILE).exists());
    }

    #[test]
    fn a_not_modified_without_a_cache_retries_without_a_validator() {
        let temp = tempdir().unwrap();
        let fake = Fake::new(vec![
            Ok(Fetched::NotModified),
            Fake::body(BODY, Some("\"v1\"")),
        ]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert_eq!(
            fake.etags_sent(),
            [None, None],
            "the retry must not repeat the validator the server accepted"
        );
        assert_eq!(fs::read(temp.path().join(CACHE_FILE)).unwrap(), BODY);
    }

    #[test]
    fn a_second_not_modified_falls_back_to_a_plain_get() {
        let temp = tempdir().unwrap();
        let fake = Fake::new(vec![
            Ok(Fetched::NotModified),
            Ok(Fetched::NotModified),
            Fake::body(BODY, Some("\"v1\"")),
        ]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert_eq!(fake.etags_sent(), [None, None]);
        assert_eq!(fake.get_count(), 1, "the fallback must use the plain GET");
    }

    #[test]
    fn a_not_modified_with_a_corrupt_cache_refetches_without_the_stale_etag() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), b"{not json", MAX_AGE + Duration::from_secs(60));
        write_etag(temp.path(), "\"broken\"");
        let fake = Fake::new(vec![
            Ok(Fetched::NotModified),
            Fake::body(OTHER_BODY, Some("\"v2\"")),
        ]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert_eq!(names(&loaded), ["Beta", "Gamma"]);
        assert_eq!(
            fake.etags_sent(),
            [Some("\"broken\"".to_owned()), None],
            "the second request must not repeat a validator for a deleted body"
        );
    }

    #[test]
    fn an_unreadable_etag_file_falls_back_to_a_plain_request() {
        let temp = tempdir().unwrap();
        write_cache(temp.path(), BODY, MAX_AGE + Duration::from_secs(60));
        write_etag(temp.path(), "   \n");
        let fake = Fake::new(vec![Fake::body(OTHER_BODY, Some("\"v2\""))]);

        let loaded = load_catalog(&fake, URL, temp.path()).unwrap();

        assert_eq!(loaded.source, CatalogSource::Downloaded);
        assert_eq!(fake.etags_sent(), [None]);
    }
}
