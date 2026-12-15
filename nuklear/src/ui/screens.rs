use super::*;

fn misses(n: u32) -> String {
    if n == 1 {
        "1 miss".into()
    } else {
        format!("{n} misses")
    }
}

impl App {
    fn heading(&self, u: &Ui, x: i32, w: i32, small: &str, title: &str, info: &str) {
        u.text(r(x, 8, w, 22), 0, 0, PINK, small);
        u.text(r(x, 34, w, 52), 9, 0, TEXT, title);
        u.note(r(x, 88, w, 26), info);
    }
    fn identity(&mut self, u: &mut Ui, d: &Catalog, x: i32, y: i32) {
        u.note(r(x, y, 190, 18), "Player");
        let name = self
            .prefs
            .filter
            .account
            .map_or("All players", |i| &d.players[i].name);
        if u.pick(r(x, y + 22, 200, 40), name) {
            self.choose(Popup::Player);
        }
        u.note(r(x + 216, y, 148, 18), "Gamemode");
        if u.pick(
            r(x + 216, y + 22, 146, 40),
            self.prefs
                .filter
                .mode
                .map_or("All modes", |i| MODES[i as usize]),
        ) {
            self.choose(Popup::Mode);
        }
    }
    pub(super) fn progress(&mut self, u: &mut Ui, d: &Catalog, x: i32, w: i32) {
        if let Some(period) = &self.analysis.drill {
            if u.button(r(x, 18, 186, 38), "‹   Back to progression", false) {
                self.analysis.drill = None;
                self.dirty = true;
            } else {
                u.text(
                    r(x + 210, 18, w - 220, 38),
                    7,
                    0,
                    TEXT,
                    &format!("{period}     ·     {} scores", self.rows.len()),
                );
            }
            self.scores(u, d, x, 74, w);
            return;
        }
        self.heading(
            u,
            x,
            w,
            "T H E   L O N G   G A M E",
            "Your progression.",
            "See how your retained score history changes over time.",
        );
        let compact = u.i.h < 850;
        let top = if compact { 119 } else { 156 };
        u.rect(r(x, top + 4, 147, 41), 5, SIDE, EDGE);
        u.text(r(x + 16, top - 6, 120, 16), 0, 0, MUTED, "Score sources");
        self.dirty |= u.check(
            r(x + 15, top + 10, 63, 32),
            &mut self.prefs.filter.stable,
            "stable",
        );
        self.dirty |= u.check(
            r(x + 83, top + 10, 60, 32),
            &mut self.prefs.filter.lazer,
            "lazer",
        );
        self.dirty |= u.check(
            r(x + 5, top + 50, 340, 26),
            &mut self.analysis.full,
            "Full history for this player and mode",
        );
        let y = top + 86;
        self.identity(u, d, x, y);
        u.note(r(x + 379, y, 147, 18), "Metric");
        if u.pick(r(x + 379, y + 22, 154, 40), metric(self.analysis.metric)) {
            self.analysis.metric = match self.analysis.metric {
                Sort::Stars => Sort::Pp,
                Sort::Pp => Sort::Accuracy,
                _ => Sort::Stars,
            };
            self.dirty = true;
        }
        u.note(r(x + 549, y, 145, 18), "Group by");
        if u.pick(
            r(x + 549, y + 22, 142, 40),
            if self.analysis.monthly {
                "Month"
            } else {
                "Year"
            },
        ) {
            self.analysis.monthly = !self.analysis.monthly;
            self.dirty = true;
        }
        let (bx, by, extra) = if w > 976 {
            (x + 713, y + 25, 0)
        } else {
            (x, y + 67, 36)
        };
        self.dirty |= u.check(
            r(bx, by, 275, 32),
            &mut self.analysis.unique,
            "Best result per map + mods in each period",
        );
        let y = y + 81 + extra;
        let h = (u.i.h - y - if compact { 38 } else { 141 }).max(193);
        u.rect(r(x, y, w, h), 9, PANEL, EDGE);
        u.text(
            r(x + 26, y + 20, w / 2, 30),
            5,
            0,
            TEXT,
            metric(self.analysis.metric),
        );
        u.note(
            r(x + 26, y + 50, w - 315, 22),
            &format!(
                "{}   ·   {} retained plays   ·   UTC   ·   Select a period to see its scores",
                if self.analysis.full {
                    "Full history"
                } else {
                    "Explorer filters"
                },
                count(self.rows.len())
            ),
        );
        u.text(r(x + w - 288, y + 30, 260, 25), 1, 2, PINK, &d.engine);
        if !self.error.is_empty() {
            u.label(r(x + 25, y + 100, w - 48, 42), &self.error);
            return;
        }
        let points = &self.report.points;
        if points.is_empty() {
            u.label(
                r(x + 30, y + 95, w - 60, 32),
                "Select one player and a gamemode with dated scores to see progression.",
            );
            return;
        }
        let left = x + 103;
        let right = x + w - 71;
        let bottom = y + h - if compact { 38 } else { 72 };
        let height = (bottom - y - if compact { 90 } else { 133 }).max(30);
        let max = points.iter().filter_map(|p| p.mean).fold(0., f64::max);
        let high = if self.analysis.metric == Sort::Accuracy {
            100.
        } else {
            (max * 1.14 * 10.).ceil().max(1.) / 10.
        };
        for i in 0..=4 {
            let py = bottom - i * height / 4;
            for xx in (left..right).step_by(13) {
                u.rect(r(xx, py, 5, 1), 0, EDGE, NONE);
            }
            u.text(
                r(x + 16, py - 15, 51, 30),
                5,
                1,
                SUB,
                &format!("{:.1}", high * i as f64 / 4.),
            );
        }
        let mut last = None;
        let mut hovered = None;
        let every = (points.len() * 68).div_ceil((right - left) as usize).max(1);
        for (i, p) in points.iter().enumerate() {
            let xx = if points.len() == 1 {
                (right + left) / 2
            } else {
                left + (i as i64 * (right - left) as i64 / (points.len() - 1) as i64) as i32
            };
            if i % every == 0 {
                u.text(r(xx - 40, bottom + 9, 80, 28), 4, 1, SUB, &p.label);
            }
            if let Some(mean) = p.mean {
                let yy = bottom - (height as f64 * mean / high).round() as i32;
                if let Some(prev) = last {
                    u.line(prev, (xx, yy), PINK, 4);
                }
                last = Some((xx, yy));
                let radius = if points.len() > 36 { 3 } else { 6 };
                u.rect(
                    r(xx - radius, yy - radius, 2 * radius, 2 * radius),
                    radius,
                    PINK,
                    NONE,
                );
                let hit = r(xx - 9, yy - 14, 18, 28);
                if u.hover(hit) {
                    hovered = Some((xx, yy, p, mean));
                }
                if u.click(hit) {
                    self.analysis.drill = Some(p.label.clone());
                    self.dirty = true;
                }
            } else {
                last = None;
            }
        }
        if let Some((xx, yy, p, v)) = hovered {
            let left = (xx - 107).clamp(x + 2, x + w - 217);
            let top = (yy - 96).max(y + 10);
            u.rect(r(left, top, 215, 87), 7, SIDE, PINK);
            u.note(r(left + 15, top + 9, 180, 20), &p.label);
            u.text(
                r(left + 15, top + 30, 180, 29),
                7,
                0,
                PINK,
                &format!(
                    "{v:.4} {}",
                    match self.analysis.metric {
                        Sort::Stars => "★",
                        Sort::Accuracy => "%",
                        _ => "pp",
                    }
                ),
            );
            u.note(
                r(left + 15, top + 61, 193, 17),
                &format!(
                    "{} included · {} unavailable",
                    count(p.count),
                    count(p.missing)
                ),
            );
        }
        if !compact {
            u.rect(r(x, y + h + 18, w, 52), 7, SIDE, EDGE);
            u.note(r(x+22,y+h+18,w-44,52),"These averages reflect retained scores. Missing periods stay empty and unavailable results are excluded.");
        }
    }
    pub(super) fn retries(&mut self, u: &mut Ui, d: &Catalog, x: i32, w: i32) {
        self.heading(u,x,w,"B A C K   I N   R E A C H","Retry list.","Rediscover maps that fit your recent form. Suggestions use your full history for this player and mode.");
        self.identity(u, d, x, 128);
        if self.prefs.filter.account.is_none() || self.prefs.filter.mode.is_none() {
            u.label(
                r(x, 222, w, 40),
                "Select a player and a gamemode to see their retries.",
            );
            return;
        }
        let scope = self.retry_scope.clone();
        if self.dirty {
            return;
        }
        let list = self.prefs.retries.entry(scope.clone()).or_default();
        u.field(
            r(x + 380, 128, 135, 62),
            "Max stars",
            &mut self.cap,
            "Automatic",
        );
        let mut changed = false;
        if u.button(r(x + 524, 150, 78, 40), "Apply", false) {
            if self.cap.trim().is_empty() {
                list.max_stars = None;
                changed = true;
            } else if let Ok(v) = self.cap.trim().parse::<f64>()
                && v.is_finite()
                && v > 0.
            {
                list.max_stars = Some(v);
                changed = true;
            } else {
                self.notice =
                    "Enter a positive star rating, or clear the field for Automatic.".into();
            }
        }
        changed |= u.check(
            r(x, 199, 296, 32),
            &mut list.any_mods,
            "Count full combos with any mods",
        );
        if !list.dismissed.is_empty()
            && u.link(
                r(x + 310, 199, 210, 32),
                &format!("Restore {} dismissed maps", list.dismissed.len()),
            )
        {
            list.dismissed.clear();
            changed = true;
        }
        let total =
            list.pins.len() as i32 * 72 + self.retry.suggestions.len().max(1) as i32 * 84 + 230;
        self.scroll(u, 245, total, 56);
        u.clip(r(x, 245, w, u.i.h - 245));
        let mut y = 245 - self.scroll;
        let slots = (w / 305).clamp(2, 4);
        let span = (w + 14) / slots;
        let mut shown = 0;
        for band in self
            .retry
            .bands
            .iter()
            .filter(|b| b.maps > 0)
            .take(slots as usize)
        {
            let left = x + shown * span;
            shown += 1;
            u.rect(r(left, y, span - 14, 82), 8, PANEL, EDGE);
            u.text(
                r(left + 16, y + 9, span - 45, 25),
                4,
                0,
                TEXT,
                &format!("{}   ·   {} maps", band.label, band.maps),
            );
            let range = match (band.comfortable, band.ceiling) {
                (Some(a), Some(b)) => format!("Comfortable  {a:.2} ★       Limit  {b:.2} ★"),
                _ => "Play more maps for an estimate".into(),
            };
            u.text(r(left + 16, y + 41, span - 43, 24), 3, 0, GREEN, &range);
        }
        if shown == 0 {
            u.note(r(x,y,w,54),"There aren’t enough recent plays for a reliable estimate. Set a star limit to see more options.");
        }
        y += 101;
        u.text(r(x, y, w, 36), 7, 0, TEXT, "Suggested retries");
        y += 46;
        let mut open = None;
        let mut pin = None;
        let mut dismiss = None;
        for item in &self.retry.suggestions {
            let play = &d.plays[item.index];
            let song = &d.songs[play.song];
            let (artist, title) = song.names(self.prefs.romanized);
            let b = r(x, y, w, 74);
            if y + 74 > 245 && y < u.i.h {
                u.rect(b, 8, if u.hover(b) { HOVER } else { PANEL }, EDGE);
                u.text(r(x + 17, y + 7, w - 513, 25), 5, 0, TEXT, title);
                u.note(
                    r(x + 17, y + 33, w - 511, 28),
                    &format!(
                        "{artist}   ·   {}  ·  {}   ·   {} attempts",
                        song.difficulty, play.mods, item.attempts
                    ),
                );
                u.text(
                    r(x + w - 483, y + 11, 291, 22),
                    4,
                    0,
                    PINK,
                    &format!(
                        "{} pp  →  {} pp if FC  ({:+.2})",
                        num(play.pp),
                        num(play.fc_pp),
                        play.gain().unwrap_or_default()
                    ),
                );
                u.note(
                    r(x + w - 483, y + 38, 291, 22),
                    &format!(
                        "{} ★     ·     {} {:.2} ★",
                        num(play.stars),
                        if item.manual {
                            "Your cap"
                        } else {
                            "Recent limit"
                        },
                        item.ceiling
                    ),
                );
                if u.i.y >= 245 {
                    if u.button(r(x + w - 181, y + 17, 85, 38), "+  Pin", false) {
                        pin = Some(item.index);
                    }
                    if u.link(r(x + w - 91, y + 17, 78, 38), "Dismiss") {
                        dismiss = Some(song.hash.to_string());
                    }
                    if u.click(b) {
                        open = Some(item.index);
                    }
                } else {
                    u.label(r(x + w - 163, y + 17, 77, 38), "+  Pin");
                    u.label(r(x + w - 83, y + 17, 78, 38), "Dismiss");
                }
            }
            y += 84;
        }
        let list = self.prefs.retries.entry(scope).or_default();
        if self.retry.suggestions.is_empty() {
            u.note(
                r(x, y, w, 40),
                "No close calls within the current limits. Pin any score from its details.",
            );
            y += 65;
        }
        if let Some(hash) = dismiss {
            list.dismissed.push(hash);
            changed = true;
        }
        y += 8;
        u.text(
            r(x, y, w, 39),
            7,
            0,
            TEXT,
            &format!("My retry list ({})", list.pins.len()),
        );
        y += 48;
        let mut remove = None;
        if list.pins.is_empty() {
            u.note(
                r(x, y, w, 34),
                "Pin a suggestion or open a score and choose Add to retry list.",
            );
        }
        for (i, p) in list.pins.iter_mut().enumerate() {
            if y >= 245 && y < u.i.h {
                let result = self.retry.pins.get(&p.goal);
                let title = p.title(self.prefs.romanized);
                u.rect(r(x, y, w, 65), 8, PANEL, EDGE);
                u.text(r(x + 13, y + 5, w - 448, 26), 4, 0, TEXT, title);
                u.note(
                    r(x + 13, y + 31, w - 448, 22),
                    &format!(
                        "{}   ·   {}",
                        p.difficulty,
                        if result.is_some_and(|r| r.fc.is_some()) {
                            "FC recorded"
                        } else if result.is_some_and(|r| r.target.is_some()) {
                            day(&p.date)
                        } else {
                            "Original score unavailable"
                        }
                    ),
                );
                if u.click(r(x, y, w - 440, 65)) {
                    open = result.and_then(|r| r.target);
                }
                u.edit(
                    r(x + w - 430, y + 14, 238, 36),
                    &mut p.note,
                    "Add a note",
                    false,
                );
                changed |= u.check(r(x + w - 176, y + 16, 78, 32), &mut p.done, "Done");
                if u.link(r(x + w - 92, y + 16, 80, 32), "Remove") {
                    remove = Some(i);
                }
            }
            y += 72;
        }
        u.clip(u.full());
        if let Some(i) = remove {
            list.pins.remove(i);
            self.notice.clear();
            changed = true;
        }
        if changed {
            self.rerank = true;
            self.save();
        }
        if let Some(i) = pin {
            self.pin(d, i);
        }
        if let Some(i) = open {
            self.detail(d, i);
        }
    }
    pub(super) fn compare(&mut self, u: &mut Ui, d: &Catalog, x: i32, w: i32) {
        self.heading(
            u,
            x,
            w,
            "S I D E   B Y   S I D E",
            "Compare players.",
            "Compare your best plays on the same map revision, mods and gameplay settings.",
        );
        self.identity(u, d, x, 126);
        u.note(r(x + 379, 126, 218, 18), "Compare with");
        let other = self
            .analysis
            .opponent
            .map_or("Choose a player", |i| &d.players[i].name);
        if u.pick(r(x + 379, 148, 215, 40), other) {
            self.choose(Popup::Opponent);
        }
        self.dirty |= u.edit(
            r(x, 206, 361, 38),
            &mut self.analysis.search,
            "Search shared maps",
            false,
        );
        self.dirty |= u.check(
            r(x + 380, 206, 300, 38),
            &mut self.analysis.unmatched,
            "Include maps played by just one player",
        );
        let Some(a) = self.prefs.filter.account else {
            u.label(r(x, 263, w, 38), "Choose a player on the left.");
            return;
        };
        if self.analysis.opponent.is_none_or(|b| a == b) {
            u.label(r(x, 263, w, 38), "Choose two different players.");
            return;
        }
        let left = &d.players[a].name;
        let pairs = &self.report.comparison;
        u.text(
            r(x, 260, w - 435, 32),
            3,
            0,
            SUB,
            &format!(
                "{} shared maps  ·  {} and {} unique plays",
                count(pairs.shared),
                count(pairs.only[0]),
                count(pairs.only[1])
            ),
        );
        u.text(r(x + w - 410, 260, 194, 32), 4, 0, PINK, left);
        u.text(r(x + w - 205, 260, 192, 32), 4, 0, GREEN, other);
        if pairs.pairs.is_empty() {
            let hint = if !self.analysis.search.is_empty() {
                "No maps match your search. Try a different song or clear the search."
            } else if !self.analysis.unmatched {
                "No shared plays with matching mods. Select “Include maps played by just one player” to see their other scores."
            } else {
                "Neither player has scores in this mode. Try another gamemode."
            };
            u.label(r(x, 310, w, 36), hint);
        }
        self.scroll(u, 301, pairs.pairs.len() as i32 * 68, 68);
        u.clip(r(x, 301, w, u.i.h - 301));
        let mut open = None;
        for (k, pair) in self
            .report
            .comparison
            .pairs
            .iter()
            .enumerate()
            .skip((self.scroll / 68) as usize)
        {
            let y = 301 + k as i32 * 68 - self.scroll;
            if y >= u.i.h {
                break;
            }
            let Some(index) = pair[0].or(pair[1]) else {
                continue;
            };
            let p = &d.plays[index];
            let s = &d.songs[p.song];
            let (artist, title) = s.names(self.prefs.romanized);
            u.rect(r(x, y, w, 61), 7, PANEL, EDGE);
            u.text(r(x + 15, y + 6, w - 453, 24), 4, 0, TEXT, title);
            u.note(
                r(x + 15, y + 30, w - 450, 21),
                &format!("{artist}  ·  {}  ·  {}", s.difficulty, p.mods),
            );
            for (j, cell) in pair.iter().enumerate() {
                let b = r(x + w - 420 + j as i32 * 205, y + 9, 192, 42);
                if let Some(i) = *cell {
                    let v = &d.plays[i];
                    if u.button(
                        b,
                        &format!("{} pp   /   {}%", pp(v.pp), num(v.accuracy)),
                        false,
                    ) && u.i.y >= 301
                    {
                        open = Some(i);
                    }
                } else {
                    u.note(b, "No matching play");
                }
            }
        }
        u.clip(u.full());
        if let Some(i) = open {
            self.detail(d, i);
        }
    }
    pub(super) fn settings(&mut self, u: &mut Ui, d: &Catalog, x: i32, w: i32) {
        self.heading(u,x,w,"Y O U R   W O R K S P A C E","Library & settings.","Browse the saved Score Explorer index without changing your original scores or osu! files.");
        let w = w.min(1060);
        u.rect(r(x, 133, w, 188), 10, PANEL, EDGE);
        u.text(r(x + 22, 148, w - 45, 31), 6, 0, TEXT, "Score library");
        u.note(r(x + 22, 182, w - 43, 26), &self.path.display().to_string());
        u.note(
            r(x + 22, 211, w - 44, 24),
            &format!(
                "{} scores    ·    {} maps    ·    {} players    ·    Last import {}",
                count(d.plays.len()),
                count(d.songs.len()),
                d.players.len(),
                d.imported.as_deref().map_or("unknown", day)
            ),
        );
        if u.button(r(x + 22, 254, 158, 40), "Reload library   F5", false) {
            self.reload();
        }
        if u.button(r(x + 193, 254, 192, 40), "Open another library", false) {
            self.open_library();
        }
        u.rect(r(x, 339, w, 258), 10, PANEL, EDGE);
        u.text(
            r(x + 22, 353, w - 44, 31),
            6,
            0,
            TEXT,
            "Appearance & playback",
        );
        u.check(
            r(x + 22, 390, 343, 33),
            &mut self.prefs.romanized,
            "Romanize Japanese titles and artist names",
        );
        u.check(
            r(x + 373, 390, 265, 33),
            &mut self.prefs.cards,
            "Show score cards with artwork",
        );
        u.label(r(x + 22, 435, 120, 34), "Music volume");
        for (i, text) in ["−", "+"].iter().enumerate() {
            if u.button(r(x + 147 + i as i32 * 121, 435, 36, 34), text, false) {
                self.prefs.volume =
                    (self.prefs.volume + if i == 0 { -0.05 } else { 0.05 }).clamp(0., 1.);
                if let Some(s) = &self.media.playing {
                    s.player.set_volume(self.prefs.volume);
                }
            }
        }
        u.text(
            r(x + 184, 435, 82, 34),
            4,
            1,
            TEXT,
            &format!("{:.0}%", self.prefs.volume * 100.),
        );
        u.label(r(x + 22, 490, w - 44, 22), "Replay exports");
        u.note(
            r(x + 22, 527, w - 285, 28),
            &self.prefs.export.as_ref().map_or_else(
                || "Ask on the first export".into(),
                |p| p.display().to_string(),
            ),
        );
        if u.button(r(x + w - 244, 523, 131, 36), "Choose folder", false)
            && !self.diagnostic
            && let Some(p) = rfd::FileDialog::new().pick_folder()
        {
            self.prefs.export = Some(p);
        }
        if u.link(r(x + w - 100, 523, 80, 36), "Clear") {
            self.prefs.export = None;
        }
        u.note(
            r(x, 605, w, 28),
            if self.store.is_some() {
                "Native preferences and retry lists are saved separately from the installed app."
            } else {
                "This library is open for this session only."
            },
        );
    }
    pub(super) fn details(&mut self, u: &mut Ui, d: &Catalog, side: i32) {
        let p = &d.plays[self.detail];
        let song = &d.songs[p.song];
        let (artist, title) = song.names(self.prefs.romanized);
        let w = (u.i.w - side - 44).min(870);
        let x = (u.i.w + side - w) / 2;
        let h = (u.i.h - 56).min(666);
        let y = (u.i.h - h) / 2;
        let b = r(x, y, w, h);
        u.rect(b, 12, SIDE, MUTED);
        if u.link(r(x + w - 54, y + 12, 44, 36), "×") || (u.i.clicked != 0 && !u.hover(b)) {
            self.popup = Popup::None;
            u.redraw = true;
            return;
        }
        u.text(r(x + 24, y + 14, w - 99, 24), 2, 0, PINK, artist);
        u.text(r(x + 24, y + 39, w - 83, 36), 8, 0, TEXT, title);
        u.note(
            r(x + 24, y + 78, w - 58, 24),
            &format!(
                "{}   ·   mapped by {}   ·   {}    ·    {} UTC",
                song.difficulty,
                song.mapper,
                p.player,
                day(&p.date)
            ),
        );
        let gap = (w - 48) / 4;
        for (j, (name, value)) in [
            ("Performance", format!("{} pp", pp(p.pp))),
            ("PP if FC", format!("{} pp", pp(p.fc_pp))),
            ("Accuracy", format!("{}%", num(p.accuracy))),
            ("Difficulty", format!("{} ★  {}", num(p.stars), p.mods)),
        ]
        .into_iter()
        .enumerate()
        {
            let left = x + 24 + j as i32 * gap;
            u.rect(r(left, y + 118, gap - 8, 72), 7, PANEL, EDGE);
            u.note(r(left + 13, y + 126, gap - 23, 20), name);
            u.text(
                r(left + 13, y + 147, gap - 23, 33),
                7,
                0,
                if j == 1 { PINK } else { TEXT },
                &value,
            );
        }
        u.label(
            r(x + 24, y + 201, w - 48, 24),
            &format!(
                "{} points   ·   {}× combo   ·   {}   ·   {}   ·   {}",
                count(p.score as usize),
                p.combo,
                misses(p.misses),
                p.source(),
                p.status
            ),
        );
        if u.button(r(x + 24, y + 240, 116, 38), "Play song", false) && !self.diagnostic {
            self.media.play(
                self.path.clone(),
                p.id.clone(),
                title.to_owned(),
                self.prefs.volume,
            );
        }
        if u.button(r(x + 151, y + 240, 125, 38), "Export replay", false) {
            self.export(d, self.detail);
        }
        if u.button(r(x + 287, y + 240, 166, 38), "＋  Add to retry list", false) {
            self.pin(d, self.detail);
        }
        if let Some((id, file)) = &self.media.last_file
            && *id == p.id
            && u.link(r(x + 463, y + 240, 140, 38), "Show in folder")
            && !self.diagnostic
            && let Err(e) = crate::media::reveal(file)
        {
            self.notice = e;
        }
        u.text(r(x + 24, y + 298, 270, 31), 6, 0, TEXT, "Attempt history");
        if u.check(
            r(x + w - 259, y + 298, 235, 32),
            &mut self.any_mods,
            "Include other mods and rates",
        ) {
            self.attempts = crate::analysis::Attempts::find(d, self.detail, self.any_mods);
            self.history = 0;
        }
        let visible = ((h - 408) / 41).max(1) as usize;
        let n = self.attempts.rows.len();
        if u.i.wheel != 0 {
            self.history = self
                .history
                .saturating_add_signed(-u.i.wheel.signum() as isize)
                .min(n.saturating_sub(visible));
        }
        let mut jump = None;
        for (j, &i) in self
            .attempts
            .rows
            .iter()
            .skip(self.history)
            .take(visible)
            .enumerate()
        {
            let a = &d.plays[i];
            let b = r(x + 24, y + 340 + j as i32 * 41, w - 48, 36);
            let mark = if self.detail == i {
                "Selected"
            } else if self.attempts.previous == Some(i) {
                "Previous"
            } else if self.attempts.pp == Some(i) {
                "Best PP"
            } else if self.attempts.accuracy == Some(i) {
                "Best accuracy"
            } else {
                ""
            };
            if u.button(
                b,
                &format!(
                    "{}     ·     {}      ·     {} pp      ·     {}%      ·     {}     {mark}",
                    day(&a.date),
                    a.mods,
                    pp(a.pp),
                    num(a.accuracy),
                    misses(a.misses)
                ),
                self.detail == i,
            ) {
                jump = Some(i);
            }
        }
        u.note(r(x + 25, y + h - 54, 280, 37), &format!("{} attempts", n));
        if u.button(r(x + w - 231, y + h - 53, 94, 34), "Earlier", false) {
            self.history = (self.history + visible).min(n.saturating_sub(visible));
        }
        if u.button(r(x + w - 126, y + h - 53, 94, 34), "Later", false) {
            self.history = self.history.saturating_sub(visible);
        }
        if let Some(i) = jump {
            self.detail(d, i);
        }
    }
}
