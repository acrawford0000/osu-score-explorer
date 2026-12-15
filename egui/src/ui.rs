use crate::{
    catalog::{Catalog, MODES},
    query::{Filter, Preset, Range, Sort},
    session::{Explorer, Results},
};
use eframe::egui::{
    self, Align, Align2, Button, Color32, ComboBox, FontId, Frame, Key, Label, Layout, Margin,
    Panel, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, pos2, vec2,
};

mod table;

const BG: Color32 = Color32::from_rgb(27, 34, 48);
const SIDEBAR: Color32 = Color32::from_rgb(33, 43, 60);
const CARD: Color32 = Color32::from_rgb(40, 53, 73);
const LINE: Color32 = Color32::from_rgb(57, 74, 98);
const TEXT: Color32 = Color32::from_rgb(239, 245, 255);
const SUB: Color32 = Color32::from_rgb(167, 188, 216);
const ROSE: Color32 = Color32::from_rgb(255, 116, 147);
const MINT: Color32 = Color32::from_rgb(118, 225, 196);
const GOLD: Color32 = Color32::from_rgb(255, 211, 134);

pub fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(9.0, 7.0);
        s.spacing.button_padding = vec2(10.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.visuals.panel_fill = BG;
        s.visuals.window_fill = SIDEBAR;
        s.visuals.extreme_bg_color = BG;
        s.visuals.override_text_color = Some(TEXT);
        s.visuals.selection.bg_fill = Color32::from_rgb(98, 56, 82);
        s.visuals.selection.stroke = Stroke::new(1.0, ROSE);
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        s.visuals.widgets.inactive.weak_bg_fill = CARD;
        s.visuals.widgets.inactive.bg_fill = CARD;
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, LINE);
        s.visuals.widgets.hovered.weak_bg_fill = LINE;
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, SUB);
        s.visuals.widgets.active.bg_stroke = Stroke::new(1.0, ROSE);
        s.visuals.hyperlink_color = MINT;
        s.visuals.warn_fg_color = GOLD;
    });
}

fn caption(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).color(SUB).size(11.0).strong());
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
    p.circle_stroke(center, 15.0, Stroke::new(2.0, ROSE));
    p.circle_stroke(center, 8.0, Stroke::new(1.5, ROSE));
    p.circle_filled(center, 3.0, ROSE);
    p.text(
        r.left_center() + vec2(44.0, -8.0),
        Align2::LEFT_CENTER,
        "Score Explorer",
        FontId::proportional(19.0),
        TEXT,
    );
    p.text(
        r.left_center() + vec2(45.0, 11.0),
        Align2::LEFT_CENTER,
        "NATIVE  PREVIEW",
        FontId::proportional(10.0),
        ROSE,
    );
}

fn range(ui: &mut Ui, title: &str, bounds: &mut Range) {
    ui.push_id(title, |ui| {
        ui.label(RichText::new(title).size(12.0).color(SUB));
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

fn sidebar(ui: &mut Ui, f: &mut Filter) {
    brand(ui);
    ui.add_space(10.0);
    caption(ui, "LIBRARY");
    ui.spacing_mut().item_spacing.y = 4.0;
    for preset in Preset::ALL {
        let on = f.preset == preset;
        let label = RichText::new(preset.name())
            .size(14.0)
            .color(if on { ROSE } else { TEXT });
        let button = Button::selectable(on, label)
            .frame_when_inactive(on)
            .corner_radius(6)
            .min_size(vec2(ui.available_width(), 31.0));
        if ui.add(button).clicked() {
            f.preset = preset;
        }
    }
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(8.0);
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
    ui.add_space(11.0);
    if ui
        .add_sized([ui.available_width(), 32.0], Button::new("Reset filters"))
        .clicked()
    {
        *f = Filter::default();
    }
}

fn choices(ui: &mut Ui, data: &Catalog, f: &mut Filter, player_search: &mut String) {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 322.0).max(150.0);
        let search = ui
            .add(
                TextEdit::singleline(&mut f.search)
                    .hint_text("Search songs, artists, mappers…    Ctrl+F")
                    .desired_width(width - 22.0)
                    .margin(Margin::symmetric(11, 8)),
            )
            .on_hover_text("Search scores");
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
            search.request_focus();
        }
        let name = f
            .account
            .map(|i| data.players[i].name.as_str())
            .unwrap_or("All players");
        let picker = ComboBox::from_id_salt("player")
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
                ui.selectable_value(&mut f.account, None, "All players");
                let term = player_search.trim().to_lowercase();
                for &i in &data.player_order {
                    let p = &data.players[i];
                    if p.search.contains(&term) || p.key.contains(&term) {
                        ui.selectable_value(&mut f.account, Some(i), &p.name)
                            .on_hover_text(&p.key);
                    }
                }
            });
        if picker.inner.is_none() {
            player_search.clear();
        }
        picker.response.on_hover_text("Player");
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
                .color(ROSE),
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
            ui.colored_label(SUB, "Sort by");
        });
    });
}

impl Explorer {
    pub fn show(&mut self, ui: &mut Ui) {
        self.poll();
        let before = self.filter.clone();
        Panel::left("navigation")
            .exact_size(232.0)
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(SIDEBAR)
                    .inner_margin(Margin::symmetric(19, 16)),
            )
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("nav")
                    .show(ui, |ui| sidebar(ui, &mut self.filter));
            });
        let mut reload = false;
        Panel::bottom("library_status")
            .resizable(false)
            .frame(
                Frame::NONE
                    .fill(SIDEBAR)
                    .inner_margin(Margin::symmetric(20, 7)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("READ ONLY").color(MINT).size(11.0).strong())
                        .on_hover_text(self.path.display().to_string());
                    if let Some(r) = &self.results {
                        let date = r
                            .data
                            .imported
                            .as_deref()
                            .and_then(|d| d.get(..10))
                            .unwrap_or("unknown");
                        ui.colored_label(
                            SUB,
                            format!(
                                "{} saved scores   ·   Last import {date}",
                                count(r.data.plays.len())
                            ),
                        )
                        .on_hover_text(&r.data.engine);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        reload = ui
                            .add_enabled(!self.pending, Button::new("Reload library"))
                            .on_hover_text(
                                "Read the latest saved scores without scanning the game folders",
                            )
                            .clicked();
                        ui.checkbox(&mut self.romanized, "Romanized titles");
                    });
                });
            });
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG).inner_margin(20))
            .show(ui, |ui| {
                if let Some(message) = &self.failure {
                    ui.heading("Could not open the library");
                    ui.label(message);
                    ui.colored_label(SUB, self.path.display().to_string());
                    return;
                }
                let Some(results) = &self.results else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Reading your saved scores…");
                    });
                    return;
                };
                choices(ui, &results.data, &mut self.filter, &mut self.player_search);
                ui.add_space(8.0);
                toolbar(ui, results, &mut self.filter, self.pending);
                ui.add_space(5.0);
                if let Some(error) = &results.error {
                    ui.colored_label(GOLD, error);
                } else if results.data.plays.is_empty() {
                    ui.label(
                        "This library is empty. Import scores in Score Explorer, then reload here.",
                    );
                } else if results.rows.is_empty() {
                    ui.label("No matching scores. Try a different search or reset the filters.");
                } else {
                    table::show(
                        ui,
                        results,
                        self.romanized,
                        &mut self.selection,
                        &mut self.scroll_to,
                    );
                }
            });
        if reload {
            self.reload(ui.ctx());
        } else if before != self.filter {
            self.submit();
            ui.ctx().request_repaint();
        }
    }
}
