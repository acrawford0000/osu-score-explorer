use super::*;
use crate::analysis::{Analysis, Attempts, Comparison, Point};

fn metric(v: Option<f64>) -> String {
    v.map_or_else(|| "—".into(), |v| format!("{v:.2}"))
}

pub(super) fn intro(ui: &mut Ui, eyebrow: &str, title: &str, text: &str) {
    ui.label(
        RichText::new(eyebrow)
            .size(10.)
            .color(palette(ui).rose)
            .strong(),
    );
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.;
        ui.label(RichText::new(title).size(32.).strong());
        ui.label(RichText::new(".").size(32.).color(palette(ui).rose));
    });
    ui.label(RichText::new(text).size(12.).color(palette(ui).sub));
    ui.add_space(7.);
}

fn graph(ui: &mut Ui, points: &[Point], metric: Sort) -> Option<String> {
    let mut drill = None;
    let height = (ui.ctx().content_rect().height() - 555.).clamp(220., 470.);
    let (outer, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    let plot = Rect::from_min_max(outer.min + vec2(57., 18.), outer.max - vec2(36., 34.));
    let p = ui.painter();
    let max = points
        .iter()
        .filter_map(|pt| pt.mean)
        .fold(0., f64::max)
        .max(0.01)
        * 1.15;
    for i in 0..=4 {
        let y = plot.bottom() - i as f32 * plot.height() / 4.;
        p.extend(egui::Shape::dashed_line(
            &[pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.2, palette(ui).line),
            5.,
            7.,
        ));
        p.text(
            pos2(plot.left() - 8., y),
            Align2::RIGHT_CENTER,
            format!("{:.1}", max * f64::from(i) / 4.),
            FontId::proportional(14.),
            palette(ui).sub,
        );
    }
    let step = plot.width() / points.len().saturating_sub(1).max(1) as f32;
    let mut last = None;
    let interval = (68. / step).ceil().max(1.) as usize;
    let mut hover = None;
    let pointer = response.hover_pos();
    for (idx, point) in points.iter().enumerate() {
        let x = if points.len() == 1 {
            plot.center().x
        } else {
            plot.left() + idx as f32 * step
        };
        if idx % interval == 0 {
            p.text(
                pos2(x, plot.bottom() + 16.),
                Align2::CENTER_CENTER,
                &point.label,
                FontId::proportional(14.),
                palette(ui).sub,
            );
        }
        let Some(value) = point.mean else {
            last = None;
            continue;
        };
        let pt = pos2(x, plot.bottom() - plot.height() * (value / max) as f32);
        if let Some(prev) = last {
            p.line_segment([prev, pt], Stroke::new(4., palette(ui).rose));
        }
        p.circle_filled(pt, (step * 0.3).clamp(2., 6.), palette(ui).rose);
        last = Some(pt);
        let hit = Rect::from_center_size(
            pos2(x, plot.center().y),
            vec2(step.clamp(1., 128.), plot.height() + 12.),
        );
        if pointer.is_some_and(|v| hit.contains(v)) {
            p.circle_filled(pt, 6., palette(ui).text);
            hover = Some((point, value));
        }
    }
    if let Some((point, value)) = hover {
        let unit = match metric {
            Sort::Stars => " ★",
            Sort::Accuracy => "%",
            _ => " pp",
        };
        if response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_ui(|ui| {
                ui.label(&point.label);
                ui.label(
                    RichText::new(format!("{value:.4}{unit}"))
                        .size(18.)
                        .color(palette(ui).rose),
                );
                ui.label(format!(
                    "{} included · {} unavailable",
                    count(point.count),
                    count(point.missing)
                ));
            })
            .clicked()
        {
            drill = Some(point.label.clone());
        }
    }
    drill
}

pub fn progression(ui: &mut Ui, a: &mut Analysis, results: &Results, ready: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(palette(ui).sub, "Metric");
        for key in [Sort::Stars, Sort::Pp, Sort::Accuracy] {
            ui.selectable_value(&mut a.metric, key, key.name());
        }
        ui.separator();
        ui.colored_label(palette(ui).sub, "Group by");
        ui.selectable_value(&mut a.monthly, false, "Year");
        ui.selectable_value(&mut a.monthly, true, "Month");
        ui.separator();
        ui.checkbox(&mut a.unique, "Best per map + mods");
    });
    if !ready {
        ui.spinner();
        return;
    }
    let points = &results.report.points;
    if points.is_empty() {
        ui.label("No matches in this history. Try Full history or change the player or mode.");
        return;
    }
    let total: usize = points.iter().map(|p| p.count + p.missing).sum();
    Frame::NONE.fill(palette(ui).card).stroke(Stroke::new(1.,palette(ui).line)).corner_radius(10).inner_margin(19).show(ui,|ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui|{
            let name = match a.metric { Sort::Stars => "Average star rating", Sort::Pp => "Average PP", _ => "Average accuracy" };
            ui.label(RichText::new(name).size(17.).strong());
            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                ui.label(RichText::new(&results.data.engine).size(11.).color(palette(ui).rose));
            });
        });
        let scope = if a.full { "Full history" } else { "Explore filters" };
        ui.label(RichText::new(format!("{scope}   ·   {} retained plays   ·   UTC   ·   Select a period to see its scores",count(total))).size(12.).color(palette(ui).sub));
        if let Some(period) = graph(ui, points, a.metric) {
            a.drill = Some(period);
        }
    });
    ui.horizontal(|ui| {
        if ui.button("Copy progression").clicked() {
            let text = points
                .iter()
                .map(|p| {
                    format!(
                        "{}\t{}\t{}\t{}",
                        p.label,
                        metric(p.mean),
                        p.count,
                        p.missing
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            ui.ctx().copy_text(format!(
                "Period\tAverage {}\tIncluded\tUnavailable\n{text}",
                a.metric.name()
            ));
        }
        ui.colored_label(
            palette(ui).sub,
            "Averages use retained scores only. Gaps mark periods without usable values.",
        );
    });
    ScrollArea::vertical().id_salt("period-table").show_rows(
        ui,
        30.,
        points.len(),
        |ui, visible| {
            for i in visible {
                let p = &points[i];
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(p.count > 0, Button::new(&p.label).min_size(vec2(98., 26.)))
                        .clicked()
                    {
                        a.drill = Some(p.label.clone());
                    }
                    ui.add_sized(
                        [120., 26.],
                        Label::new(RichText::new(metric(p.mean)).color(palette(ui).rose)),
                    );
                    ui.label(format!(
                        "{} included   ·   {} unavailable",
                        count(p.count),
                        count(p.missing)
                    ));
                });
            }
        },
    );
}

pub fn compare(
    ui: &mut Ui,
    data: &Catalog,
    report: &Comparison,
    mode: &mut Analysis,
    roman: bool,
    left: Option<usize>,
    busy: bool,
) -> Option<usize> {
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        ui.heading("Compare players");
        ui.checkbox(&mut mode.unmatched, "Include unmatched");
        if busy {
            ui.spinner();
        }
    });
    if left.is_none() || mode.opponent.is_none() || left == mode.opponent {
        ui.label("Choose two different players above to compare their full histories.");
        return None;
    }
    ui.colored_label(palette(ui).sub,format!("{} shared   ·   {} only on left   ·   {} only on right   ·   Exact revision, rules and mod settings",count(report.shared),count(report.only[0]),count(report.only[1])));
    if busy {
        return None;
    }
    if report.pairs.is_empty() {
        ui.label("No compatible scores. Try Include unmatched or clear the search.");
    }
    ScrollArea::vertical()
        .id_salt("pairs")
        .show_rows(ui, 65., report.pairs.len(), |ui, range| {
            for i in range {
                let pair = report.pairs[i];
                let Some(&index) = pair.iter().flatten().next() else {
                    continue;
                };
                let p = &data.plays[index];
                let song = &data.songs[p.song];
                let (artist, title) = song.names(roman);
                ui.horizontal(|ui| {
                    let w = (ui.available_width() * 0.39).min(475.);
                    let side = (ui.available_width() - w - 20.) * 0.5;
                    ui.allocate_ui_with_layout(vec2(w, 64.), Layout::top_down(Align::Min), |ui| {
                        ui.add(Label::new(format!("{artist} – {title}")).truncate());
                        ui.add(
                            Label::new(
                                RichText::new(format!(
                                    "{}  ·  {}  ·  {}",
                                    song.difficulty,
                                    p.mods,
                                    if data.rules[p.rules].gameplay_lazer {
                                        "lazer"
                                    } else {
                                        "stable"
                                    }
                                ))
                                .color(palette(ui).sub),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&*data.rules[p.rules].canonical);
                    });
                    for id in pair {
                        if let Some(id) = id {
                            let p = &data.plays[id];
                            let label = format!(
                                "{}   ·   {} pp\n{}%   ·   {}×",
                                data.players[p.account].name,
                                metric(p.pp),
                                metric(p.accuracy),
                                p.combo
                            );
                            if ui
                                .add_sized([side, 54.], Button::new(label).truncate())
                                .clicked()
                            {
                                chosen = Some(id);
                            }
                        } else {
                            ui.add_sized([side, 54.], Label::new("No matching play"));
                        }
                    }
                });
            }
        });
    chosen
}

fn diff(now: Option<f64>, was: Option<f64>) -> String {
    now.zip(was)
        .map_or_else(|| "—".into(), |(x, y)| format!("{:+.2}", x - y))
}

pub fn attempts(ui: &mut Ui, desk: &mut Desk, data: &Catalog, index: usize) {
    let focus = &data.plays[index];
    ui.horizontal_wrapped(|ui| {
        ui.heading("Attempt history");
        if ui
            .checkbox(&mut desk.any_mods, "Any mods and gameplay settings")
            .changed()
        {
            desk.attempts = None;
            desk.reference = None;
        }
    });
    let attempts = desk
        .attempts
        .get_or_insert_with(|| Attempts::find(data, index, desk.any_mods));
    let rules = &data.rules[focus.rules];
    ui.colored_label(
        palette(ui).sub,
        format!(
            "{} plays   ·   {} gameplay   ·   {}",
            count(attempts.rows.len()),
            if rules.gameplay_lazer {
                "lazer"
            } else {
                "stable"
            },
            focus.mods
        ),
    )
    .on_hover_text(&*rules.canonical);
    if attempts.rows.len() < 2 {
        ui.label("No other attempts match this player and map revision.");
        return;
    }
    let reference = desk
        .reference
        .or(attempts.previous)
        .or(attempts.pp)
        .or(attempts.accuracy);
    ui.horizontal_wrapped(|ui| {
        for (name, choice) in [
            ("Previous", attempts.previous),
            ("Best PP", attempts.pp),
            ("Best accuracy", attempts.accuracy),
        ] {
            if ui
                .add_enabled(
                    choice.is_some(),
                    Button::selectable(choice == reference && choice.is_some(), name),
                )
                .clicked()
            {
                desk.reference = choice;
            }
        }
    });
    if let Some(i) = reference {
        let other = &data.plays[i];
        ui.colored_label(palette(ui).mint,format!("Selected play vs {}   ·   {} pp   ·   {} accuracy pts   ·   {:+} combo   ·   {:+} misses",other.date.get(..10).unwrap_or(&other.date),diff(focus.pp,other.pp),diff(focus.accuracy,other.accuracy),i64::from(focus.combo)-i64::from(other.combo),i64::from(focus.misses)-i64::from(other.misses)));
    }
    ScrollArea::vertical()
        .id_salt("attempts")
        .max_height(185.)
        .show_rows(ui, 30., attempts.rows.len(), |ui, rows| {
            for pos in rows {
                let i = attempts.rows[pos];
                let p = &data.plays[i];
                let stamp = p.date.get(..19).unwrap_or(&p.date).replace('T', " ");
                let line = format!(
                    "{stamp}   ·   {}   ·   {} pp   ·   {}%   ·   {}×   ·   {} misses{}",
                    p.mods,
                    metric(p.pp),
                    metric(p.accuracy),
                    p.combo,
                    p.misses,
                    if i == index { "   (selected)" } else { "" }
                );
                if ui
                    .add_enabled(
                        i != index,
                        Button::selectable(Some(i) == reference, line).truncate(),
                    )
                    .on_hover_text(&*data.rules[p.rules].canonical)
                    .clicked()
                {
                    desk.reference = Some(i);
                }
            }
        });
}
