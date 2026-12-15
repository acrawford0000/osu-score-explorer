mod algorithm;
mod import;

use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, BufReader},
    path::{Path, PathBuf},
    sync::{Arc, Weak, mpsc},
};

use eframe::egui::{self, Button, RichText, ScrollArea, TextEdit, Ui};
use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, Play};

use algorithm::{Report, Suggestion};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Attempt<'a> {
    map: &'a str,
    rules: Option<(bool, &'a str)>,
}

impl<'a> Attempt<'a> {
    fn of(data: &'a Catalog, play: &'a Play) -> Self {
        let revision = &data.songs[play.song].hash;
        let rules = &data.rules[play.rules];
        Self {
            map: if revision.is_empty() {
                &play.id
            } else {
                revision
            },
            rules: Some((rules.gameplay_lazer, &rules.canonical)),
        }
    }

    fn for_completion(self, any_mods: bool) -> Self {
        if any_mods {
            Self {
                map: self.map,
                rules: None,
            }
        } else {
            self
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
struct Goal {
    map: String,
    gameplay_lazer: bool,
    #[serde(deserialize_with = "read_rules")]
    rules: String,
}

fn read_rules<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let text = String::deserialize(deserializer)?;
    let mut mods: Vec<(String, serde_json::Value)> =
        serde_json::from_str(&text).map_err(serde::de::Error::custom)?;
    Ok(crate::catalog::canonical_rules(&mut mods))
}

impl Goal {
    fn of(data: &Catalog, play: &Play) -> Self {
        let attempt = Attempt::of(data, play);
        let rules = &data.rules[play.rules];
        Self {
            map: attempt.map.to_owned(),
            gameplay_lazer: rules.gameplay_lazer,
            rules: rules.canonical.to_string(),
        }
    }

    fn borrow(&self) -> Attempt<'_> {
        Attempt {
            map: &self.map,
            rules: Some((self.gameplay_lazer, &self.rules)),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
struct Pin {
    goal: Goal,
    score_id: String,
    title: String,
    romanized: Option<String>,
    difficulty: String,
    date: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    done: bool,
}

impl Pin {
    fn of(data: &Catalog, index: usize) -> Self {
        let play = &data.plays[index];
        let song = &data.songs[play.song];
        Self {
            goal: Goal::of(data, play),
            score_id: play.id.to_string(),
            title: song.title.clone(),
            romanized: song.roman_title.clone(),
            difficulty: song.difficulty.clone(),
            date: play.date.to_string(),
            note: String::new(),
            done: false,
        }
    }

    fn title(&self, romanized: bool) -> &str {
        self.romanized
            .as_deref()
            .filter(|s| !s.trim().is_empty() && (romanized || self.title.trim().is_empty()))
            .unwrap_or(&self.title)
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct Preferences {
    pins: Vec<Pin>,
    dismissed: Vec<String>,
    any_mods: bool,
    max_stars: Option<f64>,
}

fn scope(account: &str, mode: u8) -> String {
    format!("{mode}/{account}")
}

struct Query {
    data: Weak<Catalog>,
    account: usize,
    mode: u8,
    revision: u64,
}

impl Query {
    fn matches(&self, data: &Arc<Catalog>, account: usize, mode: u8, revision: u64) -> bool {
        std::ptr::eq(self.data.as_ptr(), Arc::as_ptr(data))
            && self.account == account
            && self.mode == mode
            && self.revision == revision
    }
}

enum Change {
    Remove(usize, Pin),
    Dismiss(String),
    Restore(Vec<String>),
}

#[derive(Default)]
pub struct Retries {
    lists: HashMap<String, Preferences>,
    path: Option<PathBuf>,
    save_message: Option<String>,
    message: String,
    undo: Option<(String, Change)>,
    cap_text: String,
    cap_scope: String,
    revision: u64,
    report: Option<(Query, Report)>,
    pending: Option<(Query, mpsc::Receiver<Report>)>,
    compute_error: Option<Query>,
}

impl Retries {
    pub fn load(path: PathBuf) -> Self {
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Self {
                    path: Some(path),
                    ..Self::default()
                };
            }
            Err(error) => {
                return Self {
                    save_message: Some(format!("Could not open saved retries. {error}")),
                    ..Self::default()
                };
            }
        };
        match serde_json::from_reader(BufReader::new(file)) {
            Ok(lists) => Self {
                path: Some(path),
                lists,
                ..Self::default()
            },
            Err(error) => Self {
                save_message: Some(format!("Could not read saved retries. {error}")),
                ..Self::default()
            },
        }
    }

    /// Call after a reload that changed account identities in the same library.
    /// A pin follows its original score only if the revision and rules still match
    /// and moving it would preserve every existing note.
    pub fn reassign(&mut self, data: &Catalog) {
        let mut changes = Vec::new();
        for (from, list) in &self.lists {
            for pin in &list.pins {
                let Ok(index) = data
                    .plays
                    .binary_search_by(|p| p.id.as_ref().cmp(&pin.score_id))
                else {
                    continue;
                };
                let play = &data.plays[index];
                let to = scope(&data.players[play.account].key, play.mode);
                let same_mode = from
                    .split_once('/')
                    .and_then(|(mode, _)| mode.parse::<u8>().ok())
                    == Some(play.mode);
                if same_mode && *from != to && pin.goal.borrow() == Attempt::of(data, play) {
                    changes.push((from.clone(), to, pin.goal.clone()));
                }
            }
        }
        let mut changed = false;
        for (from, to, goal) in changes {
            if self
                .lists
                .get(&to)
                .is_some_and(|l| l.pins.iter().any(|p| p.goal == goal))
            {
                continue;
            }
            if let Some(origin) = self.lists.get_mut(&from)
                && let Some(index) = origin.pins.iter().position(|p| p.goal == goal)
            {
                let pin = origin.pins.remove(index);
                self.lists.entry(to).or_default().pins.push(pin);
                changed = true;
            }
        }
        if changed {
            self.undo = None;
            self.reset();
            self.save();
        }
    }

    #[cfg(test)]
    pub fn ranking(&self) -> bool {
        self.pending.is_some()
    }

    pub fn reset(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.report = None;
        self.compute_error = None;
    }

    fn save(&mut self) {
        if let Some(path) = &self.path {
            self.save_message = save_to(path, &self.lists)
                .err()
                .map(|error| format!("Could not save the retry list. {error}"));
        }
    }

    fn add(&mut self, data: &Catalog, index: usize) {
        let play = &data.plays[index];
        let key = scope(&data.players[play.account].key, play.mode);
        let pin = Pin::of(data, index);
        let list = self.lists.entry(key).or_default();
        if !list.pins.iter().any(|p| p.goal == pin.goal) {
            self.message = format!("Added {}.", pin.title);
            list.pins.push(pin);
            self.reset();
            self.save();
        }
    }

    pub fn pin_button(&mut self, ui: &mut Ui, data: &Arc<Catalog>, index: usize) {
        let play = &data.plays[index];
        let key = scope(&data.players[play.account].key, play.mode);
        let attempt = Attempt::of(data, play);
        let added = self
            .lists
            .get(&key)
            .is_some_and(|list| list.pins.iter().any(|pin| pin.goal.borrow() == attempt));
        if ui
            .add_enabled(
                !added,
                Button::new(if added {
                    "On retry list"
                } else {
                    "Add to retry list"
                }),
            )
            .clicked()
        {
            self.add(data, index);
        }
        if let Some(message) = &self.save_message {
            ui.label(message);
        }
    }

    fn compute(
        &mut self,
        ctx: &egui::Context,
        data: &Arc<Catalog>,
        account: usize,
        mode: u8,
        key: &str,
    ) {
        if let Some((query, receiver)) = self.pending.take() {
            match receiver.try_recv() {
                Ok(report) if query.matches(data, account, mode, self.revision) => {
                    self.report = Some((query, report));
                }
                Ok(_) => {}
                Err(mpsc::TryRecvError::Empty) => {
                    self.pending = Some((query, receiver));
                    return;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.compute_error = Some(query),
            }
        }
        let valid = |query: &Query| query.matches(data, account, mode, self.revision);
        if self.report.as_ref().is_some_and(|(query, _)| valid(query))
            || self.compute_error.as_ref().is_some_and(valid)
        {
            return;
        }
        let query = Query {
            data: Arc::downgrade(data),
            account,
            mode,
            revision: self.revision,
        };
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let data = Arc::clone(data);
        let preferences = self.lists.get(key).cloned().unwrap_or_default();
        match std::thread::Builder::new()
            .name("retry ranking".into())
            .spawn(move || {
                let now = chrono::Utc::now().timestamp_millis();
                let report = algorithm::report(&data, account, mode, &preferences, now);
                let _ = tx.send(report);
                ctx.request_repaint();
            }) {
            Ok(_) => self.pending = Some((query, rx)),
            Err(_) => self.compute_error = Some(query),
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        data: &Arc<Catalog>,
        account: Option<usize>,
        mode: Option<u8>,
        romanized: bool,
    ) -> Option<usize> {
        let (Some(account), Some(mode)) = (account, mode) else {
            ui.heading("Retry list");
            ui.label("Choose a player and mode to see their retry list.");
            return None;
        };
        let key = scope(&data.players[account].key, mode);
        self.compute(ui.ctx(), data, account, mode, &key);
        if self.cap_scope != key {
            self.cap_text = self
                .lists
                .get(&key)
                .and_then(|list| list.max_stars)
                .map(|cap| cap.to_string())
                .unwrap_or_default();
            self.cap_scope.clone_from(&key);
        }
        let valid = |query: &Query| query.matches(data, account, mode, self.revision);
        let report = self
            .report
            .as_ref()
            .filter(|(query, _)| valid(query))
            .map(|(_, report)| report);
        let failed = self.compute_error.as_ref().is_some_and(valid);
        let list = self.lists.entry(key.clone()).or_default();
        let mut clicked = None;
        let mut add = None;
        let mut save = false;
        let mut rerank = false;

        ScrollArea::vertical().id_salt("retry scroll").show(ui, |ui| {
            ui.heading("Suggested retries");
            ui.label("Close plays that fit your recent results.");
            ui.horizontal_wrapped(|ui| {
                let cap_label = ui.label("Maximum stars");
                let max = ui.add(TextEdit::singleline(&mut self.cap_text).hint_text("Automatic")
                    .desired_width(85.0)).labelled_by(cap_label.id);
                if max.changed() {
                    let text = self.cap_text.trim();
                    let cap = text.parse::<f64>().ok().filter(|n| n.is_finite() && *n > 0.0);
                    if (cap.is_some() || text.is_empty()) && cap != list.max_stars {
                        list.max_stars = cap;
                        rerank = true;
                    }
                }
                rerank |= ui.checkbox(&mut list.any_mods, "Count FCs with any mods").changed();
            });
            if !self.cap_text.trim().is_empty()
                && self.cap_text.trim().parse::<f64>().ok().is_none_or(|v| !v.is_finite() || v <= 0.0)
            {
                ui.label("Enter a positive star rating or leave it blank for automatic.");
            }
            ui.collapsing("How difficulty is estimated", |ui| {
                ui.label("Close plays and full combos at 94% accuracy or better set a difficulty limit. Each speed and difficulty group needs six distinct maps in the last 120 days.");
                ui.label("The limit uses the 70th percentile of each map's typical star rating plus 0.15 stars. If the last 30 days have six qualifying maps and suggest a lower limit, that limit wins.");
                ui.label("Two recent rough runs since the last close result can pause a suggestion. Already cleared goals stay off the suggestions. A manual limit can lower the ceiling or cover sparse history.");
            });

            if failed {
                ui.label("Could not calculate retries.");
                if ui.button("Try again").clicked() {
                    rerank = true;
                }
            } else if let Some(report) = report {
                let mut calibrated = false;
                for band in &report.bands {
                    if let (Some(comfortable), Some(ceiling)) = (band.comfortable, band.ceiling) {
                        calibrated = true;
                        let cap = ceiling.min(list.max_stars.unwrap_or(ceiling));
                        ui.colored_label(ui.visuals().hyperlink_color,format!("{} · {} maps · {comfortable:.2}★ comfortable · up to {cap:.2}★", band.label, band.maps));
                    }
                }
                if report.suggestions.is_empty() {
                    ui.label(if !calibrated && list.max_stars.is_none() {
                        "Recent scores cover too few comparable maps. Set a comfortable star limit or add a score manually."
                    } else {
                        "No close plays fit this difficulty and FC setting."
                    });
                }
                for candidate in &report.suggestions {
                    let play = &data.plays[candidate.index];
                    let song = &data.songs[play.song];
                    let title = song.names(romanized).1;
                    ui.push_id(&*play.id, |ui| {
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(RichText::new(title).strong()).clicked() {
                                clicked = Some(candidate.index);
                            }
                            if ui.button("Add").on_hover_text(format!("Add {title} to retry list")).clicked() {
                                add = Some(candidate.index);
                            }
                            if ui.button("Dismiss").on_hover_text(format!("Dismiss {title}")).clicked() {
                                let map = Attempt::of(data, play).map.to_owned();
                                if !list.dismissed.contains(&map) {
                                    list.dismissed.push(map.clone());
                                    self.undo = Some((key.clone(), Change::Dismiss(map)));
                                    self.message = format!("Dismissed {title}.");
                                    rerank = true;
                                }
                            }
                        });
                        ui.label(suggestion_text(play, candidate, &song.difficulty));
                        ui.colored_label(ui.visuals().selection.stroke.color,format!("Original play {} · FC estimate {}{}",
                            pp(play.pp), pp(play.fc_pp), play.gain().map(|g| format!(" ({g:+.1} pp)")).unwrap_or_default()));
                    });
                }
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Checking your recent scores…");
                });
            }

            if !list.dismissed.is_empty() && ui.button("Restore dismissed").clicked() {
                let dismissed = std::mem::take(&mut list.dismissed);
                self.undo = Some((key.clone(), Change::Restore(dismissed)));
                self.message = "Restored dismissed suggestions.".to_owned();
                rerank = true;
            }

            ui.add_space(13.0);
            ui.heading(format!("My retry list ({})", list.pins.len()));
            if list.pins.is_empty() {
                ui.label("Add a suggestion here or save a map from its score details.");
            }
            let len = list.pins.len();
            let mut reorder = None;
            let mut remove = None;
            for (index, pin) in list.pins.iter_mut().enumerate() {
                let result = report.and_then(|report| report.pins.get(&pin.goal));
                let target = result.and_then(|status| status.target);
                let playable_title = target.map(|i| data.songs[data.plays[i].song].names(romanized).1);
                let title = playable_title.unwrap_or_else(||pin.title(romanized)).to_owned();
                ui.push_id((&pin.goal.map, &pin.goal.rules, pin.goal.gameplay_lazer), |ui| {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if let Some(i) = target {
                            if ui.button(RichText::new(&title).strong()).clicked() {
                                clicked = Some(i);
                            }
                        } else {
                            ui.strong(&title);
                        }
                        if ui.add_enabled(index > 0,Button::new("Up")).on_hover_text(format!("Move {title} up")).clicked() {
                            reorder = Some((index,index-1));
                        }
                        if ui.add_enabled(index + 1 < len,Button::new("Down")).on_hover_text(format!("Move {title} down")).clicked() {
                            reorder = Some((index,index+1));
                        }
                        if ui.button("Remove").on_hover_text(format!("Remove {title}")).clicked() {
                            remove = Some(index);
                        }
                    });
                    if let Some(i) = target {
                        let row = &data.plays[i];
                        ui.label(format!("{} · {} · {}", data.songs[row.song].difficulty, row.mods, stars(row.stars)));
                    } else {
                        ui.label(if report.is_some() { format!("{} · Score unavailable in this library", pin.difficulty) } else { pin.difficulty.clone() });
                    }
                    if let Some(i) = result.and_then(|status| status.fc) {
                        let row = &data.plays[i];
                        ui.label(format!("FC recorded on {} UTC · {}", date_label(row), row.mods));
                    }
                    ui.horizontal_wrapped(|ui| {
                        let edited = ui.add(TextEdit::singleline(&mut pin.note).hint_text("Add a note").char_limit(160))
                            .on_hover_text(format!("Note for {title}"));
                        save |= edited.changed();
                        if ui.button(if pin.done { "Mark active" } else { "Mark done" }).clicked() {
                            pin.done = !pin.done;
                            save = true;
                        }
                        if pin.done {
                            ui.label("Marked done");
                        }
                    });
                });
            }
            if let Some((a, b)) = reorder {
                list.pins.swap(a, b);
                save = true;
            }
            if let Some(index) = remove {
                let removed = list.pins.remove(index);
                self.message = format!("Removed {}.", removed.title(romanized));
                self.undo = Some((key.clone(), Change::Remove(index, removed)));
                rerank = true;
            }
            if let Some(message) = &self.save_message {
                ui.label(message);
            }
            if !self.message.is_empty() && self.undo.as_ref().is_none_or(|(scope,_)| scope == &key) {
                ui.horizontal(|ui| {
                    ui.label(&self.message);
                    if self.undo.is_some() && ui.button("Undo").clicked()
                        && let Some((_,change)) = self.undo.take()
                    {
                        undo(list, change);
                        self.message = "Restored.".to_owned();
                        rerank = true;
                    }
                });
            }
        });

        if let Some(index) = add {
            self.add(data, index);
        } else {
            if rerank {
                self.reset();
            }
            if save || rerank {
                self.save();
            }
        }
        if rerank || add.is_some() {
            ui.ctx().request_repaint();
        }
        clicked
    }
}

fn undo(list: &mut Preferences, change: Change) {
    match change {
        Change::Remove(index, pin) => {
            if !list.pins.iter().any(|p| p.goal == pin.goal) {
                list.pins.insert(index.min(list.pins.len()), pin);
            }
        }
        Change::Dismiss(map) => list.dismissed.retain(|item| item != &map),
        Change::Restore(dismissed) => {
            for map in dismissed {
                if !list.dismissed.contains(&map) {
                    list.dismissed.push(map);
                }
            }
        }
    }
}

fn save_to(path: &Path, lists: &HashMap<String, Preferences>) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(tmp.as_file_mut(), lists)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

fn pp(value: Option<f64>) -> String {
    value.map_or_else(|| "—".to_owned(), |pp| format!("{pp:.1} pp"))
}

fn stars(value: Option<f64>) -> String {
    value.map_or_else(|| "—".to_owned(), |n| format!("{n:.2}★"))
}

fn date_label(play: &Play) -> &str {
    play.date.get(..10).unwrap_or(&play.date)
}

fn suggestion_text(play: &Play, candidate: &Suggestion, difficulty: &str) -> String {
    let accuracy = play
        .accuracy
        .map_or_else(|| "—".to_owned(), |p| format!("{p:.2}%"));
    let close = match play.misses {
        0 => "Combo break".to_owned(),
        1 => "1 miss".to_owned(),
        n => format!("{n} misses"),
    };
    let tries = if candidate.attempts == 1 {
        "close play"
    } else {
        "close plays"
    };
    let reason = if candidate.manual {
        "your limit"
    } else {
        "recent plays"
    };
    format!(
        "{difficulty} · {} · {} · {} UTC · {accuracy} · {close} · {} {tries} · up to {:.2}★ from {reason}",
        play.mods,
        stars(play.stars),
        date_label(play),
        candidate.attempts,
        candidate.ceiling,
    )
}

#[cfg(test)]
mod tests;
