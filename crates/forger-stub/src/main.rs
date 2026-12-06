//! Placeholder process launched under a game's executable name.
//!
//! Shows a small dark window (Discord only surfaces games that have one) titled
//! with the game name passed as the first argument, and idles in a blocking
//! message loop. Any further arguments are ignored but stay on the command line,
//! which is what Discord inspects for `>` executable entries.
//!
//! The window is shown off every monitor as a tool window, with
//! `SW_SHOWNOACTIVATE`: Discord still detects it, while the user never sees it,
//! finds no taskbar or Alt+Tab entry, and never loses focus to it.

#![windows_subsystem = "windows"]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, Ordering};

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DEFAULT_GUI_FONT, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetStockObject, HBRUSH, PAINTSTRUCT, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    MSG, PostQuitMessage, RegisterClassW, SW_SHOWNOACTIVATE, ShowWindow, TranslateMessage,
    UnregisterClassW, WM_CLOSE, WM_DESTROY, WM_PAINT, WNDCLASSW, WS_CAPTION, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

/// Window position far outside any monitor layout (the coordinate Windows itself
/// uses for minimised windows).
const OFF_SCREEN: i32 = -32000;

/// Window background, Discord's own dark grey (`rgb(17, 24, 39)`).
const BACKGROUND: COLORREF = rgb(17, 24, 39);
/// Text colour, light slate (`rgb(226, 232, 240)`).
const FOREGROUND: COLORREF = rgb(226, 232, 240);

/// Packs an RGB triple into a `COLORREF` (`0x00BBGGRR`).
const fn rgb(red: u32, green: u32, blue: u32) -> COLORREF {
    red | (green << 8) | (blue << 16)
}

/// Class brush, freed after the message loop ends.
static CLASS_BRUSH: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
/// The game name as UTF-16, set once before the window is created.
static GAME_NAME: OnceLock<Vec<u16>> = OnceLock::new();

/// Second line, constant for every spoof.
const HINT: &str = "Close this window or press Stop in Discord Game Forger";

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// `Spoofing <game> for Discord`, as UTF-16 without a terminator.
fn title_line() -> Vec<u16> {
    let mut line: Vec<u16> = "Spoofing ".encode_utf16().collect();
    if let Some(name) = GAME_NAME.get() {
        line.extend_from_slice(name);
    }
    line.extend(" for Discord".encode_utf16());
    line
}

/// Draws the background and the two explanatory lines.
///
/// `hdc` comes from `BeginPaint`, so the caller owns the matching `EndPaint`.
fn paint(hwnd: HWND, hdc: windows_sys::Win32::Graphics::Gdi::HDC) {
    // SAFETY: a zeroed RECT is the documented "empty rectangle" value and is
    // filled in place by GetClientRect for our own window.
    let mut client: RECT = unsafe { std::mem::zeroed() };
    // SAFETY: hwnd is the window being painted and `client` is a valid out pointer.
    unsafe { GetClientRect(hwnd, &mut client) };

    let brush: HBRUSH = CLASS_BRUSH.load(Ordering::Relaxed);
    // SAFETY: the device context is live for this paint message, the rectangle and
    // brush are both valid, and the buffer `title` outlives every call below.
    unsafe {
        if !brush.is_null() {
            FillRect(hdc, &client, brush);
        }
        SelectObject(hdc, GetStockObject(DEFAULT_GUI_FONT));
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, FOREGROUND);

        let title = title_line();
        let mut title_rect = RECT {
            left: client.left + 16,
            top: client.top + 22,
            right: (client.right - 16).max(client.left + 16),
            bottom: client.top + 52,
        };
        DrawTextW(
            hdc,
            title.as_ptr(),
            title.len() as i32,
            &mut title_rect,
            DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
        );

        let hint: Vec<u16> = HINT.encode_utf16().collect();
        let mut hint_rect = RECT {
            left: client.left + 16,
            top: client.top + 52,
            right: (client.right - 16).max(client.left + 16),
            bottom: (client.bottom - 10).max(client.top + 52),
        };
        DrawTextW(
            hdc,
            hint.as_ptr(),
            hint.len() as i32,
            &mut hint_rect,
            DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
        );
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_CLOSE => {
            // SAFETY: hwnd is the window this procedure was registered for.
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_PAINT => {
            // SAFETY: BeginPaint/EndPaint bracket this one paint request for our
            // own window and `ps` is fully written by BeginPaint before use.
            let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
            let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
            if !hdc.is_null() {
                paint(hwnd, hdc);
                // SAFETY: `ps` was initialised by BeginPaint for this hdc.
                unsafe { EndPaint(hwnd, &ps) };
            }
            0
        }
        WM_DESTROY => {
            // SAFETY: plain Win32 call on the window's own thread.
            unsafe { PostQuitMessage(0) };
            0
        }
        // SAFETY: forwards the unmodified message to the default procedure.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

fn main() {
    let title = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "Discord Game Forger".into());
    let name: Vec<u16> = title.encode_wide().collect();
    let _ = GAME_NAME.set(name);
    let title = wide(&title);
    let class_name = wide(OsStr::new("dgf_stub_window"));

    // SAFETY: all pointers passed below point to live, NUL-terminated buffers or are null
    // where the API allows it; the window and message loop stay on this thread.
    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let brush = CreateSolidBrush(BACKGROUND);
        CLASS_BRUSH.store(brush, Ordering::Relaxed);

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: brush,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        // Discord only counts a shown, non-layered window, but it does not need to be
        // on a monitor or on the taskbar: a tool window parked off every screen is
        // detected and never seen. The app's Stop button is the only control.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            OFF_SCREEN,
            OFF_SCREEN,
            376,
            132,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            std::process::exit(1);
        }
        // Never steal focus: the user may be typing in another application.
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let mut msg: MSG = std::mem::zeroed();
        // GetMessageW blocks, so the idle stub uses no CPU.
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        UnregisterClassW(class_name.as_ptr(), hinstance);
        if !brush.is_null() {
            DeleteObject(brush);
        }
    }
}
