use super::*;

impl App {
    pub(super) fn explore(&mut self, u: &mut Ui, d: &Catalog, x: i32, w: i32) {
        let compact = w < 920;
        let bar = if compact { 61 } else { 11 };
        let right = x + w;
        let a = right - 655;
        let search = r(x, 11, if compact { w } else { a - x - 10 }, 41);
        self.dirty |= u.edit(
            search,
            &mut self.prefs.filter.search,
            "         Search songs, artists, difficulties, mappers…",
            u.i.action == 70,
        );
        if !u.editing && self.prefs.filter.search.is_empty() {
            u.icon(r(x + 6, 11, 28, 41), "search", MUTED);
        }
        let player = self
            .prefs
            .filter
            .account
            .map_or("All players", |i| &d.players[i].name);
        if u.pick(r(a, bar, 155, 41), player) {
            self.choose(Popup::Player);
        }
        if u.pick(
            r(a + 164, bar, 112, 41),
            self.prefs
                .filter
                .mode
                .map_or("All modes", |i| MODES[i as usize]),
        ) {
            self.choose(Popup::Mode);
        }
        if u.button(r(a + 284, bar, 87, 41), "      Filters", self.advance) {
            self.advance = !self.advance;
        }
        u.icon(r(a + 293, bar, 18, 41), "filters", TEXT);
        if u.pick(
            r(a + 380, bar, 148, 41),
            &format!("Sort by     {}", self.prefs.filter.sort.name()),
        ) {
            self.choose(Popup::Sort);
        }
        if u.button(
            r(a + 537, bar, 36, 41),
            if self.prefs.filter.ascending {
                "↑"
            } else {
                "↓"
            },
            false,
        ) {
            self.prefs.filter.ascending = !self.prefs.filter.ascending;
            self.dirty = true;
        }
        for (index, icon) in ["grid", "list"].iter().enumerate() {
            let b = r(a + 583 + index as i32 * 36, bar, 36, 41);
            let active = self.prefs.cards == (index == 0);
            u.rect(b, 5, if active || u.hover(b) { HOVER } else { PANEL }, EDGE);
            u.text(b, 10, 1, if active { TEXT } else { MUTED }, icon);
            if u.click(b) {
                self.prefs.cards = index == 0;
                self.scroll = 0;
            }
        }
        let mut y = bar + 61;
        if self.advance {
            self.filters(u, x, y, w);
            y += 216;
        }
        let p = self.prefs.filter.preset;
        y += self.active_filters(u, x, y, w);
        if p != Preset::All {
            let info=match p{
                Preset::AlmostSs=>format!("SS chokes have 1–{} non-perfect judgments and are not SS plays. Change Max non-300s to include more. In standard, each 100, 50, or miss counts as one.",if self.prefs.filter.extra.imperfect.is_empty(){"1"}else{&self.prefs.filter.extra.imperfect}),
                Preset::OneMiss=>"One miss stopped these plays from reaching a full combo. Check PP if FC to see the potential gain.".into(),
                Preset::Combo=>"Plays with no misses that fell short of the map’s maximum combo.".into(),
                Preset::Fc=>"Full combos across the selected score sources.".into(),
                _=>"Perfect accuracy across the selected score sources.".into()
            };
            u.rect(r(x, y, w, 51), 7, SIDE, EDGE);
            u.text(r(x + 14, y, 24, 51), 10, 0, PINK, "info");
            u.note(r(x + 43, y, w - 56, 51), &info);
            y += 63;
        }
        if u.button(r(x + 148, y, 128, 30), "Saved searches", false) {
            self.choose(Popup::Searches);
        }
        if u.button(
            r(x + 284, y, 105, 30),
            &if self.marked.is_empty() {
                "Share".to_string()
            } else {
                format!("Share ({})", self.marked.len())
            },
            false,
        ) {
            self.choose(Popup::Share);
        }
        let s = if p == Preset::All {
            "scores".into()
        } else {
            p.name().to_lowercase()
        };
        u.label(r(x, y, 145, 28), &format!("{} {s}", count(self.rows.len())));
        u.text(
            r(x + 405, y, w - 405, 28),
            1,
            2,
            MUTED,
            &format!(
                "{} in library      /      {} players",
                count(d.plays.len()),
                count(d.players.len())
            ),
        );
        y += if p == Preset::All { 40 } else { 60 };
        self.scores(u, d, x, y, w);
    }
    fn active_filters(&mut self, u: &mut Ui, x: i32, y: i32, w: i32) -> i32 {
        let f = &mut self.prefs.filter;
        let mut left = x;
        let mut top = y;
        let mut count = 0;
        let mut chip = |text: &str| {
            let width = (text.chars().take(25).count() as i32 * 7 + 44).min(212);
            if left + width > x + w - 92 {
                top += 39;
                left = x;
            }
            let hit = u.button(r(left, top, width, 33), &format!("{text}   ×"), false);
            left += width + 8;
            count += 1;
            hit
        };
        if f.preset != Preset::All && chip(f.preset.name()) {
            f.preset = Preset::All;
            self.dirty = true;
        }
        // One control per bound so removing a minimum preserves the maximum.
        for (name, value) in [
            ("Stars ≥", &mut f.stars.min),
            ("Stars ≤", &mut f.stars.max),
            ("PP ≥", &mut f.pp.min),
            ("PP ≤", &mut f.pp.max),
            ("Accuracy ≥", &mut f.accuracy.min),
            ("Accuracy ≤", &mut f.accuracy.max),
            ("Misses ≤", &mut f.extra.misses),
            ("Non-300s ≤", &mut f.extra.imperfect),
            (
                match f.extra.policy {
                    ModPolicy::Exact => "Exact",
                    ModPolicy::Contains => "With",
                    ModPolicy::Exclude => "Without",
                },
                &mut f.extra.mods,
            ),
            ("Exclude", &mut f.extra.exclude),
            ("From", &mut f.extra.from),
            ("To", &mut f.extra.to),
        ] {
            if !value.is_empty() && chip(&format!("{name} {value}")) {
                value.clear();
                self.dirty = true;
            }
        }
        if f.extra.best && chip("Best per map") {
            f.extra.best = false;
            self.dirty = true;
        }
        if f.extra.cleared != Cleared::Show
            && chip(if f.extra.cleared == Cleared::Same {
                "Hide FC · same mods"
            } else {
                "Hide FC · any mods"
            })
        {
            f.extra.cleared = Cleared::Show;
            self.dirty = true;
        }
        if (!f.stable || !f.lazer)
            && chip(if f.stable {
                "stable only"
            } else if f.lazer {
                "lazer only"
            } else {
                "No sources"
            })
        {
            f.stable = true;
            f.lazer = true;
            self.dirty = true;
        }
        if count > 1 && u.link(r(x + w - 90, y, 88, 33), "Clear all") {
            *f = Filter {
                account: f.account,
                mode: f.mode,
                search: std::mem::take(&mut f.search),
                sort: f.sort,
                ascending: f.ascending,
                ..Default::default()
            };
            self.dirty = true;
        }
        if count == 0 { 0 } else { top - y + 51 }
    }
    fn filters(&mut self, u: &mut Ui, x: i32, y: i32, w: i32) {
        u.rect(r(x, y, w, 200), 9, PANEL, EDGE);
        let f = &mut self.prefs.filter;
        let gap = (w - 20) / 6;
        let mut changed = false;
        let a = &mut f.extra;
        let mut field = |i: i32, title: &str, v: &mut String| {
            changed |= u.field(
                r(x + 14 + i % 6 * gap, y + 9 + i / 6 * 62, gap - 9, 54),
                title,
                v,
                "Any",
            );
        };
        field(0, "Min stars", &mut f.stars.min);
        field(1, "Max stars", &mut f.stars.max);
        field(2, "Min PP", &mut f.pp.min);
        field(3, "Max PP", &mut f.pp.max);
        field(4, "Min accuracy", &mut f.accuracy.min);
        field(5, "Max accuracy", &mut f.accuracy.max);
        field(6, "Max misses", &mut a.misses);
        field(7, "Max non-300s", &mut a.imperfect);
        field(8, "Mods", &mut a.mods);
        field(9, "Exclude mods", &mut a.exclude);
        field(10, "From · YYYY-MM-DD", &mut a.from);
        field(11, "To · YYYY-MM-DD", &mut a.to);
        let bottom = y + 146;
        changed |= u.check(r(x + 14, bottom, 72, 32), &mut f.stable, "stable");
        changed |= u.check(r(x + 90, bottom, 65, 32), &mut f.lazer, "lazer");
        changed |= u.check(r(x + 160, bottom, 116, 32), &mut a.best, "Best per map");
        if u.button(
            r(x + 286, bottom, 125, 33),
            match a.policy {
                ModPolicy::Exact => "Exact mods",
                ModPolicy::Contains => "Contains mods",
                ModPolicy::Exclude => "Exclude mods",
            },
            false,
        ) {
            a.policy = match a.policy {
                ModPolicy::Exact => ModPolicy::Contains,
                ModPolicy::Contains => ModPolicy::Exclude,
                ModPolicy::Exclude => ModPolicy::Exact,
            };
            changed = true;
        }
        if u.button(
            r(x + 418, bottom, 163, 33),
            match a.cleared {
                Cleared::Show => "Show later FCs",
                Cleared::Same => "Hide FC · same mods",
                Cleared::Any => "Hide FC · any mods",
            },
            false,
        ) {
            a.cleared = match a.cleared {
                Cleared::Show => Cleared::Same,
                Cleared::Same => Cleared::Any,
                Cleared::Any => Cleared::Show,
            };
            changed = true;
        }
        if u.link(r(x + w - 110, bottom, 97, 33), "Reset filters") {
            *f = Filter {
                account: f.account,
                mode: f.mode,
                ..Default::default()
            };
            changed = true;
        }
        self.dirty |= changed;
    }
    pub(super) fn scores(&mut self, u: &mut Ui, d: &Catalog, x: i32, mut y: i32, w: i32) {
        if !self.error.is_empty() || self.rows.is_empty() {
            self.visible.clear();
            self.art.update(&self.path, d, &[]);
            u.text(
                r(x, y, w, 55),
                4,
                0,
                GOLD,
                if self.error.is_empty() {
                    "No matching scores. Try adjusting your filters."
                } else {
                    &self.error
                },
            );
            return;
        }
        let cards = self.prefs.cards;
        if !cards {
            u.rect(r(x, y, w, 34), 5, SIDE, NONE);
            for (start, title, sort) in [
                (12, "Beatmap", None),
                (w - 531, "Mods", None),
                (w - 459, "Stars", Some(Sort::Stars)),
                (w - 391, "Accuracy", Some(Sort::Accuracy)),
                (w - 302, "Combo", None),
                (w - 211, "PP", Some(Sort::Pp)),
                (w - 151, "PP if FC", Some(Sort::FcPp)),
                (w - 88, "Date", Some(Sort::Date)),
            ] {
                let b = r(x + start, y, 62, 34);
                u.note(b, title);
                if let Some(sort) = sort
                    && u.click(b)
                {
                    let f = &mut self.prefs.filter;
                    f.ascending = f.sort == sort && !f.ascending;
                    f.sort = sort;
                    self.dirty = true;
                }
            }
            y += 35;
        }
        let cols = if cards {
            ((w + 16) / 340).clamp(2, 6)
        } else {
            1
        };
        let cw = (w + 17) / cols - 17;
        let step = if cards { 333 } else { 56 };
        let n = self.rows.len();
        self.scroll(
            u,
            y,
            n.div_ceil(cols as usize) as i32 * step,
            if cards { 112 } else { 56 },
        );
        if !u.blocked && !u.editing {
            let current = self
                .selected
                .unwrap_or((self.scroll / step * cols) as usize)
                .min(n - 1);
            if matches!(u.i.action, 38 | 40) {
                let k = current
                    .saturating_add_signed(if u.i.action == 38 {
                        -(cols as isize)
                    } else {
                        cols as isize
                    })
                    .min(n - 1);
                self.selected = Some(k);
                let pos = k as i32 / cols * step;
                self.scroll = self.scroll.min(pos).max(pos + step - (u.i.h - y)).max(0);
            } else if u.i.action == 13 {
                self.detail(d, self.rows[current]);
            }
        }
        let start = ((self.scroll / step * cols) as usize).min(n);
        let visible = ((u.i.h - y + self.scroll % step).max(1) + step - 1) / step;
        let end = n.min(start + (visible * cols) as usize);
        self.visible.clear();
        self.visible.extend_from_slice(&self.rows[start..end]);
        self.tools.prioritize(d, &self.rows[start..end]);
        self.art.update(
            &self.path,
            d,
            if cards { &self.rows[start..end] } else { &[] },
        );
        if cards && self.prefs.lookup && !u.blocked && !self.diagnostic {
            self.online.visible(&self.path, d, &self.art, &self.visible);
        }
        u.clip(r(x, y, w, (u.i.h - y).max(1)));
        for k in start..end {
            let i = self.rows[k];
            let p = &d.plays[i];
            let row_y = y + k as i32 / cols * step - self.scroll;
            let b = r(
                x + k as i32 % cols * (cw + 17),
                row_y,
                cw,
                step - if cards { 17 } else { 1 },
            );
            let over = u.i.y >= y && u.hover(b);
            let selected = self.selected == Some(k) || self.marked.contains(&i);
            if over && u.i.ctrl != 0 && u.click(b) {
                if !self.marked.insert(i) {
                    self.marked.remove(&i);
                }
                self.copied = 0;
            }
            if cards {
                self.card(u, d, i, b, over, selected);
            } else {
                let (artist, song) = d.songs[p.song].names(self.prefs.romanized);
                u.rect(
                    b,
                    5,
                    if over || selected { HOVER } else { PANEL },
                    if selected { PINK } else { NONE },
                );
                u.text(r(x + 12, row_y + 5, w - 550, 23), 4, 0, TEXT, song);
                u.note(
                    r(x + 12, row_y + 28, w - 550, 18),
                    &format!("{artist}   ·   {}", d.songs[p.song].difficulty),
                );
                for (pos, val, c) in [
                    (531, p.mods.to_string(), GREEN),
                    (459, num(p.stars), GOLD),
                    (391, num(p.accuracy), TEXT),
                    (302, format!("{}×", p.combo), TEXT),
                    (211, pp(p.pp), TEXT),
                    (151, pp(p.fc_pp), PINK),
                    (88, day(&p.date).into(), SUB),
                ] {
                    u.text(r(x + w - pos, row_y, pos.min(70), 54), 2, 0, c, &val);
                }
            }
            if over && u.click(b) {
                self.selected = Some(k);
                self.detail(d, i);
            }
        }
        u.clip(u.full());
    }
    fn card(&mut self, u: &mut Ui, d: &Catalog, i: usize, b: Rect, over: bool, selected: bool) {
        let Rect { x, y, w, .. } = b;
        let p = &d.plays[i];
        let s = &d.songs[p.song];
        let (artist, song) = s.names(self.prefs.romanized);
        let tile = self.art.cache.get(&i);
        u.rect(b, 10, if over { HOVER } else { PANEL }, NONE);
        let cover = r(x + 1, y + 1, w - 2, 156);
        if let Some(pic) = tile.and_then(|v| v.pixels.as_ref()) {
            u.image(cover, pic, media::WIDTH, media::HEIGHT);
        } else {
            u.rect(cover, 9, 0x20283c, NONE);
        }
        u.rect(b, 10, NONE, if selected || over { PINK } else { EDGE });
        u.rect(r(x + 15, y + 15, 55, 22), 4, 0x262535, NONE);
        u.text(
            r(x + 16, y + 15, 52, 22),
            1,
            1,
            0xffd48a,
            &format!("★ {}", num(p.stars)),
        );
        let width = (p.mods.len() as i32 * 8 + 18).min(w - 100);
        u.rect(r(x + w - width - 16, y + 15, width, 22), 4, 0x252537, NONE);
        u.text(
            r(x + w - width - 16, y + 15, width, 22),
            1,
            1,
            0xffffff,
            &p.mods,
        );
        u.text(r(x + 17, y + 81, w - 31, 21), 1, 0, 0xffffff, artist);
        u.text(
            r(x + 17, y + 101, w - 31, 25),
            if song.chars().count() as i32 * 8 > w - 38 {
                4
            } else {
                5
            },
            0,
            0xffffff,
            song,
        );
        u.text(
            r(x + 17, y + 127, w - 31, 19),
            1,
            0,
            0xffffff,
            &s.difficulty,
        );
        let result = if p.fc {
            "FC".into()
        } else if p.misses > 0 {
            format!("{}×", p.misses)
        } else {
            "—".into()
        };
        u.text(
            r(x + 16, y + 171, 45, 43),
            7,
            0,
            if p.fc { GREEN } else { PINK },
            &result,
        );
        let value = pp(p.pp);
        u.text(r(x + 58, y + 170, 117, 43), 8, 0, TEXT, &value);
        u.text(
            r(x + 60 + value.len() as i32 * 14, y + 184, 30, 24),
            1,
            0,
            SUB,
            "pp",
        );
        u.text(
            r(x + w - 119, y + 172, 102, 24),
            5,
            2,
            TEXT,
            &num(p.accuracy),
        );
        u.text(r(x + w - 119, y + 196, 102, 16), 0, 2, MUTED, "% accuracy");
        let [geki, n300, katu, n100, n50] = p.hits;
        let hits = if p.mode == 3 {
            format!("{geki} / {n300} / {katu} / {n100} / {n50}")
        } else {
            format!("{n300} / {n100} / {n50}")
        };
        u.note(
            r(x + 16, y + 216, w - 165, 24),
            &format!("{hits} · {}× miss", p.misses),
        );
        if !p.fc
            && let Some(gain) = p.gain()
        {
            u.text(
                r(x + w - 167, y + 217, 151, 23),
                1,
                2,
                PINK,
                &format!("{} pp if FC ({gain:+.1})", pp(p.fc_pp)),
            );
        }
        let misses = match p.misses {
            0 => "No misses".into(),
            1 => "1 miss".into(),
            n => format!("{n} misses"),
        };
        let combo = p
            .max_combo
            .map_or_else(|| p.combo.to_string(), |v| format!("{} / {v}", p.combo));
        u.text(
            r(x + 16, y + 245, w - 141, 22),
            0,
            0,
            MUTED,
            &format!("{misses}   ·   {combo}× combo"),
        );
        u.text(
            r(x + w - 134, y + 245, 118, 22),
            0,
            2,
            MUTED,
            &format!("{} UTC", day(&p.date)),
        );
        u.rect(r(x, y + 274, w, 1), 0, EDGE, NONE);
        u.text(
            r(x + 16, y + 277, w - 110, 31),
            0,
            0,
            MUTED,
            &format!("{}    ·    {}", p.source(), p.player),
        );
        let local = tile.is_some_and(|t| t.replay);
        let online = !local
            && self.online.state.connected
            && self
                .online
                .checks
                .get(p.id.as_ref())
                .is_some_and(|s| s.state == "available");
        if local || online {
            let save = r(x + w - 86, y + 284, 70, 23);
            u.rect(save, 4, if u.hover(save) { SIDE } else { NONE }, EDGE);
            u.text(
                save,
                1,
                1,
                PINK,
                if online { "↓  Online" } else { "↓  Replay" },
            );
            if over && u.click(save) {
                self.replay(d, i, false, online);
            }
        }
    }
}
