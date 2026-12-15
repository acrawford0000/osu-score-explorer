use super::*;

pub(super) struct Palette {
    name: &'static str,
    light: bool,
    pub bg: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub line: Color32,
    pub text: Color32,
    pub sub: Color32,
    pub rose: Color32,
    pub mint: Color32,
    pub gold: Color32,
}

const fn rgb(value: u32) -> Color32 {
    Color32::from_rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

const fn theme(name: &'static str, light: bool, colors: [u32; 9]) -> Palette {
    let [bg, sidebar, card, line, text, sub, rose, mint, gold] = colors;
    Palette {
        name,
        light,
        bg: rgb(bg),
        sidebar: rgb(sidebar),
        card: rgb(card),
        line: rgb(line),
        text: rgb(text),
        sub: rgb(sub),
        rose: rgb(rose),
        mint: rgb(mint),
        gold: rgb(gold),
    }
}

// Keep positions stable. Native preferences store the selected index.
#[rustfmt::skip]
static THEMES: &[Palette] = &[
    theme("Bento", false, [0x2d394d,0x263041,0x303e54,0x455870,0xfffaf8,0xb0c2d2,0xff7a90,0xa6d7b9,0xffd48b]),
    theme("Explorer Dark", false, [0x101115,0x131419,0x191b22,0x292c35,0xececf3,0x9294a4,0xee86b3,0x8bd5b2,0xf4cc90]),
    theme("Explorer Light", true, [0xf7f7fa,0xffffff,0xffffff,0xe2e1e9,0x242332,0x656274,0xa52b63,0x006f57,0x875500]),
    theme("Serika Dark", false, [0x323437,0x2c2e31,0x383b3f,0x505359,0xd1d0c5,0xb2b2a8,0xe2b714,0x9cc39b,0xffda76]),
    theme("Nord", false, [0x242933,0x202630,0x2e3440,0x434c5e,0xeceff4,0xc1c9d8,0x88c0d0,0xa3be8c,0xebcb8b]),
    theme("Catppuccin", false, [0x1e1e2e,0x181825,0x252537,0x45475a,0xcdd6f4,0xbac2de,0xcba6f7,0xa6e3a1,0xf9e2af]),
    theme("Paper", true, [0xeeeeee,0xe3e3e3,0xf8f8f8,0xcecece,0x303030,0x666666,0x444444,0x316747,0x795400]),
    theme("osu! Web Dark", false, [0x1c1719,0x221c20,0x2a2226,0x49323d,0xf5e9ef,0xc6a9b8,0xff66aa,0x88d9ae,0xffce86]),
    theme("Discord Dark", false, [0x313338,0x1e1f22,0x2b2d31,0x45474f,0xf2f3f5,0xb5bac1,0x9fa6ff,0x74dba7,0xffd893]),
];

fn get(i: usize) -> &'static Palette {
    THEMES.get(i).unwrap_or(&THEMES[0])
}
pub(super) fn palette(ui: &Ui) -> &'static Palette {
    let bg = ui.visuals().panel_fill;
    THEMES.iter().find(|p| p.bg == bg).unwrap_or(&THEMES[0])
}

pub(super) fn choose(ui: &mut Ui, choice: &mut usize) {
    ui.heading("Appearance");
    let cols = if ui.available_width() < 650. { 2 } else { 3 };
    for (row, entries) in THEMES.chunks(cols).enumerate() {
        ui.columns(cols, |cells| {
            for (col, (cell, theme)) in cells.iter_mut().zip(entries).enumerate() {
                let index = row * cols + col;
                let selected = *choice == index;
                let colors = palette(cell);
                let button = Button::selectable(selected, theme.name)
                    .frame_when_inactive(true)
                    .min_size(vec2(cell.available_width(), 37.))
                    .stroke(Stroke::new(
                        1.,
                        if selected { colors.rose } else { colors.line },
                    ))
                    .corner_radius(7);
                let response = cell.add(button);
                for (offset, swatch) in [theme.bg, theme.text, theme.rose, theme.mint]
                    .into_iter()
                    .enumerate()
                {
                    let center = response.rect.right_center() - vec2(59. - offset as f32 * 14., 0.);
                    let rect = Rect::from_center_size(center, vec2(12., 18.));
                    cell.painter().rect(
                        rect,
                        3,
                        swatch,
                        Stroke::new(1., colors.text.gamma_multiply(0.16)),
                        egui::StrokeKind::Inside,
                    );
                }
                if response.clicked() {
                    *choice = index;
                }
            }
        });
    }
}

pub(crate) fn base_theme(choice: usize) -> egui::Theme {
    if get(choice).light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    }
}

pub fn apply(ctx: &egui::Context, choice: usize) {
    let p = get(choice);
    ctx.set_theme(base_theme(choice));
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(9.0, 7.0);
        s.spacing.button_padding = vec2(10.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.visuals.panel_fill = p.bg;
        s.visuals.window_fill = p.sidebar;
        s.visuals.extreme_bg_color = p.bg;
        s.visuals.override_text_color = Some(p.text);
        s.visuals.selection.bg_fill = p.sidebar.lerp_to_gamma(p.rose, 0.13);
        s.visuals.selection.stroke = Stroke::new(1.0, p.rose);
        s.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
        s.visuals.widgets.inactive.weak_bg_fill = p.card;
        s.visuals.widgets.inactive.bg_fill = p.card;
        s.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.line);
        s.visuals.widgets.hovered.weak_bg_fill = p.line;
        s.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.sub);
        s.visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.rose);
        s.visuals.hyperlink_color = p.mint;
        s.visuals.warn_fg_color = p.gold;
    });
    ctx.request_repaint();
}
