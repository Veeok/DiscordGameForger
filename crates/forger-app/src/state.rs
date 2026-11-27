//! UI-independent application state and the actions behind every control.
//!
//! Log messages keep the wording of the original C# app.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use forger_core::catalog::Catalog;
use forger_core::config::{self, PRODUCT_NAME};
use forger_core::search;
use forger_core::spoof_path::{self, SelectError};
use forger_core::stub::{self, Installed};
use forger_core::supervisor::{Event, Row, Supervisor};
use forger_core::update::UpdateStatus;
use log::{error, info, warn};

pub const LOADING_LINES: [&str; 3] = ["Loading...", "This can", "take a second."];
pub const DETAILS_PLACEHOLDER: &str = "Make a selection on the left to display details.";
pub const UNEXPECTED_ERROR: &str = "An unexpected error occurred. View logs for more details.";
pub const NO_VALID_PATH_TITLE: &str = "No Valid Game Path";
pub const NO_VALID_PATH_TEXT: &str = "No valid game paths were detected.\n\nPlease open a Github issue if this is unexpected.\nOpen Github issues page?";
const POLL_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    Message(String),
    /// Yes/No dialog offering to open the GitHub issues page.
    NoValidPath,
}

/// Results of the background startup work.
pub enum StartupMsg {
    Version(Result<UpdateStatus, String>),
    Catalog(Result<Catalog, String>),
}

pub struct AppState {
    pub catalog: Option<Catalog>,
    pub loading: bool,
    pub query: String,
    /// Catalog indices matching `query`, in catalog order.
    pub filtered: Vec<usize>,
    pub selected_game: Option<usize>,
    pub details: String,
    pub rows: Vec<Row>,
    pub selected_row: Option<usize>,
    pub auto_stop: bool,
    pub log_shown: bool,
    /// Latest version when it is newer than this build.
    pub update_available: Option<String>,
    pub dialog: Option<Dialog>,
    games_dir: PathBuf,
    stub_path: Option<PathBuf>,
    supervisor: Option<Supervisor>,
    next_poll: Instant,
}

impl AppState {
    pub fn new(
        games_dir: PathBuf,
        stub_path: Option<PathBuf>,
        supervisor: Option<Supervisor>,
    ) -> Self {
        Self {
            catalog: None,
            loading: true,
            query: String::new(),
            filtered: Vec::new(),
            selected_game: None,
            details: DETAILS_PLACEHOLDER.to_owned(),
            rows: Vec::new(),
            selected_row: None,
            auto_stop: false,
            log_shown: false,
            update_available: None,
            dialog: None,
            games_dir,
            stub_path,
            supervisor,
            next_poll: Instant::now(),
        }
    }

    pub fn handle(&mut self, msg: StartupMsg) {
        match msg {
            StartupMsg::Version(Ok(UpdateStatus::UpToDate)) => {
                info!("Latest version of {PRODUCT_NAME} in use.");
            }
            StartupMsg::Version(Ok(UpdateStatus::Available { latest })) => {
                info!(
                    "A new version of {PRODUCT_NAME} is available, please update to the latest version.\nThis version will keep working."
                );
                self.update_available = Some(latest);
            }
            StartupMsg::Version(Err(e)) => warn!("Failed to check version: {e}"),
            StartupMsg::Catalog(Ok(catalog)) => self.set_catalog(catalog),
            StartupMsg::Catalog(Err(e)) => {
                error!("Failed to load games: {e}");
                self.dialog = Some(Dialog::Message(format!("Failed to load games: {e}")));
                self.loading = false;
            }
        }
    }

    pub fn set_catalog(&mut self, catalog: Catalog) {
        if catalog.is_empty() {
            info!("No games were returned from the Discord API.");
        } else {
            info!("Loaded {} detectable games.", catalog.source_count());
        }
        self.catalog = Some(catalog);
        self.loading = false;
        self.apply_query();
    }

    /// Re-filters the games list; call after `query` changes.
    pub fn apply_query(&mut self) {
        self.filtered = match &self.catalog {
            Some(catalog) => search::filter(catalog, &self.query),
            None => Vec::new(),
        };
    }

    pub fn game_name(&self, index: usize) -> &str {
        self.catalog
            .as_ref()
            .and_then(|c| c.get(index))
            .map_or("", |g| g.name.as_str())
    }

    pub fn select_game(&mut self, index: usize) {
        let Some(game) = self.catalog.as_ref().and_then(|c| c.get(index)) else {
            return;
        };
        self.selected_game = Some(index);
        info!("Selected game: {}", game.name);
        self.details = search::details_text(game);
        if game.executables.is_empty() {
            info!("No Windows executables found for {}.", game.name);
        } else {
            info!(
                "Found {} Windows executable path(s) for {}.",
                game.win32_executables().count(),
                game.name
            );
        }
    }

    pub fn can_start(&self) -> bool {
        !self.loading
    }

    pub fn start_selected(&mut self) {
        let Some(game) = self
            .selected_game
            .and_then(|i| self.catalog.as_ref()?.get(i))
        else {
            info!("Start clicked, but no game is selected.");
            return;
        };
        let (id, name) = (game.id.clone(), game.name.clone());
        let Some(supervisor) = self.supervisor.as_mut() else {
            error!("Cannot start {name}: the process supervisor is unavailable.");
            self.dialog = Some(Dialog::Message(UNEXPECTED_ERROR.to_owned()));
            return;
        };
        if supervisor.contains(&id) {
            info!("{name} is already running.");
            return;
        }
        if game.executables.is_empty() {
            info!("Cannot start {name}: no executable list found.");
            return;
        }
        let target = match spoof_path::select_launch_target(&self.games_dir, game) {
            Ok(target) => target,
            Err(SelectError::NoWin32Executable) => {
                info!("Cannot start {name}: no Windows executable found.");
                return;
            }
            Err(SelectError::NoValidPath) => {
                info!("No valid executable path found for {name}.");
                self.dialog = Some(Dialog::NoValidPath);
                return;
            }
        };
        let Some(stub_path) = self.stub_path.as_ref() else {
            error!("Cannot start {name}: the spoof stub could not be installed.");
            self.dialog = Some(Dialog::Message(UNEXPECTED_ERROR.to_owned()));
            return;
        };

        match stub::install_spoof_exe(stub_path, &target.exe_path) {
            Ok(report) => {
                if let Some(dir) = &report.created_dir {
                    info!("Created spoof folder: {}", dir.display());
                }
                if report.exe == Installed::Created {
                    info!("Created spoof executable: {}", target.exe_path.display());
                }
            }
            Err(e) => {
                error!(
                    "Failed to create spoof executable {}: {e}",
                    target.exe_path.display()
                );
                self.dialog = Some(Dialog::Message(UNEXPECTED_ERROR.to_owned()));
                return;
            }
        }

        match supervisor.spawn(&id, &name, &target.exe_path, &target.args) {
            Ok(_) => {
                info!("Started spoofing {name}.");
                self.refresh_rows();
                self.selected_row = Some(self.rows.len().saturating_sub(1));
            }
            Err(e) => {
                error!("Failed to start spoof process for {name}: {e}");
                self.dialog = Some(Dialog::Message(UNEXPECTED_ERROR.to_owned()));
            }
        }
    }

    pub fn stop_selected(&mut self) {
        let (Some(index), Some(supervisor)) = (self.selected_row, self.supervisor.as_mut()) else {
            info!("Stop clicked, but no running game is selected.");
            return;
        };
        if let Some(name) = supervisor.stop(index) {
            info!("Stopped spoofing {name}.");
        }
        self.refresh_rows();
    }

    pub fn set_auto_stop(&mut self, enabled: bool) {
        self.auto_stop = enabled;
        if let Some(supervisor) = self.supervisor.as_mut() {
            supervisor.set_auto_stop(enabled.then_some(config::AUTO_STOP_AFTER));
        }
        info!(
            "Auto stop after 20 minutes {}.",
            if enabled { "enabled" } else { "disabled" }
        );
    }

    /// Reaps exited spoofs and refreshes timers at most once per second.
    pub fn tick(&mut self, now: Instant) {
        if now < self.next_poll {
            return;
        }
        self.next_poll = now + POLL_INTERVAL;
        let Some(supervisor) = self.supervisor.as_mut() else {
            return;
        };
        for event in supervisor.poll() {
            match event {
                Event::Exited { name, .. } => info!("Spoof process exited for {name}."),
                Event::AutoStopped { name } => info!("Auto-stopped {name} after 20 minutes."),
            }
        }
        self.refresh_rows();
    }

    pub fn has_running(&self) -> bool {
        !self.rows.is_empty()
    }

    pub fn shutdown(&mut self) {
        if let Some(supervisor) = self.supervisor.as_mut() {
            supervisor.stop_all();
        }
        self.rows.clear();
    }

    fn refresh_rows(&mut self) {
        if let Some(supervisor) = &self.supervisor {
            self.rows = supervisor.rows();
        }
        if self.selected_row.is_some_and(|i| i >= self.rows.len()) {
            self.selected_row = None;
        }
    }

    pub fn issues_url() -> &'static str {
        config::GITHUB_ISSUES_URL
    }
}
