use crate::catalog::Catalog;
use rodio::{Decoder, DeviceSinkBuilder, Player, Source};
use std::time::Duration;
use std::{
    collections::HashMap,
    io::Cursor,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
};

pub const WIDTH: i32 = 432;
pub const HEIGHT: i32 = 176;
pub struct Tile {
    pub pixels: Option<Arc<[u8]>>,
    pub replay: bool,
}

fn cover(path: &Path, id: &str) -> Option<Arc<[u8]>> {
    let raw = score_explorer::library::artwork_read_only(path, id).ok()??;
    let mut reader = image::ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(7000);
    limits.max_image_height = Some(7000);
    limits.max_alloc = Some(56 * 1024 * 1024);
    reader.limits(limits);
    let mut img = reader.decode().ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    // Crop before downsampling. Only the card-sized RGBA pixels survive the worker.
    let cw = w.min(h * WIDTH as u32 / HEIGHT as u32).max(1);
    let ch = h.min(w * HEIGHT as u32 / WIDTH as u32).max(1);
    let thumb = img.crop((w - cw) / 2, (h - ch) / 2, cw, ch);
    drop(img);
    let mut pixels = thumb
        .thumbnail_exact(WIDTH as u32, HEIGHT as u32)
        .to_rgba8()
        .into_raw();
    for (y, row) in pixels.chunks_mut(WIDTH as usize * 4).enumerate() {
        let t = y as f32 / HEIGHT as f32;
        let opacity = 0.12 + 0.79 * t.powf(1.55);
        for p in row.as_chunks_mut::<4>().0 {
            for (channel, tint) in p.iter_mut().zip([15., 16., 36.]) {
                *channel = (*channel as f32 * (1. - opacity) + tint * opacity) as u8;
            }
        }
    }
    Some(Arc::from(pixels))
}

type Loader = (
    mpsc::SyncSender<(usize, Box<str>)>,
    mpsc::Receiver<(usize, Tile)>,
);
#[derive(Default)]
pub struct Artwork {
    pub cache: HashMap<usize, Tile>,
    worker: Option<Loader>,
    pub pending: bool,
}
impl Artwork {
    pub fn update(&mut self, path: &Path, data: &Catalog, visible: &[usize]) {
        self.cache.retain(|i, _| visible.contains(i));
        if let Some((_, rx)) = &self.worker
            && self.pending
        {
            match rx.try_recv() {
                Ok((index, tile)) => {
                    self.pending = false;
                    if visible.contains(&index) {
                        self.cache.insert(index, tile);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => {
                    self.pending = false;
                    self.worker = None;
                }
            }
        }
        let Some(&next) = visible.iter().find(|k| !self.cache.contains_key(k)) else {
            if visible.is_empty() {
                self.worker = None;
            }
            return;
        };
        let (send, _) = self.worker.get_or_insert_with(|| {
            let path = path.to_owned();
            let (tx, rx) = mpsc::sync_channel::<(usize, Box<str>)>(1);
            let (reply, results) = mpsc::sync_channel(1);
            thread::spawn(move || {
                while let Ok((i, id)) = rx.recv() {
                    let pixels = cover(&path, &id);
                    let replay = score_explorer::replays::availability_read_only(&path, &id)
                        .unwrap_or(false);
                    if reply.send((i, Tile { pixels, replay })).is_err() {
                        break;
                    }
                }
            });
            (tx, results)
        });
        self.pending = send.try_send((next, data.plays[next].id.clone())).is_ok();
    }
}

/// Fetch only the opened play and its aliases, keeping online IDs out of the browser model.
pub fn score_url(path: &Path, id: &str, mode: u8) -> Option<String> {
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .ok()?;
    db.busy_timeout(Duration::ZERO).ok()?;
    let mut query = db
        .prepare(
            "SELECT json_extract(data,'$.soloOnlineId'), json_extract(data,'$.legacyOnlineId')
         FROM scores WHERE id=?1 OR id IN
         (SELECT alias_id FROM score_links WHERE canonical_id=?1) ORDER BY id",
        )
        .ok()?;
    let mut rows = query.query([id]).ok()?;
    let mut fallback = None;
    while let Some(row) = rows.next().ok()? {
        if let Ok(solo) = row.get::<_, String>(0)
            && let Ok(url) = score_explorer::links::score_url(&solo, mode, false)
        {
            return Some(url);
        }
        if let Ok(legacy) = row.get::<_, String>(1)
            && fallback.is_none()
        {
            fallback = score_explorer::links::score_url(&legacy, mode, true).ok();
        }
    }
    fallback
}

pub struct Song {
    pub player: Arc<Player>,
    pub title: String,
    pub duration: Option<Duration>,
    pub(crate) seek: mpsc::SyncSender<Duration>,
}
impl Song {
    pub fn seek_to(&self, fraction: f64) {
        if let Some(duration) = self.duration {
            let _ = self.seek.try_send(duration.mul_f64(fraction.clamp(0., 1.)));
        }
    }
}
pub enum Done {
    Song(Song),
    Export(Box<str>, PathBuf, String),
    Message(String),
}
#[derive(Default)]
pub struct Media {
    pub playing: Option<Song>,
    pub actions: score_explorer::replay_actions::ReplayActions,
    pub last_file: Option<(Box<str>, PathBuf)>,
    pub job: Option<mpsc::Receiver<Result<Done, String>>>,
}
impl Media {
    pub fn start(&mut self, job: impl FnOnce() -> Result<Done, String> + Send + 'static) {
        if self.job.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.job = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(job());
        });
    }
    pub fn play(&mut self, path: PathBuf, id: Box<str>, title: String, volume: f32) {
        self.playing = None;
        self.start(move || {
            let file =
                score_explorer::audio::track(&path, &id)?.ok_or("No local audio for this map.")?;
            let source = Decoder::try_from(std::fs::File::open(file).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            let (tx, rx) = mpsc::sync_channel(1);
            let duration = source.total_duration().filter(|d| !d.is_zero());
            let (seek, wait) = mpsc::sync_channel(1);
            thread::spawn(move || {
                let mut sink = match DeviceSinkBuilder::open_default_sink() {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = tx.send(Err(e.to_string()));
                        return;
                    }
                };
                sink.log_on_drop(false);
                let p = Arc::new(Player::connect_new(sink.mixer()));
                p.set_volume(volume);
                p.append(source);
                if tx.send(Ok(p.clone())).is_ok() {
                    // Seeking can wait for the audio device. Keep that off the UI thread.
                    while let Ok(position) = wait.recv() {
                        let _ = p.try_seek(position);
                    }
                }
            });
            let player = rx.recv().map_err(|_| "Audio output stopped")??;
            Ok(Done::Song(Song {
                player,
                title,
                duration,
                seek,
            }))
        });
    }
    pub fn poll(&mut self) -> Option<String> {
        if self.playing.as_ref().is_some_and(|s| s.player.empty()) {
            self.playing = None
        }
        let result = self.job.as_ref()?.try_recv();
        if matches!(result, Err(mpsc::TryRecvError::Empty)) {
            return None;
        }
        self.job = None;
        match result {
            Ok(Ok(Done::Song(song))) => {
                self.playing = Some(song);
                None
            }
            Ok(Ok(Done::Message(text))) => Some(text),
            Ok(Ok(Done::Export(id, file, msg))) => {
                self.last_file = Some((id, file));
                Some(msg)
            }
            Ok(Err(e)) => Some(e),
            Err(_) => Some("The media worker stopped.".into()),
        }
    }
}

use score_explorer::replay_actions::{Destination, Launchers, ReplayActions};
pub fn open_replay(
    actions: &ReplayActions,
    settings: &Launchers,
    target: Destination,
    file: &Path,
) -> Result<(), String> {
    if actions.open_with(settings, target, file)? {
        return Ok(());
    }
    #[cfg(windows)]
    let result = actions.open_associated(file);
    #[cfg(not(windows))]
    let result = open::that(actions.exported_path(file)?).map_err(|err| err.to_string());
    result.map_err(|error| format!("Could not open this replay. Set a system .osr association or choose an osu! launcher in Settings. {error}"))
}

pub fn reveal(actions: &ReplayActions, file: &Path) -> Result<(), String> {
    #[cfg(windows)]
    let result = actions.reveal_export(file);
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(actions.exported_path(file)?)
        .status()
        .map_err(|error| error.to_string())
        .and_then(|status| {
            if status.success() {
                Ok(())
            } else {
                Err("Could not reveal the file".into())
            }
        });
    #[cfg(not(any(windows, target_os = "macos")))]
    let result = actions.exported_path(file).and_then(|path| {
        let folder = path.parent().ok_or("Missing replay folder")?;
        open::that(folder).map_err(|err| err.to_string())
    });
    result.map_err(|error| format!("Could not open the replay folder: {error}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn links_prefer_valid_unified_ids_and_never_open_untrusted_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scores.sqlite");
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            r#"CREATE TABLE scores(id TEXT PRIMARY KEY, data TEXT);
            CREATE TABLE score_links(alias_id TEXT,canonical_id TEXT);
            INSERT INTO scores VALUES ('a','{"legacyOnlineId":"12"}'),
              ('b','{"soloOnlineId":"14"}'),('c','{"soloOnlineId":"../1"}');"#,
        )
        .unwrap();
        assert_eq!(
            super::score_url(&path, "a", 3).as_deref(),
            Some("https://osu.ppy.sh/scores/mania/12")
        );
        db.execute_batch("INSERT INTO score_links VALUES ('b','a');")
            .unwrap();
        assert_eq!(
            super::score_url(&path, "a", 3).as_deref(),
            Some("https://osu.ppy.sh/scores/14")
        );
        assert_eq!(super::score_url(&path, "c", 0), None);
    }
}
