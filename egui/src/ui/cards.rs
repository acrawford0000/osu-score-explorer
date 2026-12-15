use super::*;
use egui::{ColorImage, TextureHandle, TextureOptions};
use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    path::{Path, PathBuf},
    sync::mpsc,
};

const CARD_HEIGHT: f32 = 316.;
const ART_HEIGHT: f32 = 156.;
const GAP: f32 = 16.;
type Loaded = (usize, Option<ColorImage>);

fn thumbnail(path: &Path, id: &str) -> Option<ColorImage> {
    let bytes = score_explorer::library::artwork_read_only(path, id).ok()??;
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(6000);
    limits.max_image_height = Some(6000);
    limits.max_alloc = Some(48 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().ok()?;
    let small = decoded.thumbnail(480, 270).into_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [small.width() as usize, small.height() as usize],
        small.as_raw(),
    ))
}

type Request = (PathBuf, Box<str>, usize, egui::Context);

struct Decoder {
    send: mpsc::SyncSender<Request>,
    images: mpsc::Receiver<Loaded>,
}

impl Decoder {
    fn start() -> Option<Self> {
        let (send, work) = mpsc::sync_channel::<Request>(1);
        let (done, images) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("artwork".into())
            .spawn(move || {
                while let Ok((path, id, index, ctx)) = work.recv() {
                    if done.send((index, thumbnail(&path, &id))).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .ok()?;
        Some(Self { send, images })
    }
}

#[derive(Default)]
pub struct Artwork {
    cache: HashMap<usize, Option<TextureHandle>>,
    decoder: Option<Decoder>,
    pub(super) loading: bool,
    pub(super) scroll_top: bool,
    discard: bool,
    selected: HashSet<usize>,
}

impl Artwork {
    // A view change evicts all textures but keeps the decoder's single in-flight
    // permit. A late reply from a previous library must never populate a new one.
    pub fn clear(&mut self, ctx: &egui::Context) {
        self.cache.clear();
        self.selected.clear();
        self.discard = self.loading;
        self.poll(ctx);
        if !self.loading {
            self.decoder = None;
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(decoder) = &self.decoder {
            match decoder.images.try_recv() {
                Ok((i, img)) => {
                    if !self.discard {
                        self.cache.insert(
                            i,
                            img.map(|im| {
                                ctx.load_texture(format!("map-{i}"), im, TextureOptions::LINEAR)
                            }),
                        );
                    }
                    self.loading = false;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.loading = false;
                    self.decoder = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    fn fetch(&mut self, ui: &Ui, path: &Path, data: &Catalog, i: usize) -> Option<&TextureHandle> {
        self.selected.insert(i);
        if let Some(entry) = self.cache.get(&i) {
            return entry.as_ref();
        }
        if !self.loading {
            if self.decoder.is_none() {
                self.decoder = Decoder::start();
            }
            if let Some(decoder) = &self.decoder {
                let request = (
                    path.to_owned(),
                    data.plays[i].id.clone(),
                    i,
                    ui.ctx().clone(),
                );
                self.loading = decoder.send.try_send(request).is_ok();
                self.discard = false;
            }
        }
        None
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        path: &Path,
        results: &Results,
        romanized: bool,
        share: &mut sharing::Sharing,
        media: &mut crate::media::Media,
    ) -> Option<usize> {
        self.poll(ui.ctx());
        self.selected.clear();
        share.visible.clear();
        let marked = &mut share.marked;
        let mut open = None;
        let usable = ui.available_width() - 12.;
        let columns = ((usable + GAP) / 331.).floor().clamp(1., 6.) as usize;
        let width = (usable - (columns - 1) as f32 * GAP) / columns as f32;
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        let data = &results.data;
        let mut scroll = ScrollArea::vertical().id_salt("cards");
        if std::mem::take(&mut self.scroll_top) {
            scroll = scroll.vertical_scroll_offset(0.);
        }
        scroll.show_rows(
            ui,
            CARD_HEIGHT,
            results.rows.len().div_ceil(columns),
            |ui, range| {
                for row in range {
                    ui.horizontal(|ui| {
                        for &i in results.rows.iter().skip(row * columns).take(columns) {
                            let p = &data.plays[i];
                            let s = &data.songs[p.song];
                            let (artist, title) = s.names(romanized);
                            let (rect, response) =
                                ui.allocate_exact_size(vec2(width, CARD_HEIGHT), Sense::click());
                            if ui.is_rect_visible(rect) {
                                share.visible.push(i);
                            }
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::Button,
                                    true,
                                    marked.contains(&i),
                                    format!(
                                        "{artist} – {title} [{}], {} · {} · {} · {}",
                                        s.difficulty, p.player, p.mods, hit_counts(p), estimate(p)
                                    ),
                                )
                            });
                            let texture = self.fetch(ui, path, data, i);
                            paint_card(ui, rect, p, s, romanized, texture, response.hovered() || response.has_focus());
                            let action = Rect::from_min_size(
                                rect.right_bottom() - vec2(114., 33.),
                                vec2(100., 24.),
                            );
                            if media.replay_button(ui, action, path, i, &p.id) {
                                open = Some(i);
                            }
                            if marked.contains(&i) {
                                ui.painter_at(rect).rect_stroke(
                                    rect,
                                    7,
                                    Stroke::new(2., palette(ui).rose),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            if response
                                .on_hover_text(format!(
                                    "{artist} – {title} [{}]\n{}   ·   {}\n{}+click to select for copying",
                                    s.difficulty, hit_counts(p), p.mods, if cfg!(target_os="macos") {"Cmd"} else {"Ctrl"}
                                ))
                                .clicked()
                            {
                                if ui.input(|v| v.modifiers.command) {
                                    super::toggle(marked, i);
                                    share.copied = 0;
                                } else {
                                    open = Some(i);
                                }
                            }
                        }
                    });
                }
            },
        );
        // One decoder in flight and only textures for the current viewport, plus overscan.
        self.cache.retain(|i, _| self.selected.contains(i));
        open
    }
}

fn hit_counts(p: &crate::catalog::Play) -> String {
    let [geki, great, katu, good, meh] = p.hits;
    let counts = match p.mode {
        1 => format!("{great} / {good}"),
        2 => format!("{great} / {good} / {meh} / {katu}"),
        3 => format!("{geki} / {great} / {katu} / {good} / {meh}"),
        _ => format!("{great} / {good} / {meh}"),
    };
    format!("{counts} · {}× miss", p.misses)
}

fn estimate(p: &crate::catalog::Play) -> String {
    match (p.fc, p.fc_pp, p.gain()) {
        (false, Some(pp), Some(gain)) => format!("{pp:.0} pp if FC ({gain:+.1})"),
        (false, Some(pp), None) => format!("{pp:.0} pp if FC"),
        _ => String::new(),
    }
}

fn paint_card(
    ui: &Ui,
    rect: Rect,
    play: &crate::catalog::Play,
    song: &crate::catalog::Song,
    romanized: bool,
    art: Option<&TextureHandle>,
    hovered: bool,
) {
    let p = ui.painter_at(rect);
    let c = palette(ui);
    let width = rect.width();
    let (artist, title) = song.names(romanized);
    p.rect_filled(rect, 9, c.card);
    let top = Rect::from_min_size(rect.min, vec2(width, ART_HEIGHT));
    let corners = egui::CornerRadius {
        nw: 9,
        ne: 9,
        ..Default::default()
    };
    if let Some(handle) = art {
        let ratio = handle.resolution_vec2().x / handle.resolution_vec2().y;
        let frame = top.width() / top.height();
        let uv = Rect::from_center_size(
            pos2(0.5, 0.5),
            vec2((frame / ratio).min(1.), (ratio / frame).min(1.)),
        );
        p.add(
            egui::epaint::RectShape::filled(top, corners, Color32::WHITE)
                .with_texture(handle.id(), uv),
        );
    } else {
        p.rect_filled(top, corners, c.sidebar.lerp_to_gamma(c.rose, 0.28));
    }
    // Keep the artwork bright above the title and darken the text area.
    let mut shade = egui::Mesh::default();
    let high = Color32::from_black_alpha(5);
    let artist_shade = Color32::from_black_alpha(144);
    let low = Color32::from_black_alpha(208);
    shade.colored_vertex(top.left_top() + vec2(0., 12.), high);
    shade.colored_vertex(top.right_top() + vec2(0., 12.), high);
    shade.colored_vertex(top.left_top() + vec2(0., 84.), artist_shade);
    shade.colored_vertex(top.right_top() + vec2(0., 84.), artist_shade);
    shade.colored_vertex(top.left_bottom(), low);
    shade.colored_vertex(top.right_bottom(), low);
    for start in [0, 2] {
        shade.add_triangle(start, start + 1, start + 2);
        shade.add_triangle(start + 2, start + 1, start + 3);
    }
    p.add(shade);

    let number = |v: Option<f64>| v.map_or_else(|| "—".into(), |n| format!("{n:.2}"));
    let at = |x, y| rect.min + vec2(x, y);
    let label = |x: f32, y: f32, w: f32, text: &str, size, color| {
        table::clipped(
            &p,
            Rect::from_min_size(at(x, y - 10.), vec2(w, 20.)),
            text,
            size,
            color,
        );
    };
    let badge = |x: f32, w: f32, text: &str, color| {
        p.rect_filled(
            Rect::from_min_size(at(x, 13.), vec2(w, 23.)),
            4,
            Color32::from_rgba_unmultiplied(14, 18, 34, 175),
        );
        label(x + 7., 24., w - 12., text, 11., color);
    };
    badge(
        14.,
        62.,
        &format!("★ {}", number(play.stars)),
        Color32::from_rgb(255, 220, 139),
    );
    let mods_width = (play.mods.len() as f32 * 8. + 16.).clamp(32., (width - 112.).max(32.));
    badge(
        width - mods_width - 14.,
        mods_width,
        &play.mods,
        Color32::WHITE,
    );
    label(
        16.,
        90.,
        width - 32.,
        if artist.trim().is_empty() {
            "Unknown artist"
        } else {
            artist
        },
        11.,
        Color32::WHITE,
    );
    label(16., 113., width - 32., title, 17., Color32::WHITE);
    label(
        16.,
        136.,
        width - 32.,
        &song.difficulty,
        11.,
        Color32::WHITE,
    );

    let mark = if play.ss {
        "SS".into()
    } else if play.fc {
        "FC".into()
    } else if play.misses == 0 {
        "—".into()
    } else {
        format!("{}×", play.misses)
    };
    let mark_width = (mark.len() as f32 * 9.).clamp(32., 80.);
    label(
        15.,
        191.,
        mark_width,
        &mark,
        19.,
        if play.fc { c.mint } else { c.rose },
    );
    let pp = play.pp.map_or_else(|| "—".into(), |pp| format!("{pp:.0}"));
    let amount = p.text(
        at(25. + mark_width, 191.),
        Align2::LEFT_CENTER,
        pp,
        FontId::proportional(26.),
        c.text,
    );
    p.text(
        pos2(amount.right() + 4., amount.bottom() - 3.),
        Align2::LEFT_BOTTOM,
        "pp",
        FontId::proportional(11.),
        c.sub,
    );
    let right = |y, text: &str, size, color| {
        p.text(
            at(width - 15., y),
            Align2::RIGHT_CENTER,
            text,
            FontId::proportional(size),
            color,
        )
    };
    right(183., &number(play.accuracy), 15., c.text);
    right(201., "% accuracy", 10., c.sub);
    let estimate = right(228., &estimate(play), 11., c.rose);
    label(
        15.,
        228.,
        estimate.left() - rect.left() - 20.,
        &hit_counts(play),
        12.,
        c.sub,
    );
    let misses = match play.misses {
        0 => "No misses".to_owned(),
        1 => "1 miss".to_owned(),
        m => format!("{m} misses"),
    };
    let combo = play.max_combo.map_or_else(
        || format!("{}×", play.combo),
        |max| format!("{} / {max}×", play.combo),
    );
    let date = right(
        255.,
        &format!("{} UTC", play.date.get(..10).unwrap_or("—")),
        10.,
        c.sub,
    );
    label(
        15.,
        255.,
        date.left() - rect.left() - 21.,
        &format!("{misses}  ·  {combo} combo"),
        10.,
        c.sub,
    );
    p.line_segment([at(0., 274.), at(width, 274.)], Stroke::new(1., c.line));
    label(
        15.,
        295.,
        width - 135.,
        &format!("{}  ·  {}", play.source(), play.player),
        11.,
        c.sub,
    );
    p.rect_stroke(
        rect,
        9,
        Stroke::new(1., if hovered { c.rose } else { c.line }),
        egui::StrokeKind::Inside,
    );
}
