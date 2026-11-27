//! Discord Game Forger: spoof Discord-detectable games by running a placeholder
//! process under the game's executable name.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod state;
mod theme;
#[cfg(test)]
mod ui_tests;

use std::path::PathBuf;

use eframe::egui;
use forger_core::config::{self, PRODUCT_NAME};
use forger_core::data_root::{self, Resolved};
use forger_core::logging::{self, LogHandle};
use forger_core::stub;
use forger_core::supervisor::Supervisor;
use log::{error, info, warn};

use crate::state::AppState;

/// The spoof stub built by `build.rs` from the `forger-stub` crate.
const STUB_BYTES: &[u8] = include_bytes!(env!("DGF_STUB_PATH"));
const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
const LOG_FILE_NAME: &str = "forger.log";

fn main() {
    let logs = logging::init();
    info!("Welcome to {PRODUCT_NAME}");
    info!("{}", config::GITHUB_URL);

    let state = setup(&logs);
    if let Err(e) = run(state, logs) {
        error!("Failed to open the window: {e}");
        show_fatal(&format!(
            "{PRODUCT_NAME} could not open its window.\n\n{e}\n\nThe graphics driver must support OpenGL 3."
        ));
    }
}

/// Folders, log file, stub and supervisor. Failures are logged and surface later as
/// dialogs when the user presses Start, so the window always opens.
fn setup(logs: &LogHandle) -> AppState {
    info!("Setting up application folders...");
    let resolved = match data_root::resolve_default() {
        Ok(resolved) => resolved,
        Err(e) => {
            error!("Failed during setup: {e}");
            return AppState::new(PathBuf::new(), None, supervisor());
        }
    };
    let Resolved {
        dirs,
        created,
        fell_back,
    } = resolved;

    let log_file = dirs.logs.join(LOG_FILE_NAME);
    match std::fs::create_dir_all(&dirs.logs).and_then(|()| logs.attach_file(&log_file)) {
        Ok(()) => logging::install_panic_hook(log_file),
        Err(e) => warn!("Could not open the log file {}: {e}", log_file.display()),
    }

    if fell_back {
        info!(
            "The application folder is not writable; using {}",
            dirs.root.display()
        );
    }
    for dir in &created {
        if *dir == dirs.bin {
            info!("Created bin folder: {}", dir.display());
        } else if *dir == dirs.games {
            info!("Created games folder: {}", dir.display());
        } else {
            info!("Created folder: {}", dir.display());
        }
    }

    let stub_path = match stub::ensure_stub(&dirs.bin, STUB_BYTES) {
        Ok(path) => Some(path),
        Err(e) => {
            error!(
                "Failed to install the spoof stub in {}: {e}",
                dirs.bin.display()
            );
            None
        }
    };
    AppState::new(dirs.games, stub_path, supervisor())
}

fn supervisor() -> Option<Supervisor> {
    Supervisor::new()
        .map_err(|e| error!("Failed to create the process supervisor: {e}"))
        .ok()
}

fn run(state: AppState, logs: LogHandle) -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(PRODUCT_NAME)
        .with_inner_size(app::WINDOW_SIZE)
        .with_resizable(false)
        .with_maximize_button(false);
    match eframe::icon_data::from_png_bytes(ICON_PNG) {
        Ok(icon) => viewport = viewport.with_icon(icon),
        Err(e) => warn!("Could not decode the window icon: {e}"),
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        PRODUCT_NAME,
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::ForgerApp::new(&cc.egui_ctx, state, logs)))
        }),
    )
}

/// Native message box for failures that happen before or instead of the egui window.
fn show_fatal(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (text, caption) = (wide(message), wide(PRODUCT_NAME));
    // SAFETY: both buffers are NUL-terminated UTF-16 and outlive the call; a null owner
    // window is allowed.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}
