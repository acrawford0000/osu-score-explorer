use super::*;
use egui::{ColorImage, TextureHandle, TextureOptions};
use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    path::{Path, PathBuf},
    sync::mpsc,
};

const CARD_HEIGHT: f32 = 218.;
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
    let small = decoded.thumbnail(320, 155).into_rgba8();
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
        let columns = ((ui.available_width() - 12.) / 254.).floor().clamp(1., 6.) as usize;
        let width = (ui.available_width() - 14. - (columns - 1) as f32 * 9.) / columns as f32;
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
                                    format!("{artist} – {title} [{}], {}", s.difficulty, p.player),
                                )
                            });
                            let painter = ui.painter_at(rect);
                            painter.rect_filled(
                                rect,
                                8,
                                if response.hovered() {
                                    palette(ui).line
                                } else {
                                    palette(ui).card
                                },
                            );
                            let top = Rect::from_min_size(rect.min, vec2(width, 93.));
                            painter.rect_filled(top, 7, palette(ui).sidebar);
                            if let Some(handle) = self.fetch(ui, path, data, i) {
                                let ratio = handle.resolution_vec2().x / handle.resolution_vec2().y;
                                let frame = top.width() / top.height();
                                let uv = Rect::from_center_size(
                                    pos2(0.5, 0.5),
                                    vec2((frame / ratio).min(1.), (ratio / frame).min(1.)),
                                );
                                painter.image(handle.id(), top, uv, Color32::WHITE);
                            }
                            painter.rect_filled(top, 6, Color32::from_black_alpha(116));
                            let text = |x: f32,
                                        y: f32,
                                        align: Align2,
                                        value: String,
                                        size: f32,
                                        color: Color32| {
                                painter.text(
                                    rect.min + vec2(x, y),
                                    align,
                                    value,
                                    FontId::proportional(size),
                                    color,
                                );
                            };
                            let v = |n: Option<f64>| {
                                n.map_or_else(|| "—".into(), |n| format!("{n:.2}"))
                            };
                            text(
                                10.,
                                14.,
                                Align2::LEFT_CENTER,
                                format!("{} ★", v(p.stars)),
                                13.,
                                Color32::WHITE,
                            );
                            text(
                                width - 10.,
                                14.,
                                Align2::RIGHT_CENTER,
                                p.mods.to_string(),
                                13.,
                                Color32::WHITE,
                            );
                            for (y, line, size) in [
                                (51., format!("{artist} – {title}"), 15.),
                                (73., s.difficulty.clone(), 12.),
                            ] {
                                table::clipped(
                                    &painter,
                                    Rect::from_min_size(
                                        rect.min + vec2(10., y - 10.),
                                        vec2(width - 20., 20.),
                                    ),
                                    &line,
                                    size,
                                    Color32::WHITE,
                                );
                            }
                            let mark = if p.ss {
                                "SS".into()
                            } else if p.fc {
                                "FC".into()
                            } else if p.misses == 0 {
                                "—".into()
                            } else {
                                format!("{}×", p.misses)
                            };
                            text(
                                11.,
                                113.,
                                Align2::LEFT_CENTER,
                                format!("{mark}   {} pp", v(p.pp)),
                                17.,
                                palette(ui).mint,
                            );
                            text(
                                width - 10.,
                                113.,
                                Align2::RIGHT_CENTER,
                                format!("{}%", v(p.accuracy)),
                                14.,
                                palette(ui).text,
                            );
                            text(
                                10.,
                                139.,
                                Align2::LEFT_CENTER,
                                p.max_combo.map_or_else(
                                    || format!("{}× combo", p.combo),
                                    |max| format!("{} / {max}×", p.combo),
                                ),
                                12.,
                                palette(ui).sub,
                            );
                            text(
                                width - 10.,
                                139.,
                                Align2::RIGHT_CENTER,
                                if p.fc {
                                    "Full combo".into()
                                } else {
                                    format!("{} pp if FC", v(p.fc_pp))
                                },
                                12.,
                                palette(ui).rose,
                            );
                            let [geki, great, katu, good, meh] = p.hits;
                            let counts = match p.mode {
                                1 => format!("{great} / {good}"),
                                2 => format!("{great} / {good} / {meh} / {katu}"),
                                3 => format!("{geki} / {great} / {katu} / {good} / {meh}"),
                                _ => format!("{great} / {good} / {meh}"),
                            };
                            text(
                                10.,
                                158.,
                                Align2::LEFT_CENTER,
                                format!("{counts}   ·   {}× miss", p.misses),
                                12.,
                                palette(ui).sub,
                            );
                            table::clipped(
                                &painter,
                                Rect::from_min_size(
                                    rect.min + vec2(10., 169.),
                                    vec2(width - 20., 20.),
                                ),
                                &format!(
                                    "{}   ·   {}",
                                    p.player,
                                    p.date.get(..10).unwrap_or_default()
                                ),
                                12.,
                                palette(ui).sub,
                            );
                            text(
                                10.,
                                202.,
                                Align2::LEFT_CENTER,
                                p.source().to_string(),
                                11.,
                                palette(ui).sub,
                            );
                            let action = Rect::from_min_size(
                                rect.right_bottom() - vec2(98., 28.),
                                vec2(92., 24.),
                            );
                            if media.replay_button(ui, action, path, i, &p.id) {
                                open = Some(i);
                            }
                            if marked.contains(&i) {
                                painter.rect_stroke(
                                    rect,
                                    7,
                                    Stroke::new(2., palette(ui).rose),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            if response
                                .on_hover_text(format!(
                                    "{artist} – {title} [{}]\nCtrl+click to select for copying",
                                    s.difficulty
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
