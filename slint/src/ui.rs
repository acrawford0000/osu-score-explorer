use crate::{
    App, Popup,
    analysis::Page,
    catalog::{Catalog, MODES},
    media,
    query::{Cleared, Filter, ModPolicy, Preset, Sort},
    window::{Rect, Ui, r},
};
mod browser;
mod player;
pub(crate) use player::PlayerPanel;
mod screens;
mod settings;
mod sharing;
pub(crate) const BG: i32 = 0x2d394d;
pub(crate) const SIDE: i32 = 0x252f40;
pub(crate) const PANEL: i32 = 0x313f55;
pub(crate) const EDGE: i32 = 0x455b76;
pub(crate) const TEXT: i32 = 0xfffaf8;
pub(crate) const SUB: i32 = 0xb5c9e2;
pub(crate) const MUTED: i32 = 0x90a8c5;
pub(crate) const PINK: i32 = 0xff7892;
pub(crate) const GREEN: i32 = 0x9ce2c3;
pub(crate) const GOLD: i32 = 0xffd48b;
pub(crate) const HOVER: i32 = 0x3a4a62;
pub(crate) const ACTIVE: i32 = 0x3a374a;
pub(crate) const NONE: i32 = -1;
fn pp(n: Option<f64>) -> String {
    n.map(|v| format!("{v:.0}")).unwrap_or_else(|| "—".into())
}
fn num(n: Option<f64>) -> String {
    n.map(|v| format!("{v:.2}")).unwrap_or_else(|| "—".into())
}
fn day(s: &str) -> &str {
    s.get(..10).unwrap_or(s)
}
fn count(n: usize) -> String {
    if n < 1000 {
        n.to_string()
    } else {
        format!("{},{:03}", count(n / 1000), n % 1000)
    }
}
fn metric(s: Sort) -> &'static str {
    match s {
        Sort::Stars => "Average star rating",
        Sort::Accuracy => "Average accuracy",
        _ => "Average PP",
    }
}
impl Ui<'_> {
    pub(crate) fn label(&self, b: Rect, s: &str) {
        self.text(b, 2, 0, TEXT, s)
    }
    pub(crate) fn note(&self, b: Rect, s: &str) {
        self.text(b, 1, 0, SUB, s)
    }
    pub(crate) fn button(&mut self, b: Rect, s: &str, active: bool) -> bool {
        self.rect(
            b,
            6,
            if self.hover(b) {
                HOVER
            } else if active {
                ACTIVE
            } else {
                PANEL
            },
            if active { PINK } else { EDGE },
        );
        self.text(b.inset(3), 2, 1, if active { PINK } else { TEXT }, s);
        self.click(b)
    }
    pub(crate) fn pick(&mut self, b: Rect, s: &str) -> bool {
        self.rect(b, 6, if self.hover(b) { HOVER } else { SIDE }, EDGE);
        self.text(r(b.x + 12, b.y, b.w - 32, b.h), 2, 0, TEXT, s);
        self.text(r(b.x + b.w - 24, b.y, 18, b.h), 1, 1, TEXT, "▼");
        self.click(b)
    }
    pub(crate) fn check(&mut self, b: Rect, on: &mut bool, s: &str) -> bool {
        let y = b.y + (b.h - 14) / 2;
        self.rect(
            r(b.x, y, 14, 14),
            3,
            if *on { PINK } else { SIDE },
            if *on || self.hover(b) { PINK } else { MUTED },
        );
        if *on {
            self.text(r(b.x, y - 2, 15, 17), 4, 1, SIDE, "✓");
        }
        self.label(r(b.x + 22, b.y, b.w - 22, b.h), s);
        if self.click(b) {
            *on = !*on;
            true
        } else {
            false
        }
    }
    pub(crate) fn field(&mut self, b: Rect, title: &str, value: &mut String, hint: &str) -> bool {
        self.note(r(b.x, b.y, b.w, 17), title);
        self.edit(r(b.x, b.y + 21, b.w, b.h - 21), value, hint, false)
    }
    pub(crate) fn link(&mut self, b: Rect, text: &str) -> bool {
        self.text(b, 2, 1, if self.hover(b) { TEXT } else { PINK }, text);
        self.click(b)
    }
    pub(crate) fn full(&self) -> Rect {
        r(0, 0, self.i.w, self.i.h)
    }
}

impl App {
    pub fn draw(&mut self, u: &mut Ui) {
        u.theme(&self.prefs.theme);
        self.next_paint = false;
        let previous_page = self.analysis.page;
        if u.i.action == 27 {
            if self.popup != Popup::None {
                self.popup = Popup::None;
            } else if self.player_panel.take().is_some() {
                u.redraw = true;
            } else if self.analysis.drill.take().is_some() {
                self.dirty = true
            } else {
                self.notice.clear();
            }
        }
        if u.i.action == 116 && self.popup == Popup::None && !self.working() {
            self.reload();
        }
        if u.i.action == 70 {
            self.popup = Popup::None;
            self.analysis.page = Page::Explore;
            self.dirty = true;
        }
        let Some(data) = self.data.clone() else {
            let b = r((u.i.w - 600) / 2, u.i.h / 2 - 90, 600, 190);
            u.rect(b, 12, PANEL, EDGE);
            u.text(r(b.x, b.y + 16, b.w, 40), 7, 1, TEXT, "score explorer");
            if self.loading.is_some() || self.tools.busy() {
                u.text(
                    r(b.x, b.y + 65, b.w, 32),
                    3,
                    1,
                    SUB,
                    "Opening your score history…",
                );
            } else {
                u.text(
                    r(b.x + 12, b.y + 62, 576, 30),
                    2,
                    1,
                    SUB,
                    if self.store.is_some() && !self.path.exists() {
                        "Choose a previously indexed library or start with your osu! game folders."
                    } else {
                        &self.error
                    },
                );
                if u.button(
                    r(b.x + 122, b.y + 118, 198, 38),
                    "Open library.sqlite",
                    false,
                ) {
                    self.open_library();
                }
                if u.button(r(b.x + 340, b.y + 118, 130, 38), "Retry", false) && !self.working() {
                    self.reload();
                }
            }
            if self.store.is_some()
                && !self.path.exists()
                && self.loading.is_none()
                && !self.working()
                && u.button(
                    r(b.x + 136, b.y + 205, 328, 40),
                    "Start a new library from stable or lazer",
                    true,
                )
            {
                self.settings_tab = 1;
                self.analysis.page = Page::Settings;
                self.tools.bootstrap(None);
            }
            if let Some(msg) = self.tools.message() {
                u.label(r(20, b.y + 252, u.i.w - 40, 28), msg);
            }
            self.next_paint = u.redraw;
            return;
        };
        let side = if u.i.w >= 1350 { 238 } else { 204 };
        let margin = if u.i.w >= 1500 { 38 } else { 22 };
        let x = side + margin;
        let w = u.i.w - x - margin - 15;
        u.rect(u.full(), 0, BG, NONE);
        let modal = self.popup != Popup::None;
        let banner = r(x, u.i.h - 54, w.min(760), 42);
        if self.media.playing.is_none() {
            self.player_panel = None;
        }
        let player_blocks = self.player_panel.as_mut().is_some_and(|p| p.captures(u.i));
        u.blocked = modal || player_blocks;
        if !self.notice.is_empty() && u.click(banner) {
            self.notice.clear();
        }
        self.sidebar(u, &data, side);
        let page = self.analysis.page;
        if page != previous_page {
            self.notice.clear();
        }
        if page != Page::Explore && !(page == Page::Progression && self.analysis.drill.is_some()) {
            self.art.update(&self.path, &data, &[]);
        }
        match page {
            Page::Explore => self.explore(u, &data, x, w),
            Page::Progression => self.progress(u, &data, x, w),
            Page::Retry => self.retries(u, &data, x, w),
            Page::Compare => self.compare(u, &data, x, w),
            Page::Settings => self.settings(u, &data, x, w),
        }
        u.clip(u.full());
        u.blocked = false;
        if !modal {
            self.draw_player(u);
        }
        if !self.notice.is_empty() && !modal && !player_blocks {
            let b = banner;
            u.rect(b, 7, SIDE, PINK);
            u.label(r(x + 14, b.y, b.w - 48, b.h), &self.notice);
            if u.link(r(x + b.w - 38, b.y, 38, b.h), "×") {
                self.notice.clear();
            }
        }
        if modal {
            if self.popup == Popup::Searches || self.popup == Popup::Share {
                self.manage_scores(u, &data, side);
            } else if self.popup == Popup::Detail {
                self.details(u, &data, side);
            } else {
                self.menu(u, &data, side);
            }
        }
        self.next_paint = u.redraw;
    }
    pub(crate) fn open_library(&mut self) {
        if self.diagnostic || self.working() {
            return;
        }
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Score Explorer library", &["sqlite"])
            .pick_file()
        {
            self.save();
            self.store = None;
            self.tools = Default::default();
            self.online = Default::default();
            self.prefs = Default::default();
            self.path = p;
            self.reload();
        }
    }
    fn sidebar(&mut self, u: &mut Ui, d: &Catalog, w: i32) {
        let h = u.i.h;
        u.rect(r(0, 0, w, h), 0, SIDE, NONE);
        u.rect(r(w - 1, 0, 1, h), 0, EDGE, NONE);
        u.rect(r(25, 35, 32, 32), 16, NONE, PINK);
        u.rect(r(26, 36, 30, 30), 15, NONE, PINK);
        u.rect(r(33, 45, 16, 12), 6, NONE, PINK);
        u.text(r(68, 29, w - 70, 28), 7, 0, TEXT, "score explorer");
        u.text(
            r(68, 55, w - 72, 16),
            0,
            0,
            MUTED,
            "YOUR PLAYS, REDISCOVERED",
        );
        let step = if h < 847 { 35 } else { 46 };
        let top = if h < 847 { 107 } else { 138 };
        u.text(r(31, top - 31, w - 42, 22), 0, 0, MUTED, "L I B R A R Y");
        let entries = [
            (Page::Explore, "library", "Explore scores"),
            (Page::Progression, "progress", "Progression"),
            (Page::Retry, "target", "Retry list"),
            (Page::Compare, "trophy", "Compare players"),
            (Page::Settings, "settings", "Library & settings"),
        ];
        for (i, (page, icon, label)) in entries.into_iter().enumerate() {
            let b = r(
                18,
                if i == 4 {
                    h - 96
                } else {
                    top + i as i32 * step
                },
                w - 36,
                step - 4,
            );
            let active = self.analysis.page == page;
            if active || u.hover(b) {
                u.rect(b, 7, if active { ACTIVE } else { PANEL }, NONE);
            }
            let c = if active { PINK } else { SUB };
            u.text(r(29, b.y, 22, b.h), 10, 1, c, icon);
            u.text(r(61, b.y, w - 80, b.h), 3, 0, c, label);
            if i == 0 && w > 215 {
                u.rect(r(w - 75, b.y + 12, 44, 18), 4, ACTIVE, NONE);
                u.text(
                    r(w - 75, b.y + 12, 44, 18),
                    0,
                    1,
                    PINK,
                    &count(d.plays.len()),
                );
            }
            if u.click(b) {
                self.analysis.page = page;
                self.analysis.drill = None;
                self.dirty = true;
            }
        }
        let discover = top + step * 4 + if h < 847 { 32 } else { 55 };
        u.text(
            r(31, discover - 29, w - 42, 20),
            0,
            0,
            MUTED,
            "D I S C O V E R",
        );
        for (i, p) in [
            Preset::OneMiss,
            Preset::AlmostSs,
            Preset::Fc,
            Preset::Ss,
            Preset::Combo,
        ]
        .into_iter()
        .enumerate()
        {
            let b = r(19, discover + i as i32 * (step - 6), w - 38, step - 6);
            let active = self.prefs.filter.preset == p;
            if u.hover(b) {
                u.rect(b, 6, PANEL, NONE);
            }
            let c = if active { TEXT } else { SUB };
            u.text(
                r(29, b.y, 22, b.h),
                10,
                1,
                c,
                ["target", "star", "trophy", "check", "target"][i],
            );
            u.text(r(59, b.y, w - 80, b.h), 2, 0, c, p.name());
            if u.click(b) {
                self.analysis.page = Page::Explore;
                self.prefs.filter.preset = if active { Preset::All } else { p };
                self.dirty = true;
            }
        }
        let b = r(18, if h < 790 { h - 220 } else { h - 260 }, w - 37, 89);
        if b.y >= discover + 5 * (step - 6) {
            u.rect(b, 8, PANEL, EDGE);
            u.text(r(28, b.y + 9, 20, 34), 10, 1, PINK, "music");
            u.label(r(54, b.y + 8, w - 79, 22), "Your soundtrack");
            let play = self.media.playing.as_ref();
            u.text(
                r(54, b.y + 28, w - 79, 18),
                0,
                0,
                SUB,
                play.map_or("Play from score details", |s| s.title.as_str()),
            );
            let paused = play.is_none_or(|s| s.player.is_paused());
            let seconds = play.map_or(0, |s| s.player.get_pos().as_secs());
            let key = r(27, b.y + 49, 30, 30);
            u.text(
                key,
                10,
                1,
                if play.is_some() { PINK } else { MUTED },
                if paused { "play" } else { "pause" },
            );
            u.note(
                r(63, b.y + 49, 68, 30),
                &format!("{}:{:02}", seconds / 60, seconds % 60),
            );
            if let Some(s) = play {
                if let Some(total) = s.duration {
                    let track = r(30, b.y + 80, w - 61, 3);
                    u.rect(track, 1, EDGE, NONE);
                    let progress =
                        (s.player.get_pos().as_secs_f64() / total.as_secs_f64()).clamp(0., 1.);
                    let played = (progress * f64::from(track.w)).round() as i32;
                    u.rect(r(track.x, track.y, played, 3), 1, PINK, NONE);
                    u.rect(r(track.x + played - 3, track.y - 2, 7, 7), 4, PINK, NONE);
                    let hit = track.inset(-5);
                    if u.click(hit) {
                        s.seek_to(f64::from(u.i.x - track.x) / f64::from(track.w));
                    }
                }
                if u.click(key) {
                    if paused {
                        s.player.play()
                    } else {
                        s.player.pause()
                    }
                }
                if u.link(
                    r(w - 109, b.y + 47, 30, 28),
                    if self.player_panel.is_some() {
                        "−"
                    } else {
                        "↗"
                    },
                ) && self.player_panel.take().is_none()
                {
                    self.player_panel = Some(PlayerPanel::new(w, h));
                }
                if u.link(r(w - 78, b.y + 47, 47, 28), "Stop") {
                    self.media.playing = None;
                }
            }
        } else if self.media.playing.is_some()
            && u.button(r(18, h - 144, w - 38, 28), "Music controls", false)
        {
            self.player_panel = Some(PlayerPanel::new(w, h));
        }
        if h > 790 {
            u.text(
                r(28, h - 157, w - 44, 20),
                1,
                0,
                GREEN,
                "●   Local library ready",
            );
            u.text(
                r(28, h - 140, w - 42, 19),
                0,
                0,
                MUTED,
                "No uploads. Original files untouched.",
            );
        }
        u.rect(r(0, h - 120, w, 1), 0, EDGE, NONE);
        u.text(
            r(30, h - 39, w - 40, 24),
            0,
            0,
            MUTED,
            "SLINT     /     0.1.0",
        );
        let switch = r(w - 55, h - 44, 37, 32);
        u.icon(
            switch,
            if self.prefs.theme == "dark" {
                "sun"
            } else {
                "moon"
            },
            if u.hover(switch) { PINK } else { SUB },
        );
        if u.click(switch) {
            self.prefs.theme = if self.prefs.theme == "dark" {
                "light"
            } else {
                "dark"
            }
            .into();
            self.save();
        }
    }
    fn choose(&mut self, p: Popup) {
        self.popup = p;
        self.player_query.clear();
        self.menu_offset = 0;
    }
    fn menu(&mut self, u: &mut Ui, d: &Catalog, side: i32) {
        let player = matches!(self.popup, Popup::Player | Popup::Opponent);
        let mut entries: Vec<(Option<usize>, &str)> = match self.popup {
            Popup::Mode => std::iter::once((None, "All modes"))
                .chain(MODES.iter().enumerate().map(|(i, &s)| (Some(i), s)))
                .collect(),
            Popup::Sort => Sort::ALL
                .iter()
                .enumerate()
                .map(|(i, s)| (Some(i), s.name()))
                .collect(),
            _ => d
                .player_order
                .iter()
                .map(|&i| (Some(i), d.players[i].name.as_str()))
                .collect(),
        };
        let width = 420;
        let x = (u.i.w + side - width) / 2;
        let y = 70;
        let rows = ((u.i.h - 230) / 36).clamp(3, 13) as usize;
        let b = r(
            x,
            y,
            width,
            if player {
                152 + rows as i32 * 36
            } else {
                76 + entries.len() as i32 * 36
            },
        );
        u.rect(b, 10, SIDE, MUTED);
        u.text(
            r(x + 20, y + 8, 320, 38),
            6,
            0,
            TEXT,
            match self.popup {
                Popup::Mode => "Gamemode",
                Popup::Sort => "Sort scores by",
                Popup::Opponent => "Compare with",
                _ => "Player",
            },
        );
        let close = u.link(r(x + width - 50, y + 9, 39, 36), "×");
        if close || (u.i.clicked != 0 && !u.hover(b)) {
            self.popup = Popup::None;
            u.redraw = true;
            return;
        }
        let mut top = y + 54;
        if player {
            if u.edit(
                r(x + 16, top, width - 32, 36),
                &mut self.player_query,
                "Search names and aliases",
                false,
            ) {
                self.menu_offset = 0;
            }
            let needle = self.player_query.to_lowercase();
            entries.retain(|(i, name)| {
                i.is_some_and(|i| {
                    (self.popup != Popup::Opponent || Some(i) != self.prefs.filter.account)
                        && (d.players[i].search.contains(&needle)
                            || name.to_lowercase().contains(&needle))
                })
            });
            if needle.is_empty() && self.popup == Popup::Player {
                entries.insert(0, (None, "All players"));
            }
            top += 46;
            if u.i.wheel != 0 {
                self.menu_offset = self
                    .menu_offset
                    .saturating_add_signed(-3 * u.i.wheel.signum() as isize);
            }
            let bottom = y + b.h - 42;
            if u.button(r(x + 18, bottom, 75, 30), "Back", false) {
                self.menu_offset = self.menu_offset.saturating_sub(rows);
            }
            if u.button(r(x + width - 93, bottom, 75, 30), "Next", false) {
                self.menu_offset += rows;
            }
            self.menu_offset = self.menu_offset.min(entries.len().saturating_sub(rows));
            u.text(
                r(x + 95, bottom, width - 190, 30),
                1,
                1,
                SUB,
                &format!("{} results", entries.len()),
            );
        }
        for (j, &(key, label)) in entries.iter().skip(self.menu_offset).take(rows).enumerate() {
            let b = r(x + 16, top + j as i32 * 36, width - 32, 33);
            if u.button(b, label, false) {
                match self.popup {
                    Popup::Mode => self.prefs.filter.mode = key.map(|i| i as u8),
                    Popup::Sort => {
                        if let Some(i) = key {
                            self.prefs.filter.sort = Sort::ALL[i];
                        }
                    }
                    Popup::Player => {
                        self.prefs.filter.account = key;
                        self.prefs.player =
                            Some(key.map(|i| d.players[i].key.clone()).unwrap_or_default());
                    }
                    Popup::Opponent => self.analysis.opponent = key,
                    _ => {}
                }
                self.analysis.drill = None;
                self.popup = Popup::None;
                self.dirty = true;
                break;
            }
        }
    }
    pub(crate) fn scroll(&mut self, u: &mut Ui, top: i32, total: i32, step: i32) {
        let h = (u.i.h - top).max(1);
        let max = (total - h).max(0);
        if !u.blocked {
            self.wheel += u.i.wheel;
            let delta = self.wheel / 120;
            self.wheel %= 120;
            self.scroll -= delta * step;
            if !u.editing {
                match u.i.action {
                    33 => self.scroll -= h,
                    34 => self.scroll += h,
                    36 => self.scroll = 0,
                    35 => self.scroll = max,
                    _ => {}
                }
            }
        }
        self.scroll = self.scroll.clamp(0, max);
        if max > 0 {
            let size = (h * h / total).clamp(25.min(h), h);
            let offset = top + (self.scroll as i64 * (h - size) as i64 / max as i64) as i32;
            let bar = r(u.i.w - 14, offset, 11, size);
            if u.i.down == 0 {
                self.drag = None
            } else if self.drag.is_none() && u.hover(bar) {
                self.drag = Some(u.i.y - offset);
            }
            if !u.blocked
                && let Some(at) = self.drag
            {
                self.scroll = (((u.i.y - top - at) as i64 * max as i64) / (h - size).max(1) as i64)
                    .clamp(0, max as i64) as i32;
            }
            u.rect(r(u.i.w - 15, top, 15, h), 0, SIDE, NONE);
            u.rect(bar, 5, MUTED, NONE);
        }
    }
}
