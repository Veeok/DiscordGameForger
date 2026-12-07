//! Case-insensitive game search and the details-panel text.

use crate::catalog::Catalog;
use crate::model::Game;

/// The C# search box applies `Trim().ToLower()` once per keystroke.
pub fn normalize_query(query: &str) -> String {
    query.trim().to_lowercase()
}

/// Catalog indices whose name or any alias contains `query`, in catalog order.
/// An empty (or whitespace-only) query matches everything, like the C#
/// `Contains("")`.
pub fn filter(catalog: &Catalog, query: &str) -> Vec<usize> {
    let needle = normalize_query(query);
    (0..catalog.len())
        .filter(|&index| matches(catalog, index, &needle))
        .collect()
}

/// [`filter`] restricted to `candidates`, keeping their order. Exact when the
/// candidates are the results of a query whose normalized needle is contained
/// in this one's: every game that matches the longer needle matches the shorter.
pub fn filter_within(catalog: &Catalog, candidates: &[usize], query: &str) -> Vec<usize> {
    let needle = normalize_query(query);
    candidates
        .iter()
        .copied()
        .filter(|&index| matches(catalog, index, &needle))
        .collect()
}

fn matches(catalog: &Catalog, index: usize, needle: &str) -> bool {
    needle.is_empty()
        || catalog.lower_name(index).contains(needle)
        || catalog
            .lower_aliases(index)
            .iter()
            .any(|alias| alias.contains(needle))
}

/// The selection panel text, matching `gamesList_SelectedIndexChanged` exactly.
///
/// A game without any executable (of any OS) gets the C# placeholder; a game
/// with only non-Windows executables gets the bare header line.
pub fn details_text(game: &Game) -> String {
    if game.executables.is_empty() {
        return String::from("No executable details found.");
    }

    let mut text = String::from("Executable paths:\n");
    for exe in game.win32_executables() {
        text.push_str(" - ");
        text.push_str(&exe.name);
        text.push('\n');
    }
    text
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

    fn catalog(entries: &[(&str, &str)]) -> Catalog {
        Catalog::from_games(
            entries
                .iter()
                .map(|(id, name)| Game {
                    id: (*id).to_owned(),
                    name: (*name).to_owned(),
                    executables: vec![exe("game.exe", WIN32)],
                    aliases: Vec::new(),
                    icon_hash: None,
                    themes: Vec::new(),
                })
                .collect(),
        )
    }

    fn aliased_catalog(entries: &[(&str, &str, &[&str])]) -> Catalog {
        Catalog::from_games(
            entries
                .iter()
                .map(|(id, name, aliases)| Game {
                    id: (*id).to_owned(),
                    name: (*name).to_owned(),
                    executables: vec![exe("game.exe", WIN32)],
                    aliases: aliases.iter().map(|alias| (*alias).to_owned()).collect(),
                    icon_hash: None,
                    themes: Vec::new(),
                })
                .collect(),
        )
    }

    #[test]
    fn empty_and_whitespace_queries_match_everything() {
        let catalog = catalog(&[("1", "Alpha"), ("2", "Beta")]);
        for query in ["", " ", "   ", "\t", "\n", "\t \n ", "\u{a0}"] {
            assert_eq!(filter(&catalog, query), vec![0, 1], "query {query:?}");
            assert_eq!(normalize_query(query), "");
        }
    }

    #[test]
    fn matches_case_insensitively_and_ignores_surrounding_space() {
        let catalog = catalog(&[("1", "Minecraft"), ("2", "Terraria")]);
        assert_eq!(filter(&catalog, "  MINECRAFT  "), vec![0]);
        assert_eq!(filter(&catalog, "mine"), vec![0]);
        assert_eq!(filter(&catalog, "zzz"), Vec::<usize>::new());
    }

    #[test]
    fn results_follow_catalog_order() {
        let catalog = catalog(&[("1", "Terraria"), ("2", "Minecraft"), ("3", "Mine")]);
        assert_eq!(filter(&catalog, "mine"), vec![0, 1]);
    }

    #[test]
    fn unicode_query_matches_accented_names() {
        let catalog = catalog(&[("1", "Senran Kagura Bon Appétit!")]);
        assert_eq!(filter(&catalog, "é"), vec![0]);
        assert_eq!(filter(&catalog, "É"), vec![0]);
    }

    #[test]
    fn turkish_dotted_capital_i_lowers_to_i_plus_combining_dot() {
        // .NET's en-US ToLower maps U+0130 to "i"; Rust's Unicode lowercase maps
        // it to "i\u{307}", so this query cannot match ASCII names. Documented
        // culture divergence; the golden test pins it explicitly.
        assert_eq!(normalize_query("\u{130}"), "i\u{307}");
        let catalog = catalog(&[("1", "Minecraft")]);
        assert_eq!(filter(&catalog, "\u{130}"), Vec::<usize>::new());
        assert_eq!(filter(&catalog, "i"), vec![0]);
    }

    #[test]
    fn matches_an_alias_as_well_as_the_name() {
        let catalog = aliased_catalog(&[
            ("1", "Five Nights at Freddy's", &["FNAF"]),
            ("2", "Grand Theft Auto V", &["GTA V", "GTA5"]),
        ]);
        assert_eq!(filter(&catalog, "fnaf"), vec![0]);
        assert_eq!(filter(&catalog, "gta v"), vec![1]);
        assert_eq!(filter(&catalog, "five"), vec![0]);
        assert_eq!(filter(&catalog, "zzz"), Vec::<usize>::new());
    }

    #[test]
    fn alias_matches_do_not_duplicate_a_result() {
        let catalog = aliased_catalog(&[("1", "Minecraft", &["minecraft", "MC"])]);
        assert_eq!(filter(&catalog, "minecraft"), vec![0]);
        assert_eq!(filter(&catalog, "mc"), vec![0]);
    }

    #[test]
    fn filter_within_keeps_candidate_order_and_skips_others() {
        // Sorted by name: Mine, Minecraft, Terraria.
        let catalog = catalog(&[("1", "Terraria"), ("2", "Minecraft"), ("3", "Mine")]);
        assert_eq!(filter_within(&catalog, &[1, 2], "mine"), vec![1]);
        assert_eq!(filter_within(&catalog, &[0, 1], "mine"), vec![0, 1]);
        assert_eq!(filter_within(&catalog, &[0, 2], ""), vec![0, 2]);
    }

    proptest::proptest! {
        /// Narrowing is exact whenever the new needle contains the old one, which
        /// is the only case the app narrows in.
        #[test]
        fn filter_within_equals_filter(
            names in proptest::collection::vec("[aAbB \u{3a3}]{0,6}", 0..12),
            a in "[aAbB \u{3a3}]{0,3}",
            b in "[aAbB \u{3a3}]{0,3}",
        ) {
            let catalog = Catalog::from_games(
                names
                    .iter()
                    .enumerate()
                    .map(|(n, name)| Game {
                        id: n.to_string(),
                        name: name.clone(),
                        executables: vec![exe("game.exe", WIN32)],
                        aliases: vec![format!("{name}b")],
                        icon_hash: None,
                        themes: Vec::new(),
                    })
                    .collect(),
            );
            let wider = format!("{a}{b}");
            proptest::prop_assume!(normalize_query(&wider).contains(&normalize_query(&a)));
            proptest::prop_assert_eq!(
                filter_within(&catalog, &filter(&catalog, &a), &wider),
                filter(&catalog, &wider)
            );
        }
    }

    #[test]
    fn details_text_for_no_executables_is_the_csharp_placeholder() {
        let game = Game {
            id: "1".to_owned(),
            name: "Chess2".to_owned(),
            executables: Vec::new(),
            aliases: Vec::new(),
            icon_hash: None,
            themes: Vec::new(),
        };
        assert_eq!(details_text(&game), "No executable details found.");
    }

    #[test]
    fn details_text_for_non_windows_only_is_the_bare_header() {
        let game = Game {
            id: "1".to_owned(),
            name: "Mac Only".to_owned(),
            executables: vec![exe("Game.app", "darwin")],
            aliases: Vec::new(),
            icon_hash: None,
            themes: Vec::new(),
        };
        assert_eq!(details_text(&game), "Executable paths:\n");
    }

    #[test]
    fn details_text_lists_only_win32_executables_in_api_order() {
        let game = Game {
            id: "1".to_owned(),
            name: "Portal 2".to_owned(),
            executables: vec![
                exe("win32/portal2.exe", WIN32),
                exe("Portal2.app", "darwin"),
                exe(">hl2.exe", WIN32),
            ],
            aliases: Vec::new(),
            icon_hash: None,
            themes: Vec::new(),
        };
        assert_eq!(
            details_text(&game),
            "Executable paths:\n - win32/portal2.exe\n - >hl2.exe\n"
        );
    }
}
