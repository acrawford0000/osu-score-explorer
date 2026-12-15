//! The floating player owns pointer input only inside its bounds or during a drag.
use super::*;
use crate::window::Input;

#[derive(Clone, Copy)]
enum Drag {
    Move(i32, i32),
    Volume,
    Seek,
}
pub(crate) struct PlayerPanel {
    area: Rect,
    drag: Option<Drag>,
}

impl PlayerPanel {
    pub(super) fn new(side: i32, height: i32) -> Self {
        Self {
            area: r(side + 12, height - 185, 346, 154),
            drag: None,
        }
    }

    pub(super) fn captures(&mut self, i: Input) -> bool {
        if let Some(Drag::Move(dx, dy)) = self.drag {
            self.area.x = i.x - dx;
            self.area.y = i.y - dy;
        }
        self.area.x = self.area.x.clamp(0, (i.w - self.area.w).max(0));
        self.area.y = self.area.y.clamp(0, (i.h - self.area.h).max(0));
        self.drag.is_some() || self.area.inside(i.x, i.y)
    }
}

fn timing(sec: u64) -> String {
    format!("{}:{:02}", sec / 60, sec % 60)
}

impl App {
    pub(super) fn draw_player(&mut self, u: &mut Ui) {
        let (Some(panel), Some(song)) = (&mut self.player_panel, &self.media.playing) else {
            return;
        };
        let b = panel.area;
        let x = b.x + 14;
        let y = b.y;
        u.rect(b, 10, SIDE, EDGE);
        u.icon(r(x, y + 10, 22, 22), "music", PINK);
        u.label(r(x + 28, y + 6, 244, 31), &song.title);
        if u.link(r(x + 282, y + 4, 36, 32), "×") {
            self.player_panel = None;
            return;
        }
        if u.click(r(b.x, y, 282, 38)) {
            panel.drag = Some(Drag::Move(u.i.x - b.x, u.i.y - b.y));
        }
        let pos = song.player.get_pos();
        let seek = r(x, y + 54, 318, 4);
        if let Some(duration) = song.duration {
            let fraction = (pos.as_secs_f64() / duration.as_secs_f64()).clamp(0., 1.);
            slider(u, seek, fraction);
            if u.click(seek.inset(-7)) {
                panel.drag = Some(Drag::Seek);
            }
            if matches!(panel.drag, Some(Drag::Seek)) && u.i.down == 0 {
                song.seek_to(ratio(seek, u.i.x));
            }
            u.text(
                r(x + 230, y + 62, 88, 22),
                1,
                2,
                SUB,
                &timing(duration.as_secs()),
            );
        }
        u.note(r(x, y + 62, 88, 22), &timing(pos.as_secs()));
        let paused = song.player.is_paused();
        if u.button(
            r(x, y + 97, 65, 36),
            if paused { "Play" } else { "Pause" },
            false,
        ) {
            if paused {
                song.player.play()
            } else {
                song.player.pause()
            }
        }
        let stop = u.button(r(x + 72, y + 97, 62, 36), "Stop", false);
        let volume = r(x + 155, y + 120, 111, 4);
        u.note(r(volume.x, y + 91, 100, 18), "Volume");
        if u.click(volume.inset(-9)) {
            panel.drag = Some(Drag::Volume);
        }
        let changing = matches!(panel.drag, Some(Drag::Volume));
        if changing {
            self.prefs.volume = ratio(volume, u.i.x) as f32;
            song.player.set_volume(self.prefs.volume);
        }
        slider(u, volume, f64::from(self.prefs.volume));
        u.text(
            r(x + 274, y + 99, 44, 36),
            2,
            2,
            TEXT,
            &format!("{:.0}%", self.prefs.volume * 100.),
        );
        if u.i.down == 0 {
            panel.drag = None;
            if changing {
                self.save();
            }
        }
        if stop {
            self.media.playing = None;
            self.player_panel = None;
        }
    }
}

fn ratio(track: Rect, x: i32) -> f64 {
    (f64::from(x - track.x) / f64::from(track.w)).clamp(0., 1.)
}
fn slider(u: &Ui, track: Rect, value: f64) {
    u.rect(track, 2, EDGE, NONE);
    let filled = (value * f64::from(track.w)).round() as i32;
    u.rect(r(track.x, track.y, filled, 4), 2, PINK, NONE);
    u.rect(r(track.x + filled - 5, track.y - 3, 10, 10), 5, PINK, NONE);
}
