#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod analysis;
mod catalog;
mod diagnostics;
mod legacy;
mod media;
mod online;
mod query;
mod retry;
mod theme;
mod tools;
mod ui;
mod window;

use analysis::{Analysis, Attempts, Page, Report};
use catalog::Catalog;
use query::{Filter, Order};
use retry::{Lists, Pin, algorithm};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    time::Instant,
};

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    filter: Filter,
    player: Option<String>,
    cards: bool,
    romanized: bool,
    volume: f32,
    export: Option<PathBuf>,
    metric: query::Sort,
    monthly: bool,
    unique: bool,
    settings_version: u8,
    native: bool,
    theme: String,
    launchers: score_explorer::replay_actions::Launchers,
    reveal: bool,
    lookup: bool,
    recovery: String,
    saved: std::collections::BTreeMap<String, (Filter, Option<String>)>,
    retries: Lists,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            filter: Filter::default(),
            player: None,
            cards: true,
            romanized: true,
            volume: 0.5,
            export: None,
            metric: query::Sort::Stars,
            monthly: false,
            unique: false,
            settings_version: 0,
            native: false,
            theme: "bento".into(),
            launchers: Default::default(),
            reveal: false,
            lookup: true,
            recovery: String::new(),
            saved: Default::default(),
            retries: Lists::new(),
        }
    }
}
impl Settings {
    fn load(file: &Path) -> Result<Self, String> {
        match std::fs::read(file) {
            Ok(raw) => {
                serde_json::from_slice(&raw).map_err(|e| format!("Settings left untouched. {e}"))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }
    fn save(&self, file: &Path) -> Result<(), String> {
        let dir = file.parent().ok_or("Missing preference folder")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        serde_json::to_writer(tmp.as_file(), self).map_err(|e| e.to_string())?;
        tmp.as_file().sync_all().map_err(|e| e.to_string())?;
        tmp.persist(file).map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Popup {
    #[default]
    None,
    Player,
    Opponent,
    Mode,
    Sort,
    Detail,
    Searches,
    Share,
}
#[derive(Default)]
struct App {
    tools: tools::LibraryTools,
    online: online::Online,
    settings_tab: usize,
    retry_rescan: bool,
    refresh_due: bool,
    save_name: String,
    visible: Vec<usize>,
    share_batch: Vec<usize>,
    copied: usize,
    marked: std::collections::BTreeSet<usize>,
    path: PathBuf,
    store: Option<PathBuf>,
    prefs: Settings,
    loading: Option<mpsc::Receiver<Result<Catalog, String>>>,
    data: Option<Arc<Catalog>>,
    analysis: Analysis,
    order: Order,
    report: Report,
    rows: Vec<usize>,
    error: String,
    retry: algorithm::Report,
    cap: String,
    retry_scope: String,
    popup: Popup,
    player_query: String,
    menu_offset: usize,
    scroll: i32,
    advance: bool,
    selected: Option<usize>,
    detail: usize,
    score_url: Option<String>,
    attempts: Attempts,
    any_mods: bool,
    history: usize,
    art: media::Artwork,
    media: media::Media,
    player_panel: Option<ui::PlayerPanel>,
    notice: String,
    dirty: bool,
    rerank: bool,
    wheel: i32,
    drag: Option<i32>,
    next_paint: bool,
    diagnostic: bool,
    started: Option<Instant>,
}
impl App {
    fn new(path: PathBuf, store: Option<PathBuf>, diagnostic: bool) -> Self {
        let mut app = Self {
            path,
            store,
            diagnostic,
            ..Default::default()
        };
        if let Some(file) = &app.store {
            match if file.exists() {
                Settings::load(file)
            } else {
                legacy::read(&app.path)
            } {
                Ok(settings) => app.prefs = settings,
                Err(e) => {
                    app.store = None;
                    app.notice = e;
                }
            }
        }
        if let Some(file) = &app.store {
            let installed = app.path.clone();
            if let Err(err) = legacy::upgrade(&mut app.prefs, &installed) {
                app.notice = format!("Some settings could not be transferred. {err}");
            }
            app.online.init(file.with_file_name("online.sqlite"));
            app.tools.set_service(app.online.service.clone());
            if app.prefs.native
                && let Some(path) = tools::native_path().filter(|p| p.is_file())
            {
                app.path = path;
                app.tools.watch(&app.path);
            }
        }
        if app.prefs.filter.mode.is_some_and(|m| m >= 4) {
            app.prefs.filter.mode = Some(0)
        }
        app.prefs.volume = app.prefs.volume.clamp(0., 1.);
        app.analysis.metric = app.prefs.metric;
        app.analysis.monthly = app.prefs.monthly;
        app.analysis.unique = app.prefs.unique;
        app.reload();
        app
    }
    fn working(&self) -> bool {
        self.loading.is_some()
            || self.media.job.is_some()
            || self.tools.busy()
            || self.online.busy()
    }
    fn switch_library(&mut self, path: PathBuf) {
        self.prefs.native = tools::native_path().as_ref() == Some(&path);
        self.path = path;
        if !self.prefs.native {
            self.tools = Default::default();
            self.tools.set_service(self.online.service.clone());
        } else if self.store.is_some() {
            self.tools.watch(&self.path);
        }
        self.save();
        self.reload();
    }
    fn save(&mut self) {
        self.prefs.metric = self.analysis.metric;
        self.prefs.monthly = self.analysis.monthly;
        self.prefs.unique = self.analysis.unique;
        if let Some(file) = &self.store
            && let Err(e) = self.prefs.save(file)
        {
            self.notice = e;
        }
    }
    fn reload(&mut self) {
        if self.loading.is_some() {
            return;
        }
        self.data = None;
        self.marked.clear();
        self.visible.clear();
        self.share_batch.clear();
        self.copied = 0;
        self.media.last_file = None;
        self.media.playing = None;
        self.online.clear_checks();
        self.report = Default::default();
        self.retry = Default::default();
        self.attempts = Default::default();
        self.order = Order::default();
        self.rows.clear();
        self.art = Default::default();
        self.analysis.opponent = None;
        self.analysis.drill = None;
        self.popup = Popup::None;
        self.scroll = 0;
        self.selected = None;
        self.error.clear();
        self.started = Some(Instant::now());
        let path = self.path.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.loading = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(Catalog::open(&path));
        });
    }
    fn poll(&mut self) {
        self.online.pending = false;
        self.online.poll();
        if let Some(path) = self.tools.poll() {
            if path != self.path {
                self.switch_library(path);
            } else {
                self.refresh_due = true;
            }
        }
        if self.retry_rescan && !self.tools.busy() && self.loading.is_none() {
            self.retry_rescan = false;
            if self.store.is_some() && self.prefs.native {
                self.tools.retry_scan(&self.path);
            }
        }
        if self.refresh_due
            && self.loading.is_none()
            && self.media.job.is_none()
            && !self.tools.calculating()
        {
            self.refresh_due = false;
            self.reload();
        }
        if let Some(note) = self.media.poll() {
            self.notice = note;
        }
        if let Some(rx) = &self.loading {
            match rx.try_recv() {
                Ok(Ok(data)) => {
                    self.prefs.filter.account = match &self.prefs.player {
                        Some(k) if k.is_empty() => None,
                        Some(k) => data.account_for(k).or(data.default_player),
                        None => data.default_player,
                    };
                    retry::relink(&mut self.prefs.retries, &data);
                    if data.plays.is_empty()
                        && self.prefs.native
                        && self.analysis.page != Page::Settings
                    {
                        self.analysis.page = Page::Settings;
                        self.settings_tab = 1;
                    }
                    self.data = Some(Arc::new(data));
                    self.loading = None;
                    self.dirty = true;
                }
                Ok(Err(e)) => {
                    self.error = e;
                    self.loading = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.error = "Score reader stopped".into();
                    self.loading = None;
                }
                Err(_) => {}
            }
        }
        if self.dirty || self.rerank {
            self.compute();
        }
    }
    fn compute(&mut self) {
        self.rerank = false;
        if self.dirty {
            self.scroll = 0;
            self.selected = None;
            self.dirty = false;
        }
        let Some(data) = &self.data else { return };
        let filter = &self.prefs.filter;
        self.error.clear();
        match self.analysis.run(data, filter, &mut self.order) {
            Ok((rows, report)) => {
                self.rows = rows;
                self.report = report;
            }
            Err(e) => {
                self.rows.clear();
                self.report = Default::default();
                self.error = e;
            }
        }
        if self.analysis.page == Page::Retry {
            self.retry = Default::default();
            if let (Some(player), Some(mode)) = (filter.account, filter.mode) {
                let scope = retry::scope(&data.players[player].key, mode);
                let options = self.prefs.retries.get(&scope).cloned().unwrap_or_default();
                if self.retry_scope != scope {
                    self.cap = options.max_stars.map(|v| v.to_string()).unwrap_or_default();
                }
                self.retry_scope = scope;
                self.retry = algorithm::report(
                    data,
                    player,
                    mode,
                    &options,
                    chrono::Utc::now().timestamp_millis(),
                );
            }
        }
    }
    fn detail(&mut self, data: &Catalog, index: usize) {
        self.notice.clear();
        self.detail = index;
        self.score_url =
            media::score_url(&self.path, &data.plays[index].id, data.plays[index].mode);
        if self.prefs.lookup
            && self.online.state.connected
            && self.art.cache.get(&index).is_none_or(|t| !t.replay)
            && !self
                .online
                .checks
                .contains_key(data.plays[index].id.as_ref())
        {
            self.online.check(&self.path, &data.plays[index].id);
        }
        self.popup = Popup::Detail;
        self.history = 0;
        self.attempts = Attempts::find(data, index, self.any_mods);
    }
    fn pin(&mut self, data: &Catalog, index: usize) {
        let p = &data.plays[index];
        let list = self
            .prefs
            .retries
            .entry(retry::scope(&data.players[p.account].key, p.mode))
            .or_default();
        let pin = Pin::of(data, index);
        self.notice = if list.pins.iter().any(|a| a.goal == pin.goal) {
            "Already on your retry list.".into()
        } else {
            list.pins.push(pin);
            self.rerank = true;
            "Added to your retry list.".into()
        };
        self.save();
    }
    fn export(&mut self, data: &Catalog, index: usize) {
        self.replay(data, index, false, false);
    }
    fn replay(&mut self, data: &Catalog, index: usize, launch: bool, online: bool) {
        if self.diagnostic || self.media.job.is_some() {
            return;
        }
        let path = self.path.clone();
        let id = data.plays[index].id.clone();
        let actions = self.media.actions.clone();
        let launchers = self.prefs.launchers.clone();
        let open = move |file: &Path| -> Result<(), String> {
            media::open_replay(&actions, &launchers, launchers.preferred(), file)
        };
        if launch
            && let Some((known, file)) = &self.media.last_file
            && *known == id
        {
            let file = file.clone();
            self.media.start(move || {
                open(&file)?;
                Ok(media::Done::Message("Opened replay in osu!.".into()))
            });
            return;
        }
        let Some(dir) = self.prefs.export.clone().or_else(|| {
            rfd::FileDialog::new()
                .set_title("Save replays here")
                .pick_folder()
        }) else {
            return;
        };
        self.prefs.export = Some(dir.clone());
        self.save();
        let actions = self.media.actions.clone();
        let reveal = self.prefs.reveal;
        let cache = self.online.cache.clone();
        let service = self.online.service.clone();
        self.media.start(move || {
            let file = if online {
                service.export_read_only(
                    &path,
                    cache.as_deref().ok_or("Connect the osu! API first.")?,
                    &id,
                    &dir,
                )?
            } else {
                match score_explorer::replays::export_read_only(&path, &id, &dir) {
                    Ok(file) => file,
                    Err(e) => {
                        if let Some(cache) = cache.filter(|c| c.is_file()) {
                            score_explorer::online_replays::copy_cached_replay(
                                &path, &cache, &id, &dir,
                            )?
                            .ok_or(e)?
                        } else {
                            return Err(e);
                        }
                    }
                }
            };
            actions.record_export(&file);
            let next = if launch {
                open(&file)
            } else if reveal {
                media::reveal(&actions, &file)
            } else {
                Ok(())
            };
            let msg = match next {
                Ok(()) => format!("Saved {}", file.display()),
                Err(e) => format!("Saved replay. {e}"),
            };
            Ok(media::Done::Export(id, file, msg))
        });
    }
    fn timeout(&self) -> i32 {
        if self.next_paint || self.dirty || self.rerank {
            0
        } else if self.loading.is_some() || self.art.pending || self.media.job.is_some() {
            16
        } else if self.online.pending
            || self.tools.busy()
            || self.online.busy()
            || self.retry_rescan
            || self.refresh_due
        {
            100
        } else if self.media.playing.is_some() {
            250
        } else {
            -1
        }
    }
}
fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--smoke-test")) {
        return diagnostics::smoke(std::env::args_os().nth(2).map(PathBuf::from));
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--desktop-test")) {
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = temp.path().join("demo.sqlite");
        drop(score_explorer::library::db_for_inspection(&path)?);
        let win = window::Window::open(false)?;
        slint::Timer::single_shot(std::time::Duration::from_secs(2), || {
            let _ = slint::quit_event_loop();
        });
        return win.run(App::new(path, None, true));
    }
    let mut probe = None;
    let mut source = None;
    let mut retry = false;
    let mut cards = None;
    while let Some(arg) = args.next() {
        if arg == "--probe" {
            probe = Some(PathBuf::from(
                args.next().ok_or("Specify a diagnostics output folder")?,
            ));
        } else if arg == "--table" || arg == "--cards" {
            cards = Some(arg == "--cards");
        } else if arg == "--retry-list" {
            retry = true
        } else if source.is_none() {
            source = Some(PathBuf::from(arg))
        } else {
            return Err("Provide one library.sqlite path.".into());
        }
    }
    let root = directories::BaseDirs::new()
        .ok_or("Cannot locate the app data folder")?
        .data_local_dir()
        .to_owned();
    let store = (probe.is_none() && source.is_none())
        .then(|| root.join("dev.score-explorer.slint/preferences.json"));
    let path = source.unwrap_or_else(|| root.join("dev.score-explorer.desktop/library.sqlite"));
    let mut win = window::Window::open(probe.is_some())?;
    let mut app = App::new(path, store, probe.is_some());
    if let Some(cards) = cards {
        app.prefs.cards = cards;
    }
    if retry {
        app.retry_rescan = true;
        app.analysis.page = Page::Retry;
        app.prefs.filter.mode = Some(0);
    }
    if let Some(dir) = probe {
        return diagnostics::run(&mut win, &mut app, &dir);
    }
    win.run(app)
}
fn main() {
    if let Err(e) = run() {
        if std::env::args_os()
            .any(|a| a == "--probe" || a == "--smoke-test" || a == "--desktop-test")
        {
            eprintln!("{e}");
        } else {
            rfd::MessageDialog::new()
                .set_title("Score Explorer")
                .set_description(&e)
                .show();
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests;
