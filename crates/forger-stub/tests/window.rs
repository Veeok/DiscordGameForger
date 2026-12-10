//! The stub's window must count for Discord yet never appear to the user.
//!
//! Measured against Discord's own log (`RunningGameStore`): a shown window that
//! sits off every monitor and is a tool window (no taskbar or Alt+Tab entry) is
//! still detected; a layered (transparent) window is not.

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
};

const STUB: &str = env!("CARGO_BIN_EXE_forger-stub");

/// Kills the stub even when an assertion fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Search {
    pid: u32,
    found: HWND,
}

unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> windows_sys::core::BOOL {
    // SAFETY: `lparam` is the `Search` passed to EnumWindows below, alive for the call.
    let search = unsafe { &mut *(lparam as *mut Search) };
    let mut pid = 0;
    // SAFETY: hwnd comes from EnumWindows and `pid` is a valid out pointer.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    // The stub's GUI thread also owns an IME window, which a loaded machine can
    // enumerate first: only the stub's own class counts.
    let mut class = [0u16; 64];
    // SAFETY: hwnd comes from EnumWindows and `class` holds 64 UTF-16 units.
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    let class = String::from_utf16_lossy(&class[..len.max(0) as usize]);
    if pid == search.pid && class == "dgf_stub_window" {
        search.found = hwnd;
        return 0;
    }
    1
}

fn window_of(pid: u32) -> Option<HWND> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let mut search = Search {
            pid,
            found: std::ptr::null_mut(),
        };
        // SAFETY: `visit` only dereferences `search`, which outlives this call.
        unsafe { EnumWindows(Some(visit), &mut search as *mut Search as LPARAM) };
        if !search.found.is_null() {
            return Some(search.found);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_window_is_shown_to_discord_but_off_screen_and_off_the_taskbar() {
    let stub = Running(
        Command::new(STUB)
            .arg("Sea of Stars")
            .spawn()
            .expect("start stub"),
    );
    let hwnd = window_of(stub.0.id()).expect("the stub opens a top-level window");
    // The window exists from CreateWindowExW; ShowWindow follows a moment later.
    let deadline = Instant::now() + Duration::from_secs(10);
    // SAFETY: hwnd is a live top-level window of the stub process.
    while unsafe { IsWindowVisible(hwnd) } == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }

    // SAFETY: hwnd is a live top-level window of the stub process.
    let (visible, ex_style) = unsafe {
        (
            IsWindowVisible(hwnd) != 0,
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
        )
    };
    assert!(visible, "Discord ignores processes without a shown window");
    assert_eq!(
        ex_style & WS_EX_LAYERED,
        0,
        "Discord ignores layered windows"
    );
    assert_ne!(
        ex_style & WS_EX_TOOLWINDOW,
        0,
        "no taskbar or Alt+Tab entry"
    );
    assert_eq!(ex_style & WS_EX_APPWINDOW, 0, "no taskbar entry");

    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: hwnd is live and `rect` is a valid out pointer.
    unsafe { GetWindowRect(hwnd, &mut rect) };
    // SAFETY: `rect` is a valid RECT; the flag makes the call return null off-screen.
    let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) };
    assert!(
        monitor.is_null(),
        "the window {:?} overlaps a monitor",
        (rect.left, rect.top, rect.right, rect.bottom)
    );
}
