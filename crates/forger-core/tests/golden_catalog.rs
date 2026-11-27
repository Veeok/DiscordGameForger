//! Golden parity with the C# oracle in `tests/fixtures/golden`.
//!
//! The goldens were produced by the original WinForms logic on
//! `tests/fixtures/detectable_sample.json`, so they pin the observable behavior
//! of `LoadDetectableGamesAsync`, `searchBox_TextChanged` and
//! `gamesList_SelectedIndexChanged`.
//!
//! Sorting deliberately changes (B8): the C# app used `CompareTo` (en-US
//! culture order), we use `(lowercase name, name, id)`. The tests therefore
//! assert the same id set and our own key order, and report how many positions
//! differ from the C# order (informational, not asserted).
//!
//! `cargo test -p forger-core --test golden_catalog -- --ignored` runs the same
//! checks against the full snapshot (`DGF_FULL_SNAPSHOT`) and its goldens
//! (`DGF_FULL_GOLDEN_DIR`).

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use forger_core::catalog::Catalog;
use forger_core::model::Game;
use forger_core::search;
use serde_json::Value;

/// .NET's en-US `ToLower()` maps U+0130 to `i`; Rust's Unicode lowercase maps
/// it to `i` + U+0307 (combining dot), so this query cannot match ASCII names.
/// It is the only golden query whose result set differs, and it is pinned
/// explicitly rather than skipped.
const CULTURE_LOWERED_QUERY: &str = "\u{130}";

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_json(path: &Path) -> Value {
    let bytes =
        std::fs::read(path).unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()));
    serde_json::from_slice(&bytes)
        .unwrap_or_else(|err| panic!("cannot parse {}: {err}", path.display()))
}

fn load_catalog(snapshot: &Path) -> Catalog {
    let bytes = std::fs::read(snapshot)
        .unwrap_or_else(|err| panic!("cannot read {}: {err}", snapshot.display()));
    Catalog::from_json(&bytes)
        .unwrap_or_else(|err| panic!("cannot parse {}: {err}", snapshot.display()))
}

fn env_path(variable: &str) -> PathBuf {
    let value = std::env::var_os(variable)
        .unwrap_or_else(|| panic!("{variable} is not set; see the test's #[ignore] reason"));
    PathBuf::from(value)
}

fn sorted<T: Ord>(mut values: Vec<T>) -> Vec<T> {
    values.sort();
    values
}

/// Same id set, C#-visible names preserved, and our order equals the B8 key
/// order. Returns the number of positions that differ from the C# order.
fn check_sorted_order(catalog: &Catalog, golden: &Value) -> usize {
    let golden_games = golden["games"]
        .as_array()
        .unwrap_or_else(|| panic!("golden has no games array"));

    let mut golden_ids = BTreeSet::new();
    let mut golden_names = HashMap::new();
    for entry in golden_games {
        let id = entry["id"].as_str().expect("golden game id").to_owned();
        let name = entry["name"].as_str().expect("golden game name").to_owned();
        golden_ids.insert(id.clone());
        golden_names.insert(id, name);
    }

    let our_ids: BTreeSet<String> = catalog.games().iter().map(|g| g.id.clone()).collect();
    assert_eq!(our_ids, golden_ids, "catalog id set differs from golden");

    for game in catalog.games() {
        assert_eq!(
            game.name, golden_names[&game.id],
            "name changed for game {}",
            game.id
        );
    }

    // The B8 key, recomputed independently of the catalog's comparator.
    let key = |game: &Game| -> (String, String, String) {
        (game.name.to_lowercase(), game.name.clone(), game.id.clone())
    };
    let actual: Vec<_> = catalog.games().iter().map(key).collect();
    let expected = sorted(actual.clone());
    assert_eq!(actual, expected, "catalog is not in B8 key order");

    for pair in catalog.games().windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        assert!(
            key(a) <= key(b),
            "{} ({}) sorts after {} ({})",
            a.name,
            a.id,
            b.name,
            b.id
        );
    }

    let positions: HashMap<&str, usize> = golden_games
        .iter()
        .enumerate()
        .map(|(index, entry)| (entry["id"].as_str().unwrap(), index))
        .collect();
    catalog
        .games()
        .iter()
        .enumerate()
        .filter(|(index, game)| positions.get(game.id.as_str()) != Some(index))
        .count()
}

fn check_search(catalog: &Catalog, golden: &Value) {
    let queries = golden["queries"]
        .as_array()
        .unwrap_or_else(|| panic!("golden has no queries array"));

    let mut failures: Vec<String> = Vec::new();
    let mut alias_extras = 0usize;
    let mut extra_ids: BTreeSet<String> = BTreeSet::new();

    for entry in queries {
        let query = entry["query"].as_str().expect("query text");
        let expected: Vec<&str> = entry["ids"]
            .as_array()
            .expect("query ids")
            .iter()
            .map(|id| id.as_str().expect("query id"))
            .collect();

        let actual: Vec<&str> = search::filter(catalog, query)
            .into_iter()
            .map(|index| {
                catalog
                    .get(index)
                    .expect("filter returned an in-range index")
                    .id
                    .as_str()
            })
            .collect();

        if query == CULTURE_LOWERED_QUERY {
            assert_eq!(entry["queryTrimmedLowered"].as_str(), Some("i"));
            assert_eq!(search::normalize_query(query), "i\u{307}");
            assert!(
                !expected.is_empty(),
                "C# lowers İ to i, so the golden query has hits"
            );
            // C# lowers İ to plain "i" and so matches every name containing one.
            // Rust keeps the combining dot, so only names or aliases actually
            // spelled with İ can match; any hit here must be justified that way.
            for id in &actual {
                let game = catalog
                    .games()
                    .iter()
                    .find(|game| game.id == *id)
                    .expect("a hit belongs to the catalog");
                let dotted = game.name.to_lowercase().contains("i\u{307}")
                    || game
                        .aliases
                        .iter()
                        .any(|alias| alias.to_lowercase().contains("i\u{307}"));
                assert!(
                    dotted,
                    "{} ({id}) matched {query:?} without an İ in its name or aliases",
                    game.name
                );
                alias_extras += 1;
            }
            eprintln!(
                "search: {query:?} (İ) returns {} games, all spelled with İ",
                actual.len()
            );
            continue;
        }

        let our_set: BTreeSet<&str> = actual.iter().copied().collect();
        let golden_set: BTreeSet<&str> = expected.iter().copied().collect();
        let missing: Vec<&&str> = golden_set.difference(&our_set).collect();
        let extra: Vec<&&str> = our_set.difference(&golden_set).collect();

        if !missing.is_empty() {
            failures.push(format!(
                "query {query:?}: {} hits vs {} golden; missing {missing:?}",
                actual.len(),
                expected.len()
            ));
            continue;
        }

        // Search may return more games than the C# app, but every extra must be
        // reachable through an alias (C26), not through a looser name match.
        let needle = search::normalize_query(query);
        for id in extra {
            alias_extras += 1;
            extra_ids.insert((*id).to_owned());
            let game = catalog
                .games()
                .iter()
                .find(|game| game.id == *id)
                .expect("an extra id belongs to the catalog");
            let by_alias = game
                .aliases
                .iter()
                .any(|alias| alias.to_lowercase().contains(&needle));
            if !by_alias {
                failures.push(format!(
                    "query {query:?}: extra id {id} ({}) does not match through an alias",
                    game.name
                ));
            }
        }
    }

    eprintln!(
        "search: {alias_extras} extra hits over {} golden queries, {} distinct games, all via aliases",
        queries.len(),
        extra_ids.len()
    );

    assert!(
        failures.is_empty(),
        "{} golden queries differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn check_details(catalog: &Catalog, golden: &Value) {
    let games = golden["games"]
        .as_array()
        .unwrap_or_else(|| panic!("golden has no games array"));

    let mut failures: Vec<String> = Vec::new();

    for entry in games {
        let id = entry["id"].as_str().expect("game id");
        let expected = entry["detailsText"].as_str().expect("detailsText");
        let game = catalog
            .games()
            .iter()
            .find(|game| game.id == id)
            .unwrap_or_else(|| panic!("game {id} missing from catalog"));
        let actual = search::details_text(game);
        if actual != expected {
            failures.push(format!("{} ({id}): {actual:?} != {expected:?}", game.name));
        }
    }

    assert!(
        failures.is_empty(),
        "{} detailsText values differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn sample_catalog_matches_golden() {
    let root = workspace_root();
    let dir = root.join("tests/fixtures/golden");
    let catalog = load_catalog(&root.join("tests/fixtures/detectable_sample.json"));
    let sorted_order = read_json(&dir.join("golden_sorted_order.json"));
    let meta = read_json(&dir.join("golden_meta.json"));

    assert_eq!(
        catalog.len() as u64,
        sorted_order["count"].as_u64().expect("golden count")
    );
    assert_eq!(
        catalog.len() as u64,
        meta["loadedGameCount"].as_u64().expect("meta count")
    );
    assert_eq!(
        catalog.source_count() as u64,
        meta["apiGameCount"].as_u64().expect("meta api count")
    );
    assert_eq!(
        (catalog.source_count() - catalog.len()) as u64,
        meta["droppedNoExecutables"]
            .as_u64()
            .expect("meta dropped count")
    );

    let divergences = check_sorted_order(&catalog, &sorted_order);
    eprintln!(
        "sort: {divergences} of {} positions differ from the C# culture order (B8, informational)",
        catalog.len()
    );

    check_search(&catalog, &read_json(&dir.join("golden_search.json")));
    check_details(&catalog, &read_json(&dir.join("golden_games.json")));
}

#[test]
#[ignore = "needs DGF_FULL_SNAPSHOT (detectable.json) and DGF_FULL_GOLDEN_DIR (same golden names)"]
fn full_dataset_matches_golden() {
    let snapshot = env_path("DGF_FULL_SNAPSHOT");
    let dir = env_path("DGF_FULL_GOLDEN_DIR");
    let catalog = load_catalog(&snapshot);
    let sorted_order = read_json(&dir.join("golden_sorted_order.json"));
    let meta = read_json(&dir.join("golden_meta.json"));

    assert_eq!(
        catalog.len() as u64,
        sorted_order["count"].as_u64().expect("golden count")
    );
    assert_eq!(
        catalog.len() as u64,
        meta["loadedGameCount"].as_u64().expect("meta count")
    );
    assert_eq!(
        catalog.source_count() as u64,
        meta["apiGameCount"].as_u64().expect("meta api count")
    );

    let divergences = check_sorted_order(&catalog, &sorted_order);
    eprintln!(
        "full sort: {divergences} of {} positions differ from the C# culture order (B8, informational)",
        catalog.len()
    );

    check_search(&catalog, &read_json(&dir.join("golden_search.json")));
    check_details(&catalog, &read_json(&dir.join("golden_games.json")));
}
