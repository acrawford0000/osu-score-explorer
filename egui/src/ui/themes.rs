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
    theme("Bento", false, [0x2d394d,0x252f40,0x324157,0x455b76,0xfffaf8,0xb5c9e2,0xff829a,0x8ce5c3,0xffd48b]),
    theme("Explorer Dark", false, [0x101115,0x191920,0x20212a,0x37394a,0xececf3,0xb1b2c6,0xee86b3,0x74e1bc,0xf4cc90]),
    theme("Explorer Light", true, [0xf7f7fa,0xefeef5,0xffffff,0xdad7e5,0x242332,0x50526b,0xa52b63,0x006f57,0x875500]),
    theme("Serika Dark", false, [0x323437,0x292b2e,0x3a3c40,0x505357,0xd1d0c5,0xbebdb4,0xe2b714,0x91dbb5,0xffda76]),
    theme("Nord", false, [0x242933,0x20242d,0x2e3440,0x434c5e,0xd8dee9,0xb1bdce,0x88c0d0,0xa3d6a1,0xebcb8b]),
    theme("Catppuccin", false, [0x1e1e2e,0x181825,0x28283c,0x45475a,0xcdd6f4,0xbac2de,0xcba6f7,0xa6e3a1,0xf9e2af]),
    theme("Paper", true, [0xeeeeee,0xe3e3e3,0xfafafa,0xd1d1d1,0x363636,0x595959,0x444444,0x116753,0x795400]),
    theme("osu! Web Dark", false, [0x1c1719,0x241d21,0x33252d,0x503d47,0xf5e9ef,0xc5abb8,0xff66aa,0x8ae2bd,0xffce86]),
    theme("Discord Dark", false, [0x313338,0x2b2d31,0x383a40,0x4e5058,0xf2f3f5,0xc4c8d1,0xabb1ff,0x75dbaa,0xffd893]),
];

fn get(i: usize) -> &'static Palette {
    THEMES.get(i).unwrap_or(&THEMES[0])
}
pub(super) fn palette(ui: &Ui) -> &'static Palette {
    let bg = ui.visuals().panel_fill;
    THEMES.iter().find(|p| p.bg == bg).unwrap_or(&THEMES[0])
}

pub(super) fn choose(ui: &mut Ui, choice: &mut usize) {
    ui.horizontal_wrapped(|ui| {
        ui.heading("Appearance");
        ComboBox::from_id_salt("theme")
            .selected_text(get(*choice).name)
            .width(175.)
            .height(370.)
            .show_ui(ui, |ui| {
                for (i, p) in THEMES.iter().enumerate() {
                    ui.selectable_value(choice, i, p.name);
                }
            })
            .response
            .on_hover_text("Theme");
    });
}

pub fn apply(ctx: &egui::Context, choice: usize) {
    let p = get(choice);
    ctx.set_theme(if p.light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    });
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = vec2(9.0, 7.0);
        s.spacing.button_padding = vec2(10.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.visuals.panel_fill = p.bg;
        s.visuals.window_fill = p.sidebar;
        s.visuals.extreme_bg_color = p.bg;
        s.visuals.override_text_color = Some(p.text);
        s.visuals.selection.bg_fill = p.card.lerp_to_gamma(p.rose, 0.20);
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
}
