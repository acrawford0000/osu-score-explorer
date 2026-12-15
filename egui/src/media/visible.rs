//! Card replay badges check only the settled viewport. Keep a single
//! verification in flight, even if the user changes tabs or reloads.
use super::*;
use crate::catalog::Catalog;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Badge {
    Local,
    Online,
    Missing,
    Retry(Instant),
}

#[derive(Default)]
pub(super) struct Checks {
    viewport: Vec<usize>,
    results: HashMap<usize, Badge>,
    ready: Option<Instant>,
    pending: Option<Receiver<(usize, Badge)>>,
    discard: bool,
    connected: bool,
}

fn lookup(path: &Path, id: &str, cache: Option<&Path>, service: Option<&Service>) -> Badge {
    if replays::availability_read_only(path, id).unwrap_or(false) {
        return Badge::Local;
    }
    let Some(cache) = cache else {
        return Badge::Missing;
    };
    if cache.is_file() && online_replays::has_cached_replay(path, cache, id).unwrap_or(false) {
        return Badge::Local;
    }
    let Some(service) = service else {
        return Badge::Missing;
    };
    match service.check_read_only(path, cache, id) {
        Ok(s) if s.state == "available" => Badge::Online,
        Ok(s) if s.state == "rate-limited" => retry_after(s.retry_after),
        Ok(_) => Badge::Missing,
        Err(_) => retry_after(None),
    }
}

fn retry_after(delay: Option<u64>) -> Badge {
    Badge::Retry(Instant::now() + Duration::from_secs(delay.unwrap_or(60).clamp(1, 86400)))
}

impl Checks {
    fn expire_retries(&mut self, ctx: &egui::Context, now: Instant) {
        self.results.retain(|_, badge| {
            if let Badge::Retry(when) = badge {
                if *when <= now {
                    return false;
                }
                ctx.request_repaint_after(*when - now);
            }
            true
        });
    }
}

impl Media {
    pub fn online_progress(&self) -> Option<String> {
        let checks = &self.cards;
        if !checks.connected || checks.viewport.is_empty() {
            return None;
        }
        let local = checks
            .results
            .values()
            .filter(|b| **b == Badge::Local)
            .count();
        let online = checks
            .results
            .values()
            .filter(|b| **b == Badge::Online)
            .count();
        let checked = checks
            .results
            .values()
            .filter(|b| matches!(b, Badge::Online | Badge::Missing))
            .count();
        let total = checks.viewport.len().saturating_sub(local);
        (total > 0)
            .then(|| format!("Online replays   {checked}/{total} checked · {online} available"))
    }

    pub fn clear_cards(&mut self) {
        self.cards.results.clear();
        self.cards.viewport.clear();
        self.cards.discard = true;
    }

    pub fn check_cards(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
        data: &Catalog,
        rows: &[usize],
        automatic_online: bool,
    ) {
        let connected = automatic_online && self.api.connected && self.prefs.check_online;
        let checks = &mut self.cards;
        let rows = &rows[..rows.len().min(100)];
        if checks.connected != connected {
            checks.results.clear();
            checks.discard = true;
            checks.connected = connected;
        }
        if rows != checks.viewport {
            checks.results.retain(|i, _| rows.contains(i));
            checks.viewport.clear();
            checks.viewport.extend_from_slice(rows);
            checks.ready = Some(Instant::now() + Duration::from_millis(220));
        }
        if let Some(rx) = &checks.pending {
            match rx.try_recv() {
                Ok((i, result)) => {
                    if !checks.discard && rows.contains(&i) {
                        checks.results.insert(i, result);
                        ctx.request_repaint();
                    }
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {}
            }
            checks.pending = None;
        }
        checks.expire_retries(ctx, Instant::now());
        let Some(&i) = rows.iter().find(|i| !checks.results.contains_key(i)) else {
            return;
        };
        if let Some(delay) = checks
            .ready
            .and_then(|t| t.checked_duration_since(Instant::now()))
        {
            ctx.request_repaint_after(delay);
            return;
        }
        let (send, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        let id = data.plays[i].id.clone();
        let path = path.to_owned();
        let cache = self.saved_api_cache();
        let service = connected.then(|| self.service());
        if thread::Builder::new()
            .name("replay availability".into())
            .spawn(move || {
                let badge = lookup(&path, &id, cache.as_deref(), service.as_deref());
                let _ = send.send((i, badge));
                ctx.request_repaint();
            })
            .is_ok()
        {
            self.cards.discard = false;
            self.cards.pending = Some(rx);
        }
    }

    pub fn replay_button(
        &mut self,
        ui: &mut Ui,
        rect: egui::Rect,
        path: &Path,
        i: usize,
        id: &str,
    ) -> bool {
        let online = match self.cards.results.get(&i) {
            Some(Badge::Local) => false,
            Some(Badge::Online) => true,
            _ => return false,
        };
        let text = if online { "Online replay" } else { "Replay" };
        let button = ui.place(
            rect,
            Button::new(
                egui::RichText::new(format!("↓  {text}"))
                    .size(11.)
                    .color(ui.visuals().selection.stroke.color),
            )
            .small(),
        );
        if button.clicked() && !self.busy() {
            self.set_selection(path, id);
            self.export(ui.ctx(), Selection::new(path, id), online, None);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rate_limited_cards_wake_without_scrolling_and_preserve_local_results() {
        let mut checks = Checks::default();
        let ctx = egui::Context::default();
        checks.results.insert(0, Badge::Local);
        checks.results.insert(1, retry_after(Some(45)));
        let now = Instant::now();
        checks.expire_retries(&ctx, now + Duration::from_secs(30));
        assert!(checks.results.contains_key(&1));
        checks.expire_retries(&ctx, now + Duration::from_secs(46));
        assert!(checks.results.contains_key(&0));
        assert!(!checks.results.contains_key(&1));
    }

    #[test]
    fn old_card_replies_do_not_mark_another_library() {
        let dir = crate::tests::sample();
        let path = dir.path().join("library.sqlite");
        let data = Catalog::open(&path).unwrap();
        let mut m = Media::default();
        let ctx = egui::Context::default();
        let (tx, rx) = mpsc::channel();
        m.cards.pending = Some(rx);
        m.clear_cards();
        tx.send((0, Badge::Online)).unwrap();
        m.check_cards(&ctx, &path, &data, &[0], false);
        assert!(m.cards.results.is_empty());
        assert!(lookup(&path, &data.plays[0].id, None, None) == Badge::Missing);
        m.cards.results.insert(0, Badge::Local);
        m.check_cards(&ctx, &path, &data, &[1], false);
        assert!(m.cards.results.is_empty());
    }
}
