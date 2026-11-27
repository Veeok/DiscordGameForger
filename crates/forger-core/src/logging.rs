//! `log` backend that tees into an in-memory ring buffer (UI) and a log file.
//!
//! The C# app appended every line to a `RichTextBox`; the UI here polls the ring
//! with [`LogHandle::lines_since`] instead of pushing from a worker thread.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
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

/// The log file is truncated back to empty once it grows past this size.
const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;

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
        let ring = lock(&self.shared.ring);
        let lines = ring
            .lines
            .iter()
            .filter(|stamped| stamped.seq > seq)
            .map(|stamped| stamped.line.clone())
            .collect();
        (lines, ring.last_seq)
    }

    /// Truncates `path` and writes everything buffered so far, then keeps
    /// appending new lines on a background thread. Re-attaching replaces the
    /// previous file (its writer thread is joined first).
    pub fn attach_file(&self, path: &Path) -> io::Result<()> {
        let ring = lock(&self.shared.ring);
        let mut sink = lock(&self.shared.sink);

        let mut file = File::create(path)?;
        for stamped in &ring.lines {
            writeln!(file, "{}", stamped.line)?;
        }
        file.flush()?;

        if let Some(previous) = sink.take() {
            drop(previous.tx);
            let _ = previous.thread.join();
        }

        let (tx, rx) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name(String::from("forger-log-writer"))
            .spawn(move || write_loop(file, rx))?;
        *sink = Some(Sink { tx, thread });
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
}

#[derive(Default)]
struct Shared {
    ring: Mutex<Ring>,
    sink: Mutex<Option<Sink>>,
}

impl Shared {
    /// Stamps a line, pushes it into the ring and queues it for the file. Lock
    /// order is ring then sink everywhere to stay deadlock-free.
    fn push(&self, line: String) {
        let mut ring = lock(&self.ring);
        ring.last_seq += 1;
        let seq = ring.last_seq;
        if ring.lines.len() == RING_CAPACITY {
            ring.lines.pop_front();
        }
        ring.lines.push_back(Stamped {
            seq,
            line: line.clone(),
        });

        let sink = lock(&self.sink);
        if let Some(sink) = sink.as_ref() {
            // The writer thread is gone only if it panicked; dropping the line
            // is better than logging from inside the logger.
            let _ = sink.tx.send(line);
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_loop(mut file: File, lines: Receiver<String>) {
    let mut size = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    while let Ok(line) = lines.recv() {
        if size > MAX_FILE_BYTES && truncate(&mut file) {
            size = 0;
        }
        if writeln!(file, "{line}").is_ok() {
            size += line.len() as u64 + 1;
        }
        let _ = file.flush();
    }
}

fn truncate(file: &mut File) -> bool {
    file.set_len(0).is_ok() && file.seek(SeekFrom::Start(0)).is_ok()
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

/// Writes one line for a panic, then shows a message box. This is sync on
/// purpose: the process may be gone a moment later.
pub fn install_panic_hook(log_file: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = panic_message(info);
        let (h, m, s) = local_time();
        append_line(
            &log_file,
            &format_line(h, m, s, &format!("PANIC: {message}")),
        );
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

fn append_line(path: &Path, line: &str) {
    if let Some(parent) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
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
    use std::time::{Duration, Instant};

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
    fn log_file_is_truncated_past_five_mebibytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");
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
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("first "),
            "file should be truncated once it grows past 5 MiB"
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
