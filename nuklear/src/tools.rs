//! Only the Nuklear-owned database is writable. App::poll drives workers even
//! while browsing another screen. The installed library and CLI inputs stay read-only.
//! File and SQLite operations run on background workers. Storage tests use WAL
//! fixtures in temporary directories and never open a desktop window.
mod panels;
mod storage;
#[cfg(test)]
mod tests;

use crate::{
    catalog::Catalog,
    ui::*,
    window::{Ui, r},
};
use score_explorer::{
    calculators, downloads, library::db_for_inspection, online_replays::Service, players, scan,
    sources,
};
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

pub use storage::{installed_path, native_path};
pub fn isolated(root: &tempfile::TempDir) -> Result<(), String> {
    storage::isolated(root.path())
}

#[derive(Default)]
pub struct LibraryTools {
    writer: Option<Arc<File>>,
    lock_error: Option<String>,
    next_lock_try: Option<Instant>,
    watched: Option<PathBuf>,
    settings: Option<storage::Settings>,
    sources: Vec<sources::GameSource>,
    scan: Arc<scan::Controller>,
    calculator: Arc<calculators::Controller>,
    download: Arc<downloads::Controller>,
    service: Option<Arc<Service>>,
    calculation_status: calculators::Status,
    download_status: downloads::Status,
    next_status: Option<Instant>,
    calculating: bool,
    task: Option<Receiver<Result<Outcome, String>>>,
    note: Option<String>,
    notices: Vec<String>,
    error: Option<String>,
    account_id: String,
    account_name: String,
    aliases: String,
    editing: Option<u64>,
    undo: Option<LinkChange>,
    pub target_folder: String,
    editing_source: Option<usize>,
    account_page: usize,
    source_page: usize,
    player_filter: Option<(String, String)>,
    download_one_player: bool,
}

#[derive(Clone)]
enum LinkChange {
    Save(players::Account),
    Remove(u64),
}

impl LinkChange {
    fn apply(&self, connection: &rusqlite::Connection) -> Result<(), String> {
        match self {
            Self::Save(account) => players::save(connection, account.clone()),
            Self::Remove(id) => players::remove(connection, *id),
        }
    }
}

#[derive(Default)]
struct Outcome {
    path: Option<PathBuf>,
    settings: Option<storage::Settings>,
    note: Option<String>,
    undo: Option<LinkChange>,
    reset_accounts: bool,
    started_calculation: bool,
}

impl LibraryTools {
    pub fn set_service(&mut self, service: Arc<Service>) {
        self.service = Some(service);
    }

    pub fn set_selected_player(&mut self, player: Option<(String, String)>) {
        if player.is_none() {
            self.download_one_player = false;
        }
        self.player_filter = player;
    }

    /// Acquire the OS lock only for the dedicated native library. The caller
    /// must first reject a path explicitly supplied on the command line.
    pub fn writable(&mut self, path: &Path) -> bool {
        if storage::native_location() != Some(path) {
            if self.watched.is_some() && !self.busy() {
                self.writer = None;
                self.watched = None;
                self.lock_error = None;
            }
            return false;
        }
        if self.writer.is_some() {
            return true;
        }
        let now = Instant::now();
        if self.next_lock_try.is_some_and(|next| now < next) {
            return false;
        }
        self.next_lock_try = Some(now + Duration::from_secs(1));
        if let Err(error) = storage::require_native(path) {
            self.lock_error = Some(error);
            return false;
        }
        path.is_file() && self.lock(path)
    }

    fn lock(&mut self, path: &Path) -> bool {
        if self.writer.is_some() {
            return true;
        }
        match storage::lock_writer(path) {
            Ok(writer) => {
                self.writer = Some(Arc::new(writer));
                self.lock_error = None;
                true
            }
            Err(error) => {
                self.lock_error = Some(error);
                false
            }
        }
    }

    pub fn calculating(&self) -> bool {
        self.calculating
    }
    pub fn retry_scan(&mut self, path: &Path) {
        if let Some(settings) = &self.settings
            && !settings.sources.is_empty()
            && self
                .scan
                .status()
                .is_ok_and(|s| s.phase == scan::Phase::Idle)
        {
            self.start_scan(path, Some(settings.sources.clone()), false, None);
        }
    }
    pub fn clear_note(&mut self) {
        self.note = None;
    }
    pub fn message(&self) -> Option<&str> {
        self.error
            .as_deref()
            .or(self.lock_error.as_deref())
            .or(self.note.as_deref())
    }
    pub fn busy(&self) -> bool {
        self.task.is_some() || self.calculating || self.download.running.load(Ordering::Acquire)
    }

    fn start(&mut self, work: impl FnOnce() -> Result<Outcome, String> + Send + 'static) {
        if self.writer.is_none() {
            self.error = Some("Choose the editable library first.".into());
            return;
        }
        if self.task.is_some() {
            return;
        }
        self.note = None;
        self.error = None;

        let writer = self.writer.clone();
        let (send, receive) = mpsc::channel();
        match thread::Builder::new()
            .name("library tools".into())
            .spawn(move || {
                let result = work();
                let _ = send.send(result);

                // Keep the write lock alive until the SQLite work has completely stopped.
                drop(writer);
            }) {
            Ok(_) => self.task = Some(receive),
            Err(error) => self.error = Some(format!("Could not start library work. {error}")),
        }
    }

    pub fn poll(&mut self) -> Option<PathBuf> {
        let mut path = None;
        if let Some(task) = &self.task {
            let result = match task.try_recv() {
                Ok(result) => Some(result),
                Err(TryRecvError::Disconnected) => Some(Err("The library worker stopped.".into())),
                Err(TryRecvError::Empty) => None,
            };
            if let Some(result) = result {
                self.task = None;
                self.next_status = None;
                match result {
                    Ok(outcome) => {
                        path = outcome.path;
                        if outcome.started_calculation {
                            self.calculating = true;
                            self.next_status = None;
                        }
                        if let Some(settings) = outcome.settings {
                            self.sources.clone_from(&settings.sources);
                            if self.target_folder.is_empty()
                                && let Some(auto) = &settings.auto_recovery
                            {
                                self.target_folder.clone_from(&auto.songs);
                            }
                            self.editing_source = None;
                            self.settings = Some(settings);
                        }
                        if let Some(note) = &outcome.note
                            && (note.starts_with("Finished checking")
                                || note.starts_with("Import cancelled"))
                        {
                            self.notices =
                                note.lines().skip(1).take(32).map(str::to_owned).collect();
                        }
                        self.note = outcome.note;
                        if outcome.reset_accounts {
                            self.undo = outcome.undo;
                            self.clear_account_editor();
                        }
                    }
                    Err(error) => {
                        self.error = Some(error);
                    }
                }
            }
        }

        let now = Instant::now();
        let refresh = self.next_status.is_none_or(|next| now >= next);
        if refresh && (self.watched.is_some() || self.calculating) {
            let mut calc = self.calculator.status();
            calc.updates = Vec::new(); // committed data is read once at the end
            let mut downloads = self.download.status();
            downloads.updates = Vec::new();
            if self.calculating && !calc.running && self.task.is_none() {
                self.calculating = false;
                path = path.or_else(|| self.watched.clone());
            }
            self.calculation_status = calc;
            self.download_status = downloads;
            self.next_status = Some(now + Duration::from_millis(150));
        }
        path
    }

    pub fn watch(&mut self, path: &Path) {
        if !self.writable(path) {
            return;
        }
        if self.busy() || self.watched.as_deref() == Some(path) {
            return;
        }
        self.watched = Some(path.to_path_buf());
        self.settings = None;
        self.sources.clear();
        self.undo = None;
        self.clear_account_editor();
        let path = path.to_path_buf();
        let scan = self.scan.clone();
        let download = self.download.clone();
        self.start(move || {
            let connection = rusqlite::Connection::open_with_flags(
                &path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .map_err(|e| format!("Could not open the native library. {e}"))?;
            scan.restore(&connection)?;
            drop(connection);
            download.restore(&path);
            Ok(Outcome {
                settings: Some(storage::Settings::read(&path)?),
                ..Default::default()
            })
        });
    }

    pub fn bootstrap(&mut self, copy_from: Option<PathBuf>) {
        if self.busy() {
            return;
        }
        let Some(path) = native_path() else {
            self.error = Some("No local data folder is available.".into());
            return;
        };
        if let Err(error) = storage::require_native(&path) {
            self.error = Some(error);
            return;
        }
        if !self.lock(&path) {
            return;
        }
        self.start(move || {
            storage::create(&path, copy_from.as_deref())?;
            Ok(Outcome {
                path: Some(path),
                note: Some("Native library created.".into()),
                ..Default::default()
            })
        });
    }

    fn scan(&mut self, path: &Path, sources: Option<Vec<sources::GameSource>>, force: bool) {
        let automatic = self.settings.as_ref().and_then(|s| s.auto_recovery.clone());
        self.start_scan(path, sources, force, automatic);
    }

    fn start_scan(
        &mut self,
        path: &Path,
        sources: Option<Vec<sources::GameSource>>,
        force: bool,
        automatic: Option<downloads::Selection>,
    ) {
        let path = path.to_path_buf();
        let scan = self.scan.clone();
        let calculator = self.calculator.clone();
        let controller = self.download.clone();
        let service = self.service.clone();
        self.start(move || {
            calculator.stop_and_wait();
            let result = scan.run_summary(&path, sources, force)?;
            let mut note = if result.cancelled {
                format!(
                    "Import cancelled. {} completed folders are saved.",
                    result.completed
                )
            } else {
                format!("Finished checking {} folders.", result.completed)
            };
            if !result.errors.is_empty() {
                note.push('\n');
                note.push_str(&result.errors.join("\n"));
            }
            if !result.cancelled
                && result.completed != 0
                && let Some(selection) = automatic
                && let Err(error) = run_recovery(
                    &path,
                    downloads::Request::Automatic(selection),
                    controller,
                    service.as_deref(),
                )
            {
                note.push_str("\nAutomatic recovery could not start. ");
                note.push_str(&error);
            }
            let started_calculation = if !result.cancelled && result.completed > 0 {
                storage::calculator(&path).is_ok_and(|engine| engine == "lazer")
            } else {
                false
            };
            if started_calculation {
                calculator.start(path.clone());
            }
            Ok(Outcome {
                path: Some(path),
                note: Some(note),
                started_calculation,
                ..Default::default()
            })
        });
    }

    fn discard_scan(&mut self, path: &Path) {
        let scan = self.scan.clone();
        let path = path.to_path_buf();
        self.start(move || {
            scan.discard_interrupted(&db_for_inspection(&path)?)?;
            Ok(Outcome {
                note: Some("Discarded the interrupted request.".into()),
                ..Default::default()
            })
        });
    }

    fn save_sources(&mut self, path: &Path) {
        let path = path.to_path_buf();
        let sources = self.sources.clone();
        self.start(move || {
            sources::save_edits(&db_for_inspection(&path)?, sources)?;
            Ok(Outcome {
                settings: Some(storage::Settings::read(&path)?),
                note: Some("Source folders saved. Run a rescan to update scores.".into()),
                ..Default::default()
            })
        });
    }

    fn select_calculator(&mut self, path: &Path, engine: String) {
        let path = path.to_path_buf();
        let calculator = self.calculator.clone();
        self.start(move || {
            calculator.stop_and_wait();
            db_for_inspection(&path)?
                .execute(
                    "INSERT OR REPLACE INTO metadata VALUES('calculator',?1)",
                    [&engine],
                )
                .map_err(|e| format!("Could not switch calculators. {e}"))?;
            let started_calculation = engine == "lazer";
            if started_calculation {
                calculator.start(path.clone());
            }
            Ok(Outcome {
                settings: Some(storage::Settings::read(&path)?),
                path: Some(path),
                started_calculation,
                ..Default::default()
            })
        });
    }

    fn calculation(&mut self, path: &Path, action: calculators::Action) {
        let path = path.to_path_buf();
        let calculator = self.calculator.clone();
        self.next_status = None;
        if matches!(action, calculators::Action::Resume) {
            self.calculating = true;
        }
        self.start(move || {
            calculator.control(path, action)?;
            Ok(Outcome::default())
        });
    }

    fn account_change(&mut self, path: &Path, change: LinkChange, remember: bool) {
        let path = path.to_path_buf();
        self.start(move || {
            let db = db_for_inspection(&path)?;
            let id = match &change {
                LinkChange::Save(account) => account.id,
                LinkChange::Remove(id) => *id,
            };
            let previous = players::manual_links(&db)?
                .into_iter()
                .find(|account| account.id == id);
            change.apply(&db)?;
            Ok(Outcome {
                note: Some("Account links updated.".into()),
                settings: Some(storage::Settings::read(&path)?),
                undo: remember.then(|| previous.map_or(LinkChange::Remove(id), LinkChange::Save)),
                path: Some(path),
                reset_accounts: true,
                ..Default::default()
            })
        });
    }

    fn refresh_account(&mut self, path: &Path, id: u64) {
        let path = path.to_path_buf();
        self.start(move || {
            score_explorer::player_profiles::refresh_metadata(&path, id)?;
            Ok(Outcome {
                path: Some(path),
                note: Some("Updated public profile history.".into()),
                ..Default::default()
            })
        });
    }

    fn clear_account_editor(&mut self) {
        self.editing = None;
        self.account_id.clear();
        self.account_name.clear();
        self.aliases.clear();
    }

    fn recovery_selection(&self) -> downloads::Selection {
        let selected = self
            .player_filter
            .as_ref()
            .filter(|_| self.download_one_player);
        downloads::Selection {
            songs: self.target_folder.trim().to_owned(),
            player: selected.map(|(key, _)| key.clone()),
            player_label: selected.map(|(_, label)| label.clone()),
        }
    }

    fn automatic_recovery(&mut self, path: &Path, selection: Option<downloads::Selection>) {
        let path = path.to_path_buf();
        self.start(move || {
            let db = db_for_inspection(&path)?;
            if let Some(selection) = &selection {
                let songs = Path::new(&selection.songs);
                if !songs.is_absolute() || !songs.is_dir() {
                    return Err("Choose an existing Songs folder for automatic recovery.".into());
                }
                db.execute(
                    "INSERT OR REPLACE INTO metadata VALUES(?1,?2)",
                    rusqlite::params![
                        storage::AUTO_RECOVERY,
                        serde_json::to_string(selection).map_err(|e| e.to_string())?,
                    ],
                )
                .map_err(|e| e.to_string())?;
            } else {
                db.execute(
                    "DELETE FROM metadata WHERE key=?1",
                    [storage::AUTO_RECOVERY],
                )
                .map_err(|e| e.to_string())?;
            }
            Ok(Outcome {
                settings: Some(storage::Settings::read(&path)?),
                ..Default::default()
            })
        });
    }

    fn recover(&mut self, path: &Path, request: downloads::Request) {
        let path = path.to_path_buf();
        let controller = self.download.clone();
        let calculator = self.calculator.clone();
        let service = self.service.clone();
        self.start(move || {
            calculator.stop_and_wait();
            run_recovery(&path, request, controller, service.as_deref())?;
            Ok(Outcome {
                path: Some(path),
                ..Default::default()
            })
        });
    }
}

fn run_recovery(
    path: &Path,
    request: downloads::Request,
    controller: Arc<downloads::Controller>,
    service: Option<&Service>,
) -> Result<(), String> {
    let options = downloads::Options {
        request,
        client_id: String::new(),
        client_secret: String::new(),
    };
    if options
        .new_destination()
        .map(Path::new)
        .is_some_and(|p| !p.is_absolute() || !p.is_dir())
    {
        return Err("Choose an existing Songs folder first.".into());
    }
    controller.pause.store(false, Ordering::Release);
    controller.running.store(true, Ordering::Release);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        downloads::run_with_service(path, options, controller.clone(), service)
    }))
    .unwrap_or_else(|_| Err("Download worker stopped. Resume to retry.".into()));
    downloads::finish(&controller, result);
    Ok(())
}
