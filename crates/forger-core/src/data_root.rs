//! Resolution of the writable data root (exe folder or %LOCALAPPDATA%).
//!
//! B9: the app may sit in a read-only folder (Program Files, a zip mount), so
//! the folder beside the exe is only used when it is demonstrably writable. The
//! probe write makes that decision from a real write instead of an ACL guess,
//! and everything the app owns lives below the chosen root.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::config::DATA_DIR_NAME;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDirs {
    pub root: PathBuf,
    pub bin: PathBuf,
    pub games: PathBuf,
    pub logs: PathBuf,
}

impl DataDirs {
    fn from_root(root: PathBuf) -> DataDirs {
        let bin = root.join("bin");
        let games = bin.join("games");
        let logs = root.join("logs");
        DataDirs {
            root,
            bin,
            games,
            logs,
        }
    }
}

#[derive(Debug)]
pub struct Resolved {
    pub dirs: DataDirs,
    /// Folders this call created, outermost first. Empty when the layout existed.
    pub created: Vec<PathBuf>,
    /// True when the folder beside the exe was unusable and `%LOCALAPPDATA%` won.
    pub fell_back: bool,
}

/// Use `exe_dir` as the data root, falling back to `local_app_data\DATA_DIR_NAME`
/// when it cannot be created or written to.
pub fn resolve(exe_dir: &Path, local_app_data: Option<&Path>) -> io::Result<Resolved> {
    match prepare(exe_dir) {
        Ok((dirs, created)) => Ok(Resolved {
            dirs,
            created,
            fell_back: false,
        }),
        Err(primary) => {
            let Some(local_app_data) = local_app_data else {
                return Err(primary);
            };
            let fallback_root = local_app_data.join(DATA_DIR_NAME);
            log::warn!(
                "Cannot write to {}: {primary}. Using {} instead.",
                exe_dir.display(),
                fallback_root.display()
            );
            let (dirs, created) = prepare(&fallback_root)?;
            Ok(Resolved {
                dirs,
                created,
                fell_back: true,
            })
        }
    }
}

/// `resolve` against the running executable's folder and the real environment.
pub fn resolve_default() -> io::Result<Resolved> {
    let exe = std::env::current_exe()?;
    let exe_dir = exe.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "the program path has no parent folder",
        )
    })?;
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    resolve(exe_dir, local_app_data.as_deref())
}

fn prepare(root: &Path) -> io::Result<(DataDirs, Vec<PathBuf>)> {
    let dirs = DataDirs::from_root(root.to_path_buf());
    let mut created = Vec::new();

    ensure_root(&dirs.root, &mut created)?;
    ensure_dir(&dirs.bin, &mut created)?;
    ensure_dir(&dirs.games, &mut created)?;
    ensure_dir(&dirs.logs, &mut created)?;
    probe_write(&dirs.bin)?;

    Ok((dirs, created))
}

/// The root may sit under a folder that does not exist yet (`%LOCALAPPDATA%` of
/// a fresh profile), so its parents are created too.
fn ensure_root(dir: &Path, created: &mut Vec<PathBuf>) -> io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    created.push(dir.to_path_buf());
    Ok(())
}

fn ensure_dir(dir: &Path, created: &mut Vec<PathBuf>) -> io::Result<()> {
    if dir.is_dir() {
        return Ok(());
    }
    match fs::create_dir(dir) {
        Ok(()) => {
            created.push(dir.to_path_buf());
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && dir.is_dir() => Ok(()),
        Err(error) => Err(error),
    }
}

/// A write that cannot be faked by an ACL bit: if the folder accepts a file and
/// lets us delete it again, the log file and the stub will work there too.
fn probe_write(dir: &Path) -> io::Result<()> {
    let probe = dir.join(format!(".write-probe-{}.tmp", std::process::id()));
    fs::write(&probe, b"probe")?;
    fs::remove_file(probe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn creates_the_layout_beside_the_exe() {
        let temp = tempdir().unwrap();
        let exe_dir = temp.path().join("app");

        let resolved = resolve(&exe_dir, None).unwrap();

        assert!(!resolved.fell_back);
        assert_eq!(resolved.dirs.root, exe_dir);
        assert_eq!(resolved.dirs.bin, exe_dir.join("bin"));
        assert_eq!(resolved.dirs.games, exe_dir.join("bin").join("games"));
        assert_eq!(resolved.dirs.logs, exe_dir.join("logs"));
        assert!(
            [
                &resolved.dirs.root,
                &resolved.dirs.bin,
                &resolved.dirs.games,
                &resolved.dirs.logs
            ]
            .iter()
            .all(|dir| dir.is_dir())
        );
        assert_eq!(
            resolved.created,
            vec![
                exe_dir.clone(),
                exe_dir.join("bin"),
                exe_dir.join("bin").join("games"),
                exe_dir.join("logs"),
            ]
        );
        // The probe file is gone again, so the folder is clean for the real files.
        let leftovers: Vec<_> = fs::read_dir(&resolved.dirs.bin)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .filter(|name| name.to_string_lossy().contains("write-probe"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn reuses_an_existing_layout_without_reporting_it_as_created() {
        let temp = tempdir().unwrap();
        let exe_dir = temp.path().join("app");
        for dir in [
            exe_dir.clone(),
            exe_dir.join("bin"),
            exe_dir.join("bin").join("games"),
            exe_dir.join("logs"),
        ] {
            fs::create_dir_all(dir).unwrap();
        }

        let resolved = resolve(&exe_dir, None).unwrap();

        assert!(!resolved.fell_back);
        assert!(resolved.created.is_empty());
    }

    #[test]
    fn falls_back_to_local_app_data_when_the_exe_folder_is_unusable() {
        let temp = tempdir().unwrap();
        // A file in the way makes `create_dir` fail with "not a directory", the
        // same shape as an unwritable Program Files checkout.
        let blocker = temp.path().join("blocker");
        fs::write(&blocker, b"not a folder").unwrap();
        let exe_dir = blocker.join("app");
        let local_app_data = temp.path().join("local");

        let resolved = resolve(&exe_dir, Some(&local_app_data)).unwrap();

        assert!(resolved.fell_back);
        assert_eq!(resolved.dirs.root, local_app_data.join(DATA_DIR_NAME));
        assert_eq!(
            resolved.dirs.games,
            local_app_data.join(DATA_DIR_NAME).join("bin").join("games")
        );
        assert!(
            [
                &resolved.dirs.root,
                &resolved.dirs.bin,
                &resolved.dirs.games,
                &resolved.dirs.logs
            ]
            .iter()
            .all(|dir| dir.is_dir())
        );
        assert_eq!(resolved.created.len(), 4);
    }

    #[test]
    fn fallback_without_local_app_data_reports_the_original_error() {
        let temp = tempdir().unwrap();
        let blocker = temp.path().join("blocker");
        fs::write(&blocker, b"not a folder").unwrap();

        assert!(resolve(&blocker.join("app"), None).is_err());
    }

    #[test]
    fn failing_fallback_target_is_an_error() {
        let temp = tempdir().unwrap();
        let blocker = temp.path().join("blocker");
        fs::write(&blocker, b"not a folder").unwrap();

        assert!(resolve(&blocker.join("app"), Some(&blocker)).is_err());
    }
}
