//! One-way migration from Score Explorer for Windows. A completed import is
//! recorded with the native preferences, after persisting media and retries.
//! Automatic merges never replace native settings, notes or named searches.
mod filters;
mod storage;
#[cfg(test)]
mod tests;

use crate::{
    media::preferences::Preferences as MediaPreferences, preferences::Preferences, query::Sort,
    retry::Retries,
};
use rusqlite::{Connection, OpenFlags};
use score_explorer::replay_actions::{self, Client};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::btree_map::Entry,
    fs,
    path::{Path, PathBuf},
};
use storage::Values;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Automatic,
    Merge,
    UseInstalled,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    pub searches: usize,
    pub pins: usize,
    pub dismissed: usize,
    pub kept: usize,
    pub skipped: usize,
    pub appearance: bool,
    pub media: bool,
}

impl Report {
    pub fn summary(&self) -> String {
        let settings = match (self.appearance, self.media) {
            (true, true) => "Imported display and replay settings.",
            (false, true) => "Kept native display settings. Imported replay settings.",
            (true, false) => "Imported display settings. Kept native replay settings.",
            (false, false) => "Kept native settings.",
        };
        let mut summary = format!(
            "{settings} Added {} searches, {} pins and {} dismissals.",
            self.searches, self.pins, self.dismissed
        );
        if self.kept > 0 {
            summary.push_str(&format!(" Kept {} existing entries.", self.kept));
        }
        if self.skipped > 0 {
            summary.push_str(&format!(
                " Skipped {} invalid or unavailable items.",
                self.skipped
            ));
        }
        summary
    }
}

pub(crate) fn installed_root() -> Option<PathBuf> {
    crate::library_tools::installed_path()?
        .parent()
        .map(Path::to_owned)
}

fn value<T: serde::de::DeserializeOwned>(
    values: &Values,
    key: &str,
    report: &mut Report,
) -> Option<T> {
    let text = values.get(key)?;
    match serde_json::from_str(text) {
        Ok(v) => Some(v),
        Err(_) => {
            report.skipped += 1;
            None
        }
    }
}

fn display(prefs: &mut Preferences, values: &Values, report: &mut Report) {
    if let Some(id) = values.get("sx-theme") {
        // These indices match ui::themes::THEMES, including the original
        // native preview's choice of Bento at position zero.
        let names = [
            "bento",
            "dark",
            "light",
            "serika",
            "nord",
            "catppuccin",
            "paper",
            "osu-web",
            "discord",
        ];
        if let Some(index) = names.iter().position(|n| *n == id) {
            prefs.theme = index;
        } else {
            report.skipped += 1;
        }
    }
    if let Some(view) = value::<String>(values, "sx-view", report) {
        match view.as_str() {
            "cards" => prefs.cards = true,
            "table" => prefs.cards = false,
            _ => report.skipped += 1,
        }
    }
    if let Some(roman) = value(values, "sx-romanize-japanese", report) {
        prefs.romanized = roman;
    }
    if let Some(raw) = value::<Value>(values, "sx-filters", report) {
        if let Some(mut search) = filters::parse(raw) {
            search.default_player =
                search.account.is_none() && !values.contains_key("sx-player-selected");
            prefs.current = Some(search);
        } else {
            report.skipped += 1;
        }
    }
    if let Some(metric) = value::<String>(values, "sx-metric", report) {
        match metric.as_str() {
            "stars" => prefs.metric = Sort::Stars,
            "accuracy" => prefs.metric = Sort::Accuracy,
            "pp" => prefs.metric = Sort::Pp,
            _ => report.skipped += 1,
        }
    }
    if let Some(folder) = value::<String>(values, "sx-download-songs", report) {
        if folder.is_empty() || Path::new(&folder).is_absolute() {
            prefs.recovery_folder = folder;
        } else {
            report.skipped += 1;
        }
    }
    // A remembered destination is a suggestion. Importing preferences never
    // starts a download or silently schedules two apps against one Songs folder.
    prefs.recovery_suggested = value(values, "sx-auto-downloads", report).unwrap_or(false);
    report.appearance = true;
}

fn searches(prefs: &mut Preferences, values: &Values, report: &mut Report) {
    let Some(entries) = value::<Vec<Value>>(values, "sx-searches", report) else {
        return;
    };
    for mut item in entries {
        let Some(name) = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
        else {
            report.skipped += 1;
            continue;
        };
        let Some(mut search) = item
            .get_mut("filters")
            .and_then(|f| filters::parse(f.take()))
        else {
            report.skipped += 1;
            continue;
        };
        search.linked_from = item
            .get("linkedFrom")
            .and_then(Value::as_str)
            .map(str::to_owned);
        match prefs.saved.entry(name) {
            Entry::Vacant(slot) => {
                slot.insert(search);
                report.searches += 1;
            }
            Entry::Occupied(_) => report.kept += 1,
        }
    }
}

fn media(settings: &mut MediaPreferences, values: &Values, db: &Path, report: &mut Report) {
    if let Some(folder) = value::<String>(values, "sx-replay-folder", report) {
        if folder.is_empty() {
            settings.folder = None;
        } else if Path::new(&folder).is_absolute() {
            settings.folder = Some(folder.into());
        } else {
            report.skipped += 1;
        }
    }
    if let Some(reveal) = value(values, "sx-replay-auto-reveal", report) {
        settings.reveal = reveal;
    }
    if let Some(check) = value(values, "sx-online-replays", report) {
        settings.check_online = check;
    }
    if let Some(volume) = value::<f32>(values, "sx-volume", report) {
        if volume.is_finite() {
            settings.volume = volume.clamp(0., 1.);
        } else {
            report.skipped += 1;
        }
    }
    if db.is_file() {
        let launchers = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())
            .and_then(|c| replay_actions::read_settings(&c));
        if let Ok(mut launchers) = launchers {
            for client in [Client::Stable, Client::Lazer] {
                if let Some(path) = launchers.launcher(client)
                    && replay_actions::verified_launcher(path).is_err()
                {
                    launchers.set_launcher(client, None);
                    report.skipped += 1;
                }
            }
            settings.launchers = launchers;
        } else {
            report.skipped += 1;
        }
    }
    report.media = true;
}

pub(crate) struct Imported {
    pub prefs: Preferences,
    pub media: MediaPreferences,
    pub retries: Retries,
}

fn apply(home: &Path, db: &Path, mode: Mode, values: &Values) -> Result<Imported, String> {
    let settings = home.join("settings.json");
    let retries_path = home.join("retries.json");
    let mut prefs = Preferences::open(&settings)?;
    let mut settings_media = MediaPreferences::read(home)?;
    let mut retries = Retries::load(retries_path.clone());
    let mut report = Report::default();
    let use_settings =
        |path: &Path| mode == Mode::UseInstalled || (mode == Mode::Automatic && !path.exists());
    if use_settings(&settings) {
        display(&mut prefs, values, &mut report);
    }
    if use_settings(&home.join("media.json")) {
        media(&mut settings_media, values, db, &mut report);
    }
    searches(&mut prefs, values, &mut report);
    if let Some(raw) = values.get("sx-retry-lists-v1") {
        retries.import_old(raw, &mut report)?;
    }

    // Commit each file atomically. A failure before the final marker can be
    // retried because every merge above is keyed and idempotent.
    if mode == Mode::UseInstalled {
        let backup = tempfile::Builder::new()
            .prefix("before-import-")
            .tempdir_in(home)
            .map_err(|e| e.to_string())?;
        for name in ["settings.json", "media.json", "retries.json"] {
            let old = home.join(name);
            if old.is_file() {
                fs::copy(old, backup.path().join(name)).map_err(|e| e.to_string())?;
            }
        }
        let _ = backup.keep();
    }
    if values.contains_key("sx-retry-lists-v1") {
        retries.save_import(&retries_path)?;
    }
    if report.media {
        settings_media.write(home)?;
    }
    prefs.migration = Some(report);
    prefs.save()?;
    Ok(Imported {
        prefs,
        media: settings_media,
        retries,
    })
}

fn run(home: &Path, installed: &Path, mode: Mode) -> Result<Option<Imported>, String> {
    let path = installed.join("EBWebView/Default/Local Storage/leveldb");
    if mode == Mode::Automatic && !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(None);
    }
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(home.join("migration.lock"))
        .map_err(|e| e.to_string())?;
    lock.try_lock()
        .map_err(|_| "Another native window is importing settings.")?;
    // Recheck under the lock in case two previews started together.
    if mode == Mode::Automatic
        && Preferences::open(&home.join("settings.json"))?
            .migration
            .is_some()
    {
        return Ok(None);
    }
    let values = storage::read(&path)?;
    if values.is_empty() {
        return Err(
            "No saved Score Explorer settings were found for the installed Windows app.".into(),
        );
    }
    apply(home, &installed.join("library.sqlite"), mode, &values).map(Some)
}

pub(crate) fn first_launch(
    home: &Path,
    installed: &Path,
) -> Result<(Preferences, Option<String>), String> {
    let prefs = Preferences::open(&home.join("settings.json"))?;
    if prefs.migration.is_some() {
        return Ok((prefs, None));
    }
    match run(home, installed, Mode::Automatic) {
        Ok(Some(imported)) => {
            let msg = imported.prefs.migration.as_ref().map(Report::summary);
            Ok((imported.prefs, msg))
        }
        Ok(None) => Ok((prefs, None)),
        Err(e) => Ok((
            prefs,
            Some(format!(
                "Tauri import paused. {e} Retry in Library & settings."
            )),
        )),
    }
}

pub(crate) fn manual(home: &Path, installed: &Path, mode: Mode) -> Result<Imported, String> {
    run(home, installed, mode)?.ok_or_else(|| "No installed profile found.".into())
}
