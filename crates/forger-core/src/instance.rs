//! Single-instance guard (named mutex) and focusing the running instance.
//!
//! The C# app showed its existing form again when launched twice; here a
//! second launch takes nothing and the first instance's window is focused.

use std::io;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetForegroundWindow, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
};

/// Name of the mutex that marks this instance as running (`Local\` keeps it
/// inside the current session, like the C# `Mutex(…, "…")` without `Global\`).
pub const MUTEX_NAME: &str = "Local\\DiscordGameForger";

/// Owns the instance mutex; dropping it releases the instance.
pub struct InstanceGuard {
    handle: HANDLE,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        // SAFETY: `handle` is a live mutex handle from `CreateMutexW` and is
        // closed exactly once here.
        unsafe { CloseHandle(self.handle) };
    }
}

/// Takes the named mutex. `Ok(Some(_))` means this process owns the instance;
/// `Ok(None)` means another instance already holds it. The returned guard
/// keeps the mutex for as long as it lives.
pub fn acquire(name: &str) -> io::Result<Option<InstanceGuard>> {
    let wide = wide_null(name);
    // SAFETY: `wide` is NUL-terminated and outlives the call; no security
    // attributes are needed and initial ownership is not requested, so the
    // mutex is released as soon as the handle is closed.
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
    if handle.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: no parameters; called immediately after `CreateMutexW` so no
    // other call has reset the thread's last-error value.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // SAFETY: `handle` is a live handle from `CreateMutexW`, closed once.
        unsafe { CloseHandle(handle) };
        return Ok(None);
    }
    Ok(Some(InstanceGuard { handle }))
}

/// Restores and brings to the front a top-level window titled `window_title`.
/// Returns whether the window was found and actually took the foreground:
/// `SetForegroundWindow` may be refused (Windows then only flashes the
/// taskbar button), and the caller must not be told it succeeded.
pub fn focus_existing(window_title: &str) -> bool {
    let wide = wide_null(window_title);
    // SAFETY: `wide` is NUL-terminated and outlives the call; the class name
    // is not needed when matching by window title alone.
    let hwnd = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
    if hwnd.is_null() {
        return false;
    }
    // SAFETY: `hwnd` is a live window handle just returned by `FindWindowW`.
    if unsafe { IsIconic(hwnd) } != 0 {
        unsafe { ShowWindow(hwnd, SW_RESTORE) };
    }
    // SAFETY: `hwnd` is a live window handle just returned by `FindWindowW`.
    if unsafe { GetForegroundWindow() } == hwnd {
        return true;
    }
    // SAFETY: `hwnd` is a live window handle just returned by `FindWindowW`.
    let activated = unsafe { SetForegroundWindow(hwnd) };
    activated != 0
}

fn wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow,
    };

    // Minimal self-declared FFI for the test window: `RegisterClassW` and
    // `WNDCLASSW` are feature-gated behind `Win32_Graphics_Gdi` in
    // windows-sys, which this crate does not enable.
    #[repr(C)]
    struct TestWndClass {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: *mut core::ffi::c_void,
        h_icon: *mut core::ffi::c_void,
        h_cursor: *mut core::ffi::c_void,
        hbr_background: *mut core::ffi::c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(lpwndclass: *const TestWndClass) -> u16;
    }

    /// Tests share one process, so every mutex name must be unique.
    fn unique_name(tag: &str) -> String {
        static COUNTER: AtomicU32 = AtomicU32::new(0);
        format!(
            "Local\\DGF-test-{}-{}-{tag}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        )
    }

    #[test]
    fn acquire_returns_the_guard_once_then_none_until_dropped() {
        let name = unique_name("once");
        let first = acquire(&name).unwrap();
        assert!(first.is_some(), "the first acquire must take the mutex");
        assert!(
            acquire(&name).unwrap().is_none(),
            "a second acquire in the same process must see ERROR_ALREADY_EXISTS"
        );
        drop(first);
        assert!(
            acquire(&name).unwrap().is_some(),
            "dropping the guard must release the mutex"
        );
    }

    #[test]
    fn guards_are_independent_and_released_on_drop() {
        let name = unique_name("independent");
        let held = acquire(&name).unwrap().unwrap();
        let other = acquire(&unique_name("independent")).unwrap().unwrap();
        drop(other);
        assert!(acquire(&name).unwrap().is_none());
        drop(held);
        assert!(acquire(&name).unwrap().is_some());
    }

    #[test]
    fn focus_existing_returns_false_without_a_window() {
        assert!(!focus_existing("Discord Game Forger - no such window"));
    }

    unsafe extern "system" fn test_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: forwarding to the default procedure with the parameters we
        // received.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// The returned flag must equal whether the window really ended up in the
    /// foreground, not an unconditional `true`. Whether `SetForegroundWindow`
    /// is granted depends on the caller's foreground state, so the assertion
    /// compares the result with the observed outcome instead of a constant.
    #[test]
    fn focus_existing_reports_whether_the_window_took_the_foreground() {
        static CLASS_COUNTER: AtomicU32 = AtomicU32::new(0);
        let class_name = format!(
            "DGF-focus-{}-{}",
            std::process::id(),
            CLASS_COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        let title = format!("{class_name} window");
        let class_wide = wide_null(&class_name);
        let title_wide = wide_null(&title);

        let class = TestWndClass {
            style: 0,
            lpfn_wnd_proc: Some(test_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: std::ptr::null_mut(),
            h_icon: std::ptr::null_mut(),
            h_cursor: std::ptr::null_mut(),
            hbr_background: std::ptr::null_mut(),
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_wide.as_ptr(),
        };
        // SAFETY: both buffers are NUL-terminated and outlive the call; the
        // class is used only by this test's window.
        let atom = unsafe { RegisterClassW(&class) };
        assert_ne!(atom, 0, "RegisterClassW failed");

        // SAFETY: the class was just registered and all buffers outlive the
        // call; the window is created hidden (no WS_VISIBLE).
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_wide.as_ptr(),
                title_wide.as_ptr(),
                0,
                0,
                0,
                10,
                10,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        assert!(!hwnd.is_null(), "CreateWindowExW failed");

        let focused = focus_existing(&title);
        // SAFETY: no parameters; called right after the focus attempt.
        let in_foreground = unsafe { GetForegroundWindow() } == hwnd;
        assert_eq!(
            focused, in_foreground,
            "focus_existing must report the real SetForegroundWindow outcome"
        );
        // SAFETY: `hwnd` is a window created by this thread in this test.
        let _ = unsafe { DestroyWindow(hwnd) };
    }
}
