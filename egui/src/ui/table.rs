use super::*;
use crate::catalog::Play;

const ROW: f32 = 58.0;
const HEADER: [&str; 6] = ["Mods", "Stars", "Accuracy", "Combo", "PP", "PP if FC"];

fn misses(count: u32) -> String {
    if count == 1 {
        "1 miss".into()
    } else {
        format!("{count} misses")
    }
}

fn amount(value: Option<f64>, suffix: &str) -> String {
    value
        .map(|v| format!("{v:.2}{suffix}"))
        .unwrap_or_else(|| "—".into())
}
fn pp(value: Option<f64>) -> String {
    value
        .map(|v| format!("{v:.1}"))
        .unwrap_or_else(|| "—".into())
}

fn clipped(painter: &egui::Painter, area: Rect, text: &str, size: f32, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        FontId::proportional(size),
        color,
    );
    job.wrap.max_rows = 1;
    job.wrap.max_width = area.width().max(1.0);
    let galley = painter.layout_job(job);
    painter.galley(
        area.left_center() - vec2(0.0, galley.size().y / 2.0),
        galley,
        color,
    );
}

fn positions(rect: Rect) -> [f32; 6] {
    let spread = (rect.width() * 0.105).clamp(69.0, 108.0);
    std::array::from_fn(|i| rect.right() - 18.0 - (5 - i) as f32 * spread)
}

fn heading(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 12.0, 27.0), Sense::hover());
    let y = rect.center().y;
    let p = ui.painter();
    p.text(
        pos2(rect.left() + 12.0, y),
        Align2::LEFT_CENTER,
        "BEATMAP  /  PLAYER",
        FontId::proportional(11.0),
        SUB,
    );
    for (x, name) in positions(rect).into_iter().zip(HEADER) {
        p.text(
            pos2(x, y),
            Align2::RIGHT_CENTER,
            name.to_uppercase(),
            FontId::proportional(11.0),
            SUB,
        );
    }
}

fn row(ui: &mut Ui, data: &Catalog, play: &Play, romanized: bool, selected: bool) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width() - 12.0, ROW), Sense::click());
    let song = &data.songs[play.song];
    let (artist, title) = song.names(romanized);
    let name = format!("{artist}  –  {title}");
    let accuracy = amount(play.accuracy, "%");
    let combo = format!("{}×", play.combo);
    let stars = amount(play.stars, "");
    let actual = pp(play.pp);
    let potential = pp(play.fc_pp);
    let date = play.date.get(..10).unwrap_or(&play.date);
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            true,
            selected,
            format!(
                "{name} [{}], {}, {date}, {}, {accuracy}, {actual} pp",
                song.difficulty, play.player, play.mods
            ),
        )
    });
    let p = ui.painter();
    let fill = if selected {
        Color32::from_rgb(65, 54, 80)
    } else if response.hovered() || response.has_focus() {
        LINE
    } else {
        CARD
    };
    p.rect_filled(rect, 7, fill);
    if selected {
        p.rect_filled(
            Rect::from_min_size(rect.min + vec2(0.0, 6.0), vec2(3.0, ROW - 12.0)),
            3,
            ROSE,
        );
    }
    let (mark, color) = if play.ss {
        ("SS".into(), GOLD)
    } else if play.fc {
        ("FC".into(), MINT)
    } else if play.misses > 0 {
        (format!("{}×", play.misses), ROSE)
    } else {
        ("—".into(), SUB)
    };
    let y = rect.center().y;
    let mark_rect = Rect::from_center_size(pos2(rect.left() + 28.0, y), vec2(38.0, 26.0));
    p.rect_filled(mark_rect, 5, color.gamma_multiply(0.12));
    p.with_clip_rect(mark_rect.intersect(ui.clip_rect())).text(
        mark_rect.center(),
        Align2::CENTER_CENTER,
        mark,
        FontId::proportional(13.0),
        color,
    );
    let xs = positions(rect);
    let left = rect.left() + 57.0;
    let mods_width = if play.mods.len() <= 6 { 63.0 } else { 96.0 };
    let right = xs[0] - mods_width - 8.0;
    clipped(
        p,
        Rect::from_min_max(pos2(left, y - 21.0), pos2(right, y + 2.0)),
        &name,
        15.0,
        TEXT,
    );
    let caption = format!("{}   ·   {}   ·   {date}", song.difficulty, play.player);
    clipped(
        p,
        Rect::from_min_max(pos2(left, y + 1.0), pos2(right, y + 21.0)),
        &caption,
        12.0,
        SUB,
    );
    let values = [
        (&*play.mods, SUB),
        (&stars, GOLD),
        (&accuracy, TEXT),
        (&combo, TEXT),
        (&actual, MINT),
        (&potential, ROSE),
    ];
    for (column, (x, (value, color))) in xs.into_iter().zip(values).enumerate() {
        let width = if column == 0 {
            mods_width
        } else {
            xs[1] - xs[0] - 6.0
        };
        let mut job = egui::text::LayoutJob::simple_singleline(
            value.to_owned(),
            FontId::proportional(14.0),
            color,
        );
        job.wrap.max_width = width;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = p.layout_job(job);
        p.galley(
            pos2(x - galley.size().x, y - galley.size().y / 2.0),
            galley,
            color,
        );
    }
    response
        .on_hover_text(format!(
            "{name} [{}]\nMapped by {}  ·  {}  ·  {}  ·  {}",
            song.difficulty,
            song.mapper,
            play.source(),
            play.mods,
            misses(play.misses)
        ))
        .clicked()
}

fn details(ui: &mut Ui, data: &Catalog, p: &Play, romanized: bool) -> bool {
    let song = &data.songs[p.song];
    let (artist, title) = song.names(romanized);
    let mut close = false;
    Frame::NONE
        .fill(SIDEBAR)
        .corner_radius(8)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if ui
                    .button("Close")
                    .on_hover_text("Close details (Esc)")
                    .clicked()
                {
                    close = true;
                }
                let name = format!("{artist} – {title}  [{}]", song.difficulty);
                ui.add(Label::new(RichText::new(&name).strong().size(16.0)).truncate())
                    .on_hover_text(name);
            });
            let mode = MODES
                .get(usize::from(p.mode))
                .copied()
                .unwrap_or("Unknown mode");
            let date = p.date.get(..19).unwrap_or(&p.date).replace('T', " ");
            ui.add(
                Label::new(
                    RichText::new(format!(
                        "{}   ·   {}   ·   {}   ·   {} UTC   ·   Mapped by {}",
                        p.player,
                        mode,
                        p.source(),
                        date,
                        song.mapper
                    ))
                    .color(SUB),
                )
                .truncate(),
            );
            let [geki, great, katu, good, meh] = p.hits;
            let judgments = match p.mode {
                1 => format!("{great} great  /  {good} good"),
                2 => format!(
                    "{great} fruits  /  {good} droplets  /  {meh} tiny  /  {katu} tiny misses"
                ),
                3 => format!(
                    "{geki} MAX  /  {great} × 300  /  {katu} × 200  /  {good} × 100  /  {meh} × 50"
                ),
                _ => format!("{great} × 300  /  {good} × 100  /  {meh} × 50"),
            };
            let max = p
                .max_combo
                .map(|v| v.to_string())
                .unwrap_or_else(|| "—".into());
            ui.add(
                Label::new(format!(
                    "{judgments}   ·   {}   ·   {} / {max} combo   ·   {} score",
                    misses(p.misses),
                    p.combo,
                    count(p.score as usize)
                ))
                .truncate(),
            );
            ui.horizontal(|ui| {
                ui.colored_label(MINT, format!("{} pp", pp(p.pp)));
                ui.colored_label(ROSE, format!("{} pp if FC", pp(p.fc_pp)));
                if let Some(gain) = p.gain() {
                    ui.colored_label(SUB, format!("({gain:+.1} pp)"));
                }
                ui.add(
                    Label::new(format!(
                        "{}   ·   {} stars   ·   {}   ·   {}",
                        p.mods,
                        amount(p.stars, ""),
                        amount(p.accuracy, "%"),
                        p.status
                    ))
                    .truncate(),
                );
            });
        });
    close
}

pub fn show(
    ui: &mut Ui,
    results: &Results,
    romanized: bool,
    selection: &mut Option<usize>,
    scroll_to: &mut Option<usize>,
) {
    let rows = &results.rows;
    let data = &results.data;
    if !ui.ctx().text_edit_focused() && !egui::Popup::is_any_open(ui.ctx()) {
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            *selection = None;
        }
        let down = ui.input(|i| i.key_pressed(Key::ArrowDown));
        let up = ui.input(|i| i.key_pressed(Key::ArrowUp));
        if down || up {
            let next = selection.map_or(0, |i| {
                if up {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(rows.len() - 1)
                }
            });
            *selection = Some(next);
            *scroll_to = Some(next);
        }
    }
    heading(ui);
    ui.spacing_mut().item_spacing.y = 5.0;
    let height = (ui.available_height() - if selection.is_some() { 150.0 } else { 0.0 }).max(80.0);
    let mut scroll = ScrollArea::vertical()
        .id_salt("scores")
        .auto_shrink([false, false])
        .max_height(height);
    if let Some(target) = scroll_to.take() {
        scroll =
            scroll.vertical_scroll_offset(((ROW + 5.0) * target as f32 - height * 0.45).max(0.0));
    }
    scroll.show_rows(ui, ROW, rows.len(), |ui, visible| {
        for i in visible {
            let selected = *selection == Some(i);
            if row(ui, data, &data.plays[rows[i]], romanized, selected) {
                *selection = if selected { None } else { Some(i) };
                if !selected {
                    *scroll_to = Some(i);
                }
                ui.ctx().request_repaint();
            }
        }
    });
    if let Some(&row) = selection.and_then(|i| rows.get(i))
        && details(ui, data, &data.plays[row], romanized)
    {
        *selection = None;
    }
}
