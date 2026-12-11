//! Catalog: parse, normalize and sort Discord's detectable applications.
//!
//! Mirrors `LoadDetectableGamesAsync` from the C# app: applications with no
//! executables at all are dropped, names are trimmed (B10) and the list is
//! sorted by `(lowercase name, name, id)` (B8) instead of .NET's culture
//! compare, so the order is stable across machines and cultures.

use crate::model::Game;

#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("invalid catalog JSON: {0}")]
    Json(#[from] serde_json::Error),
}

/// A parsed, filter-ready list of detectable games in display order.
#[derive(Debug, Clone)]
pub struct Catalog {
    games: Vec<Game>,
    /// `games[i].name.to_lowercase()`, precomputed for search.
    lower_names: Vec<String>,
    /// `games[i].aliases` lowercased, precomputed for search.
    lower_aliases: Vec<Vec<String>>,
    /// Applications in the API response, before dropping executable-less ones.
    source_count: usize,
}

impl Catalog {
    /// Parses the `GET /applications/detectable` body.
    pub fn from_json(bytes: &[u8]) -> Result<Catalog, CatalogError> {
        match serde_json::from_slice::<Vec<Game>>(bytes) {
            Ok(games) => Ok(Self::from_games(games)),
            // One unreadable entry (a `null` name, a renamed field) must not lose
            // the whole list: only then is it parsed again entry by entry.
            Err(whole) => {
                let entries: Vec<&serde_json::value::RawValue> =
                    serde_json::from_slice(bytes).map_err(|_| whole)?;
                let total = entries.len();
                let games: Vec<Game> = entries
                    .into_iter()
                    .filter_map(|entry| serde_json::from_str(entry.get()).ok())
                    .collect();
                log::warn!(
                    "Skipped {} of {total} unreadable entries in the game catalog.",
                    total - games.len()
                );
                Ok(Self::from_games(games))
            }
        }
    }

    /// Normalizes and sorts applications that came from any source.
    pub fn from_games(games: Vec<Game>) -> Catalog {
        let source_count = games.len();

        let mut kept: Vec<(Game, String, Vec<String>)> = games
            .into_iter()
            .filter(|game| !game.executables.is_empty())
            .map(|mut game| {
                let trimmed = game.name.trim();
                if trimmed.len() != game.name.len() {
                    game.name = trimmed.to_owned();
                }
                let lower = game.name.to_lowercase();
                let aliases = game
                    .aliases
                    .iter()
                    .map(|alias| alias.trim().to_lowercase())
                    .collect();
                (game, lower, aliases)
            })
            .collect();

        kept.sort_by(|(a, a_lower, _), (b, b_lower, _)| {
            a_lower
                .cmp(b_lower)
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.id.cmp(&b.id))
        });

        let mut games = Vec::with_capacity(kept.len());
        let mut lower_names = Vec::with_capacity(kept.len());
        let mut lower_aliases = Vec::with_capacity(kept.len());
        for (game, lower, aliases) in kept {
            games.push(game);
            lower_names.push(lower);
            lower_aliases.push(aliases);
        }
        Catalog {
            games,
            lower_names,
            lower_aliases,
            source_count,
        }
    }

    pub fn games(&self) -> &[Game] {
        &self.games
    }

    pub fn get(&self, index: usize) -> Option<&Game> {
        self.games.get(index)
    }

    pub fn len(&self) -> usize {
        self.games.len()
    }

    pub fn is_empty(&self) -> bool {
        self.games.is_empty()
    }

    /// Number of applications in the response, including dropped ones. The C#
    /// app logs this count ("Loaded {n} detectable games.").
    pub fn source_count(&self) -> usize {
        self.source_count
    }

    /// Precomputed lowercase name for `index`; empty for an out-of-range index.
    pub fn lower_name(&self, index: usize) -> &str {
        self.lower_names.get(index).map_or("", String::as_str)
    }

    /// Precomputed lowercase aliases for `index`; empty for an out-of-range index.
    pub fn lower_aliases(&self, index: usize) -> &[String] {
        self.lower_aliases
            .get(index)
            .map_or(&[], |aliases| aliases.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Executable, WIN32};

    fn exe(name: &str, os: &str) -> Executable {
        Executable {
            name: name.to_owned(),
            os: os.to_owned(),
            is_launcher: false,
            arguments: None,
        }
    }

    fn game(id: &str, name: &str, executables: Vec<Executable>) -> Game {
        Game {
            id: id.to_owned(),
            name: name.to_owned(),
            executables,
            aliases: Vec::new(),
            icon_hash: None,
            themes: Vec::new(),
        }
    }

    fn aliased(id: &str, name: &str, aliases: &[&str]) -> Game {
        Game {
            id: id.to_owned(),
            name: name.to_owned(),
            executables: vec![exe("game.exe", WIN32)],
            aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
            icon_hash: None,
            themes: Vec::new(),
        }
    }

    fn named(id: &str, name: &str) -> Game {
        game(id, name, vec![exe("game.exe", WIN32)])
    }

    fn names(catalog: &Catalog) -> Vec<&str> {
        catalog.games().iter().map(|g| g.name.as_str()).collect()
    }

    #[test]
    fn one_malformed_entry_does_not_lose_the_list() {
        // A `null` name in one of ~25,000 entries must not leave a fresh install
        // with no games at all; the bad entry is skipped.
        let catalog = Catalog::from_json(
            br#"[{"id":"1","name":"Ok","executables":[{"name":"a.exe","os":"win32"}]},
                {"id":"2","name":null,"executables":[{"name":"b.exe","os":"win32"}]},
                {"id":"3","name":"Also ok","executables":[{"name":"c.exe","os":"win32"}]}]"#,
        )
        .expect("the good entries survive");
        assert_eq!(names(&catalog), ["Also ok", "Ok"]);
        assert!(Catalog::from_json(b"{not json").is_err());
        assert!(Catalog::from_json(br#"{"id":"1"}"#).is_err(), "not a list");
    }

    #[test]
    fn trims_names_and_precomputes_lowercase() {
        let catalog = Catalog::from_games(vec![named("1", "  Nine Sols \t\n")]);
        assert_eq!(names(&catalog), ["Nine Sols"]);
        assert_eq!(catalog.lower_name(0), "nine sols");
        assert_eq!(catalog.lower_name(1), "");
    }

    #[test]
    fn drops_games_with_no_executables_but_keeps_source_count() {
        let catalog = Catalog::from_games(vec![
            named("1", "Kept"),
            game("2", "Dropped", Vec::new()),
            game("3", "Kept Mac Only", vec![exe("App.app", "darwin")]),
        ]);
        assert_eq!(catalog.len(), 2);
        assert_eq!(catalog.source_count(), 3);
        assert!(!catalog.is_empty());
        assert!(Catalog::from_games(Vec::new()).is_empty());
    }

    #[test]
    fn sorts_by_lowercase_name_then_name_then_id() {
        let catalog = Catalog::from_games(vec![
            named("9", "banana"),
            named("2", "Apple"),
            named("1", "apricot"),
            named("5", "H1Z1"),
            named("4", "H1Z1"),
        ]);
        assert_eq!(
            names(&catalog),
            ["Apple", "apricot", "banana", "H1Z1", "H1Z1"]
        );
        let ids: Vec<&str> = catalog.games().iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, ["2", "1", "9", "4", "5"]);
    }

    #[test]
    fn lowercase_ordering_is_not_ascii_ordering() {
        // "Z" sorts after "a" case-insensitively; uppercase ties keep the
        // uppercase spelling first because of the second key.
        let catalog = Catalog::from_games(vec![named("1", "Zelda"), named("2", "apple")]);
        assert_eq!(names(&catalog), ["apple", "Zelda"]);
    }

    #[test]
    fn unicode_names_use_rust_lowercase() {
        let catalog = Catalog::from_games(vec![named("1", "Échec")]);
        assert_eq!(catalog.lower_name(0), "échec");
    }

    #[test]
    fn aliases_are_lowercased_trimmed_and_kept_in_api_order() {
        let catalog =
            Catalog::from_games(vec![aliased("1", "Five Nights", &[" FNAF ", "FiveNights"])]);
        assert_eq!(catalog.lower_aliases(0), ["fnaf", "fivenights"]);
        assert!(catalog.lower_aliases(1).is_empty());
    }

    #[test]
    fn games_without_aliases_keep_an_empty_alias_list() {
        let catalog = Catalog::from_games(vec![named("1", "Plain")]);
        assert!(catalog.lower_aliases(0).is_empty());
    }

    #[test]
    fn get_returns_none_past_the_end() {
        let catalog = Catalog::from_games(vec![named("1", "One")]);
        assert_eq!(catalog.get(0).map(|g| g.name.as_str()), Some("One"));
        assert!(catalog.get(1).is_none());
    }

    #[test]
    fn from_json_parses_real_shape_and_null_executables() {
        let catalog = Catalog::from_json(
            br#"[
                {"id":"1","name":" Foo ","executables":[{"name":"foo.exe","os":"win32"}]},
                {"id":"2","name":"Null","executables":null},
                {"id":"3","name":"Empty","executables":[]}
            ]"#,
        )
        .unwrap();
        assert_eq!(names(&catalog), ["Foo"]);
        assert_eq!(catalog.source_count(), 3);
    }

    #[test]
    fn themes_survive_the_catalog_and_its_cache_round_trip() {
        // The cache stores the response body verbatim, so parsing the bytes a
        // second time is exactly what a cache hit does.
        let body = br#"[{"id":"1","name":"Themed","themes":["Action","Fantasy"],
            "executables":[{"name":"a.exe","os":"win32"}]}]"#;
        let first = Catalog::from_json(body).unwrap();
        assert_eq!(first.get(0).unwrap().themes, ["Action", "Fantasy"]);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(crate::cache::CACHE_FILE);
        std::fs::write(&path, body).unwrap();
        let cached = std::fs::read(&path).unwrap();
        let second = Catalog::from_json(&cached).unwrap();
        assert_eq!(second.get(0).unwrap().themes, ["Action", "Fantasy"]);
    }

    #[test]
    fn from_json_reports_a_readable_error() {
        let err = Catalog::from_json(b"{not json").unwrap_err();
        assert!(err.to_string().starts_with("invalid catalog JSON: "));
        assert!(matches!(err, CatalogError::Json(_)));
    }
}
