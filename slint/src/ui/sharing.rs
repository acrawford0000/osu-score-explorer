use super::*;
use std::path::Path;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

pub(super) fn safe(s: &str) -> String {
    if s.trim_start_matches(|ch: char| ch.is_whitespace() || ch.is_control())
        .starts_with(['=', '+', '-', '@'])
    {
        format!("'{s}")
    } else {
        s.to_owned()
    }
}

pub(super) fn csv(path: &Path, data: &Catalog, rows: &[usize], roman: bool) -> Result<(), String> {
    let mut file =
        tempfile::NamedTempFile::new_in(path.parent().ok_or("Choose an export folder.")?)
            .map_err(|e| e.to_string())?;
    {
        let mut w = csv::WriterBuilder::new()
            .terminator(csv::Terminator::CRLF)
            .from_writer(&mut file);
        w.write_record("Player,Player ID,Source,Mode,Artist,Title,Difficulty,Mapper,Map hash,Mods,Mod settings,Gameplay,Stars,Accuracy %,Misses,Combo,FC,PP,PP if FC,Estimated FC PP gain per play,Played UTC,Score ID".split(',')).map_err(|e|e.to_string())?;
        for &i in rows {
            let p = &data.plays[i];
            let song = &data.songs[p.song];
            let (artist, title) = song.names(roman);
            let rule = &data.rules[p.rules];
            let number = |x: Option<f64>| x.map(|n| n.to_string()).unwrap_or_default();
            w.write_record([
                safe(&p.player),
                data.players[p.account]
                    .key
                    .strip_prefix("id:")
                    .unwrap_or("")
                    .into(),
                p.source().into(),
                MODES
                    .get(usize::from(p.mode))
                    .unwrap_or(&"unknown")
                    .trim_start_matches("osu!")
                    .into(),
                safe(artist),
                safe(title),
                safe(&song.difficulty),
                safe(&song.mapper),
                safe(&song.hash),
                safe(&p.mods),
                safe(&rule.json),
                if rule.gameplay_lazer {
                    "lazer".into()
                } else {
                    "legacy".into()
                },
                number(p.stars),
                number(p.accuracy),
                p.misses.to_string(),
                p.combo.to_string(),
                p.fc.to_string(),
                number(p.pp),
                number(p.fc_pp),
                number(p.gain()),
                safe(&p.date),
                safe(&p.id),
            ])
            .map_err(|e| e.to_string())?;
        }
        w.flush().map_err(|e| e.to_string())?;
    }
    file.persist_noclobber(path)
        .map_err(|e| format!("Choose a new CSV filename. {}", e.error))?;
    Ok(())
}

fn cell(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut width = 0;
    for ch in s.chars().take(n * 2) {
        let ch = if ch.is_control() {
            ' '
        } else if ch == '\u{60}' {
            '\''
        } else {
            ch
        };
        let size = ch.width().unwrap_or_default();
        if width + size > n {
            break;
        }
        width += size;
        out.push(ch);
    }
    out.push_str(&" ".repeat(n - out.width().min(n)));
    out
}

fn part(data: &Catalog, rows: &[usize], roman: bool) -> (String, usize) {
    let mut text = String::from(
        "\u{60}\u{60}\u{60}\nPlayer          | Title                            | Mods    | Accuracy | PP      | FC PP\n",
    );
    let mut used = 0;
    let mut length = text.encode_utf16().count();
    for &i in rows {
        let p = &data.plays[i];
        let (_, title) = data.songs[p.song].names(roman);
        let num = |x: Option<f64>| x.map_or_else(|| "—".into(), |v| format!("{v:.2}"));
        let line = format!(
            "{} | {} | {} | {:>7}% | {:>7} | {}\n",
            cell(&p.player, 15),
            cell(title, 32),
            cell(&p.mods, 7),
            num(p.accuracy),
            num(p.pp),
            num(p.fc_pp)
        );
        length += line.encode_utf16().count();
        if length > 1997 {
            break;
        }
        text.push_str(&line);
        used += 1;
    }
    text.push_str("\u{60}\u{60}\u{60}");
    (text, used)
}

impl App {
    pub(super) fn manage_scores(&mut self, u: &mut Ui, d: &std::sync::Arc<Catalog>, side: i32) {
        let named = self.popup == Popup::Searches;
        let w = (u.i.w - side - 56).min(634);
        let h = if named { 454 } else { 282 };
        let x = (u.i.w + side - w) / 2;
        let y = (u.i.h - h) / 2;
        let b = r(x, y, w, h);
        u.rect(b, 11, SIDE, MUTED);
        if u.link(r(x + w - 57, y + 11, 44, 36), "×") || (u.i.clicked != 0 && !u.hover(b)) {
            self.popup = Popup::None;
            u.redraw = true;
            return;
        }
        u.text(
            r(x + 22, y + 12, w - 98, 35),
            6,
            0,
            TEXT,
            if named {
                "Saved searches"
            } else {
                "Share scores"
            },
        );
        if named {
            u.edit(
                r(x + 22, y + 62, w - 176, 37),
                &mut self.save_name,
                "Name this search",
                false,
            );
            let exists = self.prefs.saved.contains_key(self.save_name.trim());
            if u.button(
                r(x + w - 145, y + 62, 121, 37),
                if exists {
                    "Update search"
                } else {
                    "Save search"
                },
                true,
            ) && !self.save_name.trim().is_empty()
            {
                let filter = &self.prefs.filter;
                let key = filter.account.map(|i| d.players[i].key.clone());
                self.prefs
                    .saved
                    .insert(self.save_name.trim().into(), (filter.clone(), key));
                self.save_name.clear();
                self.save();
            }
            let n = self.prefs.saved.len();
            if n == 0 {
                u.note(
                    r(x + 22, y + 115, w - 40, 26),
                    "Save filters, player, gamemode and sort order together.",
                );
            }
            let mut remove = None;
            for (i, (name, (filter, key))) in self
                .prefs
                .saved
                .iter()
                .skip(self.menu_offset)
                .take(6)
                .enumerate()
            {
                let yy = y + 114 + i as i32 * 45;
                if u.button(r(x + 22, yy, w - 133, 37), name, false) {
                    let mut f = filter.clone();
                    f.account = key.as_deref().and_then(|k| d.account_for(k));
                    if f.account.is_none() && key.is_some() {
                        self.notice = "That player is unavailable in this library.".into();
                    } else {
                        self.prefs.filter = f;
                        self.prefs.player = Some(key.clone().unwrap_or_default());
                        self.dirty = true;
                    }
                    self.popup = Popup::None;
                    return;
                }
                if u.link(r(x + w - 102, yy, 80, 37), "Delete") {
                    remove = Some(name.clone());
                }
            }
            if let Some(name) = remove {
                self.prefs.saved.remove(&name);
                self.save();
            }
            if u.button(r(x + 22, y + 393, 90, 35), "Back", false) {
                self.menu_offset = self.menu_offset.saturating_sub(6);
            }
            if u.button(r(x + w - 113, y + 393, 90, 35), "Next", false) {
                self.menu_offset += 6;
            }
            self.menu_offset = self.menu_offset.min(n.saturating_sub(1) / 6 * 6);
            u.text(
                r(x + 130, y + 393, w - 260, 35),
                2,
                1,
                SUB,
                &format!("{n} searches"),
            );
        } else {
            u.note(
                r(x + 22, y + 52, w - 44, 28),
                "Ctrl+click cards or rows to select scores across pages. Copy in chat-sized parts.",
            );
            let visible = u.button(r(x + 22, y + 92, 150, 37), "Copy visible scores", false);
            let selection = u.button(
                r(x + 184, y + 92, 157, 37),
                &format!("Copy selection ({})", self.marked.len()),
                false,
            );
            let more =
                self.copied > 0 && u.button(r(x + 354, y + 92, 153, 37), "Copy next part", true);
            if visible || selection || more {
                if visible || selection {
                    self.share_batch.clear();
                    self.copied = 0;
                    if visible {
                        self.share_batch.clone_from(&self.visible);
                    } else {
                        self.share_batch.extend(&self.marked);
                    }
                }
                let (text, n) = part(d, &self.share_batch[self.copied..], self.prefs.romanized);
                self.notice = if n == 0 {
                    "Choose scores to copy.".into()
                } else if let Err(e) = u.copy(&text) {
                    e
                } else {
                    self.copied += n;
                    let remaining = self.share_batch.len() - self.copied;
                    if remaining == 0 {
                        self.copied = 0;
                    }
                    format!("Copied {n} scores. {remaining} remaining.")
                };
            }
            let all = u.button(r(x + 22, y + 149, 150, 37), "All matches to CSV", true);
            let selected = u.button(r(x + 184, y + 149, 157, 37), "Selection to CSV", false);
            if (all || selected) && !self.diagnostic && self.media.job.is_none() {
                let indices = if all {
                    self.rows.clone()
                } else {
                    self.marked.iter().copied().collect()
                };
                if indices.is_empty() {
                    self.notice = "No scores selected for export.".into();
                } else if let Some(file) = rfd::FileDialog::new()
                    .set_file_name("scores.csv")
                    .add_filter("CSV", &["csv"])
                    .save_file()
                {
                    let data = d.clone();
                    let roman = self.prefs.romanized;
                    self.media.start(move || {
                        csv(&file, &data, &indices, roman)?;
                        Ok(media::Done::Message(format!(
                            "Exported {} scores.",
                            indices.len()
                        )))
                    });
                    self.popup = Popup::None;
                }
            }
            if u.link(r(x + 354, y + 149, 153, 37), "Clear selection") {
                self.marked.clear();
                self.share_batch.clear();
                self.copied = 0;
            }
            u.label(r(x + 22, y + 209, w - 44, 41), &self.notice);
        }
    }
}
