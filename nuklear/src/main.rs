#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod analysis;
mod catalog;
mod diagnostics;
mod legacy;
mod media;
mod query;
mod retry;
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
}
#[derive(Default)]
struct App {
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
    attempts: Attempts,
    any_mods: bool,
    history: usize,
    art: media::Artwork,
    media: media::Media,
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
        if app.prefs.filter.mode.is_some_and(|m| m >= 4) {
            app.prefs.filter.mode = Some(0)
        }
        app.prefs.volume = app.prefs.volume.clamp(0., 1.);
        app.reload();
        app
    }
    fn save(&mut self) {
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
        self.detail = index;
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
        if self.diagnostic || self.media.job.is_some() {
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
        let path = self.path.clone();
        let id = data.plays[index].id.clone();
        self.media.start(move || {
            score_explorer::replays::export_read_only(&path, &id, &dir)
                .map(|file| media::Done::Export(id, file))
        });
    }
    fn timeout(&self) -> i32 {
        if self.next_paint || self.dirty || self.rerank {
            0
        } else if self.loading.is_some() || self.art.pending || self.media.job.is_some() {
            16
        } else if self.media.playing.is_some() {
            250
        } else {
            -1
        }
    }
}
fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let mut probe = None;
    let mut source = None;
    let mut retry = false;
    let mut table = false;
    while let Some(arg) = args.next() {
        if arg == "--probe" {
            probe = Some(PathBuf::from(
                args.next().ok_or("Specify a diagnostics output folder")?,
            ));
        } else if arg == "--table" {
            table = true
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
        .then(|| root.join("dev.score-explorer.nuklear/preferences.json"));
    let path = source.unwrap_or_else(|| root.join("dev.score-explorer.desktop/library.sqlite"));
    let mut win = window::Window::open(probe.is_some())?;
    let mut app = App::new(path, store, probe.is_some());
    if table {
        app.prefs.cards = false;
    }
    if retry {
        app.analysis.page = Page::Retry;
        app.prefs.filter.mode = Some(0);
    }
    if let Some(dir) = probe {
        return diagnostics::run(&mut win, &mut app, &dir);
    }
    let mut timeout = 0;
    while let Some(mut ui) = win.begin(timeout, [0, 0])? {
        app.poll();
        app.draw(&mut ui);
        timeout = app.timeout();
    }
    app.save();
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        if std::env::args_os().any(|a| a == "--probe") {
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
