use super::*;
use crate::window::Rect;

impl LibraryTools {
    pub fn ready(&self) -> bool {
        self.writer.is_some() && self.settings.is_some()
    }
    pub fn prioritize(&self, d: &Catalog, visible: &[usize]) {
        if self.calculating {
            self.calculator
                .prioritize(visible.iter().map(|&i| d.plays[i].id.to_string()).collect());
        }
    }
    pub fn calculations(&mut self, u: &mut Ui, path: &Path, b: Rect, ready: bool, current: &str) {
        let Rect { x, y, w, .. } = b;
        let engine = self
            .settings
            .as_ref()
            .map_or(current, |s| s.calculator.as_str());
        let lazer = engine == "lazer";
        u.text(r(x, y, w, 27), 6, 0, TEXT, "PP calculator");
        u.note(r(x,y+31,w,22),"Each engine keeps its results. New lazer PP uses exact installed beatmaps. You can browse while it runs.");
        let idle = ready && !self.busy();
        for (i, (id, label)) in [("lazer", "Lazer 2026 rules"), ("rosu", "rosu-pp 4.0.1")]
            .into_iter()
            .enumerate()
        {
            let q = r(x + i as i32 * 157, y + 65, 148, 36);
            if idle {
                if u.button(q, label, engine == id) && engine != id {
                    self.select_calculator(path, id.into());
                    return;
                }
            } else if engine == id {
                u.text(q, 4, 0, PINK, label);
            }
        }
        if !ready || !lazer {
            return;
        }
        if self.calculating && self.task.is_none() {
            if u.button(r(x + 322, y + 65, 92, 36), "Pause", false) {
                self.calculation(path, calculators::Action::Pause);
            }
            if u.button(r(x + 424, y + 65, 92, 36), "Cancel", false) {
                self.calculation(path, calculators::Action::Cancel);
            }
        } else if idle && u.button(r(x + 322, y + 65, 190, 36), "Calculate remaining PP", false) {
            self.calculation(path, calculators::Action::Resume);
        }
        let p = &self.calculation_status;
        if !p.message.is_empty() {
            u.note(
                r(x, y + 110, w, 28),
                &format!("{} / {}    ·    {}", p.processed, p.total, p.message),
            );
        }
    }
    pub fn folders(&mut self, u: &mut Ui, path: &Path, d: &Catalog, b: Rect, ready: bool) {
        let Rect { x, y, w, h } = b;
        let progress = self.scan.status().unwrap_or_default();
        let idle = ready && !self.busy() && progress.phase == scan::Phase::Idle;
        if idle
            && let Some(i) = self.editing_source
            && i < self.sources.len()
        {
            let s = &mut self.sources[i];
            u.text(
                r(x, y, w, 28),
                6,
                0,
                TEXT,
                if s.kind == "lazer" {
                    "Configure lazer"
                } else {
                    "Configure stable"
                },
            );
            u.note(r(x,y+31,w,26),if s.kind=="lazer"{"Choose the data folder containing client.realm. Custom game locations are supported."}else{"Choose the folder containing scores.db. Leave Songs blank to use its default subfolder."});
            u.field(
                r(x, y + 72, w - 145, 60),
                "Game folder",
                &mut s.root,
                "Full path",
            );
            if u.button(r(x + w - 132, y + 93, 132, 39), "Choose folder", false)
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                s.root = folder.display().to_string();
            }
            if s.kind == "stable" {
                let songs = s.songs.get_or_insert_with(String::new);
                u.field(
                    r(x, y + 148, w - 145, 60),
                    "Custom Songs folder",
                    songs,
                    "Use the default Songs folder",
                );
                if u.button(r(x + w - 132, y + 169, 132, 39), "Choose Songs", false)
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                {
                    *songs = folder.display().to_string();
                }
            }
            if u.button(r(x, y + 234, 150, 38), "Save folder", true) {
                self.save_sources(path);
            }
            if u.button(r(x + 163, y + 234, 100, 38), "Cancel", false) {
                self.revert();
            }
            if self.settings.as_ref().is_some_and(|s| i < s.sources.len())
                && u.link(r(x + w - 156, y + 234, 156, 38), "Remove this folder")
            {
                self.sources.remove(i);
                self.editing_source = None;
                self.save_sources(path);
            }
            u.note(r(x,y+288,w,26),"Removing a folder stops future scans. Imported scores and original game files stay intact.");
            return;
        }
        u.text(r(x, y, w, 29), 6, 0, TEXT, "Game sources");
        u.note(r(x,y+32,w,24),"Rescan checks new and changed data. Recheck reads every map again. Completed folders are saved separately.");
        let sources = if ready {
            self.sources.as_slice()
        } else {
            &d.sources
        };
        let rows = ((h - 200) / 47).max(1) as usize;
        let total = sources.len();
        let start = pages(
            u,
            r(x + w - 174, y, 174, 30),
            &mut self.source_page,
            total,
            rows,
        );
        let mut rescan = None;
        if total == 0 {
            u.label(
                r(x, y + 71, w, 44),
                "Add a stable or lazer folder below, save it, then choose Rescan all.",
            );
        }
        for (j, source) in sources.iter().enumerate().skip(start).take(rows) {
            let yy = y + 67 + 47 * (j - start) as i32;
            u.rect(r(x, yy, w, 1), 0, EDGE, NONE);
            u.text(
                r(x, yy, 62, 46),
                4,
                0,
                TEXT,
                if source.kind == "lazer" {
                    "Lazer"
                } else {
                    "Stable"
                },
            );
            u.note(r(x + 64, yy, w - 280, 46), &source.root);
            if idle {
                if u.link(r(x + w - 198, yy, 96, 46), "Configure") {
                    self.editing_source = Some(j);
                }
                if u.link(r(x + w - 95, yy, 90, 46), "Rescan") {
                    rescan = Some(source.clone());
                }
            }
        }
        let yy = y + 68 + 47 * rows as i32;
        if let Some(source) = rescan {
            self.scan(path, Some(vec![source]), false);
            return;
        }
        if idle {
            for (i, (kind, label)) in [
                ("stable", "Add stable folder"),
                ("lazer", "Add lazer folder"),
            ]
            .into_iter()
            .enumerate()
            {
                if u.button(r(x + i as i32 * 139, yy, 132, 36), label, false) {
                    self.editing_source = Some(self.sources.len());
                    self.sources.push(sources::GameSource {
                        kind: kind.into(),
                        root: String::new(),
                        songs: None,
                    });
                }
            }
            if total > 0 {
                if u.button(r(x + 289, yy, 116, 36), "Rescan all", true) {
                    self.scan(path, Some(self.sources.clone()), false);
                }
                if u.button(r(x + 416, yy, 167, 36), "Recheck all map files", false) {
                    self.scan(path, Some(self.sources.clone()), true);
                }
            }
        } else if progress.phase == scan::Phase::Interrupted {
            u.label(r(x, yy, w - 290, 36), "The last scan was interrupted.");
            if u.button(r(x + w - 273, yy, 164, 36), "Resume import", true) {
                self.scan(path, None, false);
            }
            if u.button(r(x + w - 99, yy, 99, 36), "Discard", false) {
                self.discard_scan(path);
            }
        } else if progress.phase != scan::Phase::Idle {
            let paused = progress.phase == scan::Phase::Paused;
            u.label(
                r(x, yy, w - 226, 36),
                &format!(
                    "Folder {} / {}   ·   {}   ·   {} / {}",
                    progress.folder,
                    progress.folders,
                    progress.stage,
                    progress.processed,
                    progress.total
                ),
            );
            if u.button(
                r(x + w - 214, yy, 100, 36),
                if paused { "Resume" } else { "Pause" },
                false,
            ) {
                let _ = self.scan.control(if paused {
                    scan::Action::Resume
                } else {
                    scan::Action::Pause
                });
            }
            if u.button(r(x + w - 100, yy, 100, 36), "Cancel", false) {
                let _ = self.scan.control(scan::Action::Cancel);
            }
        } else if self.calculating {
            u.label(
                r(x, yy, w, 36),
                "Calculating PP. Open Library for progress and controls.",
            );
        }
        let notices = self.notices.iter().chain(&d.warnings);
        for (i, line) in notices.take(3).enumerate() {
            u.note(r(x, yy + 42 + i as i32 * 21, w, 21), line);
        }
    }
    fn revert(&mut self) {
        if let Some(s) = &self.settings {
            self.sources.clone_from(&s.sources);
        }
        self.editing_source = None;
        self.error = None;
    }
    pub fn accounts(&mut self, u: &mut Ui, path: &Path, b: Rect, ready: bool) {
        let Rect { x, y, w, h } = b;
        u.text(r(x, y, w, 28), 6, 0, TEXT, "Account links");
        u.note(r(x,y+30,w,24),"Changed your osu! username? Link previous names to the same account to explore your whole history together.");
        if !ready || self.busy() {
            return;
        }
        if self.editing.is_none() {
            u.field(
                r(x, y + 66, w / 2 - 9, 59),
                "osu! account ID or profile URL",
                &mut self.account_id,
                "https://osu.ppy.sh/users/…",
            );
        } else {
            u.label(
                r(x, y + 79, w / 2 - 10, 40),
                &format!("Editing account #{}", self.account_id),
            );
        }
        u.field(
            r(x + w / 2, y + 66, w / 2, 59),
            "Current username",
            &mut self.account_name,
            "Username",
        );
        u.field(
            r(x, y + 140, w, 59),
            "Previous usernames",
            &mut self.aliases,
            "Separate names with commas",
        );
        if u.button(r(x, y + 215, 166, 36), "Save account link", true) {
            if let Some(id) = account_id(&self.account_id) {
                let account = players::Account {
                    id,
                    name: self.account_name.trim().into(),
                    aliases: self
                        .aliases
                        .split([',', ';', '\n'])
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect(),
                };
                self.account_change(path, LinkChange::Save(account), true);
            } else {
                self.error = Some("Enter a numeric osu! ID or a profile link.".into());
            }
            return;
        }
        if self.editing.is_some() && u.link(r(x + 175, y + 215, 122, 36), "Cancel edit") {
            self.clear_account_editor();
        }
        if let Some(undo) = &self.undo
            && u.button(r(x + w - 155, y + 215, 155, 36), "Undo link change", false)
        {
            self.account_change(path, undo.clone(), false);
            return;
        }
        let Some(settings) = &self.settings else {
            return;
        };
        let n = settings.accounts.len();
        let rows = ((h - 305) / 46).max(1) as usize;
        let start = pages(
            u,
            r(x + w - 174, y + 258, 174, 31),
            &mut self.account_page,
            n,
            rows,
        );
        u.note(r(x,y+259,w-194,26),&format!("{n} manual links    /    Imported identities stay attached to their original scores."));
        for (i, a) in settings.accounts.iter().skip(start).take(rows).enumerate() {
            let yy = y + 295 + i as i32 * 46;
            u.rect(r(x, yy, w, 1), 0, EDGE, NONE);
            u.label(
                r(x, yy, w - 270, 45),
                &format!("{}  ·  #{}    {}", a.name, a.id, a.aliases.join(", ")),
            );
            if u.link(r(x + w - 265, yy, 66, 44), "Edit") {
                self.editing = Some(a.id);
                self.account_id = a.id.to_string();
                self.account_name.clone_from(&a.name);
                self.aliases = a.aliases.join(", ");
            }
            if u.link(r(x + w - 193, yy, 79, 44), "Remove") {
                self.account_change(path, LinkChange::Remove(a.id), true);
                return;
            }
            if u.link(r(x + w - 111, yy, 111, 44), "Refresh profile") {
                self.refresh_account(path, a.id);
                return;
            }
        }
    }
    pub fn beatmaps(&mut self, u: &mut Ui, path: &Path, b: Rect, ready: bool, target: &mut String) {
        let Rect { x, y, w, .. } = b;
        u.text(r(x, y, w, 28), 6, 0, TEXT, "Download missing beatmaps");
        u.note(r(x,y+31,w,24),"Fetch available sets without videos. PP updates when the downloaded difficulty matches the score’s revision.");
        if !ready {
            return;
        }
        let status = &self.download_status;
        if status.running {
            if u.button(r(x, y + 73, 154, 38), "Pause downloads", false) {
                self.download.pause();
            }
        } else if !self.busy() {
            u.field(
                r(x, y + 70, w - 156, 60),
                "Destination Songs folder",
                target,
                "Choose where to save beatmaps",
            );
            if u.button(r(x + w - 144, y + 91, 144, 39), "Choose folder", false)
                && let Some(folder) = rfd::FileDialog::new().pick_folder()
            {
                *target = folder.display().to_string();
            }
            self.target_folder.clone_from(target);
            if let Some((_, name)) = &self.player_filter {
                u.check(
                    r(x, y + 144, w, 31),
                    &mut self.download_one_player,
                    &format!("Only recover missing maps for {name}"),
                );
            }
            if u.button(r(x, y + 193, 147, 36), "Start new batch", true) {
                self.recover(path, downloads::Request::New(self.recovery_selection()));
                return;
            }
            if status.batch.as_ref().is_some_and(|b| b.resumable)
                && u.button(r(x + 159, y + 193, 169, 36), "Resume saved batch", false)
            {
                self.recover(path, downloads::Request::Resume);
                return;
            }
            let automatic = self
                .settings
                .as_ref()
                .and_then(|s| s.auto_recovery.as_ref());
            if let Some(auto) = automatic {
                u.note(
                    r(x, y + 240, w, 24),
                    &format!(
                        "After each scan   ·   {}   ·   {}",
                        auto.player_label.as_deref().unwrap_or("All players"),
                        auto.songs
                    ),
                );
            }
            if u.button(
                r(x, y + 272, 233, 35),
                "Use this setup after each import",
                false,
            ) {
                self.automatic_recovery(path, Some(self.recovery_selection()));
                return;
            }
            if automatic.is_some()
                && u.link(r(x + 251, y + 272, 193, 35), "Turn off automatic recovery")
            {
                self.automatic_recovery(path, None);
                return;
            }
        }
        let yy = y + if status.running { 140 } else { 319 };
        if !status.message.is_empty() {
            u.label(r(x, yy, w, 30), &status.message);
        }
        if let Some(batch) = &status.batch {
            u.note(
                r(x, yy + 34, w, 24),
                &format!(
                    "{} / {}  ·  {} unavailable    /   {}    /   {}",
                    status.completed,
                    status.total,
                    status.unavailable,
                    batch.player_label.as_deref().unwrap_or("All players"),
                    batch.songs
                ),
            );
        }
        if let Some(e) = status.issues.first() {
            u.note(r(x, yy + 61, w, 24), e);
        }
    }
}
fn pages(u: &mut Ui, b: Rect, page: &mut usize, total: usize, rows: usize) -> usize {
    let n = total.div_ceil(rows).max(1);
    *page = (*page).min(n - 1);
    if n > 1 {
        if u.button(r(b.x, b.y, 43, 30), "‹", false) {
            *page = page.saturating_sub(1);
        }
        u.text(
            r(b.x + 46, b.y, 79, 30),
            2,
            1,
            TEXT,
            &format!("{} / {n}", *page + 1),
        );
        if u.button(r(b.x + 129, b.y, 43, 30), "›", false) {
            *page = (*page + 1).min(n - 1);
        }
    }
    *page * rows
}
fn account_id(input: &str) -> Option<u64> {
    let s = input.trim();
    let id = s
        .strip_prefix("https://osu.ppy.sh/users/")
        .and_then(|v| v.split(['/', '?', '#']).next())
        .unwrap_or(s)
        .parse()
        .ok()?;
    (id > 1).then_some(id)
}
