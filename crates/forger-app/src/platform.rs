//! Native integration lives here; the shared UI does not call Win32.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};

pub fn font_directories() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let mut dirs = Vec::with_capacity(2);
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Microsoft/Windows/Fonts"));
        }
        dirs.push(
            std::env::var_os("WINDIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("C:\\Windows"))
                .join("Fonts"),
        );
        dirs
    }
    #[cfg(not(windows))]
    Vec::new()
}

pub fn read_font(file: &str) -> Option<Vec<u8>> {
    font_directories()
        .iter()
        .find_map(|dir| std::fs::read(dir.join(file)).ok())
}

/// A system font's bytes, read once and kept for the life of the process.
/// Fonts are never unloaded, and epaint shares static bytes where it would copy
/// owned ones, so each file is held in memory once.
pub fn read_font_static(file: &str) -> Option<&'static [u8]> {
    type Loaded = HashMap<String, Option<&'static [u8]>>;
    static FONTS: OnceLock<Mutex<Loaded>> = OnceLock::new();
    let mut fonts = FONTS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    *fonts
        .entry(file.to_owned())
        .or_insert_with(|| read_font(file).map(|bytes| &*Box::leak(bytes.into_boxed_slice())))
}

#[cfg(not(test))]
pub fn reduced_motion() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
        };
        let mut enabled: i32 = 1;
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL into this live buffer.
        let success = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                std::ptr::from_mut(&mut enabled).cast(),
                0,
            )
        };
        success != 0 && enabled == 0
    }
    #[cfg(not(windows))]
    false
}

/// Tests see motion on whatever the host says: Windows Server (the CI runner)
/// turns client-area animations off. A test of the OS setting sets the
/// `system-reduced-motion` value the UI caches instead.
#[cfg(test)]
pub fn reduced_motion() -> bool {
    false
}

pub fn dark_title_bar(cc: &eframe::CreationContext<'_>) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::Graphics::Dwm::{
            DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
        };
        let Ok(handle) = cc.window_handle() else {
            return;
        };
        let RawWindowHandle::Win32(window) = handle.as_raw() else {
            return;
        };
        let enabled: i32 = 1;
        // SAFETY: HWND belongs to the live eframe window and the BOOL outlives this call.
        let result = unsafe {
            DwmSetWindowAttribute(
                window.hwnd.get() as _,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                std::ptr::from_ref(&enabled).cast(),
                size_of::<i32>() as u32,
            )
        };
        if result != 0 {
            log::warn!("Could not enable the dark title bar (HRESULT {result:#x}).");
        }
    }
    #[cfg(not(windows))]
    let _ = cc;
}

pub fn show_fatal(message: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let wide = |s: &str| {
            s.encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>()
        };
        let (text, caption) = (wide(message), wide(forger_core::config::PRODUCT_NAME));
        // SAFETY: Both UTF-16 buffers are terminated and live throughout the call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                caption.as_ptr(),
                MB_OK | MB_ICONERROR,
            )
        };
    }
    #[cfg(not(windows))]
    log::error!("{message}");
}
