//! End-to-end supervision of the real stub binary.
//!
//! Each test installs a copy of `forger-stub.exe` under a game-like name in its
//! own temporary folder, launches it through [`Supervisor`], and verifies the
//! job-object behaviour the app relies on. Started processes are always killed:
//! the supervisor owns the ones it launched, and [`PidGuard`] is a second line of
//! defence should a test panic before dropping them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use forger_core::stub::{self, Installed};
use forger_core::supervisor::{Event, SpawnError, Supervisor};

const STUB: &str = env!("CARGO_BIN_EXE_forger-stub");
const GAME_RELATIVE: &str = r"sea of stars/seaofstars.exe";
const GAME_NAME: &str = "Sea of Stars";

/// Temporary folder removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> TempDir {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.subsec_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "dgf-supervisor-{}-{label}-{unique}-{nanos}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp folder");
        TempDir(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Kills every pid it saw, even when the test panicked.
#[derive(Default)]
struct PidGuard {
    pids: Vec<u32>,
}

impl PidGuard {
    fn watch(&mut self, pid: u32) {
        self.pids.push(pid);
    }
}

impl Drop for PidGuard {
    fn drop(&mut self) {
        for pid in &self.pids {
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/F"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

fn install_game_copy(dir: &Path) -> PathBuf {
    let target = dir.join(GAME_RELATIVE);
    let report = stub::install_spoof_exe(Path::new(STUB), &target).expect("install spoof copy");
    assert_eq!(report.exe, Installed::Created);
    target
}

fn wait_until(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if condition() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn is_alive(pid: u32) -> bool {
    let Ok(output) = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .output()
    else {
        return false;
    };
    let list = String::from_utf8_lossy(&output.stdout);
    list.contains(&format!("\"{pid}\""))
}

fn poll_for(
    supervisor: &mut Supervisor,
    timeout: Duration,
    matches: impl Fn(&Event) -> bool,
) -> Option<Event> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if let Some(event) = supervisor.poll().into_iter().find(&matches) {
            return Some(event);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    None
}

/// `CommandLine` of a live process, queried through WMI (`wmic` is deprecated).
fn command_line(pid: u32) -> Option<String> {
    let script = format!(
        "$p = Get-CimInstance Win32_Process -Filter 'ProcessId={pid}'; if ($p) {{ $p.CommandLine }}"
    );
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!line.is_empty()).then_some(line)
}

fn wait_for_command_line(pid: u32, timeout: Duration) -> Option<String> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(line) = command_line(pid) {
            return Some(line);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn spawn_reports_running_row_and_stop_kills_it() {
    let dir = TempDir::new("spawn");
    let exe = install_game_copy(dir.path());
    let mut supervisor = Supervisor::new().unwrap();
    let mut guard = PidGuard::default();

    let pid = supervisor
        .spawn("game-1", GAME_NAME, &exe, &[])
        .expect("spawn spoof");
    guard.watch(pid);

    assert!(supervisor.contains("game-1"));
    assert_eq!(supervisor.len(), 1);
    let rows = supervisor.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].game_id, "game-1");
    assert_eq!(rows[0].name, GAME_NAME);
    assert_eq!(rows[0].pid, pid);
    assert!(wait_until(Duration::from_secs(5), || is_alive(pid)));
    assert!(supervisor.poll().is_empty(), "a live stub is not reaped");

    let name = supervisor.stop(0).expect("stop returns the name");
    assert_eq!(name, GAME_NAME);
    assert!(supervisor.is_empty());
    assert!(supervisor.rows().is_empty());
    assert!(
        wait_until(Duration::from_secs(5), || !is_alive(pid)),
        "stop must kill the stub"
    );
}

#[test]
fn duplicate_game_id_is_rejected() {
    let dir = TempDir::new("duplicate");
    let exe = install_game_copy(dir.path());
    let mut supervisor = Supervisor::new().unwrap();
    let mut guard = PidGuard::default();

    let pid = supervisor
        .spawn("game-1", GAME_NAME, &exe, &[])
        .expect("first spawn");
    guard.watch(pid);

    match supervisor.spawn("game-1", "Other Name", &exe, &[]) {
        Err(SpawnError::Duplicate(name)) => assert_eq!(name, "Other Name"),
        other => panic!("expected Duplicate, got {other:?}"),
    }
    assert_eq!(supervisor.len(), 1, "no second process may be started");
}

#[test]
fn external_kill_yields_exited_and_drops_the_row() {
    let dir = TempDir::new("external");
    let exe = install_game_copy(dir.path());
    let mut supervisor = Supervisor::new().unwrap();
    let mut guard = PidGuard::default();

    let pid = supervisor
        .spawn("game-1", GAME_NAME, &exe, &[])
        .expect("spawn spoof");
    guard.watch(pid);
    assert!(wait_until(Duration::from_secs(5), || is_alive(pid)));

    let killed = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .expect("run taskkill");
    assert!(killed.success(), "taskkill failed for pid {pid}");

    let event = poll_for(&mut supervisor, Duration::from_secs(5), |event| {
        matches!(event, Event::Exited { .. })
    })
    .expect("poll must report the exit");
    match event {
        Event::Exited { name, .. } => assert_eq!(name, GAME_NAME),
        other => panic!("expected Exited, got {other:?}"),
    }
    assert!(supervisor.is_empty(), "the row must disappear");
}

#[test]
fn auto_stop_applies_to_running_entries() {
    let dir = TempDir::new("auto-running");
    let exe = install_game_copy(dir.path());
    let mut supervisor = Supervisor::new().unwrap();
    let mut guard = PidGuard::default();

    let pid = supervisor
        .spawn("game-1", GAME_NAME, &exe, &[])
        .expect("spawn spoof");
    guard.watch(pid);

    supervisor.set_auto_stop(Some(Duration::from_millis(500)));
    let event = poll_for(&mut supervisor, Duration::from_secs(10), |event| {
        matches!(event, Event::AutoStopped { .. })
    })
    .expect("auto-stop must fire");
    match event {
        Event::AutoStopped { name } => assert_eq!(name, GAME_NAME),
        other => panic!("expected AutoStopped, got {other:?}"),
    }
    assert!(supervisor.is_empty());
    assert!(wait_until(Duration::from_secs(5), || !is_alive(pid)));
}

#[test]
fn auto_stop_applies_to_future_entries() {
    let dir = TempDir::new("auto-future");
    let exe = install_game_copy(dir.path());
    let mut supervisor = Supervisor::new().unwrap();
    let mut guard = PidGuard::default();

    supervisor.set_auto_stop(Some(Duration::from_millis(300)));
    let pid = supervisor
        .spawn("game-1", GAME_NAME, &exe, &[])
        .expect("spawn spoof");
    guard.watch(pid);

    let event = poll_for(&mut supervisor, Duration::from_secs(10), |event| {
        matches!(event, Event::AutoStopped { .. })
    })
    .expect("auto-stop must fire for entries spawned after the limit was set");
    assert_eq!(
        event,
        Event::AutoStopped {
            name: GAME_NAME.to_string()
        }
    );
    assert!(wait_until(Duration::from_secs(5), || !is_alive(pid)));
}

#[test]
fn auto_stop_enabled_later_spares_an_entry_older_than_the_limit() {
    let dir = TempDir::new("auto-enable");
    let exe = install_game_copy(dir.path());
    let mut supervisor = Supervisor::new().unwrap();
    let mut guard = PidGuard::default();

    let pid = supervisor
        .spawn("game-1", GAME_NAME, &exe, &[])
        .expect("spawn spoof");
    guard.watch(pid);
    assert!(wait_until(Duration::from_secs(5), || is_alive(pid)));

    // Already older than the limit that is only now being switched on.
    std::thread::sleep(Duration::from_millis(700));
    supervisor.set_auto_stop(Some(Duration::from_millis(400)));

    assert!(
        supervisor.poll().is_empty(),
        "enabling auto-stop must not instantly kill a spoof older than the limit"
    );
    assert!(is_alive(pid), "the spoof must survive enabling auto-stop");

    // The limit still applies, counted from the moment it was enabled.
    let event = poll_for(&mut supervisor, Duration::from_secs(10), |event| {
        matches!(event, Event::AutoStopped { .. })
    })
    .expect("auto-stop must fire once the limit elapses after enabling");
    assert_eq!(
        event,
        Event::AutoStopped {
            name: GAME_NAME.to_string()
        }
    );
    assert!(wait_until(Duration::from_secs(5), || !is_alive(pid)));
}

#[test]
fn spawn_arguments_reach_the_command_line() {
    let dir = TempDir::new("args");
    let exe = install_game_copy(dir.path());
    let mut supervisor = Supervisor::new().unwrap();
    let mut guard = PidGuard::default();

    let pid = supervisor
        .spawn(
            "game-tf",
            "Team Fortress 2",
            &exe,
            &["-game".to_string(), "tf".to_string()],
        )
        .expect("spawn spoof");
    guard.watch(pid);

    let line = wait_for_command_line(pid, Duration::from_secs(10))
        .expect("query the process command line");
    assert!(
        line.contains("seaofstars.exe"),
        "command line must keep the game exe name: {line}"
    );
    assert!(
        line.contains("-game tf"),
        "game arguments must be appended: {line}"
    );
    assert!(
        line.contains("Team Fortress 2"),
        "the game name is the first argument: {line}"
    );
}

#[test]
fn install_over_a_running_copy_reuses_it() {
    let dir = TempDir::new("locked");
    let exe = install_game_copy(dir.path());
    let mut supervisor = Supervisor::new().unwrap();
    let mut guard = PidGuard::default();

    let pid = supervisor
        .spawn("game-1", GAME_NAME, &exe, &[])
        .expect("spawn spoof");
    guard.watch(pid);
    assert!(wait_until(Duration::from_secs(5), || is_alive(pid)));

    // Different bytes force a copy attempt; Windows refuses to overwrite a running image.
    let newer = dir.path().join("updated-stub.exe");
    let mut bytes = fs::read(STUB).expect("read stub");
    bytes.push(0);
    fs::write(&newer, &bytes).unwrap();

    let report =
        stub::install_spoof_exe(&newer, &exe).expect("a locked destination is not an error");
    assert_eq!(report.exe, Installed::Existing);
    assert_eq!(report.created_dir, None);
    assert_eq!(
        fs::read(&exe).unwrap(),
        fs::read(STUB).unwrap(),
        "the running copy must stay untouched"
    );
}

#[test]
fn dropping_the_supervisor_kills_its_stubs() {
    let dir = TempDir::new("drop");
    let exe = install_game_copy(dir.path());
    let mut supervisor = Supervisor::new().unwrap();
    let mut guard = PidGuard::default();

    let pid = supervisor
        .spawn("game-1", GAME_NAME, &exe, &[])
        .expect("spawn spoof");
    guard.watch(pid);
    assert!(wait_until(Duration::from_secs(5), || is_alive(pid)));

    drop(supervisor);

    assert!(
        wait_until(Duration::from_secs(5), || !is_alive(pid)),
        "the stub outlived the supervisor"
    );
}
