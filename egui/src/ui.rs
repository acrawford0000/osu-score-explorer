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
#[cfg(test)]
pub(crate) use themes::base_theme;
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
    p.add(egui::Shape::closed_line(
        (0..24)
            .map(|i| {
                let angle = std::f32::consts::TAU * i as f32 / 24.;
                center
                    + vec2(
                        7.5 * angle.cos() + 2. * angle.sin(),
                        4.5 * angle.sin() - 3. * angle.cos(),
                    )
            })
            .collect(),
        Stroke::new(1.8, palette(ui).rose),
    ));
    p.text(
        r.left_center() + vec2(44.0, -8.0),
        Align2::LEFT_CENTER,
        "score explorer",
        FontId::proportional(19.0),
        palette(ui).text,
    );
    p.text(
        r.left_center() + vec2(45.0, 11.0),
        Align2::LEFT_CENTER,
        "Y O U R   P L A Y S ,   R E D I S C O V E R E D",
        FontId::proportional(7.5),
        palette(ui).sub,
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

#[derive(Clone, Copy)]
enum Icon {
    Disc,
    Chart,
    Target,
    Trophy,
    Star,
    Check,
    Gear,
}

impl Icon {
    fn paint(self, p: &egui::Painter, center: egui::Pos2, color: Color32) {
        let stroke = Stroke::new(1.4, color);
        let at = |x, y| center + vec2(x, y);
        let line = |points: &[(f32, f32)]| {
            p.add(egui::Shape::line(
                points.iter().map(|&(x, y)| at(x, y)).collect(),
                stroke,
            ));
        };
        match self {
            Self::Disc | Self::Target => {
                p.circle_stroke(center, 7.5, stroke);
                p.circle_stroke(center, 2., stroke);
                if matches!(self, Self::Target) {
                    p.circle_stroke(center, 4.7, stroke);
                } else {
                    line(&[(-5., 0.), (-4., -2.), (-3., -3.)]);
                    line(&[(5., 0.), (4., 2.), (3., 3.)]);
                }
            }
            Self::Chart => {
                line(&[(-8., 4.), (-3., -1.), (1., 2.), (7., -5.)]);
                line(&[(2., -5.), (7., -5.), (7., 0.)]);
            }
            Self::Trophy => {
                line(&[
                    (-4., -7.),
                    (4., -7.),
                    (4., -2.),
                    (3., 1.),
                    (0., 3.),
                    (-3., 1.),
                    (-4., -2.),
                    (-4., -7.),
                ]);
                line(&[(-4., -5.), (-7., -5.), (-7., -2.), (-4., 0.)]);
                line(&[(4., -5.), (7., -5.), (7., -2.), (4., 0.)]);
                line(&[(0., 3.), (0., 7.)]);
                line(&[(-4., 7.), (4., 7.)]);
            }
            Self::Check => line(&[(-6., 0.), (-2., 4.), (6., -5.)]),
            Self::Gear | Self::Star => {
                let count = if matches!(self, Self::Gear) { 16 } else { 10 };
                let inner = if matches!(self, Self::Gear) {
                    p.circle_stroke(center, 2.5, stroke);
                    5.7
                } else {
                    4.
                };
                let points = (0..count)
                    .map(|i| {
                        let angle = std::f32::consts::TAU * i as f32 / count as f32;
                        center
                            + vec2(angle.sin(), -angle.cos()) * if i % 2 == 0 { 8. } else { inner }
                    })
                    .collect();
                p.add(egui::Shape::closed_line(points, stroke));
            }
        }
    }
}

fn navigation(
    ui: &mut Ui,
    name: &str,
    icon: Icon,
    selected: bool,
    height: f32,
    badge: Option<usize>,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, name));
    let p = ui.painter();
    let c = palette(ui);
    if selected || response.hovered() || response.has_focus() {
        p.rect_filled(
            rect,
            7,
            if selected {
                ui.visuals().selection.bg_fill
            } else {
                c.card
            },
        );
    }
    let color = if selected { c.rose } else { c.sub };
    icon.paint(p, rect.left_center() + vec2(21., 0.), color);
    p.text(
        rect.left_center() + vec2(42., 0.),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(13.),
        if selected { c.rose } else { c.text },
    );
    if let Some(n) = badge {
        let area = Rect::from_center_size(rect.right_center() - vec2(27., 0.), vec2(47., 19.));
        p.rect_filled(area, 4, c.rose.gamma_multiply(0.12));
        p.text(
            area.center(),
            Align2::CENTER_CENTER,
            count(n),
            FontId::proportional(10.),
            c.rose,
        );
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

fn sidebar(
    ui: &mut Ui,
    f: &mut Filter,
    page: &mut Page,
    catalog: Option<&Catalog>,
    playing: bool,
    theme: &mut usize,
) {
    let height = ui.clip_rect().height();
    let row = ((height - 285.) / 10.).clamp(30., 42.);
    let compact = height < 800.;
    ui.spacing_mut().item_spacing.y = 4.;
    ui.add_space(if compact { 2. } else { 18. });
    brand(ui);
    ui.add_space(if compact { 10. } else { 24. });
    caption(ui, "L I B R A R Y");
    ui.add_space(5.);
    for (tab, name, icon) in [
        (Page::Explore, "Explore scores", Icon::Disc),
        (Page::Progression, "Progression", Icon::Chart),
        (Page::Retry, "Retry list", Icon::Target),
        (Page::Compare, "Compare players", Icon::Trophy),
    ] {
        let badge = catalog
            .filter(|_| tab == Page::Explore)
            .map(|d| d.plays.len());
        if navigation(ui, name, icon, tab == *page, row, badge) {
            *page = tab;
            if tab == Page::Explore {
                f.preset = Preset::All;
            }
        }
    }
    ui.add_space(if compact { 12. } else { 25. });
    caption(ui, "D I S C O V E R");
    ui.add_space(5.);
    for preset in Preset::ALL.into_iter().skip(1) {
        let icon = match preset {
            Preset::All => Icon::Disc,
            Preset::OneMiss | Preset::Combo => Icon::Target,
            Preset::AlmostSs => Icon::Star,
            Preset::Fc => Icon::Trophy,
            Preset::Ss => Icon::Check,
        };
        if navigation(
            ui,
            preset.name(),
            icon,
            *page == Page::Explore && f.preset == preset,
            row - 3.,
            None,
        ) {
            *page = Page::Explore;
            f.preset = preset;
        }
    }

    let show_audio = !compact && !playing;
    // Keep the version and theme switch visible below the Settings row.
    let reserve = row + if show_audio { 184. } else { 98. };
    ui.add_space((ui.clip_rect().bottom() - ui.cursor().top() - reserve).max(9.));
    if show_audio {
        Frame::NONE
            .fill(palette(ui).card)
            .stroke(Stroke::new(1., palette(ui).line))
            .corner_radius(8)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.colored_label(palette(ui).rose, "♪");
                    ui.strong("Your soundtrack");
                });
                ui.label(
                    RichText::new("Play a song from score details")
                        .size(11.)
                        .color(palette(ui).sub),
                );
            });
        ui.add_space(10.);
    }
    if let Some(data) = catalog {
        let warnings = data.warnings.len();
        let (color, message) = if warnings > 0 {
            (palette(ui).gold, format!("●   {warnings} import notices"))
        } else {
            (palette(ui).mint, "●   Local library ready".to_owned())
        };
        if ui
            .add(egui::Button::new(RichText::new(message).size(11.).color(color)).frame(false))
            .on_hover_text("Open library information")
            .clicked()
        {
            *page = Page::Settings;
        }
    }
    ui.separator();
    if navigation(
        ui,
        "Library & settings",
        Icon::Gear,
        *page == Page::Settings,
        row,
        None,
    ) {
        *page = Page::Settings;
    }
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(concat!("EGUI  PREVIEW     ", env!("CARGO_PKG_VERSION")))
                .size(10.)
                .color(palette(ui).sub),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let dark = *theme == 1;
            let label = if dark { "Light" } else { "Dark" };
            if ui
                .small_button(label)
                .on_hover_text(format!("Switch to Explorer {label}"))
                .clicked()
            {
                *theme = if dark { 2 } else { 1 };
            }
        });
    });
}

fn sources(ui: &mut Ui, f: &mut Filter) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Score sources").color(palette(ui).sub));
        ui.checkbox(&mut f.stable, "stable");
        ui.checkbox(&mut f.lazer, "lazer");
    });
}

fn filters(ui: &mut Ui, f: &mut Filter) {
    Frame::NONE
        .fill(palette(ui).card)
        .stroke(Stroke::new(1., palette(ui).line))
        .inner_margin(12)
        .corner_radius(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.columns(3, |cols| {
                range(&mut cols[0], "Stars", &mut f.stars);
                range(&mut cols[1], "PP", &mut f.pp);
                range(&mut cols[2], "Accuracy (%)", &mut f.accuracy);
            });
            sources(ui, f);
            advanced(ui, &mut f.extra);
        });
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
                        .hint_text(if cfg!(target_os = "macos") {
                            "Search songs, artists, difficulties, mappers…    Cmd+F"
                        } else {
                            "Search songs, artists, difficulties, mappers…    Ctrl+F"
                        })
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

fn sort_controls(ui: &mut Ui, f: &mut Filter) {
    ui.separator();
    if ui
        .button(if f.ascending { "↑" } else { "↓" })
        .on_hover_text(if f.ascending {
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
        .width(99.)
        .show_ui(ui, |ui| {
            for key in Sort::ALL {
                ui.selectable_value(&mut f.sort, key, key.name());
            }
        })
        .response
        .on_hover_text("Sort scores by");
    ui.colored_label(palette(ui).sub, "Sort by");
}

fn filter_chips(ui: &mut Ui, f: &mut Filter) {
    let x = &mut f.extra;
    ui.horizontal_wrapped(|ui| {
        let close = |ui: &mut Ui, label: &str| {
            ui.add(
                Button::new(format!("{label}   ×"))
                    .truncate()
                    .min_size(vec2(0., 26.)),
            )
            .on_hover_text(format!("Remove {label}"))
            .clicked()
        };
        if f.preset != Preset::All && close(ui, f.preset.name()) {
            f.preset = Preset::All;
        }
        if !f.stable && close(ui, "No stable") {
            f.stable = true;
        }
        if !f.lazer && close(ui, "No lazer") {
            f.lazer = true;
        }
        for (value, name) in [
            (&mut f.stars.min, "Min stars"),
            (&mut f.stars.max, "Max stars"),
            (&mut f.pp.min, "Min PP"),
            (&mut f.pp.max, "Max PP"),
            (&mut f.accuracy.min, "Min accuracy"),
            (&mut f.accuracy.max, "Max accuracy"),
            (&mut x.from, "From"),
            (&mut x.to, "Through"),
            (&mut x.misses, "Max misses"),
            (&mut x.imperfect, "Max non-300s"),
            (&mut x.exclude, "Without"),
        ] {
            if !value.trim().is_empty() && close(ui, &format!("{name} {value}")) {
                value.clear();
            }
        }
        if !x.mods.is_empty() && close(ui, &format!("{:?} {}", x.policy, x.mods)) {
            x.mods.clear();
        }
        if x.best && close(ui, "Best per map") {
            x.best = false;
        }
        if x.cleared != Cleared::Show
            && close(
                ui,
                if x.cleared == Cleared::Same {
                    "Hide later FCs · same mods"
                } else {
                    "Hide later FCs · any mods"
                },
            )
        {
            x.cleared = Cleared::Show;
        }
    });
}

fn toolbar(ui: &mut Ui, results: &Results, f: &mut Filter, pending: bool) {
    if f.preset != Preset::All || f.has_criteria() {
        filter_chips(ui, f);
    }
    let note = match f.preset {
        Preset::AlmostSs => {
            let max = f.extra.imperfect.trim().parse::<u64>().unwrap_or(1);
            let range = if max == 1 { "one non-perfect judgment".to_owned() } else { format!("1–{max} non-perfect judgments") };
            Some(format!("SS chokes have {range} and fall short of SS. Change Max non-300s in Filters to include more."))
        },
        Preset::Combo => Some("Combo chokes have no misses and a combo below the map’s maximum. A slider break can cause this in standard.".to_owned()),
        _=> None
    };
    if let Some(message) = note {
        Frame::NONE
            .fill(palette(ui).sidebar)
            .stroke(Stroke::new(1., palette(ui).line))
            .inner_margin(12)
            .corner_radius(7)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.colored_label(palette(ui).rose, "●");
                    ui.label(RichText::new(message).size(12.).color(palette(ui).sub));
                });
            });
    }
    ui.horizontal(|ui| {
        ui.strong(count(results.rows.len()));
        let description = if f.preset == Preset::All {
            "plays".to_owned()
        } else {
            f.preset.name().to_lowercase()
        };
        ui.colored_label(palette(ui).sub, description);
        if pending {
            ui.spinner();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "{} with calculated stars",
                    count(results.data.rated)
                ))
                .size(11.)
                .color(palette(ui).sub),
            )
            .on_hover_text(&results.data.engine);
            if let Some((first, last)) = results.years {
                ui.label(
                    RichText::new(format!("{first} — {last}     /"))
                        .size(11.)
                        .color(palette(ui).sub),
                );
            }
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
            if !self.custom && !self.path.exists() {
                insights::intro(
                    ui,
                    "WELCOME TO YOUR SCORE ARCHIVE",
                    "Explore your osu! history",
                    "Connect a stable or lazer folder to browse scores, track progress and plan retries.",
                );
                if ui.button("Set up library").clicked() {
                    self.analysis.page = Page::Settings;
                }
                return;
            }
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
        if self.analysis.page == Page::Progression && self.analysis.drill.is_none() {
            insights::intro(
                ui,
                "THE LONG GAME",
                "Your progression",
                "See how your retained score history changes over time.",
            );
            ui.add_enabled_ui(!self.analysis.full, |ui| sources(ui, &mut self.filter));
            ui.checkbox(&mut self.analysis.full, "Full history")
                .on_hover_text("Ignore Explore filters for this player and mode");
        }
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
            ui.horizontal_wrapped(|ui| {
                let title = if !self.filter.has_criteria() {
                    "Filters"
                } else {
                    "Filters •"
                };
                ui.toggle_value(&mut self.desk.advanced, title);
                if ui
                    .button("Reset filters")
                    .on_hover_text("Keep the player, mode and sort order")
                    .clicked()
                {
                    self.filter = Filter {
                        account: self.filter.account,
                        mode: self.filter.mode,
                        sort: self.filter.sort,
                        ascending: self.filter.ascending,
                        ..Default::default()
                    };
                }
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
                    sort_controls(ui, &mut self.filter);
                });
            });
            if self.desk.advanced {
                ScrollArea::vertical()
                    .id_salt("filters")
                    .max_height(250.)
                    .show(ui, |ui| filters(ui, &mut self.filter));
            }
            toolbar(ui, r, &mut self.filter, self.pending);
        }
        if let Some(error) = &r.error {
            ui.colored_label(palette(ui).gold, error);
        } else if r.data.plays.is_empty() {
            ui.label("This library is empty. Add a folder and rescan in Library & settings.");
        } else if r.rows.is_empty() {
            ui.label("No matching scores. Try a different search or reset the filters.");
        } else if self.prefs.cards {
            if let Some(progress) = self.media.online_progress() {
                ui.colored_label(palette(ui).sub, progress);
            }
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
            .exact_size(238.)
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(palette(ui).sidebar)
                    .inner_margin(Margin::symmetric(18, 12)),
            )
            .show(ui, |ui| {
                ScrollArea::vertical().id_salt("nav").show(ui, |ui| {
                    sidebar(
                        ui,
                        &mut self.filter,
                        &mut self.analysis.page,
                        self.results.as_ref().map(|r| r.data.as_ref()),
                        self.media.playing(),
                        &mut self.prefs.theme,
                    );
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
            .frame(Frame::NONE.fill(palette(ui).bg).inner_margin(Margin::symmetric(if ui.available_width()>1250. { 36 } else { 20 },16)))
            .show(ui, |ui| {
                if self.analysis.page == Page::Settings {
                    ScrollArea::vertical().id_salt("settings").show(ui, |ui| {
                        insights::intro(ui,"YOUR COLLECTION","Library & settings","Manage your local scores, display preferences and replay actions.");
                        Frame::NONE.fill(palette(ui).card).stroke(Stroke::new(1.,palette(ui).line)).inner_margin(14).corner_radius(8).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.strong(concat!("egui-v",env!("CARGO_PKG_VERSION")));
                                ui.hyperlink_to("Check for egui updates ↗", "https://github.com/acrawford0000/osu-score-explorer/releases?q=egui");
                            });
                            ui.label(RichText::new("Download new egui previews manually. The desktop updater follows the Tauri release channel.").color(palette(ui).sub));
                            themes::choose(ui, &mut self.prefs.theme);
                        });
                        if let Some(r) = &self.results {
                            if !r.data.warnings.is_empty() {
                                ui.heading("Import notices");
                                for message in &r.data.warnings {
                                    ui.colored_label(palette(ui).gold,message);
                                }
                            }
                            ui.label(RichText::new(format!("{} scores   ·   {} players   ·   {} with calculated stars   ·   {}",count(r.data.plays.len()), count(r.data.players.len()), count(r.data.rated),r.data.engine)).color(palette(ui).sub));
                        }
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
