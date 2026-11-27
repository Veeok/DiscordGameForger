//! Spoof process supervision: Job Object, polling, stop, auto-stop.
//!
//! Every spoof stub is spawned into one process-wide Job Object that is created
//! with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`, so no stub survives the app —
//! including on panic or a fast exit where `Drop` never runs. Individual stops
//! go through [`std::process::Child::kill`] because killing the whole job would
//! also stop processes the user did not select, and `TerminateJobObject` reports
//! exit code 0 for everything, which makes "stopped by us" indistinguishable
//! from a clean exit.

use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};

/// `ERROR_ACCESS_DENIED`; assigning an already-exited child is reported with it.
const ERROR_ACCESS_DENIED: i32 = 5;

/// Why a spoof stub could not be started.
#[derive(Debug, thiserror::Error)]
pub enum SpawnError {
    /// The same game is already being spoofed.
    #[error("{0} is already running.")]
    Duplicate(String),
    /// The spoof executable vanished between installation and launch.
    #[error("the spoof executable no longer exists: {}", .0.display())]
    NotFound(PathBuf),
    /// Windows denied access to the spoof executable.
    #[error("access denied launching the spoof executable: {}", .0.display())]
    AccessDenied(PathBuf),
    /// Another process holds the spoof executable open for writing.
    #[error("the spoof executable is locked by another process: {}", .0.display())]
    InUse(PathBuf),
    /// The file is not a valid executable image for this machine.
    #[error("the spoof executable is corrupt or not a valid Windows binary: {}", .0.display())]
    BadImage(PathBuf),
    /// Any other failure, kept intact for the log.
    #[error("failed to launch the spoof executable: {0}")]
    Io(io::Error),
}

fn classify(error: io::Error, path: &Path) -> SpawnError {
    match error.raw_os_error() {
        Some(2) | Some(3) => SpawnError::NotFound(path.to_path_buf()),
        Some(ERROR_ACCESS_DENIED) => SpawnError::AccessDenied(path.to_path_buf()),
        Some(32) => SpawnError::InUse(path.to_path_buf()),
        Some(193) | Some(216) => SpawnError::BadImage(path.to_path_buf()),
        _ => SpawnError::Io(error),
    }
}

/// One running spoof row, as shown in the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub game_id: String,
    pub name: String,
    pub pid: u32,
    pub elapsed: Duration,
}

/// Something that happened to a running spoof while polling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The stub exited on its own or was killed externally.
    Exited { name: String, code: Option<i32> },
    /// The auto-stop limit elapsed and the stub was killed.
    AutoStopped { name: String },
}

/// Owns the job object that guarantees no spoof stub outlives the app.
struct Job(HANDLE);

// SAFETY: a job object handle is a kernel handle with no thread affinity; the
// `Supervisor` owns it exclusively and only closes it once, on whatever thread
// drops it.
unsafe impl Send for Job {}

impl Job {
    fn create() -> io::Result<Job> {
        // SAFETY: both arguments are optional; null asks for an unnamed job with
        // default security. The returned handle is checked and then owned by `Job`.
        let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = Job(handle);

        // SAFETY: the limit struct is plain old data and all-zero is a valid value.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: `info` is fully initialised and the byte length matches its type.
        let assigned = unsafe {
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&info).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if assigned == 0 {
            // `job` is dropped here, closing the handle it owns.
            return Err(io::Error::last_os_error());
        }
        Ok(job)
    }

    /// Assigns `child` to the job, tolerating an access denial for a child that
    /// is already gone.
    ///
    /// `ERROR_ACCESS_DENIED` is ambiguous: it means either that the process
    /// already exited (nothing left to supervise, so success) or that the job is
    /// unusable for this process (a leak, so failure). `try_wait` distinguishes
    /// the two; the caller kills the child on every failure path.
    fn assign(&self, child: &mut Child) -> io::Result<()> {
        // SAFETY: the job handle and the child process handle are both valid for
        // the duration of the call.
        let assigned = unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle()) };
        if assigned != 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_ACCESS_DENIED)
            && matches!(child.try_wait(), Ok(Some(_)))
        {
            return Ok(());
        }
        Err(error)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: `self.0` is the handle this job owns and it is closed exactly once;
        // closing the last handle triggers `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Entry {
    game_id: String,
    name: String,
    pid: u32,
    child: Child,
    started: Instant,
    deadline: Option<Instant>,
}

/// Spawns spoof stubs and keeps them inside a single kill-on-close job object.
pub struct Supervisor {
    job: Job,
    entries: Vec<Entry>,
    auto_stop: Option<Duration>,
}

impl Supervisor {
    /// Creates the job object that later owns every spoof stub.
    pub fn new() -> io::Result<Supervisor> {
        Ok(Supervisor {
            job: Job::create()?,
            entries: Vec::new(),
            auto_stop: None,
        })
    }

    /// Whether the given game is already being spoofed.
    pub fn contains(&self, game_id: &str) -> bool {
        self.entries.iter().any(|entry| entry.game_id == game_id)
    }

    /// Starts `exe` with `[name, args...]` in the executable's own folder and
    /// assigns it to the job object. The command line is what Discord matches
    /// `>` executable entries against.
    pub fn spawn(
        &mut self,
        game_id: &str,
        name: &str,
        exe: &Path,
        args: &[String],
    ) -> Result<u32, SpawnError> {
        if self.contains(game_id) {
            return Err(SpawnError::Duplicate(name.to_string()));
        }

        // Run inside the stub's own folder rather than inheriting the app's cwd.
        let cwd = exe
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let mut child = Command::new(exe)
            .arg(name)
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| classify(error, exe))?;
        let pid = child.id();

        if let Err(error) = self.job.assign(&mut child) {
            // Without the job this process could outlive us: do not hand it to the UI.
            log::warn!("Failed to assign spoof process {pid} to the job object: {error}");
            let _ = child.kill();
            let _ = child.wait();
            return Err(SpawnError::Io(error));
        }

        let started = Instant::now();
        self.entries.push(Entry {
            game_id: game_id.to_string(),
            name: name.to_string(),
            pid,
            child,
            started,
            deadline: self.auto_stop.and_then(|limit| started.checked_add(limit)),
        });
        Ok(pid)
    }

    /// Enables or disables auto-stop for running and future entries.
    ///
    /// The limit counts from the later of the entry's start and this call: a
    /// spoof that has already run longer than the limit must not be killed the
    /// moment the option is switched on, and it must not run forever either.
    pub fn set_auto_stop(&mut self, limit: Option<Duration>) {
        self.auto_stop = limit;
        let now = Instant::now();
        for entry in &mut self.entries {
            entry.deadline = limit.and_then(|limit| entry.started.max(now).checked_add(limit));
        }
    }

    /// Reaps exited entries and enforces auto-stop. Call about once per second.
    pub fn poll(&mut self) -> Vec<Event> {
        let now = Instant::now();
        let mut events = Vec::new();
        let mut index = 0;
        while index < self.entries.len() {
            if self.entries[index]
                .deadline
                .is_some_and(|deadline| now >= deadline)
            {
                let mut entry = self.entries.remove(index);
                let _ = entry.child.kill();
                let _ = entry.child.wait();
                events.push(Event::AutoStopped { name: entry.name });
                continue;
            }

            match self.entries[index].child.try_wait() {
                Ok(None) => index += 1,
                Ok(Some(status)) => {
                    let entry = self.entries.remove(index);
                    events.push(Event::Exited {
                        name: entry.name,
                        code: status.code(),
                    });
                }
                Err(error) => {
                    // The process handle is unusable; there is nothing to supervise.
                    log::warn!(
                        "Failed to query spoof process {}: {error}",
                        self.entries[index].pid
                    );
                    let entry = self.entries.remove(index);
                    events.push(Event::Exited {
                        name: entry.name,
                        code: None,
                    });
                }
            }
        }
        events
    }

    /// Kills and removes the entry at `index`, returning its game name.
    pub fn stop(&mut self, index: usize) -> Option<String> {
        if index >= self.entries.len() {
            return None;
        }
        let mut entry = self.entries.remove(index);
        let _ = entry.child.kill();
        let _ = entry.child.wait();
        Some(entry.name)
    }

    /// Kills every running spoof.
    pub fn stop_all(&mut self) {
        for mut entry in self.entries.drain(..) {
            let _ = entry.child.kill();
            let _ = entry.child.wait();
        }
    }

    /// Snapshot of the running spoofs for the UI, oldest first.
    pub fn rows(&self) -> Vec<Row> {
        let now = Instant::now();
        self.entries
            .iter()
            .map(|entry| Row {
                game_id: entry.game_id.clone(),
                name: entry.name.clone(),
                pid: entry.pid,
                elapsed: now.saturating_duration_since(entry.started),
            })
            .collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        // Deterministic cleanup on the normal path; the job handle closed right
        // after this is the safety net for panics and abrupt exits.
        self.stop_all();
    }
}

/// Formats an elapsed duration as `HH:MM:SS` with total hours (B4).
///
/// The C# code used `TimeSpan.ToString("hh\:mm\:ss")`, whose hours component
/// wraps at 24 (25 h prints as `01:00:00`); this keeps counting instead, so
/// 90061 s prints as `25:01:01`.
pub fn format_elapsed(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    let hours = seconds / 3600;
    let minutes = (seconds / 60) % 60;
    let seconds = seconds % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct GoldenElapsed {
        samples: Vec<GoldenSample>,
    }

    #[derive(Deserialize)]
    struct GoldenSample {
        seconds: u64,
        formatted: String,
    }

    #[test]
    fn supervisor_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<Supervisor>();
    }

    #[test]
    fn new_supervisor_starts_empty() {
        let mut supervisor = Supervisor::new().expect("create job object");
        assert!(supervisor.is_empty());
        assert_eq!(supervisor.len(), 0);
        assert!(!supervisor.contains("any"));
        assert!(supervisor.rows().is_empty());
        assert!(supervisor.poll().is_empty());
        assert_eq!(supervisor.stop(0), None);
    }

    #[test]
    fn format_elapsed_matches_csharp_below_24h_and_totals_above() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/golden/golden_elapsed.json");
        let golden: GoldenElapsed = serde_json::from_slice(
            &std::fs::read(&path)
                .unwrap_or_else(|error| panic!("read {}: {error}", path.display())),
        )
        .expect("parse golden_elapsed.json");
        assert!(!golden.samples.is_empty(), "golden file has no samples");

        for sample in golden.samples {
            let elapsed = Duration::from_secs(sample.seconds);
            let ours = format_elapsed(elapsed);
            let total_hours = format!(
                "{:02}:{:02}:{:02}",
                sample.seconds / 3600,
                (sample.seconds / 60) % 60,
                sample.seconds % 60
            );
            if sample.seconds < 86_400 {
                assert_eq!(ours, sample.formatted, "below 24 h must match C#");
                assert_eq!(ours, total_hours);
            } else {
                assert_eq!(ours, total_hours, "B4 shows total hours");
                assert_ne!(ours, sample.formatted, "C# wraps the hours at 24");
            }
        }
    }

    #[test]
    fn assigning_an_exited_child_is_not_an_error() {
        let job = Job::create().expect("create job object");
        let mut child = Command::new("cmd.exe")
            .args(["/C", "exit"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn a short-lived helper process");

        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match child.try_wait().expect("query the helper process") {
                Some(_) => break,
                None if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                None => panic!("the helper process did not exit"),
            }
        }

        assert!(
            job.assign(&mut child).is_ok(),
            "access denied for an already exited child must not be an error"
        );
    }

    #[test]
    fn classifies_spawn_errors_by_raw_os_error() {
        let path = Path::new(r"C:\games\spoof.exe");
        let cases = [
            (2, "not found"),
            (3, "not found"),
            (5, "access denied"),
            (32, "in use"),
            (193, "bad image"),
            (216, "bad image"),
        ];
        for (code, expected) in cases {
            let error = classify(io::Error::from_raw_os_error(code), path);
            let variant = match error {
                SpawnError::NotFound(p) => ("not found", p),
                SpawnError::AccessDenied(p) => ("access denied", p),
                SpawnError::InUse(p) => ("in use", p),
                SpawnError::BadImage(p) => ("bad image", p),
                SpawnError::Duplicate(_) | SpawnError::Io(_) => {
                    panic!("unexpected mapping for {code}")
                }
            };
            assert_eq!(variant.0, expected, "raw_os_error {code}");
            assert_eq!(variant.1, path, "raw_os_error {code} carries the path");
        }

        assert!(matches!(
            classify(io::Error::from_raw_os_error(87), path),
            SpawnError::Io(error) if error.raw_os_error() == Some(87)
        ));
    }

    #[test]
    fn spawn_error_messages_are_readable_sentences() {
        let duplicate = SpawnError::Duplicate("Sea of Stars".to_string());
        assert_eq!(duplicate.to_string(), "Sea of Stars is already running.");

        let missing = SpawnError::NotFound(PathBuf::from(r"C:\games\spoof.exe"));
        assert!(
            missing.to_string().contains(r"C:\games\spoof.exe"),
            "{missing}"
        );
    }
}
