//! Single-instance guard (named mutex) and focusing the running instance.
//!
//! The C# app showed its existing form again when launched twice; here a
//! second launch takes nothing and the first instance's window is focused.

use std::io;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, IsIconic, SW_RESTORE, SetForegroundWindow, ShowWindow,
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
/// Returns whether such a window was found.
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
    unsafe { SetForegroundWindow(hwnd) };
    true
}

fn wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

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
}
