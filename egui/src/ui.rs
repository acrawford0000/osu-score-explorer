use crate::{
    catalog::{Catalog, MODES},
    query::{Filter, Preset, Range, Sort},
    session::{Explorer, Results},
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, ComboBox, FontId, Frame, Key, Label, Layout, Margin,
    Panel, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, pos2, vec2,
};

use crate::{
    analysis::Page,
    preferences::Search,
    query::{Advanced, Cleared, ModPolicy},
};
mod cards;
mod import;
mod insights;
mod sharing;
mod table;

fn toggle(indices: &mut std::collections::BTreeSet<usize>, id: usize) {
    if !indices.remove(&id) {
        indices.insert(id);
    }
}

#[derive(Default)]
pub struct Desk {
    pub message: Option<String>,
    preset_name: String,
    compare_search: String,
    detail: Option<usize>,
    attempts: Option<crate::analysis::Attempts>,
    reference: Option<usize>,
    any_mods: bool,
    advanced: bool,
    sharing: sharing::Sharing,
    art: cards::Artwork,
    prioritized: Vec<usize>,
    show_exit: bool,
    floating: bool,
    confirm_import: bool,
    reassign: bool,

    saved_changes: bool,
}
impl Desk {
    pub fn restore(imported: bool, current: Option<&Search>) -> Self {
        Self {
            reassign: imported,
            advanced: current.is_some_and(|s| s.filter.extra != Advanced::default()),
            ..Default::default()
        }
    }

    pub fn open(&mut self, index: usize) {
        self.detail = Some(index);
        self.attempts = None;
        self.reference = None;
        self.any_mods = false;
    }
    pub fn reset_catalog(&mut self, ctx: &egui::Context) {
        self.detail = None;
        self.attempts = None;
        self.reference = None;
        self.prioritized.clear();
        self.sharing.marked.clear();
        self.sharing.visible.clear();
        self.sharing.copied = 0;
        self.art.clear(ctx);
    }
}
impl Explorer {
    #[cfg(test)]
    pub fn art_pending(&self) -> bool {
        self.desk.art.loading
    }

    pub fn save_preferences(&mut self) {
        if let Err(error) = self.try_save_preferences() {
            self.desk.message = Some(error);
        }
    }

    fn try_save_preferences(&mut self) -> Result<(), String> {
        self.prefs.romanized = self.romanized;
        self.prefs.metric = self.analysis.metric;
        self.prefs.recovery_folder = self.tools.recovery_folder().to_owned();
        if let Some(r) = &self.results {
            self.prefs.current = Some(crate::preferences::Search::capture(&self.filter, &r.data));
        }
        self.prefs.save()
    }
}

mod themes;
pub use themes::apply as apply_theme;
use themes::palette;

fn caption(ui: &mut Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .color(palette(ui).sub)
            .size(11.0)
            .strong(),
    );
}

fn count(n: usize) -> String {
    if n < 1000 {
        n.to_string()
    } else {
        format!("{},{:03}", count(n / 1000), n % 1000)
    }
}

fn brand(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let p = ui.painter();
    let center = r.left_center() + vec2(17.0, 0.0);
    p.circle_stroke(center, 15.0, Stroke::new(2.0, palette(ui).rose));
    p.circle_stroke(center, 8.0, Stroke::new(1.5, palette(ui).rose));
    p.circle_filled(center, 3.0, palette(ui).rose);
    p.text(
        r.left_center() + vec2(44.0, -8.0),
        Align2::LEFT_CENTER,
        "Score Explorer",
        FontId::proportional(19.0),
        palette(ui).text,
    );
    p.text(
        r.left_center() + vec2(45.0, 11.0),
        Align2::LEFT_CENTER,
        "NATIVE  PREVIEW",
        FontId::proportional(10.0),
        palette(ui).rose,
    );
}

fn range(ui: &mut Ui, title: &str, bounds: &mut Range) {
    ui.push_id(title, |ui| {
        ui.label(RichText::new(title).size(12.0).color(palette(ui).sub));
        ui.horizontal(|ui| {
            for (value, hint) in [(&mut bounds.min, "Min"), (&mut bounds.max, "Max")] {
                ui.add(
                    TextEdit::singleline(value)
                        .hint_text(hint)
                        .desired_width(82.0)
                        .margin(Margin::symmetric(9, 6)),
                )
                .on_hover_text(format!("{hint} {title}"));
            }
        });
    });
}

fn sidebar(ui: &mut Ui, f: &mut Filter, page: &mut Page) {
    brand(ui);
    ui.add_space(5.);
    ui.spacing_mut().interact_size.y = 22.;
    ui.spacing_mut().button_padding.y = 3.;
    ui.spacing_mut().item_spacing.y = 2.;
    caption(ui, "LIBRARY");
    for (tab, name) in [
        (Page::Explore, "Explore scores"),
        (Page::Progression, "Progression"),
        (Page::Retry, "Retry list"),
        (Page::Compare, "Compare players"),
        (Page::Settings, "Library & settings"),
    ] {
        if ui
            .add(
                Button::selectable(
                    tab == *page,
                    RichText::new(name).color(if tab == *page {
                        palette(ui).rose
                    } else {
                        palette(ui).text
                    }),
                )
                .min_size(vec2(ui.available_width(), 26.)),
            )
            .clicked()
        {
            *page = tab;
            if tab == Page::Explore {
                f.preset = Preset::All;
            }
        }
    }
    if matches!(page, Page::Settings | Page::Compare | Page::Retry) {
        ui.add_space(12.);
        ui.separator();
        ui.add_space(9.);
        ui.colored_label(palette(ui).sub,match page {
            Page::Retry=>"Suggestions use recent form and the full history for this player and mode.",
            Page::Compare=>"Compare compatible plays across the full library, independent of Explore filters.",
            _=>"Manage libraries, imports, calculations and replay preferences here."
        });
        return;
    }
    ui.add_space(6.);
    caption(ui, "DISCOVER");
    ui.spacing_mut().item_spacing.y = 2.0;
    for preset in Preset::ALL.into_iter().skip(1) {
        let on = f.preset == preset;
        let label = RichText::new(preset.name()).size(14.0).color(if on {
            palette(ui).rose
        } else {
            palette(ui).text
        });
        let button = Button::selectable(on, label)
            .frame_when_inactive(on)
            .corner_radius(6)
            .min_size(vec2(ui.available_width(), 24.0));
        if ui.add(button).clicked() {
            *page = Page::Explore;
            f.preset = preset;
        }
    }
    ui.add_space(4.);
    ui.separator();
    ui.add_space(4.);
    caption(ui, "SCORE SOURCES");
    ui.horizontal(|ui| {
        ui.checkbox(&mut f.stable, "stable");
        ui.add_space(12.0);
        ui.checkbox(&mut f.lazer, "lazer");
    });
    ui.add_space(6.0);
    range(ui, "Stars", &mut f.stars);
    ui.add_space(3.0);
    range(ui, "PP", &mut f.pp);
    ui.add_space(3.0);
    range(ui, "Accuracy (%)", &mut f.accuracy);
    ui.add_space(5.);
    if ui
        .add_sized([ui.available_width(), 32.0], Button::new("Reset filters"))
        .clicked()
    {
        *f = Filter::default();
    }
}

fn picker(
    ui: &mut Ui,
    label: &str,
    data: &Catalog,
    account: &mut Option<usize>,
    player_search: &mut String,
) {
    let name = (*account)
        .map(|i| data.players[i].name.as_str())
        .unwrap_or("All players");
    let picker = ComboBox::from_id_salt(label)
        .width(176.0)
        .truncate()
        .selected_text(name)
        .show_ui(ui, |ui| {
            ui.add(
                TextEdit::singleline(player_search)
                    .desired_width(154.0)
                    .hint_text("Name or alias"),
            )
            .on_hover_text("Find a player");
            ui.selectable_value(account, None, "All players");
            let term = player_search.trim().to_lowercase();
            for &i in &data.player_order {
                let p = &data.players[i];
                if p.search.contains(&term) || p.key.contains(&term) {
                    ui.selectable_value(account, Some(i), &p.name)
                        .on_hover_text(&p.key);
                }
            }
        });
    if picker.inner.is_none() {
        player_search.clear();
    }
    picker.response.on_hover_text(label);
}
fn choices(
    ui: &mut Ui,
    data: &Catalog,
    f: &mut Filter,
    analysis: &mut crate::analysis::Analysis,
    player_search: &mut String,
    compare_search: &mut String,
) {
    ui.horizontal(|ui| {
        let compare = analysis.page == Page::Compare;
        if matches!(analysis.page, Page::Explore | Page::Compare) || analysis.drill.is_some() {
            let width = (ui.available_width() - if compare { 510. } else { 316. }).max(135.);
            let value = if compare {
                &mut analysis.search
            } else {
                &mut f.search
            };
            let search = ui
                .add(
                    TextEdit::singleline(value)
                        .hint_text("Search songs, artists, mappers…    Ctrl+F")
                        .desired_width(width - 26.)
                        .margin(Margin::symmetric(11, 8)),
                )
                .on_hover_text("Search scores");
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
                search.request_focus();
            }
        }
        picker(ui, "Player", data, &mut f.account, player_search);
        if compare {
            picker(
                ui,
                "Second player",
                data,
                &mut analysis.opponent,
                compare_search,
            );
        }
        let mode = f.mode.map(|m| MODES[usize::from(m)]).unwrap_or("All modes");
        ComboBox::from_id_salt("mode")
            .width(142.0)
            .selected_text(mode)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut f.mode, None, "All modes");
                for (i, label) in (0_u8..).zip(MODES) {
                    ui.selectable_value(&mut f.mode, Some(i), label);
                }
            })
            .response
            .on_hover_text("Game mode");
    });
}

fn toolbar(ui: &mut Ui, results: &Results, f: &mut Filter, pending: bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(f.preset.name()).size(23.0).strong());
        ui.label(
            RichText::new(count(results.rows.len()))
                .size(17.0)
                .color(palette(ui).rose),
        );
        if pending {
            ui.spinner();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .button(if f.ascending {
                    "Ascending"
                } else {
                    "Descending"
                })
                .clicked()
            {
                f.ascending = !f.ascending;
            }
            ComboBox::from_id_salt("sort")
                .selected_text(f.sort.name())
                .width(104.0)
                .show_ui(ui, |ui| {
                    for key in Sort::ALL {
                        ui.selectable_value(&mut f.sort, key, key.name());
                    }
                })
                .response
                .on_hover_text("Sort scores by");
            ui.colored_label(palette(ui).sub, "Sort by");
        });
    });
}

fn advanced(ui: &mut Ui, x: &mut Advanced) {
    ui.horizontal_wrapped(|ui| {
        for (label, edit) in [("From UTC", &mut x.from), ("To UTC", &mut x.to)] {
            ui.label(label);
            ui.add(
                TextEdit::singleline(edit)
                    .hint_text("YYYY-MM-DD")
                    .desired_width(94.),
            )
            .on_hover_text(label);
        }
        for (label, edit) in [
            ("Max misses", &mut x.misses),
            ("Max non-300s", &mut x.imperfect),
        ] {
            ui.label(label);
            ui.add(
                TextEdit::singleline(edit)
                    .hint_text("Any")
                    .desired_width(42.),
            )
            .on_hover_text(label);
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Mods");
        ComboBox::from_id_salt("mods-policy")
            .selected_text(format!("{:?}", x.policy))
            .show_ui(ui, |ui| {
                for rule in [ModPolicy::Exact, ModPolicy::Contains, ModPolicy::Exclude] {
                    ui.selectable_value(&mut x.policy, rule, format!("{rule:?}"));
                }
            })
            .response
            .on_hover_text("Mod matching");
        ui.add(
            TextEdit::singleline(&mut x.mods)
                .hint_text("HDHR")
                .desired_width(86.),
        )
        .on_hover_text("Mods");
        ui.label("Without");
        ui.add(
            TextEdit::singleline(&mut x.exclude)
                .hint_text("DT,NC")
                .desired_width(86.),
        )
        .on_hover_text("Exclude mods");
        ui.checkbox(&mut x.best, "Best per map");
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Hide later FCs");
        for (kind, name) in [
            (Cleared::Show, "Off"),
            (Cleared::Same, "Same mods"),
            (Cleared::Any, "Any mods"),
        ] {
            ui.selectable_value(&mut x.cleared, kind, name);
        }
        if ui.button("Clear advanced").clicked() {
            *x = Advanced::default();
        }
    });
}

fn search_menu(
    ui: &mut Ui,
    f: &mut Filter,
    desk: &mut Desk,
    prefs: &mut crate::preferences::Preferences,
    data: &Catalog,
) {
    ui.menu_button("Saved searches", |ui| {
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut desk.preset_name)
                    .desired_width(182.)
                    .hint_text("Name this search"),
            )
            .on_hover_text("Search name");
            let name = desk.preset_name.trim();
            if ui
                .add_enabled(
                    !name.is_empty(),
                    Button::new(if prefs.saved.contains_key(name) {
                        "Replace"
                    } else {
                        "Save"
                    }),
                )
                .clicked()
            {
                prefs
                    .saved
                    .insert(name.to_owned(), Search::capture(f, data));
                desk.preset_name.clear();
                desk.saved_changes = true;
                ui.close();
            }
        });
        let mut remove = None;
        ScrollArea::vertical().max_height(265.).show(ui, |ui| {
            for (name, saved) in &prefs.saved {
                ui.horizontal(|ui| {
                    if ui
                        .add_sized([184., 30.], Button::new(name).truncate())
                        .clicked()
                    {
                        match saved.apply(data) {
                            Ok(next) => {
                                *f = next;
                                desk.advanced = f.extra != Advanced::default();
                            }
                            Err(e) => desk.message = Some(e),
                        }
                        ui.close();
                    }
                    if ui.small_button("Remove").clicked() {
                        remove = Some(name.clone());
                    }
                });
            }
        });
        if let Some(name) = remove {
            prefs.saved.remove(&name);
            desk.saved_changes = true;
        }
    });
}

impl Explorer {
    fn popup(&mut self, ctx: &egui::Context, writable: bool) {
        let Some(index) = self.desk.detail else {
            return;
        };
        let Some(r) = self.results.as_ref() else {
            return;
        };
        let Some(play) = r.data.plays.get(index) else {
            return;
        };
        let song = &r.data.songs[play.song];
        let (artist, title) = song.names(self.romanized);
        let mut open = !ctx.input(|i| i.key_pressed(Key::Escape)) || ctx.text_edit_focused();
        egui::Window::new("Score details")
            .open(&mut open)
            .default_width(690.)
            .default_height(540.)
            .vscroll(true)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.heading(format!("{artist} – {title}"));
                ui.label(format!(
                    "{}   ·   Mapped by {}   ·   {}   ·   {}",
                    song.difficulty,
                    song.mapper,
                    play.player,
                    play.source()
                ));
                let v = |x: Option<f64>| x.map(|n| format!("{n:.2}")).unwrap_or_else(|| "—".into());
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(palette(ui).mint, format!("{} pp", v(play.pp)));
                    ui.colored_label(palette(ui).rose, format!("{} pp if FC", v(play.fc_pp)));
                    if let Some(gain) = play.gain() {
                        ui.label(format!("({gain:+.1} pp)"));
                    }
                    ui.label(format!(
                        "{} stars   ·   {}%   ·   {}× combo   ·   {}× miss",
                        v(play.stars),
                        v(play.accuracy),
                        play.combo,
                        play.misses
                    ));
                });
                ui.colored_label(
                    palette(ui).sub,
                    format!(
                        "{}   ·   {}   ·   {}   ·   {} score",
                        format_args!(
                            "{} UTC",
                            play.date.get(..19).unwrap_or(&play.date).replace('T', " ")
                        ),
                        play.mods,
                        play.status,
                        count(play.score as usize)
                    ),
                );
                self.retries.pin_button(ui, &r.data, index);
                ui.separator();
                self.media.actions(ui, &self.path, play, writable);
                ui.separator();
                insights::attempts(ui, &mut self.desk, &r.data, index);
            });
        if !open {
            self.desk.detail = None;
        }
    }

    fn browse(&mut self, ui: &mut Ui) {
        if let Some(message) = &self.failure {
            ui.heading("Could not open the library");
            ui.label(message);
            ui.colored_label(palette(ui).sub, self.path.display().to_string());
            if ui.button("Set up library").clicked() {
                self.analysis.page = Page::Settings;
            }
            return;
        }
        let Some(r) = &self.results else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading your saved scores…");
            });
            return;
        };
        choices(
            ui,
            &r.data,
            &mut self.filter,
            &mut self.analysis,
            &mut self.player_search,
            &mut self.desk.compare_search,
        );
        ui.add_space(5.);
        match self.analysis.page {
            Page::Retry => {
                if let Some(i) = self.retries.show(
                    ui,
                    &r.data,
                    self.filter.account,
                    self.filter.mode,
                    self.romanized,
                ) {
                    self.desk.open(i);
                }
                return;
            }
            Page::Compare => {
                if let Some(i) = insights::compare(
                    ui,
                    &r.data,
                    &r.report.comparison,
                    &mut self.analysis,
                    self.romanized,
                    self.filter.account,
                    self.pending,
                ) {
                    self.desk.open(i);
                }
                return;
            }
            Page::Progression => {
                if self.filter.account.is_none() || self.filter.mode.is_none() {
                    ui.label("Choose a player and a game mode to see progression.");
                    return;
                }
                if let Some(period) = self.analysis.drill.clone() {
                    ui.horizontal(|ui| {
                        if ui.button("Back to progression").clicked() {
                            self.analysis.drill = None;
                        }
                        ui.label(format!(
                            "{period}   ·   {} contributing plays   ·   {}",
                            count(r.rows.len()),
                            self.analysis.metric.name()
                        ));
                    });
                } else {
                    ScrollArea::vertical().id_salt("chart").show(ui, |ui| {
                        insights::progression(ui, &mut self.analysis, r, !self.pending);
                        if let Some(e) = &r.error {
                            ui.colored_label(palette(ui).gold, e);
                        }
                    });
                    return;
                }
            }
            Page::Explore | Page::Settings => {}
        }
        if self.analysis.drill.is_none() {
            toolbar(ui, r, &mut self.filter, self.pending);
            ui.horizontal_wrapped(|ui| {
                let title = if self.filter.extra == Advanced::default() {
                    "Filters"
                } else {
                    "Filters •"
                };
                ui.toggle_value(&mut self.desk.advanced, title);
                search_menu(
                    ui,
                    &mut self.filter,
                    &mut self.desk,
                    &mut self.prefs,
                    &r.data,
                );
                ui.add_enabled_ui(!self.pending && !r.rows.is_empty(), |ui| {
                    self.desk
                        .sharing
                        .menu(ui, r, self.romanized, &mut self.desk.message);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.selectable_value(&mut self.prefs.cards, true, "Cards");
                    ui.selectable_value(&mut self.prefs.cards, false, "Table");
                });
            });
            if self.desk.advanced {
                advanced(ui, &mut self.filter.extra);
            }
        }
        if let Some(error) = &r.error {
            ui.colored_label(palette(ui).gold, error);
        } else if r.data.plays.is_empty() {
            ui.label("This library is empty. Add a folder and rescan in Library & settings.");
        } else if r.rows.is_empty() {
            ui.label("No matching scores. Try a different search or reset the filters.");
        } else if self.prefs.cards {
            self.desk.art.scroll_top = self.scroll_to.take().is_some();
            if let Some(i) = self.desk.art.show(
                ui,
                &self.path,
                r,
                self.romanized,
                &mut self.desk.sharing,
                &mut self.media,
            ) {
                self.desk.open(i);
            }
            if !self.pending {
                self.media.check_cards(
                    ui.ctx(),
                    &self.path,
                    &r.data,
                    &self.desk.sharing.visible,
                    !self.custom,
                );
            }
        } else {
            table::show(
                ui,
                r,
                self.romanized,
                &mut self.selection,
                &mut self.scroll_to,
                &mut self.desk,
            );
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll();
        self.media.poll(&ctx);
        if let Some(message) = self.desk.sharing.poll() {
            self.desk.message = Some(message);
        }
        let mut navigate = self.tools.poll(&ctx);
        let writable = !self.custom && self.tools.writable(&self.path);
        if let Some(retry) = self.startup_retry
            && (!writable
                || self.failure.is_some()
                || (self.results.is_some() && self.tools.startup(&self.path, retry, &ctx)))
        {
            self.startup_retry = None;
        }
        let busy = self.tools.busy() || self.media.busy() || self.desk.sharing.busy();
        if busy && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.desk.show_exit = true;
        }
        if self.desk.show_exit {
            if busy {
                egui::Window::new("Work in progress")
                    .collapsible(false)
                    .resizable(false)
                    .show(&ctx, |ui| {
                        ui.label("Let the current task finish or stop it before closing.");
                        if ui.button("Keep working").clicked() {
                            self.desk.show_exit = false;
                        }
                    });
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if self.desk.reassign
            && let Some(r) = &self.results
        {
            self.retries.reassign(&r.data);
            self.desk.reassign = false;
        }
        let before = (self.filter.clone(), self.analysis.clone());
        let prefs_before = (self.romanized, self.prefs.cards, self.prefs.theme);
        Panel::left("navigation")
            .exact_size(232.)
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(palette(ui).sidebar)
                    .inner_margin(Margin::symmetric(19, 12)),
            )
            .show(ui, |ui| {
                ScrollArea::vertical().id_salt("nav").show(ui, |ui| {
                    sidebar(ui, &mut self.filter, &mut self.analysis.page);
                });
            });
        if before.1.page != self.analysis.page {
            self.analysis.drill = None;
            self.desk.detail = None;
            self.selection = None;
        }
        let mut reload = false;
        Panel::bottom("library_status")
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(palette(ui).sidebar)
                    .inner_margin(Margin::symmetric(14, 6)),
            )
            .show(ui, |ui| {
                if self.media.playing() && !self.desk.floating {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Float player").clicked() {
                            self.desk.floating = true;
                        }
                        self.media.player(ui);
                    });
                }
                if let Some(message) = &self.desk.message {
                    let mut close = false;
                    ui.horizontal(|ui| {
                        close = ui.small_button("Dismiss").clicked();
                        ui.add(Label::new(message).truncate())
                            .on_hover_text(message);
                    });
                    if close {
                        self.desk.message = None;
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if writable { "NATIVE" } else { "READ ONLY" })
                            .color(palette(ui).mint)
                            .size(11.)
                            .strong(),
                    )
                    .on_hover_text(self.path.display().to_string());
                    if let Some(r) = &self.results {
                        let date = r
                            .data
                            .imported
                            .as_deref()
                            .and_then(|d| d.get(..10))
                            .unwrap_or("unknown");
                        ui.colored_label(
                            palette(ui).sub,
                            format!("{} scores   ·   {date}", count(r.data.plays.len())),
                        )
                        .on_hover_text(format!("Last import   ·   {}", r.data.engine));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        reload = ui
                            .add_enabled(!self.pending && !busy, Button::new("Reload library"))
                            .clicked();
                        ui.checkbox(&mut self.romanized, "Romanized titles");
                        if busy {
                            ui.spinner();
                        }
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(palette(ui).bg).inner_margin(16))
            .show(ui, |ui| {
                if self.analysis.page == Page::Settings {
                    ScrollArea::vertical().id_salt("settings").show(ui, |ui| {
                        themes::choose(ui, &mut self.prefs.theme);
                        self.import_controls(ui, busy || self.pending);
                        ui.separator();
                        let player = self
                            .results
                            .as_ref()
                            .and_then(|r| self.filter.account.and_then(|id| r.data.players.get(id)))
                            .map(|p| (p.key.clone(), p.name.clone()));
                        self.tools.set_selected_player(player);
                        if let Some(path) = self.tools.show(ui, &self.path, writable) {
                            navigate = Some(path);
                        }
                        ui.separator();
                        self.media.settings(ui, &self.path, writable);
                    });
                } else {
                    self.browse(ui);
                }
            });
        self.popup(&ctx, writable);
        if self.desk.floating && self.media.playing() {
            egui::Window::new("Your soundtrack")
                .default_width(440.)
                .resizable(true)
                .show(&ctx, |ui| {
                    if ui.button("Dock player").clicked() {
                        self.desk.floating = false;
                    }
                    self.media.player(ui);
                });
        }
        if !self.prefs.cards
            || self.results.as_ref().is_none_or(|r| r.rows.is_empty())
            || !matches!(self.analysis.page, Page::Explore | Page::Progression)
            || (self.analysis.page == Page::Progression && self.analysis.drill.is_none())
        {
            self.desk.art.clear(&ctx);
            self.media.clear_cards();
        }
        if self.tools.is_calculating()
            && let Some(r) = &self.results
        {
            let browsing = self.analysis.page == Page::Explore || self.analysis.drill.is_some();
            let focus = self
                .desk
                .detail
                .or_else(|| self.selection.and_then(|i| r.rows.get(i).copied()));
            let visible = self
                .desk
                .sharing
                .visible
                .iter()
                .copied()
                .filter(|i| browsing && !r.rows.is_empty() && Some(*i) != focus);
            let priorities = focus.into_iter().chain(visible).take(128);
            if self.desk.prioritized.iter().copied().ne(priorities.clone()) {
                self.desk.prioritized.clear();
                self.desk.prioritized.extend(priorities);
                self.tools.prioritize_scores(
                    self.desk
                        .prioritized
                        .iter()
                        .map(|&i| r.data.plays[i].id.to_string())
                        .collect(),
                );
            }
        } else {
            self.desk.prioritized.clear();
        }
        if prefs_before.2 != self.prefs.theme {
            apply_theme(&ctx, self.prefs.theme);
        }
        if self.desk.saved_changes
            || prefs_before != (self.romanized, self.prefs.cards, self.prefs.theme)
        {
            self.desk.saved_changes = false;
            self.save_preferences();
        }
        if let Some(path) = navigate {
            let changed = self.path != path;
            self.desk.reassign = !changed && writable;
            if changed {
                let keep_filters =
                    writable || crate::library_tools::installed_path().as_ref() == Some(&self.path);
                self.custom = false;
                if !keep_filters {
                    self.filter = Filter::default();
                    self.version_reset();
                    self.prefs.current = None;
                }
                self.prefs.native = crate::library_tools::native_path().as_ref() == Some(&path);
                self.path = path;
            }
            self.reload(&ctx);
            if changed {
                self.save_preferences();
            }
        } else if reload {
            self.reload(&ctx);
        } else if before.0 != self.filter || before.1 != self.analysis {
            self.submit();
            ctx.request_repaint();
        }
    }
}
