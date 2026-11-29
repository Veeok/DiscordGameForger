//! Discord Game Forger: spoof Discord-detectable games by running a placeholder
//! process under the game's executable name.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod prefs;
mod state;
mod theme;
#[cfg(test)]
mod ui_tests;

use eframe::egui;
use forger_core::config::{self, PRODUCT_NAME};
use forger_core::data_root::{self, Resolved};
use forger_core::instance;
use forger_core::logging::{self, LogHandle};
use forger_core::stub;
use forger_core::supervisor::Supervisor;
use log::{error, info, warn};

use crate::state::{AppDirs, AppState};

const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
const LOG_FILE_NAME: &str = "forger.log";

fn main() {
    // The panic hook goes in first so every later failure is recorded (C16).
    let logs = logging::init();
    logging::install_panic_hook();

    // One instance per session; a second launch focuses the first (C17). The
    // guard lives until the process exits.
    let _instance = match instance::acquire(instance::MUTEX_NAME) {
        Ok(Some(guard)) => Some(guard),
        Ok(None) => {
            info!("{PRODUCT_NAME} is already running; focusing the existing window.");
            if !instance::focus_existing(PRODUCT_NAME) {
                warn!("The running {PRODUCT_NAME} window could not be found.");
            }
            return;
        }
        Err(e) => {
            warn!("Could not take the single-instance mutex: {e}");
            None
        }
    };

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

/// Folders, log file, stub and supervisor. Failures are logged and surface later
/// as status-bar notices when the user presses Start, so the window always opens.
fn setup(logs: &LogHandle) -> AppState {
    info!("Setting up application folders...");
    let resolved = match data_root::resolve_default() {
        Ok(resolved) => resolved,
        Err(e) => {
            error!("Failed during setup: {e}");
            // Nothing is startable without the data root. Never fall back to an
            // empty or relative path: the catalog still needs a writable folder,
            // and Start stays disabled with the reason in the status bar (A4).
            let cache = std::env::temp_dir()
                .join(config::DATA_DIR_NAME)
                .join("cache");
            let root = cache.parent().unwrap_or(&cache).to_path_buf();
            return AppState::unstartable(
                AppDirs::new(root.join("games"), root.join("bin"), cache),
                supervisor(),
                format!("Cannot start games: the application folder could not be resolved: {e}"),
            );
        }
    };
    let Resolved {
        dirs,
        created,
        fell_back,
    } = resolved;

    let log_file = dirs.logs.join(LOG_FILE_NAME);
    if let Err(e) = std::fs::create_dir_all(&dirs.logs).and_then(|()| logs.attach_file(&log_file)) {
        warn!("Could not open the log file {}: {e}", log_file.display());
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

    let cache_dir = dirs.root.join("cache");
    if let Err(e) = std::fs::create_dir_all(&cache_dir) {
        warn!(
            "Could not create the cache folder {}: {e}",
            cache_dir.display()
        );
    }

    let stub_path = match stub::ensure_stub(&dirs.bin, app::STUB_BYTES) {
        Ok(path) => Some(path),
        Err(e) => {
            error!(
                "Failed to install the spoof stub in {}: {e}",
                dirs.bin.display()
            );
            None
        }
    };
    AppState::new(
        AppDirs::new(dirs.games, dirs.bin, cache_dir),
        stub_path,
        supervisor(),
    )
}

fn supervisor() -> Option<Supervisor> {
    Supervisor::new()
        .map_err(|e| error!("Failed to create the process supervisor: {e}"))
        .ok()
}

fn run(mut state: AppState, logs: LogHandle) -> eframe::Result {
    if let Some(root) = state.cache_dir().parent() {
        state.prefs = crate::prefs::Prefs::load(&root.join("preferences.json"));
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(PRODUCT_NAME)
        .with_inner_size(app::WINDOW_SIZE)
        .with_min_inner_size(app::MIN_WINDOW_SIZE)
        .with_resizable(true)
        .with_maximize_button(true);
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
            dark_title_bar(cc);
            Ok(Box::new(app::ForgerApp::new(&cc.egui_ctx, state, logs)))
        }),
    )
}

/// Dark caption bar to match the dark UI. winit's theme request is ignored on current
/// Windows 11 builds, so ask DWM directly.
fn dark_title_bar(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};

    let Ok(handle) = cc.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(window) = handle.as_raw() else {
        return;
    };
    let enabled: i32 = 1;
    // SAFETY: `window.hwnd` is this app's live top-level window; the BOOL value outlives
    // the call and its size is passed alongside it.
    let result = unsafe {
        DwmSetWindowAttribute(
            window.hwnd.get() as _,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            std::ptr::from_ref(&enabled).cast(),
            size_of::<i32>() as u32,
        )
    };
    if result != 0 {
        warn!("Could not enable the dark title bar (HRESULT {result:#x}).");
    }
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
