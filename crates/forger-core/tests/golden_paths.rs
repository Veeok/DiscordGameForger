//! Golden parity for `spoof_path`: every path the C# oracle accepted must map to
//! the same file, and every game it rejected must be reported, not guessed.
//!
//! The goldens were produced by running the verbatim C# `startButton_Click`
//! logic on `tests/fixtures/detectable_sample.json` with
//! `gamePath = C:\DGF\app\bin\games`. Every game C# could start must resolve to
//! exactly the same file, and the chosen entry's `arguments` (split on
//! whitespace, empty when absent) must reach the command line (R03-F8). The one
//! intended difference is B6: a game C# rejected may now launch a `>` entry
//! (`>hl2.exe`) from `bin\games\by-id\<game id>\` with its arguments.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use forger_core::model::{Executable, Game, WIN32};
use forger_core::spoof_path::{BY_ID_DIR, LaunchTarget, SelectError, select_launch_target};

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenGames {
    game_path: String,
    games: Vec<GoldenGame>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenGame {
    id: String,
    name: String,
    win32_exes: Vec<String>,
    start_status: String,
    selected_exe: Option<String>,
    full_exe_path: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenFixtures {
    game_path: String,
    fixtures: Vec<GoldenFixture>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenFixture {
    id: String,
    name: String,
    exes: Vec<String>,
    selected_exe: Option<String>,
    full_exe_path: Option<String>,
    status: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// Same file the C# code would have launched.
    ExactPath,
    /// A `>` entry: C# skipped the name, we launch it from the per-game folder.
    ById,
    /// C# showed the "No valid game paths" dialog.
    NoValidPath,
    /// C# showed "no Windows executable found".
    NoWin32,
}

#[derive(Default)]
struct Counts {
    exact_path: usize,
    by_id: usize,
    no_valid_path: usize,
    no_win32: usize,
}

impl Counts {
    fn record(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::ExactPath => self.exact_path += 1,
            Outcome::ById => self.by_id += 1,
            Outcome::NoValidPath => self.no_valid_path += 1,
            Outcome::NoWin32 => self.no_win32 += 1,
        }
    }

    fn total(&self) -> usize {
        self.exact_path + self.by_id + self.no_valid_path + self.no_win32
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn read_json<T: DeserializeOwned>(path: &Path) -> T {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    serde_json::from_slice(&bytes)
        .unwrap_or_else(|e| panic!("cannot parse {}: {e}", path.display()))
}

fn by_game_id(games: &[Game]) -> HashMap<&str, &Game> {
    games.iter().map(|game| (game.id.as_str(), game)).collect()
}

/// Compare one golden row against our selection. `Err` carries a readable
/// mismatch so the full-dataset run can report all of them at once.
fn classify(root: &Path, game: &Game, expected: &GoldenGame) -> Result<Outcome, String> {
    let outcome = select_launch_target(root, game);
    let name = &expected.name;

    match expected.start_status.as_str() {
        "ok" => match outcome {
            Ok(target) => {
                let full = expected
                    .full_exe_path
                    .as_deref()
                    .ok_or_else(|| format!("{name}: C# reported success without a full path"))?;
                if target.exe_path != Path::new(full) {
                    return Err(format!(
                        "{name}: {} instead of {full}",
                        target.exe_path.display()
                    ));
                }
                if Some(target.exe_name.as_str()) != expected.selected_exe.as_deref() {
                    return Err(format!(
                        "{name}: selected {:?} instead of {:?}",
                        target.exe_name, expected.selected_exe
                    ));
                }
                let expected_args = chosen_arguments(game, &target.exe_name, name)?;
                if target.args != expected_args {
                    return Err(format!(
                        "{name}: arguments are {:?} instead of {expected_args:?}",
                        target.args
                    ));
                }
                Ok(Outcome::ExactPath)
            }
            Err(error) => Err(format!("{name}: C# launched it, we returned {error}")),
        },
        "reject:no-valid-executable-path" => match outcome {
            Err(SelectError::NoValidPath) => Ok(Outcome::NoValidPath),
            Ok(target) => check_by_id(root, game, &target).map(|()| Outcome::ById),
            Err(error) => Err(format!(
                "{name}: C# reported no valid path, we returned {error}"
            )),
        },
        "reject:no-windows-executable" => match outcome {
            Err(SelectError::NoWin32Executable) => Ok(Outcome::NoWin32),
            other => Err(format!(
                "{name}: C# reported no win32 executable, we returned {other:?}"
            )),
        },
        other => Err(format!("{name}: unknown golden status {other:?}")),
    }
}

/// The command line of the entry C# chose. Golden rows record paths only, so
/// the snapshot entry itself is the source of truth for `arguments` (R03-F8):
/// plain and `>` entries both carry them.
fn chosen_arguments(game: &Game, exe_name: &str, name: &str) -> Result<Vec<String>, String> {
    game.win32_executables()
        .find(|entry| entry.name == exe_name)
        .map(|entry| split_arguments(entry.arguments.as_deref()))
        .ok_or_else(|| format!("{name}: no win32 entry named {exe_name}"))
}

/// `arguments` split exactly the way `select_launch_target` does.
fn split_arguments(arguments: Option<&str>) -> Vec<String> {
    arguments
        .map(|raw| raw.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// A `>` fallback must live in `by-id\<id>\<basename>` and carry the entry's arguments.
fn check_by_id(root: &Path, game: &Game, target: &LaunchTarget) -> Result<(), String> {
    let name = &game.name;
    let entry = game
        .win32_executables()
        .find(|entry| entry.name.strip_prefix('>') == Some(target.exe_name.as_str()))
        .ok_or_else(|| {
            format!(
                "{name}: C# rejected it, we resolved to {}",
                target.exe_path.display()
            )
        })?;
    let expected_path = root.join(BY_ID_DIR).join(&game.id).join(&target.exe_name);
    if target.exe_path != expected_path {
        return Err(format!(
            "{name}: '>' path is {} instead of {}",
            target.exe_path.display(),
            expected_path.display()
        ));
    }
    let expected_args = split_arguments(entry.arguments.as_deref());
    if target.args != expected_args {
        return Err(format!(
            "{name}: arguments are {:?} instead of {expected_args:?}",
            target.args
        ));
    }
    Ok(())
}

/// Games C# rejected that have a `>` entry: the only rows allowed to launch one.
fn expected_by_id(games: &[GoldenGame]) -> usize {
    games
        .iter()
        .filter(|game| {
            game.start_status == "reject:no-valid-executable-path"
                && game.win32_exes.iter().any(|name| name.starts_with('>'))
                && game.id.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
        .count()
}

#[test]
fn sample_golden_executables_match_the_snapshot() {
    let golden: GoldenGames = read_json(&fixture("golden/golden_games.json"));
    let snapshot: Vec<Game> = read_json(&fixture("detectable_sample.json"));
    let games = by_game_id(&snapshot);
    assert_eq!(golden.games.len(), 209);

    for expected in &golden.games {
        let game = games
            .get(expected.id.as_str())
            .unwrap_or_else(|| panic!("{} is missing from the snapshot", expected.name));
        let names: Vec<String> = game
            .win32_executables()
            .map(|entry| entry.name.clone())
            .collect();
        assert_eq!(names, expected.win32_exes, "{}", expected.name);
    }
}

#[test]
fn sample_golden_games_resolve_like_csharp() {
    let golden: GoldenGames = read_json(&fixture("golden/golden_games.json"));
    let snapshot: Vec<Game> = read_json(&fixture("detectable_sample.json"));
    let games = by_game_id(&snapshot);
    let root = PathBuf::from(&golden.game_path);

    let mut counts = Counts::default();
    for expected in &golden.games {
        let game = games
            .get(expected.id.as_str())
            .unwrap_or_else(|| panic!("{} is missing from the snapshot", expected.name));
        let outcome = classify(&root, game, expected).unwrap_or_else(|message| panic!("{message}"));
        counts.record(outcome);
    }

    let ok_games = golden
        .games
        .iter()
        .filter(|game| game.start_status == "ok")
        .count();
    let rejected = golden
        .games
        .iter()
        .filter(|game| game.start_status == "reject:no-valid-executable-path")
        .count();
    let no_win32 = golden
        .games
        .iter()
        .filter(|game| game.start_status == "reject:no-windows-executable")
        .count();

    let by_id = expected_by_id(&golden.games);
    assert_eq!(counts.total(), golden.games.len());
    assert_eq!(counts.exact_path, ok_games);
    assert_eq!(counts.by_id, by_id);
    assert_eq!(counts.no_valid_path + counts.by_id, rejected);
    assert_eq!(counts.no_win32, no_win32);
}

/// Garry's Mod, Half-Life 2 and Team Fortress 2 list `>hl2.exe` first; they must
/// still launch the plain executable C# chose, not the `>` entry.
#[test]
fn arrow_entries_do_not_displace_csharp_choices() {
    let golden: GoldenGames = read_json(&fixture("golden/golden_games.json"));
    let arrow_first: Vec<&GoldenGame> = golden
        .games
        .iter()
        .filter(|game| {
            game.start_status == "ok"
                && game
                    .win32_exes
                    .first()
                    .is_some_and(|name| name.starts_with('>'))
        })
        .collect();
    assert_eq!(arrow_first.len(), 3);
    for game in arrow_first {
        assert!(
            game.selected_exe
                .as_deref()
                .is_some_and(|exe| !exe.starts_with('>')),
            "{}",
            game.name
        );
    }
}

#[test]
fn arrow_entry_is_the_fallback_when_nothing_else_is_valid() {
    let game = Game {
        id: "356888577310851072".into(),
        name: "Team Fortress 2".into(),
        aliases: Vec::new(),
        icon_hash: None,
        themes: Vec::new(),
        executables: vec![
            Executable {
                name: "tf?.exe".into(),
                os: WIN32.into(),
                is_launcher: false,
                arguments: None,
            },
            Executable {
                name: ">hl2.exe".into(),
                os: WIN32.into(),
                is_launcher: false,
                arguments: Some("-game tf".into()),
            },
        ],
    };
    let root = PathBuf::from(r"C:\DGF\app\bin\games");
    let target = select_launch_target(&root, &game).unwrap();
    check_by_id(&root, &game, &target).unwrap();
    assert_eq!(target.args, ["-game", "tf"]);
}

/// R03-F8: a plain entry's `arguments` reach the command line, and the golden
/// harness compares them against the chosen entry instead of demanding none.
#[test]
fn plain_executable_carries_the_entry_arguments() {
    let game = Game {
        id: "356888577310851072".into(),
        name: "Team Fortress 2".into(),
        aliases: Vec::new(),
        icon_hash: None,
        themes: Vec::new(),
        executables: vec![
            Executable {
                name: ">hl2.exe".into(),
                os: WIN32.into(),
                is_launcher: false,
                arguments: Some("-game tf".into()),
            },
            Executable {
                name: "hl2tf.exe".into(),
                os: WIN32.into(),
                is_launcher: false,
                arguments: Some("-game tf".into()),
            },
        ],
    };
    let expected = GoldenGame {
        id: game.id.clone(),
        name: game.name.clone(),
        win32_exes: vec![">hl2.exe".into(), "hl2tf.exe".into()],
        start_status: "ok".into(),
        selected_exe: Some("hl2tf.exe".into()),
        full_exe_path: Some(r"C:\DGF\app\bin\games\hl2tf.exe".into()),
    };
    let root = PathBuf::from(r"C:\DGF\app\bin\games");
    assert_eq!(classify(&root, &game, &expected), Ok(Outcome::ExactPath));

    // The harness reads the command line off the chosen entry, split the way the
    // launcher splits it, and reports an entry it cannot find instead of
    // guessing. (A launcher that drops the arguments fails the sample and full
    // golden runs, where TF2/HL2/L4D2 carry theirs.)
    assert_eq!(
        chosen_arguments(&game, "hl2tf.exe", "Team Fortress 2").unwrap(),
        ["-game", "tf"]
    );
    let error = chosen_arguments(&game, "missing.exe", "Team Fortress 2").unwrap_err();
    assert!(error.contains("no win32 entry"), "{error}");
}

#[test]
fn sample_golden_fixtures_resolve_like_csharp() {
    let golden: GoldenFixtures = read_json(&fixture("golden/golden_fixtures.json"));
    let root = PathBuf::from(&golden.game_path);
    assert_eq!(golden.fixtures.len(), 24);

    for expected in &golden.fixtures {
        let game = fixture_game(expected);
        let outcome = select_launch_target(&root, &game);
        let id = &expected.id;

        match expected.status.as_str() {
            "ok" => {
                // The stricter validator (B7) refuses a trailing separator; C#
                // copied the stub to an extensionless path and then failed to
                // start it, so rejecting it earlier is the intended change.
                if id == "fixture-trailing-slash" {
                    assert_eq!(outcome, Err(SelectError::NoValidPath), "{id}");
                    continue;
                }
                let target = outcome.unwrap_or_else(|e| panic!("{id}: {e}"));
                assert_eq!(
                    Some(target.exe_name.as_str()),
                    expected.selected_exe.as_deref(),
                    "{id}"
                );
                let full = expected
                    .full_exe_path
                    .as_deref()
                    .unwrap_or_else(|| panic!("{id}: no full path"));
                assert_eq!(target.exe_path, PathBuf::from(full), "{id}");
                assert!(target.args.is_empty(), "{id}");
            }
            "reject:blocked-unsafe-path" | "reject:no-valid-executable-path" => {
                assert_eq!(outcome, Err(SelectError::NoValidPath), "{id}");
            }
            "reject:no-windows-executable" => {
                assert_eq!(outcome, Err(SelectError::NoWin32Executable), "{id}");
            }
            other => panic!("{id}: unknown fixture status {other:?}"),
        }
    }
}

fn fixture_game(expected: &GoldenFixture) -> Game {
    // The only fixture without a win32 executable is the darwin-only one; the
    // fixture format records the OS in its id, not in the exe list.
    let os = if expected.id == "fixture-darwin-only" {
        "darwin"
    } else {
        WIN32
    };
    Game {
        id: expected.id.clone(),
        name: expected.name.clone(),
        aliases: Vec::new(),
        icon_hash: None,
        themes: Vec::new(),
        executables: expected
            .exes
            .iter()
            .map(|name| Executable {
                name: name.clone(),
                os: os.to_owned(),
                is_launcher: false,
                arguments: None,
            })
            .collect(),
    }
}

#[test]
#[ignore = "full dataset: set DGF_FULL_SNAPSHOT and DGF_FULL_GOLDEN_DIR"]
fn full_dataset_matches_golden_paths() {
    let snapshot_path = env::var_os("DGF_FULL_SNAPSHOT").expect("DGF_FULL_SNAPSHOT is not set");
    let golden_dir = env::var_os("DGF_FULL_GOLDEN_DIR").expect("DGF_FULL_GOLDEN_DIR is not set");

    let snapshot: Vec<Game> = read_json(Path::new(&snapshot_path));
    let golden: GoldenGames = read_json(&Path::new(&golden_dir).join("golden_games.json"));
    let games = by_game_id(&snapshot);
    let root = PathBuf::from(&golden.game_path);

    let mut counts = Counts::default();
    let mut failures: Vec<String> = Vec::new();
    for expected in &golden.games {
        let Some(game) = games.get(expected.id.as_str()) else {
            failures.push(format!("{} is missing from the snapshot", expected.name));
            continue;
        };
        match classify(&root, game, expected) {
            Ok(outcome) => counts.record(outcome),
            Err(message) => failures.push(message),
        }
    }

    let ok_games = golden
        .games
        .iter()
        .filter(|game| game.start_status == "ok")
        .count();
    let rejected = golden
        .games
        .iter()
        .filter(|game| game.start_status == "reject:no-valid-executable-path")
        .count();
    let no_win32 = golden
        .games
        .iter()
        .filter(|game| game.start_status == "reject:no-windows-executable")
        .count();
    let by_id = expected_by_id(&golden.games);

    println!(
        "full dataset: {} games, {} matched the C# path, {} selected a '>' entry, {} no valid path, {} no win32 executable",
        counts.total(),
        counts.exact_path,
        counts.by_id,
        counts.no_valid_path,
        counts.no_win32
    );

    assert!(
        failures.is_empty(),
        "{} of {} games differ from the golden oracle:\n{}",
        failures.len(),
        golden.games.len(),
        failures
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert_eq!(counts.total(), golden.games.len());
    assert_eq!(counts.exact_path, ok_games);
    assert_eq!(counts.by_id, by_id);
    assert_eq!(counts.no_valid_path + counts.by_id, rejected);
    assert_eq!(counts.no_win32, no_win32);
}
