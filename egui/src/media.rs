//! Native playback and replay actions. Heavy work starts only after an action.
mod audio;
pub(crate) mod preferences;
mod visible;

use self::{audio::Playback, preferences::Preferences};
use crate::catalog::Play;
use eframe::egui::{self, Button, Ui};
use score_explorer::{
    api_settings,
    online_replays::{self, Service},
    replay_actions::{Client, Destination, Launchers, ReplayActions},
    replays,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

#[derive(Clone, PartialEq, Eq)]
struct Selection {
    library: PathBuf,
    id: Box<str>,
}

impl Selection {
    fn new(path: &Path, id: &str) -> Self {
        Self {
            library: path.to_path_buf(),
            id: id.into(),
        }
    }

    fn matches(&self, path: &Path, id: &str) -> bool {
        self.library == path && self.id.as_ref() == id
    }
}

struct ReplayState {
    selection: Selection,
    local: Option<bool>,
    online: Option<bool>,
    feedback: String,
}

struct Exported {
    selection: Selection,
    path: PathBuf,
}

enum Done {
    Audio(Playback),
    Local(Selection, bool),
    Online(Selection, online_replays::Status),
    Export(Exported, Option<String>, Option<PathBuf>),
    FileAction,
    Api(api_settings::State),
    Folder(Option<PathBuf>),
    Launcher(Client, Option<PathBuf>),
}

pub struct Media {
    prefs: Preferences,
    cards: visible::Checks,
    settings_dir: Option<PathBuf>,
    service: Arc<Service>,
    api: api_settings::State,
    client_id: String,
    secret: String,
    restore: bool,
    replay: Option<ReplayState>,
    exports: ReplayActions,
    last_export: Option<Exported>,
    active: Option<Playback>,
    volume_dirty: bool,
    job: Option<Receiver<Result<Done, String>>>,
    feedback: String,
}

impl Default for Media {
    fn default() -> Self {
        Self::isolated()
    }
}

impl Media {
    pub fn isolated() -> Self {
        Self::from_home(None)
    }

    pub fn from_home(settings_dir: Option<PathBuf>) -> Self {
        let (prefs, feedback) = match settings_dir.as_deref().map(Preferences::read).transpose() {
            Ok(prefs) => (prefs.unwrap_or_default(), String::new()),
            Err(error) => (Preferences::default(), error),
        };
        Self {
            prefs,
            cards: Default::default(),
            settings_dir,
            service: Arc::default(),
            api: api_settings::State::default(),
            client_id: String::new(),
            secret: String::new(),
            restore: true,
            replay: None,
            exports: ReplayActions::default(),
            last_export: None,
            active: None,
            volume_dirty: false,
            job: None,
            feedback,
        }
    }
}

impl Media {
    pub fn service(&self) -> Arc<Service> {
        Arc::clone(&self.service)
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub fn apply_preferences(&mut self, prefs: Preferences) {
        self.prefs = prefs;
        self.clear_cards();
    }

    pub fn playing(&self) -> bool {
        self.active.is_some()
    }

    fn saved_api_cache(&self) -> Option<PathBuf> {
        self.settings_dir
            .as_ref()
            .map(|dir| dir.join("osu-api.sqlite"))
    }

    fn cache_path(&self) -> Result<PathBuf, String> {
        let base = self
            .settings_dir
            .as_ref()
            .ok_or("Could not locate native settings")?;
        std::fs::create_dir_all(base)
            .map_err(|error| format!("Could not prepare native settings: {error}"))?;
        Ok(base.join("osu-api.sqlite"))
    }

    fn save(&mut self) {
        if let Some(dir) = &self.settings_dir
            && let Err(error) = self.prefs.write(dir)
        {
            self.feedback = error;
        }
    }

    fn start(
        &mut self,
        ctx: &egui::Context,
        work: impl FnOnce() -> Result<Done, String> + Send + 'static,
    ) {
        if self.busy() {
            return;
        }
        self.feedback.clear();
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        match thread::Builder::new()
            .name("score media".into())
            .spawn(move || {
                let _ = tx.send(work());
                ctx.request_repaint();
            }) {
            Ok(_) => self.job = Some(rx),
            Err(error) => self.feedback = format!("Could not start the media task: {error}"),
        };
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if self.active.as_ref().is_some_and(Playback::ended) {
            self.active = None;
        }
        if !self.busy()
            && std::mem::take(&mut self.restore)
            && let Some(path) = self.saved_api_cache()
            && path.is_file()
        {
            let service = self.service();
            self.start(ctx, move || {
                api_settings::restore(&path, &service).map(Done::Api)
            });
        }
        let Some(rx) = &self.job else {
            return;
        };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err("The media task stopped unexpectedly. Try again.".into())
            }
        };
        self.job = None;
        match result {
            Ok(Done::Audio(playback)) => self.active = Some(playback),
            Ok(Done::Local(selection, available)) => {
                if let Some(row) = self
                    .replay
                    .as_mut()
                    .filter(|row| row.selection == selection)
                {
                    row.local = Some(available);
                    row.feedback = if available {
                        "Local replay available"
                    } else {
                        "No matching local replay found"
                    }
                    .into();
                }
            }
            Ok(Done::Online(selection, status)) => {
                if let Some(row) = self
                    .replay
                    .as_mut()
                    .filter(|row| row.selection == selection)
                {
                    row.online = match status.state.as_str() {
                        "available" => Some(true),
                        "unavailable" | "no-id" | "mismatch" => Some(false),
                        _ => None,
                    };
                    row.feedback = status.message;
                    if let Some(wait) = status.retry_after {
                        row.feedback
                            .push_str(&format!(" Try again in {wait} seconds."));
                    }
                }
            }
            Ok(Done::Export(exported, warning, chosen)) => {
                self.feedback = match warning {
                    Some(warning) => format!("Replay saved. {warning}"),
                    None => "Replay saved.".into(),
                };
                self.last_export = Some(exported);
                if let Some(dir) = chosen {
                    self.prefs.folder = Some(dir);
                    self.save();
                }
            }
            Ok(Done::FileAction) => {}
            Ok(Done::Api(state)) => {
                self.client_id.clone_from(&state.client_id);
                self.api = state;
            }
            Ok(Done::Folder(Some(dir))) => {
                self.prefs.folder = Some(dir);
                self.save();
            }
            Ok(Done::Launcher(client, Some(file))) => {
                self.prefs.launchers.set_launcher(client, Some(file));
                self.save();
            }
            Ok(Done::Folder(None) | Done::Launcher(_, None)) => {}
            Err(error) => self.feedback = error,
        }
    }

    fn set_selection(&mut self, path: &Path, id: &str) {
        if self
            .replay
            .as_ref()
            .is_none_or(|row| !row.selection.matches(path, id))
        {
            self.replay = Some(ReplayState {
                selection: Selection::new(path, id),
                local: None,
                online: None,
                feedback: String::new(),
            });
        }
    }

    pub fn actions(&mut self, ui: &mut Ui, path: &Path, play: &Play, _writable: bool) {
        let id = &play.id;
        self.set_selection(path, id);
        let row = self.replay.as_ref();
        let online = row.is_some_and(|row| row.online == Some(true));
        let local = row.is_some_and(|row| row.local == Some(true));
        let exported = self
            .last_export
            .as_ref()
            .is_some_and(|item| item.selection.matches(path, id));
        let ready = !self.busy();
        let ctx = ui.ctx().clone();
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(ready, Button::new("Play song")).clicked() {
                let selection = Selection::new(path, id);
                self.active = None;
                let volume = self.prefs.volume;
                let repaint = ctx.clone();
                self.start(&ctx, move || {
                    let track = audio::load(&selection.library, &selection.id)?;
                    Playback::start(track, volume, repaint).map(Done::Audio)
                });
            }
            if ui
                .add_enabled(ready, Button::new("Check local replay"))
                .clicked()
            {
                let selection = Selection::new(path, id);
                let cache = self.saved_api_cache();
                self.start(&ctx, move || {
                    let mut available =
                        replays::availability_read_only(&selection.library, &selection.id)?;
                    if !available && let Some(cache) = cache.filter(|path| path.is_file()) {
                        available = online_replays::has_cached_replay(
                            &selection.library,
                            &cache,
                            &selection.id,
                        )?;
                    }
                    Ok(Done::Local(selection, available))
                });
            }
            if ui
                .add_enabled(
                    ready,
                    Button::new(if online && !local {
                        "Download replay"
                    } else {
                        "Export replay"
                    }),
                )
                .clicked()
            {
                self.export(&ctx, Selection::new(path, id), online, None);
            }
            if ui.add_enabled(ready, Button::new("Open in osu!")).clicked() {
                self.open(&ctx, path, id, online, self.prefs.launchers.preferred());
            }
            ui.add_enabled_ui(ready, |ui| {
                let mut choice = None;
                ui.menu_button("Open with", |ui| {
                    for (target, label, enabled) in [
                        (Destination::Default, "System default (.osr)", true),
                        (
                            Destination::Stable,
                            "osu!stable",
                            self.prefs.launchers.launcher(Client::Stable).is_some(),
                        ),
                        (
                            Destination::Lazer,
                            "osu!lazer",
                            self.prefs.launchers.launcher(Client::Lazer).is_some(),
                        ),
                    ] {
                        if ui.add_enabled(enabled, Button::new(label)).clicked() {
                            choice = Some(target);
                            ui.close();
                        }
                    }
                });
                if let Some(target) = choice {
                    self.open(&ctx, path, id, online, target);
                }
            });
            if exported
                && ui
                    .add_enabled(ready, Button::new("Show in folder"))
                    .clicked()
                && let Some(item) = &self.last_export
            {
                let file = item.path.clone();
                let exports = self.exports.clone();
                self.start(&ctx, move || {
                    reveal(&exports, &file)?;
                    Ok(Done::FileAction)
                });
            }
            if ui
                .add_enabled(
                    ready && self.api.connected,
                    Button::new("Check online replay"),
                )
                .on_disabled_hover_text(
                    "Connect the osu! API in Library & settings to check for online replays.",
                )
                .clicked()
            {
                let selection = Selection::new(path, id);
                let service = self.service();
                match self.cache_path() {
                    Ok(cache) => self.start(&ctx, move || {
                        let status =
                            service.check_read_only(&selection.library, &cache, &selection.id)?;
                        Ok(Done::Online(selection, status))
                    }),
                    Err(error) => self.feedback = error,
                }
            }
            if ui.add_enabled(ready, Button::new("Score page")).clicked() {
                let selection = Selection::new(path, id);
                self.start(&ctx, move || {
                    let url =
                        online_replays::preferred_score_url(&selection.library, &selection.id)?;
                    open::that(url).map_err(|error| {
                        format!("Could not open the score in your browser: {error}")
                    })?;
                    Ok(Done::FileAction)
                });
            }
            if self.busy() {
                ui.spinner();
            }
        });
        if let Some(row) = self.replay.as_ref().filter(|row| !row.feedback.is_empty()) {
            ui.label(&row.feedback);
        }
        if !self.feedback.is_empty() {
            ui.label(&self.feedback);
        }
    }

    fn open(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        id: &str,
        online: bool,
        target: Destination,
    ) {
        if let Some(item) = self
            .last_export
            .as_ref()
            .filter(|item| item.selection.matches(path, id))
        {
            let file = item.path.clone();
            let exports = self.exports.clone();
            let launchers = self.prefs.launchers.clone();
            self.start(ctx, move || {
                open_replay(&exports, &launchers, target, &file)?;
                Ok(Done::FileAction)
            });
        } else {
            self.export(ctx, Selection::new(path, id), online, Some(target));
        }
    }

    fn export(
        &mut self,
        ctx: &egui::Context,
        selection: Selection,
        online: bool,
        target: Option<Destination>,
    ) {
        let folder = self.prefs.folder.clone();
        let reveal_after = self.prefs.reveal;
        let remember = self.prefs.remember_folder;
        let launchers = self.prefs.launchers.clone();
        let exports = self.exports.clone();
        let service = self.service();
        let cache = if online {
            match self.cache_path() {
                Ok(path) => Some(path),
                Err(error) => {
                    self.feedback = error;
                    return;
                }
            }
        } else {
            None
        };
        let saved_cache = self.saved_api_cache();
        self.start(ctx, move || {
            let picked = folder.is_none();
            let Some(dir) = folder.or_else(pick_folder) else {
                return Ok(Done::FileAction);
            };
            let file = if let Some(cache) = cache {
                service.export_read_only(&selection.library, &cache, &selection.id, &dir)?
            } else {
                match replays::export_read_only(&selection.library, &selection.id, &dir) {
                    Ok(file) => file,
                    Err(error) => {
                        let Some(saved_cache) = saved_cache.filter(|path| path.is_file()) else {
                            return Err(error);
                        };
                        online_replays::copy_cached_replay(
                            &selection.library,
                            &saved_cache,
                            &selection.id,
                            &dir,
                        )?
                        .ok_or(error)?
                    }
                }
            };
            exports.record_export(&file);
            let action = if let Some(target) = target {
                open_replay(&exports, &launchers, target, &file)
            } else if reveal_after {
                reveal(&exports, &file)
            } else {
                Ok(())
            };
            Ok(Done::Export(
                Exported {
                    selection,
                    path: file,
                },
                action.err(),
                (picked && remember).then_some(dir),
            ))
        });
    }

    pub fn player(&mut self, ui: &mut Ui) {
        let previous = self.prefs.volume;
        if self
            .active
            .as_mut()
            .is_some_and(|playback| playback.show(ui, &mut self.prefs.volume, &mut self.feedback))
        {
            self.active = None;
        }
        self.volume_dirty |= previous.to_bits() != self.prefs.volume.to_bits();
        if self.volume_dirty && !ui.input(|input| input.pointer.primary_down()) {
            self.volume_dirty = false;
            self.save();
        }
    }
}

fn pick_folder() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose a replay export folder")
        .pick_folder()
}

fn open_replay(
    actions: &ReplayActions,
    settings: &Launchers,
    target: Destination,
    file: &Path,
) -> Result<(), String> {
    if actions.open_with(settings, target, file)? {
        return Ok(());
    }
    #[cfg(windows)]
    let result = actions.open_associated(file);
    #[cfg(not(windows))]
    let result = open::that(actions.exported_path(file)?).map_err(|err| err.to_string());
    result.map_err(|error| format!("Could not open this replay. Set a system .osr association or choose an osu! launcher in Settings. {error}"))
}

fn reveal(actions: &ReplayActions, file: &Path) -> Result<(), String> {
    #[cfg(windows)]
    let result = actions.reveal_export(file);
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(actions.exported_path(file)?)
        .status()
        .map_err(|error| error.to_string())
        .and_then(|status| {
            if status.success() {
                Ok(())
            } else {
                Err("Could not reveal the file".into())
            }
        });
    #[cfg(not(any(windows, target_os = "macos")))]
    let result = actions.exported_path(file).and_then(|path| {
        let folder = path.parent().ok_or("Missing replay folder")?;
        open::that(folder).map_err(|err| err.to_string())
    });
    result.map_err(|error| format!("Could not open the replay folder: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Catalog;
    use egui_kittest::{Harness, kittest::Queryable};
    use rusqlite::params;
    use std::time::{Duration, Instant};

    fn settle(harness: &mut Harness<'_, Media>) {
        let deadline = Instant::now() + Duration::from_secs(5);
        harness.step();
        while harness.state().busy() || harness.state().restore {
            assert!(Instant::now() < deadline, "media work did not finish");
            thread::sleep(Duration::from_millis(4));
            harness.step();
        }
        harness.run();
    }

    #[test]
    fn reopening_checks_only_the_private_api_cache_and_allows_retry() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("osu-api.sqlite");
        let open = || {
            Harness::builder()
                .with_size([910.0, 1200.0])
                .build_ui_state(
                    |ui, media: &mut Media| {
                        media.poll(ui.ctx());
                        media.settings(ui, Path::new("unused.sqlite"), false);
                    },
                    Media::from_home(Some(dir.path().to_owned())),
                )
        };
        let mut first = open();
        settle(&mut first);
        assert!(!first.state().api.saved && !cache.exists());
        drop(first);

        // Malformed records fail before any network or system keyring access.
        score_explorer::library::db_for_inspection(&cache)
            .unwrap()
            .execute_batch(
                "INSERT INTO metadata VALUES('osu_api_connection_dpapi_v1','invalid fixture');
                 INSERT INTO metadata VALUES('osu_api_connection_keyring_v1','invalid fixture');",
            )
            .unwrap();
        let mut reopened = open();
        settle(&mut reopened);
        assert!(reopened.state().api.saved && !reopened.state().api.connected);
        let message = &reopened.state().api.message;
        assert!(!message.is_empty() && !message.contains("invalid fixture"));
        reopened.get_by_label(message);

        // Simulate the cache being cleared in a second window, then retry.
        rusqlite::Connection::open(&cache)
            .unwrap()
            .execute(
                "DELETE FROM metadata WHERE key LIKE 'osu_api_connection_%'",
                [],
            )
            .unwrap();
        reopened.get_by_label("Retry saved connection").click();
        settle(&mut reopened);
        assert!(!reopened.state().api.saved && !reopened.state().api.connected);
        assert!(reopened.state().api.message.is_empty());
    }

    #[test]
    fn offline_media_controls_check_local_replay_and_report_missing_audio() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.sqlite");
        let conn = score_explorer::library::db_for_inspection(&db).unwrap();
        let score = serde_json::json!({
            "id": "stable:fixture", "mapHash": "0123456789abcdef0123456789abcdef",
            "player": "Fixture", "mode": 0, "date": "2018-01-01T00:00:00Z",
            "title": "Practice song", "artist": "Artist", "difficulty": "Test", "mapper": "Mapper",
            "n300": 10, "n100": 0, "n50": 0, "misses": 0, "mods": 0, "combo": 10,
            "rawScore": 100000, "fc": true, "ss": true, "source": "stable",
            "status": "Fixture", "hasArtwork": false
        });
        conn.execute(
            "INSERT INTO scores (id, data) VALUES (?1, ?2)",
            params!["stable:fixture", score.to_string()],
        )
        .unwrap();
        drop(conn);
        let before = std::fs::read(&db).unwrap();
        let data = Catalog::open(&db).unwrap();
        let path = db.clone();
        let mut harness = Harness::builder().with_size([730.0, 400.0]).build_ui_state(
            move |ui, state: &mut Media| {
                state.poll(ui.ctx());
                state.actions(ui, &path, &data.plays[0], false);
            },
            Media::default(),
        );

        harness.get_by_label("Check local replay").click();
        settle(&mut harness);
        harness.get_by_label("No matching local replay found");
        harness.get_by_label("Play song").click();
        settle(&mut harness);
        harness.get_by_label_contains("No installed audio found");
        assert_eq!(std::fs::read(&db).unwrap(), before);
    }

    #[test]
    fn media_preferences_are_available_without_a_saved_library() {
        let mut harness = Harness::builder().with_size([790.0, 990.0]).build_ui_state(
            |ui, state: &mut Media| {
                state.settings(ui, Path::new("unused.sqlite"), false);
            },
            Media::default(),
        );
        harness
            .get_by_label("Show in folder after exporting")
            .click();
        harness.run();
        assert!(harness.state().prefs.reveal);
        assert!(!harness.state().busy());
    }
}
