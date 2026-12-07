//! Safe mapping of a Discord executable name to a path under the games folder.
//!
//! The C# original joined the API-supplied name onto `bin\games` and relied on a
//! late `StartsWith` check (B7). Here every path segment is validated up front,
//! so an accepted path is inside the games folder by construction. The pick
//! order stays C#'s - the first usable win32 executable wins - except that `>`
//! entries, which name a bare file plus launch arguments, are now understood
//! (B6) and placed in a per-game folder so two games can share a file name.
//! Whatever entry wins, its `arguments` ride along on the command line (R03-F8).

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use crate::model::Game;

/// Characters Win32 refuses in a file name, plus `:` (drive / alternate data
/// stream) and NUL. `\` is included because it is a real separator: allowing it
/// inside a "segment" would let one segment reconstitute a path.
const BAD_CHARS: &[char] = &['<', '>', '"', '\\', '|', '*', '?', '~', ':', '\0'];

/// Device names Win32 resolves before the extension (`CON.txt` is still `CON`).
const RESERVED_NAMES: &[&str] = &["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

/// NT namespace ceiling for one file or directory name, in UTF-16 units.
const MAX_SEGMENT: usize = 255;

/// NT namespace ceiling for a whole path, in UTF-16 units.
const MAX_PATH: usize = 32_767;

/// Folder that holds one subfolder per game for `>` entries.
pub const BY_ID_DIR: &str = "by-id";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PathError {
    #[error("executable name is empty")]
    Empty,
    #[error("executable name contains the illegal character {0:?}")]
    BadChar(char),
    #[error("executable name contains a '.' or '..' path segment")]
    DotSegment,
    #[error("a path segment ends with a dot or space")]
    TrailingDotOrSpace,
    #[error("path segment {0:?} is a reserved Windows device name")]
    Reserved(String),
    #[error("executable path is too long")]
    TooLong,
    #[error("executable name is not a relative path")]
    NotRelative,
    #[error("resolved path would leave the games folder")]
    Escapes,
}

/// A resolved spoof target: the copied file name, where it lives and how the
/// stub must be launched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchTarget {
    pub exe_name: String,
    pub exe_path: PathBuf,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SelectError {
    #[error("no Windows executable found")]
    NoWin32Executable,
    #[error("no valid executable path found")]
    NoValidPath,
}

/// Turn a Discord `executables[].name` into an absolute path under `games_root`.
///
/// Pure: no I/O, nothing created, nothing canonicalized. The caller creates the
/// parent folder and copies the stub afterwards.
///
/// Guarantees: the result is absolute and strictly inside `games_root`, every
/// component is a single `Component::Normal`, and there are no `.`/`..`/empty
/// segments, trailing dots or spaces, control characters, reserved device names
/// or oversized components.
pub fn resolve_spoof_path(games_root: &Path, exe_name: &str) -> Result<PathBuf, PathError> {
    if exe_name.is_empty() {
        return Err(PathError::Empty);
    }

    // A root that cannot be made absolute cannot be proven to contain anything,
    // so the containment error is the honest failure here.
    let root = absolute_lexical(games_root).ok_or(PathError::Escapes)?;

    let mut candidate = root.clone();
    for segment in exe_name.split('/') {
        validate_segment(segment)?;
        candidate.push(segment);
    }

    if !strictly_inside(&candidate, &root) {
        return Err(PathError::Escapes);
    }
    if utf16_len(&candidate) > MAX_PATH {
        return Err(PathError::TooLong);
    }

    Ok(candidate)
}

/// First plain executable in API order that yields a target (B7), so every game
/// the C# app could start resolves to the same file. A plain entry carries its
/// own `arguments` too (R03-F8), so they reach the command line. `>` entries
/// (B6) are only a fallback for games that would otherwise have no valid path.
pub fn select_launch_target(games_root: &Path, game: &Game) -> Result<LaunchTarget, SelectError> {
    if game.win32_executables().next().is_none() {
        return Err(SelectError::NoWin32Executable);
    }

    let plain = game
        .win32_executables()
        .filter(|executable| !executable.name.starts_with('>'))
        .find_map(|executable| {
            let exe_path = resolve_spoof_path(games_root, &executable.name).ok()?;
            Some(LaunchTarget {
                exe_name: executable.name.clone(),
                exe_path,
                args: split_arguments(executable.arguments.as_deref()),
            })
        });
    if let Some(target) = plain {
        return Ok(target);
    }

    game.win32_executables()
        .find_map(|executable| {
            let basename = executable.name.strip_prefix('>')?;
            by_id_target(
                games_root,
                &game.id,
                basename,
                executable.arguments.as_deref(),
            )
        })
        .ok_or(SelectError::NoValidPath)
}

/// `>name` entries: one bare file name, its own folder per game so Garry's Mod,
/// Team Fortress 2 and Half-Life 2 can all keep a `hl2.exe`.
fn by_id_target(
    games_root: &Path,
    game_id: &str,
    basename: &str,
    arguments: Option<&str>,
) -> Option<LaunchTarget> {
    if game_id.is_empty() || !game_id.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return None;
    }
    validate_segment(basename).ok()?;

    let root = absolute_lexical(games_root)?;
    let exe_path = root.join(BY_ID_DIR).join(game_id).join(basename);
    if utf16_len(&exe_path) > MAX_PATH {
        return None;
    }

    let args = split_arguments(arguments);

    Some(LaunchTarget {
        exe_name: basename.to_owned(),
        exe_path,
        args,
    })
}

/// The command line an entry requires, split on whitespace. The dataset holds
/// no quoted arguments (C31), so a plain split reproduces the string exactly.
fn split_arguments(arguments: Option<&str>) -> Vec<String> {
    arguments
        .map(|raw| raw.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

fn validate_segment(segment: &str) -> Result<(), PathError> {
    if segment.is_empty() {
        return Err(PathError::NotRelative);
    }
    if segment == "." || segment == ".." || segment.contains("..") {
        return Err(PathError::DotSegment);
    }

    for ch in segment.chars() {
        if BAD_CHARS.contains(&ch) || ch.is_control() {
            return Err(PathError::BadChar(ch));
        }
    }
    if segment.ends_with('.') || segment.ends_with(' ') {
        return Err(PathError::TrailingDotOrSpace);
    }
    if is_reserved_name(segment) {
        return Err(PathError::Reserved(segment.to_owned()));
    }
    if segment.encode_utf16().count() > MAX_SEGMENT {
        return Err(PathError::TooLong);
    }

    // Exactly one `Normal` component: rejects `C:`, `C:\`, `\\server` and any
    // separator or dot segment the textual checks above missed.
    let mut components = Path::new(segment).components();
    let single =
        matches!(components.next(), Some(Component::Normal(_))) && components.next().is_none();
    if !single {
        return Err(PathError::NotRelative);
    }

    Ok(())
}

/// True for `CON`, `nul`, `COM1`, `LPT9`, `CON.txt`, `nul.tar.gz`, ...
/// Win32 resolves these before the extension and before trailing dots/spaces.
fn is_reserved_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or(segment);
    let stem = stem.trim_end_matches([' ', '.']).to_ascii_uppercase();

    if RESERVED_NAMES.contains(&stem.as_str()) {
        return true;
    }
    let bytes = stem.as_bytes();
    bytes.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && bytes[3].is_ascii_digit()
        && bytes[3] != b'0'
}

/// `std::path::absolute` plus a lexical cleanup: `..` is applied by popping,
/// never by touching the file system. `fs::canonicalize` is the wrong tool here
/// - it requires the target to exist, follows junctions out of the sandbox, and
///   returns a `\\?\` path whose prefix no longer compares equal to a plain one.
fn absolute_lexical(path: &Path) -> Option<PathBuf> {
    let absolute = std::path::absolute(path).ok()?;
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

/// Case-insensitive `candidate.starts_with(root)` that also demands the
/// candidate be strictly deeper. C# compares against `root + separator`, so an
/// equal path fails there too.
fn strictly_inside(candidate: &Path, root: &Path) -> bool {
    let mut rest = candidate.components();
    for expected in root.components() {
        match rest.next() {
            Some(actual) if ascii_eq_ignore_case(actual.as_os_str(), expected.as_os_str()) => {}
            _ => return false,
        }
    }
    rest.next().is_some()
}

/// `OrdinalIgnoreCase` for ASCII only; everything else compares byte-exact, so
/// this cannot turn `straße` into `STRASSE`.
fn ascii_eq_ignore_case(left: &OsStr, right: &OsStr) -> bool {
    left.to_string_lossy()
        .eq_ignore_ascii_case(&right.to_string_lossy())
}

#[cfg(windows)]
fn utf16_len(path: &Path) -> usize {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().count()
}

#[cfg(not(windows))]
fn utf16_len(path: &Path) -> usize {
    path.to_string_lossy().encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Executable;

    const ROOT: &str = r"C:\Program Files\Discord Game Forger\bin\games";

    fn root() -> PathBuf {
        PathBuf::from(ROOT)
    }

    fn resolved(exe_name: &str) -> Result<PathBuf, PathError> {
        resolve_spoof_path(&root(), exe_name)
    }

    fn game(id: &str, names: &[(&str, Option<&str>)]) -> Game {
        Game {
            id: id.to_owned(),
            name: "game".to_owned(),
            aliases: Vec::new(),
            icon_hash: None,
            themes: Vec::new(),
            executables: names
                .iter()
                .map(|(name, arguments)| Executable {
                    name: (*name).to_owned(),
                    os: crate::model::WIN32.to_owned(),
                    is_launcher: false,
                    arguments: arguments.map(str::to_owned),
                })
                .collect(),
        }
    }

    // ---- accepted shapes ---------------------------------------------------

    #[test]
    fn resolves_plain_and_nested_names() {
        assert_eq!(resolved("game.exe").unwrap(), root().join("game.exe"));
        assert_eq!(
            resolved("a/b/c/d/e/f.exe").unwrap(),
            root()
                .join("a")
                .join("b")
                .join("c")
                .join("d")
                .join("e")
                .join("f.exe")
        );
        assert_eq!(
            resolved("MyDir/MyGame.EXE").unwrap(),
            root().join("MyDir").join("MyGame.EXE")
        );
    }

    #[test]
    fn resolves_real_dataset_names() {
        for name in [
            "don't starve together/bin/dontstarve.exe",
            "command & conquer generals - zero hour/game.dat",
            "x/[y]{z}#$&+,;@!.exe",
            "蒼の彼方のフォーリズム.exe",
            "流亡黯道/pathofexilesteam.exe",
            "tom clancy’s rainbow six extraction/r6-extraction.exe",
            "pso2_bin/gameguard.des",
            "frontier/client.jar",
            "aion.bin",
            "bin/rakion",
        ] {
            assert!(resolved(name).is_ok(), "{name:?} must resolve");
        }
    }

    #[test]
    fn resolves_around_root_spelling() {
        assert_eq!(
            resolve_spoof_path(&PathBuf::from(format!("{ROOT}\\")), "g.exe").unwrap(),
            root().join("g.exe")
        );
        assert_eq!(
            resolve_spoof_path(&PathBuf::from(r"C:\Games\..\Games\bin\games"), "g.exe").unwrap(),
            PathBuf::from(r"C:\Games\bin\games\g.exe")
        );
    }

    #[test]
    fn allows_reserved_name_lookalikes() {
        for name in [
            "CONS",
            "COM0",
            "COM10",
            "LPT0",
            "nul_",
            "myCON",
            "auxiliary.exe",
        ] {
            assert!(resolved(&format!("dir/{name}")).is_ok(), "{name}");
        }
    }

    #[test]
    fn allows_255_unit_segment() {
        assert!(resolved(&format!("dir/{}", "a".repeat(255))).is_ok());
        assert_eq!(
            resolved(&format!("dir/{}", "a".repeat(256))),
            Err(PathError::TooLong)
        );
    }

    // ---- rejected shapes ---------------------------------------------------

    #[test]
    fn rejects_traversal_and_empty_segments() {
        assert_eq!(resolved(""), Err(PathError::Empty));
        assert_eq!(resolved("../evil.exe"), Err(PathError::DotSegment));
        assert_eq!(resolved("a/../../evil.exe"), Err(PathError::DotSegment));
        assert_eq!(resolved("a/./evil.exe"), Err(PathError::DotSegment));
        assert_eq!(resolved("a//b.exe"), Err(PathError::NotRelative));
        assert_eq!(resolved("/evil.exe"), Err(PathError::NotRelative));
        assert_eq!(
            resolved("//server/share/e.exe"),
            Err(PathError::NotRelative)
        );
        assert_eq!(resolved("a/b/"), Err(PathError::NotRelative));
    }

    #[test]
    fn rejects_dotdot_inside_a_name() {
        assert_eq!(
            resolved("missedmessageswindows/missed messages..exe"),
            Err(PathError::DotSegment)
        );
        assert_eq!(
            resolved("oh...sir! the insult simulator/ohsir.exe"),
            Err(PathError::DotSegment)
        );
    }

    #[test]
    fn rejects_csharp_disallowed_characters() {
        for ch in ['<', '>', '"', '|', '*', '?', '~'] {
            assert_eq!(
                resolved(&format!("dir/game{ch}.exe")),
                Err(PathError::BadChar(ch)),
                "{ch:?}"
            );
        }
        assert_eq!(resolved(">hl2.exe"), Err(PathError::BadChar('>')));
        assert_eq!(
            resolved("selene ~apoptosis~/selene.exe"),
            Err(PathError::BadChar('~'))
        );
        assert_eq!(resolved(r"dir\game.exe"), Err(PathError::BadChar('\\')));
    }

    #[test]
    fn rejects_prefixes_streams_and_control_characters() {
        assert_eq!(resolved("C:/evil.exe"), Err(PathError::BadChar(':')));
        assert_eq!(resolved("C:evil.exe"), Err(PathError::BadChar(':')));
        assert_eq!(resolved(r"C:\evil.exe"), Err(PathError::BadChar(':')));
        assert_eq!(resolved("dir/game.exe:evil"), Err(PathError::BadChar(':')));
        assert_eq!(resolved("g\u{0}.exe"), Err(PathError::BadChar('\u{0}')));
        assert_eq!(
            resolved("dir/ga\u{1}me.exe"),
            Err(PathError::BadChar('\u{1}'))
        );
        assert_eq!(resolved("dir/ga\tme.exe"), Err(PathError::BadChar('\t')));
    }

    #[test]
    fn rejects_win32_name_mangling() {
        assert_eq!(resolved("dir./g.exe"), Err(PathError::TrailingDotOrSpace));
        assert_eq!(resolved("dir /g.exe"), Err(PathError::TrailingDotOrSpace));
        assert_eq!(resolved("dir/g.exe."), Err(PathError::TrailingDotOrSpace));

        for name in [
            "CON", "con", "CON.txt", "nul.exe", "AUX", "prn", "COM1", "com9.exe",
        ] {
            assert_eq!(
                resolved(&format!("dir/{name}")),
                Err(PathError::Reserved(name.to_owned())),
                "{name}"
            );
        }
        for name in ["LPT1", "lpt9.tar.gz", "CONIN$", "conout$"] {
            assert!(matches!(
                resolved(&format!("dir/{name}")),
                Err(PathError::Reserved(_))
            ));
        }
    }

    // ---- containment -------------------------------------------------------

    #[test]
    fn containment_is_component_wise_and_strict() {
        let games = Path::new(r"C:\Games\bin\games");
        assert!(!strictly_inside(
            Path::new(r"C:\Games\bin\games2\x.exe"),
            games
        ));
        assert!(strictly_inside(
            Path::new(r"c:\GAMES\BIN\GAMES\x.exe"),
            games
        ));
        assert!(!strictly_inside(Path::new(r"C:\Games\bin\games"), games));
        assert!(!ascii_eq_ignore_case(
            OsStr::new("straße"),
            OsStr::new("STRASSE")
        ));
    }

    // ---- selection ---------------------------------------------------------

    #[test]
    fn selection_skips_invalid_names_in_api_order() {
        let selected = select_launch_target(
            &root(),
            &game("1", &[("bad~name/x.exe", None), ("good/y.exe", None)]),
        )
        .unwrap();
        assert_eq!(selected.exe_name, "good/y.exe");
        assert_eq!(selected.exe_path, root().join("good").join("y.exe"));
        assert!(selected.args.is_empty());
    }

    #[test]
    fn selection_passes_arguments_of_plain_executables() {
        // Team Fortress 2: the plain entry, not the `>` one, is chosen and its
        // arguments must survive (R03-F8).
        let selected = select_launch_target(
            &root(),
            &game(
                "356888577310851072",
                &[
                    (">hl2.exe", Some("-game tf")),
                    ("hl2tf.exe", Some("-game tf")),
                ],
            ),
        )
        .unwrap();
        assert_eq!(selected.exe_name, "hl2tf.exe");
        assert_eq!(selected.exe_path, root().join("hl2tf.exe"));
        assert_eq!(selected.args, ["-game", "tf"]);

        // An entry with only whitespace for arguments still launches bare.
        let bare = select_launch_target(
            &root(),
            &game("1", &[("other.exe", Some("   ")), ("game.exe", None)]),
        )
        .unwrap();
        assert_eq!(bare.exe_name, "other.exe");
        assert!(bare.args.is_empty());
    }

    #[test]
    fn selection_uses_by_id_folder_for_file_name_entries() {
        let selected = select_launch_target(
            &root(),
            &game("356888577310851072", &[(">hl2.exe", Some("-game tf"))]),
        )
        .unwrap();
        assert_eq!(selected.exe_name, "hl2.exe");
        assert_eq!(
            selected.exe_path,
            root()
                .join(BY_ID_DIR)
                .join("356888577310851072")
                .join("hl2.exe")
        );
        assert_eq!(selected.args, ["-game", "tf"]);
    }

    #[test]
    fn selection_keeps_games_with_the_same_file_name_apart() {
        let tf2 =
            select_launch_target(&root(), &game("1", &[(">hl2.exe", Some("-game tf"))])).unwrap();
        let hl2 =
            select_launch_target(&root(), &game("2", &[(">hl2.exe", Some("-game hl2"))])).unwrap();
        assert_ne!(tf2.exe_path, hl2.exe_path);
    }

    #[test]
    fn selection_rejects_bad_by_id_without_panicking() {
        for id in ["", "fixture-simple", "a/b", "a\\b", "a b"] {
            assert_eq!(
                select_launch_target(&root(), &game(id, &[(">hl2.exe", None)])),
                Err(SelectError::NoValidPath),
                "{id:?}"
            );
        }
        assert_eq!(
            select_launch_target(&root(), &game("1", &[(">a/b.exe", None)])),
            Err(SelectError::NoValidPath)
        );
    }

    #[test]
    fn selection_reports_missing_win32_executables() {
        let mut darwin = game("1", &[("Game.app", None)]);
        darwin.executables[0].os = "darwin".to_owned();
        assert_eq!(
            select_launch_target(&root(), &darwin),
            Err(SelectError::NoWin32Executable)
        );
        assert_eq!(
            select_launch_target(&root(), &game("1", &[])),
            Err(SelectError::NoWin32Executable)
        );
    }

    // ---- properties --------------------------------------------------------

    proptest::proptest! {
        #[test]
        fn any_accepted_path_is_strictly_inside_root(name in proptest::prelude::any::<String>()) {
            let root = PathBuf::from(ROOT);
            if let Ok(path) = resolve_spoof_path(&root, &name) {
                proptest::prop_assert!(path.is_absolute());
                proptest::prop_assert!(path.starts_with(&root));
                proptest::prop_assert_ne!(path.as_path(), root.as_path());
                proptest::prop_assert_eq!(
                    resolve_spoof_path(&root, &name),
                    Ok(path),
                    "resolution is pure and repeatable"
                );
            }
        }

        #[test]
        fn safe_segment_lists_always_resolve(
            segments in proptest::collection::vec("[A-Za-z0-9][A-Za-z0-9_-]{0,23}", 1..6),
        ) {
            // The generator can spell a device name (`coN`); those are rejected on purpose.
            proptest::prop_assume!(!segments.iter().any(|s| {
                let s = s.to_ascii_lowercase();
                matches!(s.as_str(), "con" | "prn" | "aux" | "nul")
                    || ((s.starts_with("com") || s.starts_with("lpt"))
                        && s.len() == 4
                        && matches!(s.as_bytes()[3], b'1'..=b'9'))
            }));
            let name = segments.join("/");
            let path = resolve_spoof_path(&root(), &name).expect("safe segments must resolve");
            proptest::prop_assert!(path.starts_with(root()));
            proptest::prop_assert_eq!(path.components().count(), root().components().count() + segments.len());
        }
    }
}
