//! Exercise the release renderer with a real, unshown HWND. All synthetic
//! events are queued only to its window procedure. No global input APIs.
use super::*;
use crate::window::Window;
use std::{thread, time::Duration};

struct Probe<'a> {
    win: &'a mut Window,
    app: &'a mut App,
    dir: &'a Path,
    size: [i32; 2],
}
impl Probe<'_> {
    fn frame(&mut self) -> Result<(), String> {
        let mut ui = self.win.begin(0, self.size)?.ok_or("Window closed")?;
        self.app.poll();
        self.app.draw(&mut ui);
        Ok(())
    }
    fn settle(&mut self) -> Result<(), String> {
        let start = Instant::now();
        loop {
            self.frame()?;
            if !self.app.error.is_empty() {
                return Err(self.app.error.clone());
            }
            if self.app.timeout() < 0 {
                return Ok(());
            }
            if start.elapsed() > Duration::from_secs(60) {
                return Err("Preview timed out".into());
            }
            thread::sleep(Duration::from_millis(6));
        }
    }
    fn click(&mut self, x: i32, y: i32) -> Result<(), String> {
        self.win.simulate(0, x, y);
        self.win.simulate(1, x, y);
        self.frame()?;
        self.win.simulate(2, x, y);
        self.settle()
    }
    fn type_text(&mut self, value: &str) -> Result<(), String> {
        for ch in value.encode_utf16() {
            self.win.simulate(3, ch as i32, 0);
        }
        self.settle()
    }
    fn save(&self, name: &str) -> Result<(), String> {
        self.win.capture(self.size, &self.dir.join(name))
    }
    fn mark(&self, label: &str) -> Result<(), String> {
        std::fs::write(self.dir.join("stage.txt"), label).map_err(|e| e.to_string())?;
        thread::sleep(Duration::from_millis(600));
        Ok(())
    }
}
pub fn run(win: &mut Window, app: &mut App, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut p = Probe {
        app,
        win,
        dir,
        size: [1920, 1017],
    };
    p.settle()?;
    let total = p.app.data.as_ref().ok_or("No catalog")?.plays.len();
    let loaded = p.app.started.map(|s| s.elapsed()).unwrap_or_default();
    let initial = p.app.rows.len();
    let art = p
        .app
        .art
        .cache
        .values()
        .filter(|t| t.pixels.is_some())
        .count();
    p.mark("cards")?;
    p.save("explore.png")?;
    p.click(86, 438)?;
    if p.app.prefs.filter.preset != query::Preset::AlmostSs {
        return Err("SS chokes did not activate".into());
    }
    let almost = p.app.rows.len();
    p.save("ss-chokes.png")?;
    if almost > 0 {
        p.click(392, 337)?;
        if p.app.popup != Popup::Detail {
            return Err("Could not open score details".into());
        }
        p.save("details.png")?;
        p.click(995, 432)?;
        if p.app.prefs.retries.values().all(|l| l.pins.is_empty()) {
            return Err("Could not pin the score".into());
        }
        p.win.simulate(4, 27, 0);
        p.settle()?;
    }
    p.click(86, 438)?;
    p.click(95, 204)?;
    if p.app.analysis.page != Page::Progression {
        return Err("Progression did not activate".into());
    }
    p.win.simulate(0, 851, 502);
    p.settle()?;
    p.mark("progression")?;
    p.save("progression.png")?;
    p.click(95, 250)?;
    p.mark("retry")?;
    p.save("retry.png")?;
    if almost > 0 && p.app.prefs.filter.account.is_some() {
        let cy = 245
            + 101
            + 46
            + if p.app.retry.suggestions.is_empty() {
                65
            } else {
                84 * p.app.retry.suggestions.len() as i32
            }
            + 8
            + 48
            + 30;
        p.click(1818, cy)?;
        if p.app.prefs.retries.values().any(|l| !l.pins.is_empty()) {
            return Err("Remove pin failed".into());
        }
    }
    p.click(95, 295)?;
    // Search for an active opponent so the screenshot exercises real rows
    // even when the first alphabetic player only has one unrelated play.
    let name = p.app.data.as_ref().and_then(|d| {
        let mut counts = vec![0usize; d.players.len()];
        let f = &p.app.prefs.filter;
        for play in &d.plays {
            if Some(play.account) != f.account && f.mode.is_none_or(|m| m == play.mode) {
                counts[play.account] += 1;
            }
        }
        counts
            .into_iter()
            .enumerate()
            .filter(|(_, n)| *n != 0)
            .max_by_key(|(_, n)| *n)
            .map(|(i, _)| d.players[i].name.clone())
    });
    if let Some(name) = name {
        p.click(731, 163)?;
        p.click(1040, 142)?;
        p.type_text(&name)?;
        p.click(1042, 185)?;
        if p.app.analysis.opponent.is_none() {
            return Err("Opponent selection failed".into());
        }
        if p.app.report.comparison.shared == 0 {
            p.click(665, 225)?;
        }
    }
    p.save("comparison.png")?;
    p.click(93, 157)?;
    p.click(1849, 30)?;
    p.size = [1350, 840];
    p.settle()?;
    p.mark("table")?;
    p.save("table.png")?;
    if p.app.prefs.cards {
        return Err("Table view failed".into());
    }
    p.click(978, 30)?;
    if !p.app.advance {
        return Err("Could not open filters".into());
    }
    p.click(300, 117)?;
    p.type_text("4.5")?;
    p.click(483, 117)?;
    p.type_text("6.5")?;
    if p.app.prefs.filter.stars.min != "4.5" || p.app.prefs.filter.stars.max != "6.5" {
        return Err(format!(
            "Star range input failed {:?}",
            p.app.prefs.filter.stars
        ));
    }
    p.save("filters.png")?;
    p.click(347, 30)?;
    p.type_text("日本語🎵")?;
    if p.app.prefs.filter.search != "日本語🎵" {
        return Err(format!(
            "Unicode search input failed {:?}",
            p.app.prefs.filter.search
        ));
    }
    p.app.prefs.filter.search.clear();
    p.app.prefs.filter.stars = Default::default();
    p.app.dirty = true;
    p.click(978, 30)?;
    p.click(1258, 30)?;
    p.size = [1024, 700];
    p.settle()?;
    p.save("compact.png")?;
    p.click(427, 133)?;
    if p.app.popup != Popup::Searches {
        return Err("Saved searches did not open".into());
    }
    p.click(418, 206)?;
    p.type_text("Weekend")?;
    p.click(794, 206)?;
    if !p.app.prefs.saved.contains_key("Weekend") {
        return Err("Saving a search failed".into());
    }
    p.save("searches.png")?;
    p.click(548, 255)?;
    if p.app.popup != Popup::None {
        return Err("Loading a search failed".into());
    }
    p.click(84, 623)?;
    p.save("settings.png")?;
    for (i, name) in [
        "sources",
        "appearance",
        "replays",
        "accounts",
        "beatmaps",
        "api",
    ]
    .into_iter()
    .enumerate()
    {
        p.click(280 + (i as i32 + 1) * 112, 145)?;
        if p.app.settings_tab != i + 1 {
            return Err(format!("Settings tab {name} failed"));
        }
        p.save(&format!("{name}.png"))?;
    }
    p.click(505, 146)?;
    p.click(582, 286)?;
    if p.app.prefs.theme != "light" {
        return Err("Theme switch failed".into());
    }
    p.save("light.png")?;
    p.click(88, 123)?;
    p.save("cards-light.png")?;
    p.click(83, 620)?;
    p.click(173, 670)?;
    if p.app.prefs.theme != "dark" {
        return Err("Quick dark mode failed".into());
    }
    p.click(173, 670)?;
    if p.app.prefs.theme != "light" {
        return Err("Quick light mode failed".into());
    }
    p.click(838, 286)?;
    p.click(620, 146)?;
    p.click(257, 296)?;
    if !p.app.prefs.reveal {
        return Err("Replay auto-reveal switch failed".into());
    }
    p.size = [1350, 840];
    p.settle()?;
    let handles = p.win.handles();
    for i in 0..24 {
        p.size = if i % 2 == 0 { [1024, 700] } else { [1350, 840] };
        p.frame()?;
    }
    let after = p.win.handles();
    if after > handles + 2 {
        return Err(format!(
            "Renderer handles increased from {handles} to {after}"
        ));
    }
    std::fs::write(dir.join("summary.txt"),format!("{total} scores, {initial} results, {art} covers, {almost} SS chokes, cards ready in {loaded:?}, renderer handles {handles} -> {after}")).map_err(|e|e.to_string())?;
    Ok(())
}

pub fn smoke(captures: Option<PathBuf>) -> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
    crate::tools::isolated(&temp)?;
    let dir = captures.as_deref().unwrap_or(temp.path());
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let original = temp.path().join("source.sqlite");
    drop(score_explorer::library::db_for_inspection(&original)?);
    let stable = temp.path().join("stable");
    std::fs::create_dir_all(stable.join("Songs")).map_err(|e| e.to_string())?;
    std::fs::write(
        stable.join("scores.db"),
        [20200101_i32.to_le_bytes(), 0_i32.to_le_bytes()].concat(),
    )
    .map_err(|e| e.to_string())?;
    let prefs = temp.path().join("preferences.json");
    let mut win = Window::open(true)?;
    let mut app = App::new(original.clone(), Some(prefs.clone()), true);
    app.analysis.page = Page::Settings;
    let mut p = Probe {
        win: &mut win,
        app: &mut app,
        dir,
        size: [1024, 700],
    };
    p.settle()?;
    p.click(895, 223)?;
    if !p.app.prefs.native || !p.app.tools.ready() {
        return Err(format!("Library copy failed: {:?}", p.app.tools.message()));
    }
    p.click(395, 148)?;
    p.click(310, 473)?;
    p.click(328, 309)?;
    p.type_text(&stable.display().to_string())?;
    p.click(308, 447)?;
    let db = || score_explorer::library::db_for_inspection(&p.app.path);
    if score_explorer::sources::list(&db()?)?.len() != 1 {
        return Err(format!("Folder setup failed: {:?}", p.app.tools.message()));
    }
    p.click(586, 472)?;
    if !p
        .app
        .tools
        .message()
        .is_some_and(|n| n.starts_with("Finished checking"))
    {
        return Err(format!("Rescan failed: {:?}", p.app.tools.message()));
    }
    p.save("source-actions.png")?;
    p.click(725, 150)?;
    p.click(296, 306)?;
    p.type_text("42")?;
    p.click(688, 306)?;
    p.type_text("Current Player")?;
    p.click(311, 378)?;
    p.type_text("Earlier Player")?;
    p.click(358, 428)?;
    let db = score_explorer::library::db_for_inspection(&p.app.path)?;
    if score_explorer::players::manual_links(&db)?.len() != 1 {
        return Err(format!("Link failed: {:?}", p.app.tools.message()));
    }
    p.save("account-links.png")?;
    p.click(898, 430)?;
    if !score_explorer::players::manual_links(&db)?.is_empty() {
        return Err("Undo failed".into());
    }
    p.click(829, 145)?;
    p.save("recovery.png")?;
    p.click(946, 145)?;
    p.save("api-setup.png")?;
    p.click(500, 145)?;
    for (i, palette) in crate::theme::THEMES.iter().enumerate() {
        p.click(304 + (i as i32 % 3) * 242, 285 + (i as i32 / 3) * 56)?;
        p.app.save();
        if p.app.prefs.theme != palette.id || Settings::load(&prefs)?.theme != palette.id {
            return Err(format!("Theme {} did not round trip", palette.label));
        }
        p.save(&format!("theme-{}.png", palette.id))?;
    }
    p.click(553, 345)?;
    if p.app.prefs.theme != "nord" {
        return Err("Theme switch failed".into());
    }
    p.save("nord.png")?;
    p.click(620, 144)?;
    p.click(257, 296)?;
    p.app.save();
    let saved = Settings::load(&prefs)?;
    if !saved.reveal || saved.theme != "nord" || !saved.native {
        return Err("Preferences did not persist".into());
    }
    let source =
        rusqlite::Connection::open_with_flags(original, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| e.to_string())?;
    if !score_explorer::sources::list(&source)?.is_empty() {
        return Err("Original library changed".into());
    }
    Ok(())
}
