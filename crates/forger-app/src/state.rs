//! UI-independent application state and the actions behind every control.
//!
//! Log messages keep the wording of the original C# app. Everything here is
//! testable without a window: the UI only reads these fields and calls these
//! methods.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use forger_core::cache::{CatalogSource, LoadedCatalog};
use forger_core::catalog::Catalog;
use forger_core::config::{self, PRODUCT_NAME};
use forger_core::model::{Executable, Game};
use forger_core::search;
use forger_core::spoof_path::{self, SelectError};
use forger_core::stub::{self, Installed};
use forger_core::supervisor::{Event, Row, Supervisor};
use forger_core::update::UpdateStatus;
use log::{error, info, warn};

pub const DETAILS_PLACEHOLDER: &str = "Make a selection on the left to display details.";
pub const LOADING_TEXT: &str = "Loading Discord's game list…";
pub const NO_VALID_PATH_TITLE: &str = "No Valid Game Path";
pub const NO_VALID_PATH_TEXT: &str = "No valid game paths were detected.\n\nPlease open a Github issue if this is unexpected.\nOpen Github issues page?";
/// How long an informational notice stays visible: the prototype's toast is
/// removed after 2.2 s (`toast()` in the script), so the toast and the state agree (C08).
pub const NOTICE_TTL: Duration = Duration::from_millis(2200);
/// `.toast { transition: .18s }`: the pill fades out after its life, so the notice
/// is kept until the fade has finished.
pub const NOTICE_FADE: Duration = Duration::from_millis(180);
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// The game-list control (`setListStatus` in the prototype).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListState {
    /// The first load at startup: the markup's own copy, nothing to press.
    Connecting,
    /// A check the user asked for is running.
    Checking,
    /// Discord could not be reached, or the check the user asked for failed.
    Error,
    /// The saved list is in use and no check has succeeded yet.
    Saved,
    /// The list was checked against Discord.
    Ok,
}

/// Where the app keeps its files; the UI only needs the cache for a retry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppDirs {
    pub games: PathBuf,
    pub bin: PathBuf,
    pub cache: PathBuf,
}

impl AppDirs {
    pub fn new(games: PathBuf, bin: PathBuf, cache: PathBuf) -> Self {
        Self { games, bin, cache }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

/// One line of the status bar. `Info` clears itself after [`NOTICE_TTL`].
#[derive(Debug, Clone)]
pub struct Notice {
    pub level: Level,
    pub text: String,
    pub at: Instant,
}

/// Results of the background startup work; each thread sends its own message.
pub enum StartupMsg {
    Version(Result<UpdateStatus, String>),
    Catalog(Result<LoadedCatalog, String>),
    /// The spoof stub, installed off the startup path.
    Stub(Result<PathBuf, String>),
}

pub struct AppState {
    pub prefs: crate::prefs::Prefs,
    pub settings_open: bool,
    pub running_open: bool,
    pub activity_open: bool,
    pub custom_goal_open: bool,
    /// "Stop running games?" is showing: a close was asked for while games run.
    pub close_confirm_open: bool,
    /// The user confirmed closing, so the next close request goes through.
    pub quitting: bool,
    goal_starts: std::collections::BTreeMap<String, Instant>,
    pub catalog: Option<Catalog>,
    pub loading: bool,
    /// Why the last catalog load failed; the list offers a retry instead of a dialog.
    pub catalog_error: Option<String>,
    pub source: Option<CatalogSource>,
    pub source_age: Option<Duration>,
    /// When the catalog result arrived, so "checked … ago" keeps counting.
    pub source_at: Option<Instant>,
    /// The running load was asked for from the status bar or the Retry button.
    pub manual_check: bool,
    /// The last check the user asked for kept the saved list: Discord was offline.
    pub check_failed: bool,
    /// `listNote`: what the last check the user asked for added.
    pub list_note: Option<String>,
    pub query: String,
    /// Catalog indices matching `query`, in catalog order.
    pub filtered: Vec<usize>,
    /// The normalized query `filtered` holds the results of, so typing can
    /// narrow them instead of scanning the whole catalog again.
    filtered_needle: Option<String>,
    /// Id of the selected game, never an index (C01).
    pub selected_game: Option<String>,
    /// Where `selected_game` was last found in the catalog; checked against the
    /// id before use, so a stale value only costs a scan.
    selected_hint: Option<usize>,
    pub details: String,
    pub rows: Vec<Row>,
    /// Id of the selected running row, never an index (C01).
    pub selected_running: Option<String>,
    /// Latest version when it is newer than this build.
    pub update_available: Option<String>,
    pub notice: Option<Notice>,
    pub no_valid_path_dialog: bool,
    /// Set when the data folders could not be resolved: nothing can be started
    /// and the reason is shown as a notice (A4).
    start_blocked: Option<String>,
    /// True while the status-bar notice describes a catalog load failure, so the
    /// next successful load clears it (A2).
    catalog_error_notice: bool,
    dirs: AppDirs,
    stub_path: Option<PathBuf>,
    supervisor: Option<Supervisor>,
    next_poll: Instant,
    retry_requested: bool,
}

impl AppState {
    pub fn new(dirs: AppDirs, stub_path: Option<PathBuf>, supervisor: Option<Supervisor>) -> Self {
        Self {
            prefs: crate::prefs::Prefs::default(),
            settings_open: false,
            running_open: false,
            activity_open: false,
            custom_goal_open: false,
            close_confirm_open: false,
            quitting: false,
            goal_starts: std::collections::BTreeMap::new(),
            catalog: None,
            loading: true,
            catalog_error: None,
            source: None,
            source_age: None,
            source_at: None,
            manual_check: false,
            check_failed: false,
            list_note: None,
            query: String::new(),
            filtered: Vec::new(),
            filtered_needle: None,
            selected_game: None,
            selected_hint: None,
            details: DETAILS_PLACEHOLDER.to_owned(),
            rows: Vec::new(),
            selected_running: None,
            update_available: None,
            notice: None,
            no_valid_path_dialog: false,
            start_blocked: None,
            catalog_error_notice: false,
            dirs,
            stub_path,
            supervisor,
            next_poll: Instant::now(),
            retry_requested: false,
        }
    }

    /// A state for an unresolved data root: the catalog still loads into
    /// `cache_dir`, but Start stays disabled and the reason is a visible notice
    /// (A4). No path is empty or relative.
    pub fn unstartable(
        dirs: AppDirs,
        supervisor: Option<Supervisor>,
        reason: impl Into<String>,
    ) -> Self {
        let reason = reason.into();
        let mut state = Self::new(dirs, None, supervisor);
        error!("{reason}");
        state.start_blocked = Some(reason.clone());
        state.set_notice(Level::Error, reason);
        state
    }

    pub fn cache_dir(&self) -> &Path {
        &self.dirs.cache
    }

    /// Where the spoof stub is installed, once it is.
    #[cfg(test)]
    pub fn stub_path(&self) -> Option<&Path> {
        self.stub_path.as_deref()
    }

    /// The folder to install the stub into, when it is not installed yet and
    /// games can be started at all.
    pub fn stub_to_install(&self) -> Option<PathBuf> {
        (self.stub_path.is_none() && self.start_blocked.is_none()).then(|| self.dirs.bin.clone())
    }

    /// The folder that holds the settings, logs, cache and game copies.
    pub fn data_root(&self) -> &Path {
        self.dirs.cache.parent().unwrap_or(&self.dirs.cache)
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
            StartupMsg::Stub(Ok(path)) => self.stub_path = Some(path),
            // Start installs it again and reports a failure where it matters.
            StartupMsg::Stub(Err(e)) => error!("Failed to install the spoof stub: {e}"),
            StartupMsg::Catalog(Ok(loaded)) => {
                let source = loaded.source.clone();
                let age = loaded.cache_age;
                let manual = std::mem::take(&mut self.manual_check);
                let reached = !matches!(source, CatalogSource::Offline { .. });
                if manual && reached {
                    // `listNote`: a check reports the games it brought in, or nothing.
                    let added = self.catalog.as_ref().map_or(0, |old| {
                        loaded
                            .catalog
                            .games()
                            .iter()
                            .filter(|game| !old.games().iter().any(|known| known.id == game.id))
                            .count()
                    });
                    self.list_note = (added > 0).then(|| {
                        let s = if added == 1 { "" } else { "s" };
                        format!("{} new game{s} added", grouped(added))
                    });
                }
                self.check_failed = manual && !reached;
                self.set_catalog(loaded.catalog);
                self.source = Some(source.clone());
                self.source_age = age;
                self.source_at = Some(Instant::now());
                if let CatalogSource::Offline { .. } = source {
                    let text = format!(
                        "Offline — showing the cached game list from {} ago",
                        quantity(age)
                    );
                    warn!("{text}");
                    self.set_notice(Level::Warn, text);
                    // Like a load failure, this notice describes the list's source:
                    // the next successful load clears it.
                    self.catalog_error_notice = true;
                }
            }
            StartupMsg::Catalog(Err(e)) => {
                error!("Failed to load games: {e}");
                self.loading = false;
                self.manual_check = false;
                self.source = None;
                self.source_age = None;
                self.catalog_error = Some(e.clone());
                if self.catalog.is_none() {
                    self.filtered.clear();
                    self.clear_selection();
                }
                self.set_notice(Level::Error, format!("Failed to load games: {e}"));
                self.catalog_error_notice = true;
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
        self.filtered_needle = None;
        self.loading = false;
        self.catalog_error = None;
        // The failed load this notice described is over: a retry that succeeds
        // must not leave the red error behind (A2).
        if self.catalog_error_notice {
            self.catalog_error_notice = false;
            self.notice = None;
        }
        // A data-root failure blocks Start for the whole session; a recovered
        // catalog load clears only its own error notice, never that reason
        // (V3-F4).
        if let Some(reason) = self.start_blocked.clone() {
            self.set_notice(Level::Error, reason);
        }
        self.apply_query();
    }

    /// Starts the catalog download again after a failure (C04).
    pub fn retry_catalog(&mut self) {
        self.loading = true;
        self.catalog_error = None;
        self.retry_requested = true;
        self.manual_check = true;
        self.check_failed = false;
        info!("Retrying the game list download.");
    }

    /// The game-list control's state, as `setListStatus` would set it.
    pub fn list_state(&self) -> ListState {
        if self.loading {
            return if self.manual_check {
                ListState::Checking
            } else {
                ListState::Connecting
            };
        }
        if self.catalog_error.is_some() || self.check_failed {
            return ListState::Error;
        }
        match self.source {
            Some(CatalogSource::Downloaded | CatalogSource::NotModified | CatalogSource::Fresh) => {
                ListState::Ok
            }
            Some(CatalogSource::Offline { .. }) | None => ListState::Saved,
        }
    }

    /// How long ago the list was last checked against Discord (`lastChecked`): at
    /// the load for a download, or when the cache that was used was written.
    pub fn list_checked_age(&self, now: Instant) -> Option<Duration> {
        let since_load = self
            .source_at
            .map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        match self.source.as_ref()? {
            CatalogSource::Downloaded | CatalogSource::NotModified => Some(since_load),
            CatalogSource::Fresh | CatalogSource::Offline { .. } => {
                Some(self.source_age? + since_load)
            }
        }
    }

    /// True once, right after [`Self::retry_catalog`].
    pub fn take_retry_request(&mut self) -> bool {
        std::mem::take(&mut self.retry_requested)
    }

    /// True while the list should offer a retry button instead of a dialog.
    pub fn can_retry(&self) -> bool {
        self.catalog.is_none() && !self.loading && self.catalog_error.is_some()
    }

    /// Re-filters the games list; call after `query` changes.
    pub fn apply_query(&mut self) {
        self.refilter();
        // A selection the filter hides is cleared, like the C# app did (C02).
        if self.selected_game.is_some() && self.selected_row().is_none() {
            self.clear_selection();
        }
    }

    /// Re-filters after the user typed in the search box. The prototype's `input`
    /// handler moves a selection the results hide to the first match (an empty
    /// result keeps it): `if (filtered.length && !filtered.includes(selected))
    /// select(filtered[0], true)`.
    pub fn apply_query_from_input(&mut self) {
        self.refilter();
        if let Some(&first) = self.filtered.first()
            && self.selected_row().is_none()
        {
            self.select_game(first);
        }
    }

    /// Updates `filtered` for `query`, narrowing the last results when the new
    /// needle contains the old one (each keystroke while typing forward).
    fn refilter(&mut self) {
        let Some(catalog) = &self.catalog else {
            self.filtered.clear();
            self.filtered_needle = None;
            return;
        };
        let needle = search::normalize_query(&self.query);
        match &self.filtered_needle {
            Some(old) if *old == needle => {}
            Some(old) if needle.contains(old.as_str()) => {
                self.filtered = search::filter_within(catalog, &self.filtered, &needle);
            }
            _ => self.filtered = search::filter(catalog, &needle),
        }
        self.filtered_needle = Some(needle);
    }

    /// The selected game's position in `filtered`, if the results show it.
    pub fn selected_row(&self) -> Option<usize> {
        let index = self.selected_index()?;
        self.filtered.iter().position(|&i| i == index)
    }

    pub fn clear_query(&mut self) {
        self.query.clear();
        self.apply_query();
    }

    pub fn clear_selection(&mut self) {
        self.selected_game = None;
        self.selected_hint = None;
        self.details = DETAILS_PLACEHOLDER.to_owned();
    }

    pub fn game_id(&self, index: usize) -> Option<&str> {
        self.catalog.as_ref()?.get(index).map(|g| g.id.as_str())
    }

    pub fn game_name(&self, index: usize) -> &str {
        self.catalog
            .as_ref()
            .and_then(|c| c.get(index))
            .map_or("", |g| g.name.as_str())
    }

    /// The genres line of a row: the first two themes joined with " · ", or
    /// "Game" when Discord sent none (`.row .sub`, prototype `g.themes.join(' · ')
    /// || 'Game'` — the prototype keeps two themes per game, so only two show).
    pub fn row_subtitle(&self, index: usize) -> String {
        let Some(game) = self.catalog.as_ref().and_then(|c| c.get(index)) else {
            return String::from("Game");
        };
        let joined = game
            .themes
            .iter()
            .take(2)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" · ");
        if joined.is_empty() {
            String::from("Game")
        } else {
            joined
        }
    }

    /// The catalog index of the selected game, if it still exists.
    pub fn selected_index(&self) -> Option<usize> {
        let id = self.selected_game.as_deref()?;
        let catalog = self.catalog.as_ref()?;
        if let Some(hint) = self.selected_hint
            && catalog.get(hint).is_some_and(|g| g.id == id)
        {
            return Some(hint);
        }
        (0..catalog.len()).find(|&i| catalog.get(i).is_some_and(|g| g.id == id))
    }

    pub fn select_game(&mut self, index: usize) {
        let Some(game) = self.catalog.as_ref().and_then(|c| c.get(index)) else {
            return;
        };
        self.selected_hint = Some(index);
        if self.selected_game.as_deref() == Some(game.id.as_str()) {
            return;
        }
        self.selected_game = Some(game.id.clone());
        info!("Selected game: {}", game.name);
        self.details = launch_details(&self.dirs.games, game);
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

    /// Moves the selection through `filtered`; returns the new row position so
    /// the list can scroll it into view (C19).
    pub fn move_selection(&mut self, delta: isize) -> Option<usize> {
        if self.filtered.is_empty() {
            return None;
        }
        let current = self.selected_row();
        let last = self.filtered.len() as isize - 1;
        let next = match current {
            Some(position) => (position as isize + delta).clamp(0, last) as usize,
            // Nothing selected yet: Down starts at the top, Up at the bottom.
            None if delta > 0 => 0,
            None => last as usize,
        };
        self.select_game(self.filtered[next]);
        Some(next)
    }

    pub fn is_running(&self, game_id: &str) -> bool {
        self.rows.iter().any(|row| row.game_id == game_id)
    }

    /// Start is only actionable with a loaded catalog and a startable selection.
    pub fn can_start(&self) -> bool {
        if self.start_blocked.is_some() || self.loading || self.catalog.is_none() {
            return false;
        }
        self.selected_game
            .as_deref()
            .is_some_and(|id| !self.is_running(id))
            && self.selected_index().is_some()
    }

    pub fn start_selected(&mut self, stub_bytes: &[u8]) {
        if let Some(reason) = &self.start_blocked {
            info!("Start clicked, but the application folder is unusable.");
            let reason = reason.clone();
            self.set_notice(Level::Error, reason);
            return;
        }
        let Some(index) = self.selected_index() else {
            info!("Start clicked, but no game is selected.");
            self.set_notice(Level::Warn, "Select a game first.");
            return;
        };
        let Some(game) = self.catalog.as_ref().and_then(|c| c.get(index)) else {
            return;
        };
        let (id, name, has_executables) = (
            game.id.clone(),
            game.name.clone(),
            !game.executables.is_empty(),
        );

        if self.is_running(&id) {
            info!("{name} is already running.");
            self.set_notice(Level::Warn, format!("{name} is already running"));
            return;
        }
        if !has_executables {
            info!("Cannot start {name}: no executable list found.");
            self.set_notice(
                Level::Warn,
                format!("Cannot start {name}: no executable list found."),
            );
            return;
        }

        // Selected up front so the borrow of the catalog ends before the spawn.
        let selected = self
            .catalog
            .as_ref()
            .and_then(|c| c.get(index))
            .map(|game| spoof_path::select_launch_target(&self.dirs.games, game));
        let target = match selected {
            Some(Ok(target)) => target,
            Some(Err(SelectError::NoWin32Executable)) => {
                info!("Cannot start {name}: no Windows executable found.");
                self.set_notice(
                    Level::Warn,
                    format!("Cannot start {name}: no Windows executable found."),
                );
                return;
            }
            Some(Err(SelectError::NoValidPath)) => {
                info!("No valid executable path found for {name}.");
                self.set_notice(
                    Level::Warn,
                    format!("No valid executable path found for {name}."),
                );
                self.no_valid_path_dialog = true;
                return;
            }
            None => return,
        };

        if self.supervisor.is_none() {
            error!("Cannot start {name}: the process supervisor is unavailable.");
            self.set_notice(
                Level::Error,
                format!("Cannot start {name}: the process supervisor is unavailable."),
            );
            return;
        }
        // The stub can disappear between launches (antivirus, a cleanup tool); a
        // second install attempt is cheap and makes Start recover (R11-F11, A3).
        let stub_missing = self.stub_path.as_ref().is_none_or(|path| !path.is_file());
        if stub_missing {
            match stub::ensure_stub(&self.dirs.bin, stub_bytes) {
                Ok(path) => {
                    info!("Installed the spoof stub: {}", path.display());
                    self.stub_path = Some(path);
                }
                // An older stub held open (a stub from a crashed session, an AV
                // scan) still starts games; it is replaced on a later launch.
                Err(e) if self.dirs.bin.join(stub::STUB_FILE_NAME).is_file() => {
                    warn!("Cannot update the spoof stub ({e}); using the installed one.");
                    self.stub_path = Some(self.dirs.bin.join(stub::STUB_FILE_NAME));
                }
                Err(e) => {
                    error!("Cannot start {name}: installing the spoof stub failed: {e}");
                    self.set_notice(
                        Level::Error,
                        format!("Cannot start {name}: installing the spoof stub failed: {e}"),
                    );
                    return;
                }
            }
        }
        let Some(stub_path) = self.stub_path.clone() else {
            error!("Cannot start {name}: the spoof stub could not be installed.");
            self.set_notice(
                Level::Error,
                format!("Cannot start {name}: the spoof stub could not be installed."),
            );
            return;
        };

        match stub::install_spoof_exe(&stub_path, &target.exe_path) {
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
                self.set_notice(
                    Level::Error,
                    format!("Could not start {name}: creating the spoof executable failed: {e}"),
                );
                return;
            }
        }

        let Some(supervisor) = self.supervisor.as_mut() else {
            // Unreachable: the supervisor was checked before the spawn attempt.
            return;
        };
        let spawned = supervisor
            .spawn(&id, &name, &target.exe_path, &target.args)
            .map(|_| ())
            .map_err(|e| e.to_string());
        match spawned {
            Ok(()) => {
                info!("Started spoofing {name}.");
                self.goal_starts.insert(id.clone(), Instant::now());
                self.refresh_rows();
                self.selected_running = Some(id);
                self.set_notice(Level::Info, format!("{name} is now showing on Discord"));
            }
            Err(e) => {
                error!("Failed to start spoof process for {name}: {e}");
                self.set_notice(Level::Error, format!("Could not start {name}: {e}"));
            }
        }
    }

    /// Stops the selected running row and returns its name (C01).
    pub fn stop_selected(&mut self) -> Option<String> {
        let Some(id) = self.selected_running.clone() else {
            info!("Stop clicked, but no running game is selected.");
            self.set_notice(Level::Warn, "Select a running game to stop.");
            return None;
        };
        self.stop_running(&id)
    }

    /// Stops the running row with `game_id`; the id stays correct when other
    /// rows exited before it (C01).
    pub fn stop_running(&mut self, game_id: &str) -> Option<String> {
        let Some(supervisor) = self.supervisor.as_mut() else {
            error!("Cannot stop {game_id}: the process supervisor is unavailable.");
            self.set_notice(
                Level::Error,
                "The process supervisor is unavailable.".to_owned(),
            );
            return None;
        };
        let index = supervisor
            .rows()
            .iter()
            .position(|row| row.game_id == game_id);
        let name = index.and_then(|index| supervisor.stop(index));
        self.goal_starts.remove(game_id);
        self.refresh_rows();
        if self.selected_running.as_deref() == Some(game_id) {
            self.selected_running = None;
        }
        // `stop()` only logs: the row leaving the drawer is the feedback.
        if let Some(name) = &name {
            info!("Stopped spoofing {name}.");
        }
        name
    }

    /// Reaps exited spoofs, refreshes timers and expires old notices.
    pub fn tick(&mut self, now: Instant) {
        if now >= self.next_poll {
            self.next_poll = now + POLL_INTERVAL;
            let events = self
                .supervisor
                .as_mut()
                .map(Supervisor::poll)
                .unwrap_or_default();
            for event in events {
                match event {
                    Event::Exited { name, .. } => {
                        info!("Spoof process exited for {name}.");
                        self.set_notice(
                            Level::Info,
                            format!("{name} stopped: the placeholder process exited."),
                        );
                    }
                    Event::AutoStopped { name } => {
                        info!("Auto-stopped {name}.");
                        self.set_notice(Level::Info, format!("Auto-stopped {name}."));
                    }
                }
            }
            self.refresh_rows();
        }
        if self.notice.as_ref().is_some_and(|notice| {
            notice.level == Level::Info
                && now.saturating_duration_since(notice.at) >= NOTICE_TTL + NOTICE_FADE
        }) {
            self.notice = None;
        }
        // Use the injected monotonic clock, not the selected row or wall clock:
        // every active goal is enforced even when its game is hidden by search.
        let finished: Vec<_> = self
            .goal_starts
            .iter()
            .filter_map(|(id, started)| {
                let minutes = self.prefs.goals.get(id)?;
                (now.saturating_duration_since(*started)
                    >= Duration::from_secs(u64::from(*minutes) * 60))
                .then(|| id.clone())
            })
            .collect();
        for id in finished {
            if let Some(name) = self.stop_running(&id) {
                let text = format!("{name} reached its goal and was stopped");
                info!("{text}");
                self.set_notice(Level::Info, text);
                if let Some(notice) = &mut self.notice {
                    notice.at = now;
                }
            }
        }
    }

    pub fn selected_goal(&self) -> Option<u16> {
        self.prefs.goals.get(self.selected_game.as_ref()?).copied()
    }

    pub fn set_selected_goal(&mut self, minutes: Option<u16>) {
        if minutes.is_some_and(|m| !(1..=10080).contains(&m)) {
            return;
        }
        let Some(id) = &self.selected_game else {
            return;
        };
        if let Some(minutes) = minutes {
            self.prefs.goals.insert(id.clone(), minutes);
        } else {
            self.prefs.goals.remove(id);
        }
    }

    pub fn has_running(&self) -> bool {
        !self.rows.is_empty()
    }

    /// Whether the window needs periodic frames: running timers, or an `Info`
    /// notice that still has to expire. `Warn`/`Error` notices are static text
    /// and must not keep the app awake (A1).
    pub fn needs_repaint(&self) -> bool {
        self.has_running()
            || self
                .notice
                .as_ref()
                .is_some_and(|notice| notice.level == Level::Info)
    }

    pub fn shutdown(&mut self) {
        if let Some(supervisor) = self.supervisor.as_mut() {
            supervisor.stop_all();
        }
        self.rows.clear();
        self.goal_starts.clear();
        self.selected_running = None;
    }

    pub fn issues_url() -> &'static str {
        config::GITHUB_ISSUES_URL
    }

    /// The preferences could not be written: they hold for this session only.
    pub fn settings_not_saved(&mut self) {
        self.set_notice(Level::Info, "Settings apply for this session only");
    }

    fn set_notice(&mut self, level: Level, text: impl Into<String>) {
        self.catalog_error_notice = false;
        self.notice = Some(Notice {
            level,
            text: text.into(),
            at: Instant::now(),
        });
    }

    fn refresh_rows(&mut self) {
        if let Some(supervisor) = &self.supervisor {
            self.rows = supervisor.rows();
        }
        self.goal_starts
            .retain(|id, _| self.rows.iter().any(|row| &row.game_id == id));
        if self
            .selected_running
            .as_deref()
            .is_some_and(|id| !self.is_running(id))
        {
            self.selected_running = None;
        }
    }
}

/// The Details tab text: which entry will be launched, with its arguments, and
/// what happened to every other Windows entry (A8).
///
/// `search::details_text` keeps the C# wording and cannot know the launch
/// target; the picker lives in `spoof_path`, so the annotation is built here.
pub fn launch_details(games_root: &Path, game: &Game) -> String {
    if game.executables.is_empty() {
        return String::from("No executable details found.");
    }
    const HEADER: &str = "Executable paths:\n";
    let target = spoof_path::select_launch_target(games_root, game);
    let mut text = String::from(HEADER);
    match &target {
        Ok(target) => {
            text.push_str("Will launch: ");
            text.push_str(&target.exe_name);
            for arg in &target.args {
                text.push(' ');
                text.push_str(arg);
            }
            text.push('\n');
        }
        Err(SelectError::NoWin32Executable) => {
            text.push_str("No Windows executable — this game cannot be started.\n");
        }
        Err(SelectError::NoValidPath) => {
            text.push_str("No valid executable path — this game cannot be started.\n");
        }
    }
    if game.win32_executables().next().is_some() {
        text.push('\n');
    }
    let chosen = match &target {
        Ok(target) => Some(target.exe_name.as_str()),
        Err(_) => None,
    };
    let mut marked = false;
    for exe in game.win32_executables() {
        text.push_str(" - ");
        text.push_str(&exe.name);
        text.push_str("  ");
        text.push_str(&entry_note(games_root, game, exe, chosen, &mut marked));
        text.push('\n');
    }
    text
}

/// What the picker did with one Windows entry. `marked` keeps the "launching"
/// note on the single entry the picker actually took (B7 order).
fn entry_note(
    games_root: &Path,
    game: &Game,
    exe: &Executable,
    chosen: Option<&str>,
    marked: &mut bool,
) -> String {
    // A `>` entry's launch name is the bare file name.
    let launch_name = exe.name.strip_prefix('>').unwrap_or(&exe.name);
    if !*marked && chosen == Some(launch_name) {
        *marked = true;
        return "(launching)".to_owned();
    }
    let Some(basename) = exe.name.strip_prefix('>') else {
        return match spoof_path::resolve_spoof_path(games_root, &exe.name) {
            Ok(_) => "(valid, not used)".to_owned(),
            Err(e) => format!("(rejected: {e})"),
        };
    };
    // A `>` name is a bare file in a per-game folder; it needs an id that can be
    // used as a folder name.
    let usable_id = !game.id.is_empty() && game.id.bytes().all(|b| b.is_ascii_alphanumeric());
    if !usable_id {
        return "(rejected: the game id cannot be used as a folder name)".to_owned();
    }
    match spoof_path::resolve_spoof_path(games_root, basename) {
        Ok(_) => "(valid, not used)".to_owned(),
        Err(e) => format!("(rejected: {e})"),
    }
}

/// "less than a minute", "3 min", "2 h" — the age phrase of the status bar.
/// `count.toLocaleString()`: digits grouped in threes with commas.
fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn quantity(age: Option<Duration>) -> String {
    let Some(age) = age else {
        return "a moment".to_owned();
    };
    let minutes = age.as_secs() / 60;
    match minutes {
        0 => "less than a minute".to_owned(),
        1 => "1 min".to_owned(),
        2..=59 => format!("{minutes} min"),
        _ => {
            let hours = minutes / 60;
            if hours == 1 {
                "1 h".to_owned()
            } else {
                format!("{hours} h")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &[u8] = include_bytes!("../../../tests/fixtures/detectable_sample.json");

    fn catalog() -> Catalog {
        Catalog::from_json(SAMPLE).expect("sample catalog parses")
    }

    fn dirs() -> AppDirs {
        let base = std::env::temp_dir().join(format!("dgf-state-{}", std::process::id()));
        AppDirs::new(base.join("games"), base.join("bin"), base.join("cache"))
    }

    fn state() -> AppState {
        let mut state = AppState::new(dirs(), None, None);
        state.set_catalog(catalog());
        state
    }

    fn index_of(state: &AppState, name: &str) -> usize {
        (0..state.catalog.as_ref().unwrap().len())
            .find(|&i| state.game_name(i) == name)
            .unwrap_or_else(|| panic!("{name} is in the sample catalog"))
    }

    #[test]
    fn start_needs_an_actionable_selection() {
        let mut state = state();
        assert!(!state.can_start(), "nothing is selected");

        state.select_game(index_of(&state, "Rounds"));
        assert!(state.can_start());
    }

    #[test]
    fn a_hidden_selection_is_cleared_by_the_filter() {
        let mut state = state();
        state.select_game(index_of(&state, "Rounds"));
        assert!(state.details.starts_with("Executable paths:\n"));

        state.query = "dokapon".to_owned();
        state.apply_query();

        assert_eq!(state.selected_game, None, "the selection must not survive");
        assert_eq!(state.details, DETAILS_PLACEHOLDER);
        assert!(!state.filtered.is_empty());
    }

    #[test]
    fn a_visible_selection_survives_the_filter() {
        let mut state = state();
        let index = index_of(&state, "Rounds");
        state.select_game(index);
        state.query = "round".to_owned();
        state.apply_query();
        assert_eq!(state.selected_game.as_deref(), state.game_id(index));
    }

    #[test]
    fn typing_selects_the_first_match() {
        // Prototype `q` input handler: `if (filtered.length && !filtered.includes(selected))
        // select(filtered[0], true)`.
        let mut state = state();
        state.query = "team".to_owned();
        state.apply_query_from_input();

        assert!(!state.filtered.is_empty());
        assert_eq!(
            state.selected_game.as_deref(),
            state.game_id(state.filtered[0])
        );
        assert!(state.details.starts_with("Executable paths:\n"));
    }

    #[test]
    fn a_query_with_no_results_selects_nothing() {
        let mut state = state();
        state.query = "zzzz-no-such-game".to_owned();
        state.apply_query_from_input();
        assert!(state.filtered.is_empty());
        assert_eq!(state.selected_game, None);
    }

    #[test]
    fn a_query_with_no_results_keeps_the_selection() {
        // `filtered.length &&`: an empty result changes nothing.
        let mut state = state();
        let index = index_of(&state, "Rounds");
        state.select_game(index);
        state.query = "zzzz-no-such-game".to_owned();
        state.apply_query_from_input();
        assert!(state.filtered.is_empty());
        assert_eq!(state.selected_index(), Some(index));
    }

    #[test]
    fn a_visible_selection_is_kept() {
        let mut state = state();
        let index = index_of(&state, "Rounds");
        state.select_game(index);
        state.query = "n".to_owned();
        state.apply_query_from_input();
        assert_ne!(state.filtered[0], index, "the test needs an earlier match");
        assert_eq!(state.selected_index(), Some(index));
    }

    #[test]
    fn a_hidden_selection_moves_to_the_first_match() {
        let mut state = state();
        state.select_game(index_of(&state, "Rounds"));
        state.query = "dokapon".to_owned();
        state.apply_query_from_input();
        assert!(!state.filtered.is_empty());
        assert_eq!(state.selected_index(), Some(state.filtered[0]));
    }

    #[test]
    fn narrowed_results_match_a_full_filter() {
        let mut state = state();
        for query in [
            "t", "te", "tea", "team", "team ", " team", "Team F", "tea", "", "dok", "x", "",
        ] {
            state.query = query.to_owned();
            state.apply_query_from_input();
            assert_eq!(
                state.filtered,
                search::filter(state.catalog.as_ref().unwrap(), query),
                "{query:?}"
            );
        }
    }

    #[test]
    fn cached_selection_index_matches_a_scan() {
        let mut state = state();
        let scan = |state: &AppState| {
            let id = state.selected_game.as_deref()?;
            let catalog = state.catalog.as_ref()?;
            (0..catalog.len()).find(|&i| catalog.get(i).is_some_and(|g| g.id == id))
        };
        let check = |state: &mut AppState, step: &dyn Fn(&mut AppState)| {
            step(state);
            assert_eq!(state.selected_index(), scan(state));
        };
        check(&mut state, &|s| s.select_game(index_of(s, "Rounds")));
        check(&mut state, &|s| {
            s.query = "team".to_owned();
            s.apply_query_from_input();
        });
        check(&mut state, &|s| {
            s.move_selection(1);
        });
        check(&mut state, &|s| s.clear_query());
        check(&mut state, &|s| s.clear_selection());
        check(&mut state, &|s| {
            s.move_selection(-1);
        });
        check(&mut state, &|s| {
            // A selection set directly (tests and the running list do this).
            s.selected_game = s.game_id(3).map(str::to_owned);
        });
        check(&mut state, &|s| s.set_catalog(catalog()));
    }

    /// `cargo test -p forger-app filter_25k_keystrokes -- --ignored --nocapture`
    #[test]
    #[ignore = "timing report"]
    fn filter_25k_keystrokes() {
        let sample = catalog();
        let games: Vec<_> = (0..25_000)
            .map(|n| {
                let mut game = sample.games()[n % sample.len()].clone();
                game.id = format!("{n}");
                game
            })
            .collect();
        let mut state = AppState::new(dirs(), None, None);
        state.set_catalog(Catalog::from_games(games));
        let keys = ["t", "te", "tea", "team", "team ", "team f"];
        let start = Instant::now();
        for query in keys {
            state.query = query.to_owned();
            state.apply_query_from_input();
        }
        let typed = start.elapsed();
        let catalog = state.catalog.as_ref().unwrap();
        let start = Instant::now();
        for query in keys {
            std::hint::black_box(search::filter(catalog, query));
        }
        let full = start.elapsed();
        println!(
            "25k games, per keystroke: typing {:.3} ms, full catalog scan {:.3} ms",
            typed.as_secs_f64() * 1000.0 / keys.len() as f64,
            full.as_secs_f64() * 1000.0 / keys.len() as f64
        );
    }

    #[test]
    fn move_selection_walks_the_filtered_rows() {
        let mut state = state();
        state.query = "team fortress".to_owned();
        state.apply_query();
        assert!(state.filtered.len() >= 2);

        assert_eq!(state.move_selection(1), Some(0));
        assert_eq!(
            state.selected_game.as_deref(),
            state.game_id(state.filtered[0])
        );

        assert_eq!(state.move_selection(1), Some(1));
        assert_eq!(
            state.selected_game.as_deref(),
            state.game_id(state.filtered[1])
        );

        // Clamped at the bottom and back at the top.
        let last = state.filtered.len() - 1;
        assert_eq!(state.move_selection(100), Some(last));
        assert_eq!(state.move_selection(-100), Some(0));
    }

    #[test]
    fn an_empty_filter_has_no_movement() {
        let mut state = state();
        state.query = "zzzz-no-such-game".to_owned();
        state.apply_query();
        assert!(state.filtered.is_empty());
        assert_eq!(state.move_selection(1), None);
        assert_eq!(state.selected_game, None);
    }

    #[test]
    fn row_subtitle_uses_two_themes_or_game() {
        use forger_core::model::WIN32;
        let exe = Executable {
            name: "game.exe".to_owned(),
            os: WIN32.to_owned(),
            is_launcher: false,
            arguments: None,
        };
        let themed = |id: &str, name: &str, themes: &[&str]| Game {
            id: id.to_owned(),
            name: name.to_owned(),
            executables: vec![exe.clone()],
            aliases: Vec::new(),
            icon_hash: None,
            themes: themes.iter().map(|theme| (*theme).to_owned()).collect(),
        };
        let mut state = AppState::new(dirs(), None, None);
        state.set_catalog(Catalog::from_games(vec![
            themed("1", "Many", &["Action", "Fantasy", "RPG"]),
            themed("2", "None", &[]),
            themed("3", "One", &["Educational"]),
        ]));
        assert_eq!(
            state.row_subtitle(index_of(&state, "Many")),
            "Action · Fantasy"
        );
        assert_eq!(state.row_subtitle(index_of(&state, "None")), "Game");
        assert_eq!(state.row_subtitle(index_of(&state, "One")), "Educational");
        // Out of range never panics: there is no row to describe.
        assert_eq!(state.row_subtitle(usize::MAX), "Game");
    }

    #[test]
    fn the_sample_catalog_carries_discord_themes() {
        let state = state();
        assert_eq!(
            state.row_subtitle(index_of(&state, "Rounds")),
            "Action · Comedy"
        );
        assert_eq!(
            state.row_subtitle(index_of(&state, "The Walking Dead: A New Frontier")),
            "Action · Drama",
            "the row keeps the first two themes"
        );
        assert_eq!(state.row_subtitle(index_of(&state, "Zup! X")), "Game");
    }

    #[test]
    fn a_successful_check_clears_the_offline_warning() {
        let mut state = AppState::new(AppDirs::default(), None, None);
        state.handle(StartupMsg::Catalog(Ok(LoadedCatalog {
            catalog: catalog(),
            source: CatalogSource::Offline {
                error: "could not fetch".to_owned(),
            },
            cache_age: Some(Duration::from_secs(3 * 60)),
        })));
        assert_eq!(state.notice.as_ref().map(|n| n.level), Some(Level::Warn));

        state.retry_catalog();
        state.handle(StartupMsg::Catalog(Ok(LoadedCatalog {
            catalog: catalog(),
            source: CatalogSource::Downloaded,
            cache_age: None,
        })));

        assert!(state.notice.is_none(), "{:?}", state.notice);
    }

    #[test]
    fn offline_catalog_sets_a_warning() {
        let mut state = AppState::new(AppDirs::default(), None, None);
        let loaded = LoadedCatalog {
            catalog: catalog(),
            source: CatalogSource::Offline {
                error: "could not fetch".to_owned(),
            },
            cache_age: Some(Duration::from_secs(3 * 60)),
        };
        state.handle(StartupMsg::Catalog(Ok(loaded)));

        let notice = state.notice.as_ref().expect("an offline notice");
        assert_eq!(notice.level, Level::Warn);
        assert_eq!(
            notice.text,
            "Offline — showing the cached game list from 3 min ago"
        );
    }

    #[test]
    fn a_failed_load_offers_a_retry_without_a_dialog() {
        let mut state = AppState::new(AppDirs::default(), None, None);
        state.handle(StartupMsg::Catalog(Err(
            "could not download the game catalog: host not found".to_owned(),
        )));
        assert!(state.can_retry());
        assert!(!state.no_valid_path_dialog);
        assert!(state.catalog_error.is_some());
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.level),
            Some(Level::Error)
        );

        state.retry_catalog();
        assert!(state.loading);
        assert!(!state.can_retry(), "no retry while a load is running");
        assert!(state.take_retry_request());
        assert!(!state.take_retry_request());
    }

    #[test]
    fn a_no_valid_path_start_opens_the_dialog_and_notices() {
        let mut state = state();
        let index = index_of(&state, "DOKAPON! Sword of Fury");
        state.select_game(index);
        state.start_selected(b"not a real stub");
        assert!(state.no_valid_path_dialog);
        assert!(
            state
                .notice
                .as_ref()
                .is_some_and(|notice| notice.level == Level::Warn)
        );
    }

    #[test]
    fn a_start_without_a_selection_is_a_warning_notice() {
        let mut state = state();
        state.start_selected(b"not a real stub");
        let notice = state.notice.as_ref().expect("a notice");
        assert_eq!(notice.level, Level::Warn);
        assert_eq!(notice.text, "Select a game first.");
    }

    #[test]
    fn a_start_without_a_supervisor_reports_the_reason() {
        let mut state = state();
        state.select_game(index_of(&state, "Rounds"));
        state.start_selected(b"not a real stub");
        let notice = state.notice.as_ref().expect("a notice");
        assert_eq!(notice.level, Level::Error);
        assert!(
            notice.text.contains("process supervisor is unavailable"),
            "{}",
            notice.text
        );
    }

    #[test]
    fn info_notices_expire_but_warnings_do_not() {
        let mut state = state();
        state.set_notice(Level::Info, "short lived");
        state.tick(Instant::now() + NOTICE_TTL + Duration::from_secs(1));
        assert!(state.notice.is_none(), "info notices clear themselves");

        state.set_notice(Level::Warn, "stays");
        state.tick(Instant::now() + NOTICE_TTL + Duration::from_secs(1));
        assert!(state.notice.is_some(), "warnings stay until replaced");
    }

    #[test]
    fn unsaved_settings_raise_a_toast() {
        // `savePrefs`: `toast('Settings apply for this session only')`.
        let mut state = state();
        state.settings_not_saved();
        let notice = state.notice.as_ref().expect("a toast");
        assert_eq!(notice.level, Level::Info);
        assert_eq!(notice.text, "Settings apply for this session only");
    }

    #[test]
    fn only_expiring_notices_ask_for_periodic_repaints() {
        let mut state = state();
        assert!(!state.needs_repaint(), "an idle window needs no frames");

        state.set_notice(Level::Warn, "offline");
        assert!(!state.needs_repaint(), "a warning is static text");

        state.set_notice(Level::Error, "failed");
        assert!(!state.needs_repaint(), "an error is static text");

        // Only Info has a TTL, so only Info needs frames to expire.
        state.set_notice(Level::Info, "started");
        assert!(state.needs_repaint(), "an info notice has to expire");
        state.tick(Instant::now() + NOTICE_TTL + Duration::from_secs(1));
        assert!(
            !state.needs_repaint(),
            "the expired notice stops the frames"
        );

        state.rows.push(Row {
            game_id: "1".to_owned(),
            name: "Rounds".to_owned(),
            pid: 0,
            elapsed: Duration::ZERO,
        });
        assert!(state.needs_repaint(), "elapsed timers need frames");
    }

    #[test]
    fn a_successful_load_clears_only_the_catalog_error_notice() {
        // The setup reason blocks Start even after a failed load and a
        // successful retry; the status bar must not end up empty (V3-F4).
        let reason = "Cannot start games: the application folder could not be resolved: no access";
        let mut state = AppState::unstartable(AppDirs::default(), None, reason);
        state.handle(StartupMsg::Catalog(Err("download failed".to_owned())));
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.text.as_str()),
            Some("Failed to load games: download failed"),
            "the failed retry replaces the notice while it runs"
        );

        state.set_catalog(catalog());
        let notice = state.notice.as_ref().expect("the setup error survives");
        assert_eq!(notice.level, Level::Error);
        assert_eq!(notice.text, reason);
        assert!(!state.can_start(), "the setup error still blocks Start");
    }

    #[test]
    fn a_successful_load_clears_the_catalog_error_notice() {
        let mut state = AppState::new(AppDirs::default(), None, None);
        state.handle(StartupMsg::Catalog(Err(
            "could not download the game catalog: host not found".to_owned(),
        )));
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.level),
            Some(Level::Error)
        );

        state.retry_catalog();
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.level),
            Some(Level::Error),
            "the old failure stays visible while the retry runs"
        );
        state.set_catalog(catalog());

        assert!(state.notice.is_none(), "the recovered state shows no error");
        assert_eq!(state.catalog_error, None);
        assert!(!state.can_retry());
    }

    #[test]
    fn an_unrelated_notice_survives_a_successful_catalog_load() {
        let mut state = AppState::new(AppDirs::default(), None, None);
        state.set_notice(Level::Warn, "Select a game first.");
        state.set_catalog(catalog());
        assert!(
            state.notice.as_ref().is_some_and(|notice| {
                notice.level == Level::Warn && notice.text == "Select a game first."
            }),
            "only the catalog failure notice is cleared"
        );
    }

    #[test]
    fn an_unresolved_data_root_blocks_start_with_an_explanation() {
        let reason = "Cannot start games: the application folder could not be resolved: no access";
        let mut state = AppState::unstartable(AppDirs::default(), None, reason);
        assert!(!state.can_start(), "nothing is startable");
        let notice = state.notice.as_ref().expect("an explanatory notice");
        assert_eq!(notice.level, Level::Error);
        assert_eq!(notice.text, reason);
        assert!(
            !state.needs_repaint(),
            "the error notice does not keep the app awake"
        );

        // Selecting a game cannot override the missing data root.
        state.set_catalog(catalog());
        state.select_game(0);
        assert!(!state.can_start(), "a blocked state stays blocked");
        assert!(state.notice.is_some(), "the reason is still visible");
        state.start_selected(b"not a real stub");
        assert!(state.rows.is_empty());
        assert_eq!(
            state.notice.as_ref().map(|notice| notice.level),
            Some(Level::Error),
            "a start attempt repeats the reason"
        );
    }

    #[test]
    fn details_name_the_launch_target_and_mark_the_other_entries() {
        let state = state();
        let game = &state.catalog.as_ref().unwrap().games()[index_of(&state, "Team Fortress 2")];
        let text = launch_details(Path::new(r"C:\Games\bin\games"), game);
        assert!(text.starts_with("Executable paths:\n"), "{text}");
        assert!(text.contains("Will launch: hl2tf.exe -game tf"), "{text}");
        assert!(text.contains(" - hl2tf.exe  (launching)"), "{text}");
        assert!(text.contains(" - >hl2.exe  (valid, not used)"), "{text}");
    }

    #[test]
    fn details_say_plainly_when_no_path_is_valid() {
        let state = state();
        let game =
            &state.catalog.as_ref().unwrap().games()[index_of(&state, "DOKAPON! Sword of Fury")];
        let text = launch_details(Path::new(r"C:\Games\bin\games"), game);
        assert!(
            text.contains("No valid executable path"),
            "the failure must be stated: {text}"
        );
        assert!(
            text.contains("(rejected:"),
            "the reason must be shown: {text}"
        );
    }

    #[test]
    fn details_for_a_game_without_executables_keep_the_csharp_placeholder() {
        let game = Game {
            id: "1".to_owned(),
            name: "Chess2".to_owned(),
            executables: Vec::new(),
            aliases: Vec::new(),
            icon_hash: None,
            themes: Vec::new(),
        };
        assert_eq!(
            launch_details(Path::new(r"C:\Games\bin\games"), &game),
            "No executable details found."
        );
    }
}
