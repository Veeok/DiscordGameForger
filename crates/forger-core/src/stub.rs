//! Installs the embedded stub executable and per-game spoof copies.
//!
//! The app embeds `forger-stub.exe` at build time and materialises it under `bin`,
//! then copies it once per spoof target under a game-like file name. Copies are
//! refreshed only when the embedded bytes changed, and a copy that is currently
//! running (Windows refuses the write with a sharing violation) is kept as is.
//! Every write goes through a temporary file in the destination folder that is
//! renamed into place, so no reader ever sees a partially written executable.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// File name of the stub inside the app's `bin` folder.
pub const STUB_FILE_NAME: &str = "forger-stub.exe";

/// `ERROR_SHARING_VIOLATION`: the destination is mapped by a running process.
const ERROR_SHARING_VIOLATION: i32 = 32;

/// `ERROR_ACCESS_DENIED`: Windows also reports it when replacing a running image.
const ERROR_ACCESS_DENIED: i32 = 5;

/// What [`install_spoof_exe`] did with the target file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    /// The target did not exist.
    Created,
    /// The target existed with different bytes and was replaced.
    Updated,
    /// The target already matched, or was locked by a running copy.
    Existing,
}

/// Outcome of installing one spoof executable.
#[derive(Debug)]
pub struct InstallReport {
    /// Folder created for the target, if it did not exist yet.
    pub created_dir: Option<PathBuf>,
    /// What happened to the executable file itself.
    pub exe: Installed,
}

/// (Re)writes `bin_dir/forger-stub.exe` when it is missing or differs from `stub_bytes`.
///
/// The write goes to a temporary file that is renamed into place, so an interrupted
/// write never leaves a truncated stub under the real name.
pub fn ensure_stub(bin_dir: &Path, stub_bytes: &[u8]) -> std::io::Result<PathBuf> {
    fs::create_dir_all(bin_dir)?;
    sweep_stale_temps(bin_dir);
    let target = bin_dir.join(STUB_FILE_NAME);
    if file_matches(&target, stub_bytes) {
        return Ok(target);
    }
    write_atomically(&target, stub_bytes)?;
    Ok(target)
}

/// Copies `stub` to `target`, creating the target's folder when needed.
///
/// The file is only written when it is missing or its bytes differ from `stub`.
/// The bytes go to a temporary file next to the target and are renamed into
/// place, so a reader (or an antivirus scan) never sees a half-written
/// executable. When Windows refuses to replace a file that another process is
/// executing (`ERROR_SHARING_VIOLATION`) or mapping (`ERROR_ACCESS_DENIED`), the
/// existing copy is reused and reported as [`Installed::Existing`].
pub fn install_spoof_exe(stub: &Path, target: &Path) -> std::io::Result<InstallReport> {
    let created_dir = match target.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        Some(dir) if !dir.exists() => {
            fs::create_dir_all(dir)?;
            Some(dir.to_path_buf())
        }
        _ => None,
    };

    let existed = target.exists();
    if existed && same_contents(stub, target) {
        return Ok(InstallReport {
            created_dir,
            exe: Installed::Existing,
        });
    }

    match copy_atomically(stub, target) {
        Ok(()) => Ok(InstallReport {
            created_dir,
            exe: if existed {
                Installed::Updated
            } else {
                Installed::Created
            },
        }),
        // A running copy owns the image file; keep it rather than reporting a failure.
        Err(error)
            if existed
                && matches!(
                    error.raw_os_error(),
                    Some(ERROR_SHARING_VIOLATION) | Some(ERROR_ACCESS_DENIED)
                ) =>
        {
            log::warn!(
                "Spoof executable is in use, reusing the existing copy: {}",
                target.display()
            );
            Ok(InstallReport {
                created_dir,
                exe: Installed::Existing,
            })
        }
        Err(error) => Err(error),
    }
}

fn file_matches(path: &Path, bytes: &[u8]) -> bool {
    match fs::read(path) {
        Ok(existing) => existing == bytes,
        Err(_) => false,
    }
}

/// Compares two files, reading their bytes only when the lengths already match.
fn same_contents(left: &Path, right: &Path) -> bool {
    let (Ok(left_meta), Ok(right_meta)) = (fs::metadata(left), fs::metadata(right)) else {
        return false;
    };
    if left_meta.len() != right_meta.len() {
        return false;
    }
    let (Ok(left_bytes), Ok(right_bytes)) = (fs::read(left), fs::read(right)) else {
        return false;
    };
    left_bytes == right_bytes
}

/// Copies `source` to `target` through a temporary file in the target's folder,
/// then renames it into place. The temporary file never survives a failure.
fn copy_atomically(source: &Path, target: &Path) -> io::Result<()> {
    let temp = temp_sibling(target);
    let result = fs::copy(source, &temp).and_then(|_| fs::rename(&temp, target));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Removes `*.tmp` files a crash left in `dir` between a write and its rename.
/// Recent ones may belong to a write still in progress, so only those older
/// than five minutes go; any failure just leaves the file for the next start.
fn sweep_stale_temps(dir: &Path) {
    const STALE: std::time::Duration = std::time::Duration::from_secs(5 * 60);
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let stale = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > STALE);
        if stale && path.extension().is_some_and(|ext| ext == "tmp") && path.is_file() {
            let _ = fs::remove_file(&path);
        }
    }
}

/// Path of a uniquely named temporary file next to `target`, on the same volume
/// so that the final rename is atomic.
fn temp_sibling(target: &Path) -> PathBuf {
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let file_name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| STUB_FILE_NAME.to_owned());
    let serial = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    target.with_file_name(format!("{file_name}.{}.{serial}.tmp", std::process::id()))
}

fn write_atomically(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = temp_sibling(target);

    if let Err(error) = fs::write(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    // `fs::rename` replaces an existing file on Windows (MoveFileEx with replace).
    match fs::rename(&temp, target) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(&temp);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_stub_creates_missing_file_and_folder() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");

        let path = ensure_stub(&bin, b"fresh stub").unwrap();

        assert_eq!(path, bin.join(STUB_FILE_NAME));
        assert_eq!(fs::read(&path).unwrap(), b"fresh stub");
        assert_eq!(
            fs::read_dir(&bin).unwrap().filter_map(Result::ok).count(),
            1,
            "no temporary file may be left behind"
        );
    }

    #[test]
    fn ensure_stub_removes_stale_temp_copies() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let old = bin.join(format!("{STUB_FILE_NAME}.123.0.tmp"));
        let fresh = bin.join(format!("{STUB_FILE_NAME}.456.0.tmp"));
        fs::write(&old, b"left by a crash").unwrap();
        fs::write(&fresh, b"another run's write in progress").unwrap();
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(600))
            .unwrap();

        ensure_stub(&bin, b"fresh stub").unwrap();

        assert!(
            !old.exists(),
            "a temp copy older than five minutes is swept"
        );
        assert!(
            fresh.exists(),
            "a recent temp copy may belong to another run"
        );
    }

    #[test]
    fn ensure_stub_rewrites_stale_file() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join(STUB_FILE_NAME), b"stale stub").unwrap();

        let path = ensure_stub(&bin, b"fresh stub").unwrap();

        assert_eq!(fs::read(path).unwrap(), b"fresh stub");
    }

    #[test]
    fn ensure_stub_keeps_identical_file() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        let path = ensure_stub(&bin, b"same stub").unwrap();
        let modified = fs::metadata(&path).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));

        let path = ensure_stub(&bin, b"same stub").unwrap();

        assert_eq!(fs::read(&path).unwrap(), b"same stub");
        assert_eq!(
            fs::metadata(&path).unwrap().modified().unwrap(),
            modified,
            "identical bytes must not rewrite the file"
        );
    }

    #[test]
    fn install_creates_folders_and_file() {
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("source.exe");
        fs::write(&stub, b"stub bytes").unwrap();
        let target = dir.path().join("sea of stars").join("seaofstars.exe");

        let report = install_spoof_exe(&stub, &target).unwrap();

        assert_eq!(report.exe, Installed::Created);
        assert_eq!(report.created_dir, Some(dir.path().join("sea of stars")));
        assert_eq!(fs::read(&target).unwrap(), b"stub bytes");
    }

    #[test]
    fn install_reports_existing_for_identical_file() {
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("source.exe");
        fs::write(&stub, b"stub bytes").unwrap();
        let target = dir.path().join("games").join("game.exe");
        install_spoof_exe(&stub, &target).unwrap();

        let report = install_spoof_exe(&stub, &target).unwrap();

        assert_eq!(report.exe, Installed::Existing);
        assert_eq!(report.created_dir, None);
    }

    #[test]
    fn install_updates_changed_file() {
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("source.exe");
        fs::write(&stub, b"old stub").unwrap();
        let target = dir.path().join("games").join("game.exe");
        install_spoof_exe(&stub, &target).unwrap();
        fs::write(&stub, b"new stub").unwrap();

        let report = install_spoof_exe(&stub, &target).unwrap();

        assert_eq!(report.exe, Installed::Updated);
        assert_eq!(fs::read(&target).unwrap(), b"new stub");
    }

    #[test]
    fn install_leaves_no_temporary_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("source.exe");
        fs::write(&stub, b"old stub").unwrap();
        let target = dir.path().join("games").join("game.exe");
        install_spoof_exe(&stub, &target).unwrap();
        fs::write(&stub, b"new stub").unwrap();

        let report = install_spoof_exe(&stub, &target).unwrap();

        assert_eq!(report.exe, Installed::Updated);
        let mut names: Vec<String> = fs::read_dir(target.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["game.exe"],
            "the temporary copy must be renamed away"
        );
        assert_eq!(fs::read(&target).unwrap(), b"new stub");
    }

    #[test]
    fn same_contents_skips_byte_reads_when_lengths_differ() {
        let dir = tempfile::tempdir().unwrap();
        let short = dir.path().join("short.bin");
        let long = dir.path().join("long.bin");
        fs::write(&short, b"short").unwrap();
        fs::write(&long, b"a longer file").unwrap();
        fs::write(dir.path().join("same.bin"), b"short").unwrap();

        assert!(!same_contents(&short, &long));
        assert!(same_contents(&short, &dir.path().join("same.bin")));
        assert!(!same_contents(&short, &dir.path().join("missing.bin")));
    }

    #[test]
    fn install_reuses_directory_that_already_exists() {
        let dir = tempfile::tempdir().unwrap();
        let stub = dir.path().join("source.exe");
        fs::write(&stub, b"stub bytes").unwrap();
        let target = dir.path().join("preset").join("game.exe");
        fs::create_dir_all(target.parent().unwrap()).unwrap();

        let report = install_spoof_exe(&stub, &target).unwrap();

        assert_eq!(report.exe, Installed::Created);
        assert_eq!(report.created_dir, None);
    }
}
