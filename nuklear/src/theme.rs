//! Palette slots correspond to the roles used by the desktop styles.
use crate::ui::*;
pub struct Theme {
    pub id: &'static str,
    pub label: &'static str,
    pub colors: [i32; 11],
}
impl Theme {
    pub fn color(&self, c: i32) -> i32 {
        let slot = match c {
            GOLD if matches!(self.id, "light" | "paper") => return 0x775100,
            BG => 0,
            SIDE => 1,
            PANEL => 2,
            HOVER => 3,
            EDGE => 4,
            TEXT => 5,
            SUB => 6,
            MUTED | 0x97adc8 => 7,
            PINK | 0xff829a => 8,
            GREEN => 9,
            ACTIVE => 10,
            _ => return c,
        };
        self.colors[slot]
    }
}
pub fn get(id: &str) -> &'static Theme {
    THEMES.iter().find(|t| t.id == id).unwrap_or(&THEMES[2])
}
pub const THEMES: [Theme; 9] = [
    Theme {
        id: "dark",
        label: "Explorer Dark",
        colors: [
            0x101115, 0x131419, 0x191b22, 0x20222c, 0x292c35, 0xececf3, 0xb0afc1, 0x9696a6,
            0xee86b3, 0x8bd5b2, 0x3e2738,
        ],
    },
    Theme {
        id: "light",
        label: "Explorer Light",
        colors: [
            0xf7f7fa, 0xffffff, 0xffffff, 0xf0eff5, 0xe2e1e9, 0x242332, 0x555469, 0x686679,
            0xb23970, 0x256c4a, 0xfbe5ef,
        ],
    },
    Theme {
        id: "bento",
        label: "Bento",
        colors: [
            0x2d394d, 0x263041, 0x303e54, 0x3a4b65, 0x455870, 0xfffaf8, 0xb5c9e2, 0x90a8c5,
            0xff7a90, 0xa6d7b9, 0x3a374a,
        ],
    },
    Theme {
        id: "serika",
        label: "Serika Dark",
        colors: [
            0x323437, 0x2c2e31, 0x383b3f, 0x42464a, 0x505359, 0xd1d0c5, 0xb2b2a8, 0x95988f,
            0xe2b714, 0x9cc39b, 0x484434,
        ],
    },
    Theme {
        id: "nord",
        label: "Nord",
        colors: [
            0x242933, 0x202630, 0x2e3440, 0x3b4252, 0x434c5e, 0xeceff4, 0xc1c9d8, 0x929aaa,
            0x88c0d0, 0xa3be8c, 0x324353,
        ],
    },
    Theme {
        id: "catppuccin",
        label: "Catppuccin",
        colors: [
            0x1e1e2e, 0x181825, 0x252537, 0x313244, 0x45475a, 0xcdd6f4, 0xbac2de, 0x9399b2,
            0xcba6f7, 0xa6e3a1, 0x383348,
        ],
    },
    Theme {
        id: "paper",
        label: "Paper",
        colors: [
            0xeeeeee, 0xe3e3e3, 0xf8f8f8, 0xe4e4e4, 0xcecece, 0x303030, 0x606060, 0x727272,
            0x444444, 0x3b7a59, 0xdadada,
        ],
    },
    Theme {
        id: "osu-web",
        label: "osu! Web Dark",
        colors: [
            0x1c1719, 0x221c20, 0x2a2226, 0x362b31, 0x49323d, 0xf5e9ef, 0xcbbcc5, 0xb3a4ae,
            0xff66aa, 0x99e699, 0x492d3e,
        ],
    },
    Theme {
        id: "discord",
        label: "Discord Dark",
        colors: [
            0x313338, 0x1e1f22, 0x2b2d31, 0x383a40, 0x45474f, 0xf2f3f5, 0xc4c8ce, 0xa1a6ae,
            0xa4adff, 0x70daa4, 0x404463,
        ],
    },
];
