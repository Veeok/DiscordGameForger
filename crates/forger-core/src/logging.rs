//! `log` backend that tees into an in-memory ring buffer (UI) and a log file.
//!
//! The C# app appended every line to a `RichTextBox`; the UI here polls the ring
//! with [`LogHandle::lines_since`] instead of pushing from a worker thread.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;

use log::{Level, LevelFilter, Log, Metadata, Record};
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

use crate::config::PRODUCT_NAME;

/// Lines kept for the UI log pane. Older lines scroll out of the buffer.
pub const RING_CAPACITY: usize = 2000;

/// The log file is rotated to `<stem>.prev.log` once it grows past this size.
const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;

/// Rotation notices held back for the UI pane. One per failed streak, so this
/// only has to absorb a series of different failures.
const MAX_PENDING_NOTICES: usize = 16;

/// Formats one log line exactly like the C# `log()` helper: `[HH:mm:ss] text`.
pub fn format_line(h: u16, m: u16, s: u16, message: &str) -> String {
    format!("[{h:02}:{m:02}:{s:02}] {message}")
}

/// A reader's view of the shared log buffer. Cheap to clone; every clone sees
/// the same ring and file.
#[derive(Clone)]
pub struct LogHandle {
    shared: Arc<Shared>,
}

impl LogHandle {
    /// Buffered lines newer than `seq`, plus the newest sequence number. Pass
    /// the returned number as the next `seq`; start with `0`.
    ///
    /// Lines older than [`RING_CAPACITY`] are gone even if their sequence
    /// number is greater than `seq`.
    pub fn lines_since(&self, seq: u64) -> (Vec<String>, u64) {
        self.shared.flush_notices();
        let ring = lock(&self.shared.ring);
        let lines = ring
            .lines
            .iter()
            .filter(|stamped| stamped.seq > seq)
            .map(|stamped| stamped.line.clone())
            .collect();
        (lines, ring.last_seq)
    }

    /// Keeps the previous log as `<stem>.prev.log` and starts a new file:
    /// an existing non-empty file is renamed to `<stem>.prev.log` (replacing
    /// any older copy), then everything buffered so far is written and new
    /// lines keep appending on a background thread. Re-attaching replaces the
    /// previous file (its writer thread is joined first).
    pub fn attach_file(&self, path: &Path) -> io::Result<()> {
        // Rotation notices the writer could not log belong in the new file too.
        self.shared.flush_notices();
        let mut ring = lock(&self.shared.ring);
        let mut sink = lock(&self.shared.sink);

        // The previous writer must be gone before its file is rotated away, or
        // it could keep appending to the file after it was renamed.
        if let Some(previous) = sink.take() {
            drop(previous.tx);
            let _ = previous.thread.join();
        }

        let mut append = false;
        if std::fs::metadata(path).is_ok_and(|meta| meta.len() > 0) {
            let prev = prev_path(path);
            if let Err(rotate) = std::fs::rename(path, &prev) {
                // `<stem>.prev.log` may still exist; only then replace it.
                let replaced = prev.exists()
                    && std::fs::remove_file(&prev)
                        .and_then(|()| std::fs::rename(path, &prev))
                        .is_ok();
                if !replaced {
                    // Held without delete sharing (an AV scan, an editor): this
                    // session continues in the same file instead of losing it.
                    append = true;
                    let (h, m, s) = local_time();
                    let text = format!("Could not start a new log file ({rotate}); appending.");
                    push_stamped(&mut ring, format_line(h, m, s, &text));
                }
            }
        }

        let mut file = if append {
            File::options().append(true).open(path)?
        } else {
            File::create(path)?
        };
        for stamped in &ring.lines {
            writeln!(file, "{}", stamped.line)?;
        }
        file.flush()?;

        // The panic hook writes through this same handle, so a PANIC line
        // cannot be interleaved with or overwritten by the writer thread.
        let shared_file = Arc::new(Mutex::new(Some(file)));
        let writer_file = Arc::clone(&shared_file);
        let writer_notices = Arc::clone(&self.shared.notices);
        let writer_path = path.to_path_buf();
        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name(String::from("forger-log-writer"))
            .spawn(move || write_loop(writer_file, writer_path, writer_notices, rx))?;
        *sink = Some(Sink {
            tx,
            thread,
            file: shared_file,
        });
        Ok(())
    }
}

struct Stamped {
    seq: u64,
    line: String,
}

#[derive(Default)]
struct Ring {
    lines: VecDeque<Stamped>,
    last_seq: u64,
}

struct Sink {
    tx: Sender<String>,
    thread: JoinHandle<()>,
    /// The same handle the panic hook writes through, kept open here.
    file: Arc<Mutex<Option<File>>>,
}

#[derive(Default)]
struct Shared {
    ring: Mutex<Ring>,
    sink: Mutex<Option<Sink>>,
    /// Problems the writer thread found while rotating. It must not call the
    /// `log` macros: those take the ring lock that `attach_file` holds while it
    /// joins the writer, so a warning logged from there could deadlock the
    /// attach. The text waits here until a reader moves it into the ring.
    notices: Arc<Mutex<Vec<String>>>,
}

impl Shared {
    /// Appends a line to the ring buffer only, without queueing it for the
    /// file. Used by the panic hook, which writes the file itself.
    fn push_ring(&self, line: String) {
        push_stamped(&mut lock(&self.ring), line);
    }

    /// Moves the writer's pending rotation notices into the ring, stamped like
    /// any other line so the pane's `[HH:mm:ss] text` format stays uniform.
    /// Called by readers only, never by the writer itself.
    fn flush_notices(&self) {
        let pending = {
            let mut notices = lock(&self.notices);
            if notices.is_empty() {
                return;
            }
            std::mem::take(&mut *notices)
        };
        let (h, m, s) = local_time();
        let mut ring = lock(&self.ring);
        for text in pending {
            push_stamped(&mut ring, format_line(h, m, s, &text));
        }
    }

    /// Stamps a line, pushes it into the ring and queues it for the file. Lock
    /// order is ring then sink everywhere to stay deadlock-free; `notices` is
    /// only ever taken on its own or before the ring.
    fn push(&self, line: String) {
        self.push_ring(line.clone());

        let sink = lock(&self.sink);
        if let Some(sink) = sink.as_ref() {
            // The writer thread is gone only if it panicked; dropping the line
            // is better than logging from inside the logger.
            let _ = sink.tx.send(line);
        }
    }

    /// Writes a PANIC line to the ring and, synchronously, through the same
    /// file handle the writer thread uses. Sync is the point: the process may
    /// be gone a moment later, and the writer must not overwrite the line.
    fn push_panic(&self, line: String) {
        self.push_ring(line.clone());

        let sink = lock(&self.sink);
        if let Some(sink) = sink.as_ref() {
            let mut file = lock(&sink.file);
            if let Some(file) = file.as_mut() {
                let _ = writeln!(file, "{line}");
                let _ = file.flush();
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn push_stamped(ring: &mut Ring, line: String) {
    ring.last_seq += 1;
    let seq = ring.last_seq;
    if ring.lines.len() == RING_CAPACITY {
        ring.lines.pop_front();
    }
    ring.lines.push_back(Stamped { seq, line });
}

/// Records one rotation problem for the UI pane, at most once per failed
/// streak. Deliberately does not use the `log` macros: they take the ring lock
/// `attach_file` holds while joining this thread, so a warning logged here can
/// deadlock the attach that is waiting for the writer to exit.
fn note_rotation_problem(notices: &Mutex<Vec<String>>, warned: &mut bool, text: String) {
    if std::mem::replace(warned, true) {
        return;
    }
    let mut pending = lock(notices);
    if pending.len() == MAX_PENDING_NOTICES {
        pending.remove(0);
    }
    pending.push(text);
}

fn write_loop(
    file: Arc<Mutex<Option<File>>>,
    path: PathBuf,
    notices: Arc<Mutex<Vec<String>>>,
    lines: Receiver<String>,
) {
    let mut size = {
        let file = lock(&file);
        file.as_ref()
            .and_then(|file| file.metadata().ok())
            .map_or(0, |meta| meta.len())
    };
    // One warning per failed rotation streak; every line would repeat it
    // while the rotation keeps being retried.
    let mut rotation_warned = false;
    // True while the handle names the retained `.prev` copy instead of `path`;
    // that file must never be unlinked by a later rotation.
    let mut off_path = false;
    while let Ok(line) = lines.recv() {
        if size > MAX_FILE_BYTES {
            let (rotated_size, outcome) = rotate(&file, &path, &mut off_path);
            size = rotated_size;
            match outcome {
                Rotated::FreshFile => rotation_warned = false,
                Rotated::TruncatedInPlace => note_rotation_problem(
                    &notices,
                    &mut rotation_warned,
                    format!(
                        "Could not move the grown log to {}; the file was truncated in place.",
                        prev_path(&path).display()
                    ),
                ),
                Rotated::RetainedPrev => note_rotation_problem(
                    &notices,
                    &mut rotation_warned,
                    format!(
                        "Could not reopen the log after rotating; logging continues in {}.",
                        prev_path(&path).display()
                    ),
                ),
                Rotated::Stuck => note_rotation_problem(
                    &notices,
                    &mut rotation_warned,
                    format!(
                        "Could not rotate or truncate the log file at {}; keeping it as it is.",
                        path.display()
                    ),
                ),
            }
        }
        let mut file = lock(&file);
        if let Some(file) = file.as_mut() {
            if writeln!(file, "{line}").is_ok() {
                size += line.len() as u64 + 1;
            }
            let _ = file.flush();
        }
    }
}

/// What a rotation attempt ended with; the caller turns it into one log line.
enum Rotated {
    /// A fresh file at `path` took over.
    FreshFile,
    /// The rename was refused (the log is locked elsewhere, the target is
    /// occupied, …), so the current file was cleared in place and the same
    /// handle stays open.
    TruncatedInPlace,
    /// The rename succeeded but reopening failed, and moving the grown file
    /// back failed too; the still-open handle now points at `.prev`, where
    /// logging continues. The writer remembers that, so the next rotation
    /// recreates `path` instead of deleting the file it is writing to.
    RetainedPrev,
    /// Nothing could be done; the writer keeps its current handle (or none).
    Stuck,
}

/// Moves the grown log to `<stem>.prev.log` and starts a new one. Both runs
/// share the same file mutex, so no panic line can slip in mid-rotation. The
/// old handle stays open until the rename and reopen have both succeeded: if
/// either fails, it is still there to fall back to, so a failed rotation can
/// never leave the writer without a file.
///
/// `off_path` reports that the handle names the retained `.prev` copy because a
/// previous rotation could not reopen the log. That file is then the live log:
/// it must not be unlinked, so the rotation only recreates `path` and re-points
/// the handle at it.
fn rotate(file: &Mutex<Option<File>>, path: &Path, off_path: &mut bool) -> (u64, Rotated) {
    let prev = prev_path(path);
    let mut file = lock(file);
    if *off_path {
        // `prev` is what the writer holds; removing it would make every later
        // line land in a file that no longer exists on disk.
        return match File::create(path) {
            Ok(fresh) => {
                *file = Some(fresh);
                *off_path = false;
                (0, Rotated::FreshFile)
            }
            Err(_) => (grown_size(&file), Rotated::RetainedPrev),
        };
    }
    let _ = std::fs::remove_file(&prev);
    if std::fs::rename(path, &prev).is_ok() {
        match File::create(path) {
            Ok(fresh) => {
                // The dropped handle now points at the renamed `.prev` file.
                *file = Some(fresh);
                return (0, Rotated::FreshFile);
            }
            Err(_) => {
                // Put the grown file back so the still-open handle points at
                // the log again; then truncate it in place below.
                if std::fs::rename(&prev, path).is_err() {
                    // The handle now names `.prev` and `path` is gone: the next
                    // rotation must not treat `prev` as a throwaway copy.
                    *off_path = true;
                    return (grown_size(&file), Rotated::RetainedPrev);
                }
            }
        }
    }
    // The rename is impossible; clear the file in place so the size cap
    // holds and logging continues on the same handle.
    match file.as_mut() {
        Some(handle) => {
            let truncated = handle
                .flush()
                .and_then(|()| handle.set_len(0))
                .and_then(|()| handle.rewind());
            if truncated.is_ok() {
                (0, Rotated::TruncatedInPlace)
            } else {
                let size = handle.metadata().map_or(0, |meta| meta.len());
                (size, Rotated::Stuck)
            }
        }
        None => match File::create(path) {
            Ok(fresh) => {
                *file = Some(fresh);
                (0, Rotated::FreshFile)
            }
            // Keep the size past the cap so the next line retries the
            // rotation instead of giving up for good.
            Err(_) => (MAX_FILE_BYTES + 1, Rotated::Stuck),
        },
    }
}

/// The size of the file the handle holds, kept past the cap while it cannot be
/// rotated so the next line retries instead of accepting an oversized log.
fn grown_size(file: &Option<File>) -> u64 {
    file.as_ref()
        .and_then(|handle| handle.metadata().ok())
        .map_or(MAX_FILE_BYTES + 1, |meta| meta.len())
        .max(MAX_FILE_BYTES + 1)
}

/// `dir/foo.log` → `dir/foo.prev.log`, the retained copy of the last log.
fn prev_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_stem()
        .map(OsStr::to_os_string)
        .unwrap_or_default();
    name.push(".prev.log");
    path.with_file_name(name)
}

struct Logger {
    shared: Arc<Shared>,
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= Level::Info
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let (h, m, s) = local_time();
        self.shared
            .push(format_line(h, m, s, &record.args().to_string()));
    }

    fn flush(&self) {}
}

static HANDLE: OnceLock<LogHandle> = OnceLock::new();

/// Installs the global logger once and returns the shared buffer. Later calls
/// (from any thread) return the same handle.
///
/// If another logger was installed first, the returned handle still works for
/// its own [`LogHandle::attach_file`] but receives no `log` records.
pub fn init() -> LogHandle {
    HANDLE
        .get_or_init(|| {
            let shared = Arc::new(Shared::default());
            let installed = log::set_boxed_logger(Box::new(Logger {
                shared: Arc::clone(&shared),
            }))
            .is_ok();
            if installed {
                log::set_max_level(LevelFilter::Info);
            }
            LogHandle { shared }
        })
        .clone()
}

/// Writes one line for a panic through the attached file's shared handle (so
/// the writer thread cannot overwrite it) and into the ring, then shows a
/// message box. This is sync on purpose: the process may be gone a moment
/// later. Call [`init`] and [`LogHandle::attach_file`] first for the file.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = panic_message(info);
        let (h, m, s) = local_time();
        let line = format_line(h, m, s, &format!("PANIC: {message}"));
        if let Some(handle) = HANDLE.get() {
            handle.shared.push_panic(line);
        }
        if std::env::var_os("DGF_NO_CRASH_DIALOG").is_none() {
            show_crash_dialog(&format!("{PRODUCT_NAME} crashed.\n\n{message}"));
        }
        previous(info);
    }));
}

fn panic_message(info: &std::panic::PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    let message = if let Some(text) = payload.downcast_ref::<&str>() {
        *text
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.as_str()
    } else {
        "unknown panic payload"
    };

    match info.location() {
        Some(location) => format!(
            "{message} ({}:{}:{})",
            location.file(),
            location.line(),
            location.column()
        ),
        None => message.to_owned(),
    }
}

fn show_crash_dialog(message: &str) {
    let text = wide_null(message);
    let caption = wide_null(&format!("{PRODUCT_NAME} crashed"));
    // SAFETY: both buffers are NUL-terminated and outlive the call; no owner
    // window is needed, and the call is blocking by design.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn local_time() -> (u16, u16, u16) {
    let mut now = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    // SAFETY: `now` is a valid, writable SYSTEMTIME for the duration of the call.
    unsafe { GetLocalTime(&mut now) };
    (now.wHour, now.wMinute, now.wSecond)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::{Duration, Instant};

    /// `FILE_SHARE_READ | FILE_SHARE_WRITE`, i.e. every access except delete.
    const SHARE_READ_WRITE: u32 = 0x0000_0003;

    fn handle() -> LogHandle {
        LogHandle {
            shared: Arc::new(Shared::default()),
        }
    }

    fn wait_for_line(path: &Path, needle: &str) -> bool {
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if std::fs::read_to_string(path).is_ok_and(|text| text.contains(needle)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn format_line_zero_pads_the_clock() {
        assert_eq!(format_line(0, 5, 9, "hi"), "[00:05:09] hi");
        assert_eq!(format_line(23, 59, 59, ""), "[23:59:59] ");
    }

    #[test]
    fn lines_since_reports_new_lines_and_the_latest_sequence() {
        let handle = handle();
        handle.shared.push(String::from("one"));
        handle.shared.push(String::from("two"));

        assert_eq!(
            handle.lines_since(0),
            (vec![String::from("one"), String::from("two")], 2)
        );
        assert_eq!(handle.lines_since(1), (vec![String::from("two")], 2));
        assert_eq!(handle.lines_since(2), (Vec::new(), 2));
        assert_eq!(handle.lines_since(99), (Vec::new(), 2));
    }

    #[test]
    fn ring_evicts_the_oldest_lines_at_capacity() {
        let handle = handle();
        for index in 0..(RING_CAPACITY + 5) {
            handle.shared.push(format!("line {index}"));
        }

        let (lines, latest) = handle.lines_since(0);
        assert_eq!(lines.len(), RING_CAPACITY);
        assert_eq!(latest as usize, RING_CAPACITY + 5);
        assert_eq!(lines.first().map(String::as_str), Some("line 5"));
        let expected_last = format!("line {}", RING_CAPACITY + 4);
        assert_eq!(
            lines.last().map(String::as_str),
            Some(expected_last.as_str())
        );
    }

    #[test]
    fn attach_file_writes_buffered_lines_then_appends_new_ones() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");

        let handle = handle();
        handle.shared.push(String::from("[00:00:01] first"));
        handle.shared.push(String::from("[00:00:02] second"));

        handle.attach_file(&path).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[00:00:01] first\n[00:00:02] second\n"
        );

        handle.shared.push(String::from("[00:00:03] third"));
        assert!(
            wait_for_line(&path, "[00:00:03] third"),
            "background writer never appended the third line"
        );
    }

    #[test]
    fn attach_file_can_be_replaced_and_keeps_buffered_lines() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.log");
        let second = dir.path().join("second.log");

        let handle = handle();
        handle.shared.push(String::from("[00:00:01] first"));
        handle.attach_file(&first).unwrap();
        handle.attach_file(&second).unwrap();

        assert_eq!(
            std::fs::read_to_string(&second).unwrap(),
            "[00:00:01] first\n"
        );
        handle.shared.push(String::from("[00:00:02] second"));
        assert!(wait_for_line(&second, "[00:00:02] second"));
        assert_eq!(
            std::fs::read_to_string(&first).unwrap(),
            "[00:00:01] first\n"
        );
    }

    #[test]
    fn attach_file_renames_an_existing_log_to_prev() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");
        let prev = dir.path().join("app.prev.log");
        std::fs::write(&path, "from the previous run\n").unwrap();

        let handle = handle();
        handle.shared.push(String::from("[00:00:01] first"));
        handle.attach_file(&path).unwrap();

        assert_eq!(
            std::fs::read_to_string(&prev).unwrap(),
            "from the previous run\n"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[00:00:01] first\n"
        );
        handle.shared.push(String::from("[00:00:02] second"));
        assert!(wait_for_line(&path, "[00:00:02] second"));
        assert_eq!(
            std::fs::read_to_string(&prev).unwrap(),
            "from the previous run\n"
        );
    }

    #[test]
    fn attach_file_replaces_prev_on_the_next_attach() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");
        let prev = dir.path().join("app.prev.log");

        let handle = handle();
        handle.shared.push(String::from("[00:00:01] run one"));
        handle.attach_file(&path).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[00:00:01] run one\n"
        );

        handle.shared.push(String::from("[00:00:02] run two"));
        assert!(wait_for_line(&path, "run two"));

        // The second attach moves that generation to `.prev`…
        handle.attach_file(&path).unwrap();
        let snapshot = std::fs::read_to_string(&prev).unwrap();
        assert!(snapshot.contains("run two"));

        handle.shared.push(String::from("[00:00:03] run three"));
        assert!(wait_for_line(&path, "run three"));

        // …and the third attach replaces `.prev` with the newer generation.
        handle.attach_file(&path).unwrap();
        let replaced = std::fs::read_to_string(&prev).unwrap();
        assert!(replaced.contains("run three"));
        assert_ne!(replaced, snapshot);
    }

    #[test]
    fn log_file_rotates_to_prev_past_five_mebibytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");
        let prev = dir.path().join("app.prev.log");
        let filler = "x".repeat(100 * 1024);

        let handle = handle();
        handle.shared.push(format!("[00:00:00] first {filler}"));
        handle.attach_file(&path).unwrap();
        for index in 0..60 {
            handle
                .shared
                .push(format!("[00:00:01] line {index} {filler}"));
        }

        assert!(wait_for_line(&path, "[00:00:01] line 59 "));
        assert!(
            std::fs::read_to_string(&prev).is_ok_and(|text| text.contains("first ")),
            "the grown log should have been rotated to the .prev file"
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("first "),
            "the fresh file must not contain the rotated-away lines"
        );
    }

    /// Denies file creation and renaming inside `dir` for everyone (deny
    /// ACEs win over allows), while handles that are already open keep
    /// working: ACLs are checked when a handle is opened, not per operation.
    /// This is the same shape as a log file held open without
    /// `FILE_SHARE_DELETE` elsewhere.
    fn deny_dir_writes(dir: &Path) {
        let status = std::process::Command::new("icacls")
            .arg(dir)
            .args(["/deny", "*S-1-1-0:(OI)(CI)(WD,AD)"])
            .status()
            .expect("icacls must be available on Windows");
        assert!(status.success(), "icacls could not deny writes on {dir:?}");
    }

    #[test]
    fn a_refused_rotation_truncates_in_place_and_keeps_logging() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");

        let handle = handle();
        handle.shared.push(String::from("[00:00:00] first"));
        handle.attach_file(&path).unwrap();
        // The writer starts with the size of the file it was given, so one
        // oversized line is enough to cross the rotation cap on the next one.
        let filler = "x".repeat(5 * 1024 * 1024 + 1024);
        handle.shared.push(format!("[00:00:01] giant {filler}"));
        assert!(wait_for_line(&path, "giant"));

        deny_dir_writes(dir.path());
        handle
            .shared
            .push(String::from("[00:00:02] after the lock"));
        assert!(
            wait_for_line(&path, "after the lock"),
            "a failed rotation must never disable the writer"
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("first"),
            "the log must have been truncated in place: {text}"
        );

        // The panic hook writes through the same handle, so it must keep
        // working after the failed rotation.
        handle
            .shared
            .push_panic(String::from("[00:00:03] PANIC: after the failed rotation"));
        assert!(wait_for_line(&path, "PANIC: after the failed rotation"));
    }

    #[test]
    fn a_second_rotation_never_unlinks_the_retained_prev_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");
        let prev = dir.path().join("app.prev.log");

        // The state a failed rotation leaves behind: the writer's handle names
        // the retained copy and the canonical path is gone.
        std::fs::write(&prev, "grown\n").unwrap();
        let file = Mutex::new(Some(File::options().append(true).open(&prev).unwrap()));
        let mut off_path = true;

        let (_, outcome) = rotate(&file, &path, &mut off_path);

        assert!(
            prev.is_file(),
            "the file the writer held must not be removed by the next rotation"
        );
        assert_eq!(
            std::fs::read_to_string(&prev).unwrap(),
            "grown\n",
            "the retained file must not be truncated either"
        );
        assert!(path.is_file(), "logging must continue in a file on disk");
        assert!(
            matches!(outcome, Rotated::FreshFile),
            "the rotation must recover the canonical path"
        );
        assert!(!off_path, "the handle names the canonical path again");

        // A line written through the re-pointed handle lands in that file.
        {
            let mut guard = lock(&file);
            let handle = guard.as_mut().expect("the writer kept a handle");
            writeln!(handle, "after the recovery").unwrap();
            handle.flush().unwrap();
        }
        assert!(
            std::fs::read_to_string(&path).is_ok_and(|text| text.contains("after the recovery")),
            "the line after the second rotation must be readable from disk"
        );
    }

    #[test]
    fn a_rotation_notice_reaches_the_ring_without_the_logger() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");

        let handle = handle();
        handle.shared.push(String::from("[00:00:00] first"));
        handle.attach_file(&path).unwrap();
        let filler = "x".repeat(5 * 1024 * 1024 + 1024);
        handle.shared.push(format!("[00:00:01] giant {filler}"));
        assert!(wait_for_line(&path, "giant"));

        deny_dir_writes(dir.path());
        handle
            .shared
            .push(String::from("[00:00:02] after the lock"));
        assert!(wait_for_line(&path, "after the lock"));

        let deadline = Instant::now() + Duration::from_secs(5);
        let reported = loop {
            let (lines, _) = handle.lines_since(0);
            if lines.iter().any(|line| line.contains("truncated in place")) {
                break true;
            }
            if Instant::now() > deadline {
                break false;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(
            reported,
            "a rotation problem must still reach the log pane without the writer logging"
        );
    }

    /// While the writer rotates it must not touch the shared logger: a warning
    /// from there takes the ring lock `attach_file` holds across its `join`, so
    /// re-attaching during a failed rotation used to deadlock.
    #[test]
    fn reattaching_while_a_rotation_fails_does_not_deadlock() {
        // The global logger is what a writer-thread `log` call would re-enter;
        // holding its ring makes the hazard deterministic instead of a race.
        let global = init();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");

        let handle = handle();
        handle.shared.push(String::from("[00:00:00] first"));
        handle.attach_file(&path).unwrap();
        let filler = "x".repeat(5 * 1024 * 1024 + 1024);
        handle.shared.push(format!("[00:00:01] giant {filler}"));
        assert!(wait_for_line(&path, "giant"));

        // A handle that does not share deletion refuses the rename, so the
        // next oversized line runs into a failing rotation.
        let locked = File::options()
            .read(true)
            .share_mode(SHARE_READ_WRITE)
            .open(&path)
            .unwrap();

        let ring = lock(&global.shared.ring);
        handle
            .shared
            .push(String::from("[00:00:02] after the lock"));

        let (tx, rx) = mpsc::channel();
        let attaching = handle.clone();
        let reattached = dir.path().join("reattached.log");
        std::thread::spawn(move || {
            let _ = tx.send(attaching.attach_file(&reattached));
        });

        let attached = rx.recv_timeout(Duration::from_secs(20));
        drop(ring);
        let attached = attached.expect(
            "attach_file hung: the log writer waited for a lock the attach holds across its join",
        );
        attached.expect("re-attaching must replace the writer");
        drop(locked);
    }

    #[test]
    fn a_locked_log_keeps_logging_by_appending() {
        // An AV scan or an editor holding the old log without delete sharing
        // blocks the rotation; the session must still log to the file.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");
        std::fs::write(&path, "[00:00:00] last session\n").unwrap();
        let locked = File::options()
            .read(true)
            .share_mode(SHARE_READ_WRITE)
            .open(&path)
            .unwrap();

        let handle = handle();
        handle.shared.push(String::from("[00:00:01] this session"));
        handle
            .attach_file(&path)
            .expect("a failed rotation must not cost the log file");
        handle.shared.push(String::from("[00:00:02] later"));
        assert!(wait_for_line(&path, "later"));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("[00:00:00] last session"), "{text}");
        assert!(text.contains("this session"), "{text}");
        drop(locked);
    }

    #[test]
    fn panic_line_goes_through_the_shared_file_handle() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");

        let handle = handle();
        handle.shared.push(String::from("[00:00:00] before"));
        handle.attach_file(&path).unwrap();
        // The panic hook's write path, called directly: the MessageBox is
        // never triggered here.
        handle
            .shared
            .push_panic(String::from("[00:00:01] PANIC: test explosion"));
        handle.shared.push(String::from("[00:00:02] after"));

        assert!(
            wait_for_line(&path, "[00:00:02] after"),
            "the writer thread never appended the line after the panic"
        );
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("[00:00:01] PANIC: test explosion"),
            "the panic line is missing from the file: {text}"
        );
        // The panic line also lands in the ring for the UI pane.
        let (lines, _) = handle.lines_since(1);
        assert!(
            lines
                .iter()
                .any(|line| line.contains("PANIC: test explosion"))
        );
    }

    #[test]
    fn init_installs_one_logger_shared_by_all_callers() {
        let handles: Vec<LogHandle> = (0..4)
            .map(|_| std::thread::spawn(init).join().unwrap())
            .collect();

        let first = Arc::as_ptr(&handles[0].shared);
        for handle in &handles {
            assert!(std::ptr::eq(first, Arc::as_ptr(&handle.shared)));
        }

        log::info!("init probe line");
        let (lines, _) = handles[0].lines_since(0);
        assert!(
            lines.iter().any(|line| line.ends_with("init probe line")),
            "global logger did not buffer its own record: {lines:?}"
        );
        assert!(lines.iter().all(|line| line.starts_with('[')));
    }
}
