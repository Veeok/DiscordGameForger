//! Wire model of Discord's `GET /applications/detectable` response.
//!
//! Only the fields the app uses are deserialized; unknown fields are ignored so
//! additions to the API do not break parsing.

use serde::{Deserialize, Deserializer};

/// The `os` value of Windows executables.
pub const WIN32: &str = "win32";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Executable {
    /// Path suffix Discord matches against, e.g. `"sea of stars/seaofstars.exe"`.
    /// A leading `>` means "match the file name only, plus [`Executable::arguments`]".
    pub name: String,
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub is_launcher: bool,
    /// Command-line substring Discord requires for `>` entries.
    #[serde(default)]
    pub arguments: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Game {
    pub id: String,
    pub name: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    pub executables: Vec<Executable>,
    /// Alternative names Discord users search for ("fnaf", "GTA V", …).
    #[serde(default, deserialize_with = "null_as_empty")]
    pub aliases: Vec<String>,
    #[serde(default, alias = "icon")]
    pub icon_hash: Option<String>,
    /// Discord's genres for the game ("Action", "Fantasy", …). The API sends
    /// `null` for games without any, so the field is defaulted like `aliases`.
    #[serde(default, deserialize_with = "null_as_empty")]
    pub themes: Vec<String>,
}

impl Game {
    /// Windows executables in API order.
    pub fn win32_executables(&self) -> impl Iterator<Item = &Executable> + '_ {
        self.executables.iter().filter(|e| e.os == WIN32)
    }
}

/// `serde(default)` only covers a missing field; the API also sends `null`.
fn null_as_empty<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_hash_accepts_both_discord_spellings_and_missing_values() {
        for key in ["icon_hash", "icon"] {
            let game: Game =
                serde_json::from_str(&format!(r#"{{"id":"1","name":"g","{key}":"abc123"}}"#))
                    .unwrap();
            assert_eq!(game.icon_hash.as_deref(), Some("abc123"));
        }
        let game: Game = serde_json::from_str(r#"{"id":"1","name":"g","icon_hash":null}"#).unwrap();
        assert_eq!(game.icon_hash, None);
    }

    #[test]
    fn null_and_missing_executables_are_empty() {
        let games: Vec<Game> = serde_json::from_str(
            r#"[{"id":"1","name":"a","executables":null},{"id":"2","name":"b","extra":1}]"#,
        )
        .unwrap();
        assert!(games.iter().all(|g| g.executables.is_empty()));
    }

    #[test]
    fn aliases_default_to_empty_and_parse_when_present() {
        let games: Vec<Game> = serde_json::from_str(
            r#"[{"id":"1","name":"a"},{"id":"2","name":"b","aliases":null},
                {"id":"3","name":"c","aliases":["Cee","see"]}]"#,
        )
        .unwrap();
        assert!(games[0].aliases.is_empty());
        assert!(games[1].aliases.is_empty());
        assert_eq!(games[2].aliases, ["Cee", "see"]);
    }

    #[test]
    fn themes_parse_and_null_is_empty() {
        let games: Vec<Game> = serde_json::from_str(
            r#"[{"id":"1","name":"a","themes":["Action","Fantasy"]},
                {"id":"2","name":"b","themes":null},
                {"id":"3","name":"c"}]"#,
        )
        .unwrap();
        assert_eq!(games[0].themes, ["Action", "Fantasy"]);
        assert!(games[1].themes.is_empty(), "null themes are empty");
        assert!(games[2].themes.is_empty(), "missing themes are empty");
    }

    #[test]
    fn win32_filter_keeps_api_order() {
        let game: Game = serde_json::from_str(
            r#"{"id":"1","name":"g","executables":[
                {"name":"b.exe","os":"win32"},{"name":"mac","os":"darwin"},
                {"name":">hl2.exe","os":"win32","arguments":"-game tf","is_launcher":false}]}"#,
        )
        .unwrap();
        let names: Vec<_> = game.win32_executables().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["b.exe", ">hl2.exe"]);
        assert_eq!(game.executables[2].arguments.as_deref(), Some("-game tf"));
    }
}
