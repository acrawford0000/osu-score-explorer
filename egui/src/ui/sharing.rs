use super::*;
use std::{
    path::Path,
    sync::{Arc, mpsc},
};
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

#[derive(Default)]
pub struct Sharing {
    pub marked: std::collections::BTreeSet<usize>,
    pub visible: Vec<usize>,
    pub copied: usize,
    batch: Vec<usize>,
    task: Option<mpsc::Receiver<Result<String, String>>>,
}

impl Sharing {
    pub fn busy(&self) -> bool {
        self.task.is_some()
    }
    pub fn poll(&mut self) -> Option<String> {
        let result = match self.task.as_ref()?.try_recv() {
            Ok(Ok(value)) | Ok(Err(value)) => value,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => "CSV export stopped.".into(),
        };
        self.task = None;
        Some(result)
    }
    pub fn menu(
        &mut self,
        ui: &mut Ui,
        results: &Results,
        roman: bool,
        message: &mut Option<String>,
    ) {
        ui.menu_button(
            if self.marked.is_empty() {
                "Share".to_owned()
            } else {
                format!("Share ({})", self.marked.len())
            },
            |ui| {
                ui.weak(if cfg!(target_os = "macos") {
                    "Cmd+click rows or cards to select."
                } else {
                    "Ctrl+click rows or cards to select."
                });
                let visible = ui.button("Copy visible scores").clicked();
                let selected = !self.marked.is_empty() && ui.button("Copy selection").clicked();
                let resume = self.copied != 0 && ui.button("Copy next part").clicked();
                if visible || selected || resume {
                    if visible {
                        self.batch.clone_from(&self.visible);
                        self.copied = 0;
                    } else if selected {
                        self.batch.clear();
                        self.batch.extend(self.marked.iter().copied());
                        self.copied = 0;
                    }
                    let (text, used) = part(&results.data, &self.batch[self.copied..], roman);
                    ui.ctx().copy_text(text);
                    self.copied += used;
                    *message = Some(format!(
                        "Copied through score {} of {} for Discord.",
                        self.copied,
                        self.batch.len()
                    ));
                    if self.copied >= self.batch.len() {
                        self.copied = 0;
                        self.batch.clear();
                    }
                    ui.close();
                }
                if !self.marked.is_empty() && ui.button("Clear selection").clicked() {
                    self.marked.clear();
                    self.batch.clear();
                    self.copied = 0;
                    ui.close();
                }
                if ui
                    .add_enabled(self.task.is_none(), Button::new("Export matches to CSV"))
                    .clicked()
                {
                    ui.close();
                    let rows = results.rows.clone();
                    let data = Arc::clone(&results.data);
                    let ctx = ui.ctx().clone();
                    let (tx, rx) = mpsc::channel();
                    self.task = Some(rx);
                    std::thread::spawn(move || {
                        let done = if let Some(path) = rfd::FileDialog::new()
                            .set_file_name("scores.csv")
                            .add_filter("CSV", &["csv"])
                            .save_file()
                        {
                            csv(&path, &data, &rows, roman).map(|()| {
                                format!("Exported {} scores to {}", rows.len(), path.display())
                            })
                        } else {
                            Ok("Export cancelled.".into())
                        };
                        let _ = tx.send(done);
                        ctx.request_repaint();
                    });
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_preserves_unicode_escapes_formulas_and_never_overwrites() {
        let dir = crate::tests::sample();
        let mut data = Catalog::open(&dir.path().join("library.sqlite")).unwrap();
        let path = dir.path().join("scores.csv");
        data.songs[data.plays[0].song].artist = "  =1+1".into();
        csv(&path, &data, &[0], false).unwrap();
        let mut reader = csv::Reader::from_path(&path).unwrap();
        let row = reader.records().next().unwrap().unwrap();
        assert_eq!(&row[4], "'  =1+1");
        assert_eq!(&row[5], "夜の歌");
        assert_eq!(&row[17], "205");
        assert_eq!(&row[18], "213");
        assert!(csv(&path, &data, &[1], true).is_err());
        let (chunk, n) = part(&data, &[0; 96], false);
        assert!((1..96).contains(&n));
        assert!(chunk.encode_utf16().count() <= 2000);
        assert_eq!(chunk.matches("夜の歌").count(), n);
    }
}
