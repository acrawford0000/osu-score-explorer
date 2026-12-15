use super::*;
use crate::{online::Action, theme::THEMES, tools};
use score_explorer::replay_actions::{Client, Destination, verified_launcher};
const TABS: [&str; 7] = [
    "Library",
    "Sources",
    "Appearance",
    "Replays",
    "Accounts",
    "Beatmaps",
    "osu! API",
];

impl App {
    pub(super) fn settings(&mut self, u: &mut Ui, d: &Catalog, x: i32, w: i32) {
        let w = w.min(1200);
        let managed = self.store.is_some()
            && self.prefs.native
            && tools::native_path().as_ref() == Some(&self.path);
        let profile = self.store.is_some();
        if managed {
            self.tools.watch(&self.path);
        }
        let intro = if !profile {
            "Temporary session   /   Scores are read only. Settings and retries in this session won’t be saved."
        } else if managed {
            "Nuklear library   /   Changes stay here. Original game files and the installed Score Explorer index stay untouched."
        } else {
            "Installed library   /   Browse your existing history or make a separate copy for imports, account links and PP calculations."
        };
        self.heading(
            u,
            x,
            w,
            "Y O U R   W O R K S P A C E",
            "Library & settings.",
            intro,
        );
        let dx = (w + 7) / 7;
        for (i, title) in TABS.iter().enumerate() {
            if u.button(
                r(x + dx * i as i32, 128, dx - 7, 38),
                title,
                self.settings_tab == i,
            ) {
                if self.settings_tab != i {
                    self.tools.clear_note();
                }
                self.settings_tab = i;
                self.notice.clear();
                self.scroll = 0;
                self.save();
            }
        }
        let h = (u.i.h - 240).clamp(382, 564);
        u.rect(r(x, 183, w, h), 11, PANEL, EDGE);
        let left = x + 22;
        let width = w - 44;
        let ready = managed && self.tools.ready();
        let busy = self.working();
        let mut top = 200;
        if !ready && matches!(self.settings_tab, 0 | 1 | 4 | 5) {
            u.rect(r(left, top, width, 52), 7, SIDE, EDGE);
            if profile && !managed && !busy {
                let has = tools::native_path().filter(|p| p.is_file());
                let hint = if has.is_some() {
                    "Your editable Nuklear library is available."
                } else {
                    "Make a one-time copy to edit sources and accounts. The two libraries won’t sync."
                };
                u.note(r(left + 12, top, width - 201, 52), hint);
                if u.button(
                    r(left + width - 179, top + 9, 169, 34),
                    if has.is_some() {
                        "Open Nuklear library"
                    } else {
                        "Copy saved library"
                    },
                    true,
                ) {
                    if let Some(path) = has {
                        self.switch_library(path);
                    } else {
                        self.tools.bootstrap(Some(self.path.clone()));
                    }
                    return;
                }
            } else {
                u.note(
                    r(left + 12, top, width - 24, 52),
                    if busy {
                        "Working in the background. You can still browse scores."
                    } else if !profile {
                        "Open the app normally to manage a private copy. This session is read only."
                    } else {
                        "This library is read only until the other window closes."
                    },
                );
            }
            top += 65;
        }
        let area = r(left, top, width, 183 + h - top - 14);
        match self.settings_tab {
            0 => {
                u.text(r(left, top, width, 28), 6, 0, TEXT, "Score library");
                u.note(
                    r(left, top + 30, width, 22),
                    &self.path.display().to_string(),
                );
                let [stable, lazer, native, merged] = d.counts;
                for (i, (name, v)) in [
                    ("Scores", d.plays.len()),
                    ("Stable", stable),
                    ("Lazer", lazer),
                    ("Native lazer", native),
                    ("Duplicates", merged),
                ]
                .into_iter()
                .enumerate()
                {
                    let unit = width / 5;
                    let l = left + unit * i as i32;
                    u.note(r(l, top + 64, unit, 20), name);
                    u.text(r(l, top + 84, unit, 31), 7, 0, TEXT, &count(v));
                }
                u.note(
                    r(left, top + 118, width, 25),
                    &format!(
                        "Last import  {}     /     {} maps     /     {} players     /     {}",
                        d.imported.as_deref().map_or("Never", day),
                        count(d.songs.len()),
                        d.players.len(),
                        d.engine
                    ),
                );
                if !busy {
                    if u.button(r(left, top + 152, 138, 35), "Reload library   F5", false) {
                        self.reload();
                    }
                    if u.button(
                        r(left + 147, top + 152, 148, 35),
                        "Open another library",
                        false,
                    ) {
                        self.open_library();
                    }
                    if managed
                        && let Some(path) = tools::installed_path().filter(|p| p.is_file())
                        && u.button(
                            r(left + 305, top + 152, 170, 35),
                            "View installed library",
                            false,
                        )
                    {
                        self.switch_library(path);
                        return;
                    }
                    if profile
                        && !managed
                        && tools::native_path().is_none_or(|p| !p.exists())
                        && u.button(
                            r(left + 305, top + 152, 180, 35),
                            "Start an empty library",
                            false,
                        )
                    {
                        self.settings_tab = 1;
                        self.tools.bootstrap(None);
                    }
                }
                u.rect(r(left, top + 202, width, 1), 0, EDGE, NONE);
                self.tools.calculations(
                    u,
                    &self.path,
                    r(left, top + 213, width, area.h - 213),
                    ready,
                    &d.calculator,
                );
            }
            1 => self.tools.folders(u, &self.path, d, area, ready),
            2 => self.appearance(u, area),
            3 => self.replays(u, area),
            4 => self.tools.accounts(u, &self.path, area, ready),
            5 => {
                self.tools.set_selected_player(
                    self.prefs
                        .filter
                        .account
                        .map(|i| (d.players[i].key.clone(), d.players[i].name.clone())),
                );
                self.tools
                    .beatmaps(u, &self.path, area, ready, &mut self.prefs.recovery);
            }
            _ => self.api(u, area),
        }
        let status = if self.settings_tab == 6 {
            &self.online.message
        } else if matches!(self.settings_tab, 0 | 1 | 4 | 5) {
            self.tools
                .message()
                .unwrap_or(if busy { "Working…" } else { "" })
        } else {
            ""
        };
        let pos = 183 + h + 8;
        if !status.is_empty() {
            u.note(r(x, pos, w, 31), status.lines().next().unwrap_or_default());
        } else {
            u.note(r(x,pos,w-200,30),"Score Explorer   /   Nuklear preview    ·    Updates are optional and installed manually.");
            if u.link(r(x + w - 180, pos, 180, 30), "Nuklear releases  ↗") && !self.diagnostic {
                let _ = open::that_detached(
                    "https://github.com/acrawford0000/osu-score-explorer/releases?q=nuklear",
                );
            }
        }
    }
    fn appearance(&mut self, u: &mut Ui, b: Rect) {
        let Rect { x, y, w, .. } = b;
        u.text(r(x, y, w, 30), 6, 0, TEXT, "Appearance & session");
        u.note(r(x, y + 32, w, 22), if self.store.is_some() {
            "Themes apply across the app. Your filters, sort order and layout are remembered on this device."
        } else {
            "Theme and layout changes apply to this session only."
        });
        let cw = (w + 10) / 3;
        let mut changed = false;
        for (i, t) in THEMES.iter().enumerate() {
            let q = r(
                x + i as i32 % 3 * cw,
                y + 68 + i as i32 / 3 * 56,
                cw - 10,
                46,
            );
            let active = self.prefs.theme == t.id;
            u.rect(
                q,
                7,
                if u.hover(q) { HOVER } else { SIDE },
                if active { PINK } else { EDGE },
            );
            for (j, c) in [0, 8, 5].into_iter().enumerate() {
                u.swatch(r(q.x + 13 + j as i32 * 14, q.y + 17, 12, 12), t.colors[c]);
            }
            u.text(
                r(q.x + 66, q.y, q.w - 78, q.h),
                3,
                0,
                if active { PINK } else { TEXT },
                t.label,
            );
            if u.click(q) {
                self.prefs.theme = t.id.into();
                changed = true;
            }
        }
        changed |= u.check(
            r(x, y + 244, 342, 32),
            &mut self.prefs.romanized,
            "Romanize Japanese song titles and artist names",
        );
        changed |= u.check(
            r(x + 353, y + 244, w - 353, 32),
            &mut self.prefs.cards,
            "Show artwork cards instead of the table",
        );
        u.label(r(x, y + 288, 128, 32), "Music volume");
        for (i, label) in ["−", "+"].iter().enumerate() {
            if u.button(r(x + 126 + i as i32 * 116, y + 287, 34, 34), label, false) {
                self.prefs.volume =
                    (self.prefs.volume + if i == 0 { -0.05 } else { 0.05 }).clamp(0., 1.);
                if let Some(s) = &self.media.playing {
                    s.player.set_volume(self.prefs.volume);
                }
                changed = true;
            }
        }
        u.text(
            r(x + 161, y + 287, 80, 34),
            3,
            1,
            TEXT,
            &format!("{:.0}%", self.prefs.volume * 100.),
        );
        if u.button(r(x, y + 337, 200, 35), "Reset browser preferences", false) {
            self.prefs.filter = Filter {
                account: self.prefs.filter.account,
                ..Default::default()
            };
            self.prefs.cards = true;
            self.dirty = true;
            changed = true;
        }
        u.note(
            r(x + 212, y + 337, w - 212, 35),
            "Resets filters, sorting and layout. Saved searches and retry lists stay intact.",
        );
        if changed {
            self.save();
        }
    }
    fn replays(&mut self, u: &mut Ui, b: Rect) {
        let Rect { x, y, w, .. } = b;
        u.text(r(x, y, w, 28), 6, 0, TEXT, "Replay exports");
        u.note(
            r(x, y + 34, w - 213, 35),
            &self.prefs.export.as_ref().map_or_else(
                || "Ask on the first export".into(),
                |p| p.display().to_string(),
            ),
        );
        if u.button(r(x + w - 202, y + 34, 137, 36), "Choose folder", false)
            && !self.diagnostic
            && let Some(p) = rfd::FileDialog::new().pick_folder()
        {
            self.prefs.export = Some(p);
        }
        if u.link(r(x + w - 60, y + 34, 60, 36), "Clear") {
            self.prefs.export = None;
        }
        u.check(
            r(x, y + 80, w, 30),
            &mut self.prefs.reveal,
            "Show in folder after exporting a replay",
        );
        u.check(
            r(x, y + 113, w, 30),
            &mut self.prefs.lookup,
            "Check online replays automatically when connected to the osu! API",
        );
        u.rect(r(x, y + 158, w, 1), 0, EDGE, NONE);
        u.text(r(x, y + 170, w, 32), 6, 0, TEXT, "Open in osu!");
        u.note(r(x,y+203,w,23),"System default uses your .osr file association. Choose a launcher below to use a specific client.");
        let l = &mut self.prefs.launchers;
        for (i, (dest, name)) in [
            (Destination::Default, "System default"),
            (Destination::Stable, "osu!stable"),
            (Destination::Lazer, "osu!lazer"),
        ]
        .into_iter()
        .enumerate()
        {
            if u.button(
                r(x + i as i32 * 155, y + 236, 145, 35),
                name,
                l.preferred() == dest,
            ) && let Err(e) = l.prefer(dest)
            {
                self.notice = e;
            }
        }
        for (i, client) in [Client::Stable, Client::Lazer].into_iter().enumerate() {
            let yy = y + 287 + i as i32 * 46;
            u.label(r(x, yy, 92, 35), client.label());
            u.note(
                r(x + 96, yy, w - 302, 35),
                &l.launcher(client).map_or_else(
                    || "No launcher selected".into(),
                    |p| p.display().to_string(),
                ),
            );
            if u.button(r(x + w - 202, yy, 137, 35), "Choose launcher", false)
                && !self.diagnostic
                && let Some(path) = choose_launcher()
            {
                match verified_launcher(&path) {
                    Ok(path) => l.set_launcher(client, Some(path)),
                    Err(e) => self.notice = e,
                }
            }
            if u.link(r(x + w - 60, yy, 60, 35), "Clear") {
                l.set_launcher(client, None);
            }
        }
    }
    fn api(&mut self, u: &mut Ui, b: Rect) {
        let Rect { x, y, w, .. } = b;
        let api = &mut self.online;
        u.text(r(x, y, w, 29), 6, 0, TEXT, "osu! API connection");
        u.text(
            r(x + w - 230, y, 230, 29),
            3,
            2,
            if api.state.connected { GREEN } else { MUTED },
            if api.state.connected && !api.state.saved {
                "Connected this session only"
            } else if api.state.connected {
                "Connected"
            } else if api.busy() {
                "Working…"
            } else {
                "Offline"
            },
        );
        u.note(r(x,y+30,w,25),"One connection for public replay checks and missing beatmap lookup. Your friends don’t need to sign in.");
        for (i,line) in [
            "1. Sign in to your account on the osu! website.",
            "2. Open the OAuth application settings  ↗",
            "3. Click “New OAuth Application”.",
            "4. Enter “osu! Score Explorer” as the name. Leave “Application Callback URLs” blank.",
            "5. Click “Register Application”.",
            "6. Enter the Client ID. Copy the Client Secret, click Paste secret, then Connect API. Keep both private.",
        ].iter().enumerate(){
            let line_box=r(x+7,y+64+i as i32*26,w-14,26);
            u.text(line_box,2,0,if i==1{PINK}else{TEXT},line);
            if i==1 && u.click(line_box)&&!self.diagnostic && let Err(e)=open::that_detached("https://osu.ppy.sh/home/account/edit#new-oauth-application").map_err(|e|e.to_string()){api.message=e;}
        }
        if api.cache.is_none() {
            u.label(
                r(x, y + 245, w, 48),
                "Open the app normally to use a private, encrypted connection.",
            );
            return;
        }
        if api.busy() {
            return;
        }
        u.field(
            r(x, y + 230, 196, 57),
            "Client ID",
            &mut api.client,
            "Numeric ID",
        );
        u.note(r(x + 210, y + 230, 280, 17), "Client Secret");
        if u.button(
            r(x + 210, y + 251, 165, 36),
            if !api.secret.is_empty() {
                "●●●●   Replace"
            } else if api.state.saved
                && !api.state.client_id.is_empty()
                && api.client.trim() == api.state.client_id
            {
                "Saved   ·   Replace"
            } else {
                "Paste secret"
            },
            false,
        ) {
            match u.paste_secret() {
                Ok(s) => api.secret = s,
                Err(e) => api.message = e,
            }
        }
        if u.button(
            r(x + 386, y + 251, 129, 36),
            if api.state.connected {
                "Reconnect API"
            } else {
                "Connect API"
            },
            true,
        ) {
            api.change(Action::Connect);
        }
        if api.state.connected && u.button(r(x + 525, y + 251, 111, 36), "Disconnect", false) {
            api.change(Action::Disconnect);
        }
        if api.state.saved {
            if u.link(r(x, y + 302, 178, 34), "Forget saved connection") {
                api.change(Action::Forget);
            }
            if api.state.client_id.is_empty()
                && u.link(r(x + 192, y + 302, 180, 34), "Retry saved connection")
            {
                api.change(Action::Restore);
            }
        } else if !api.state.connected
            && tools::installed_path().is_some_and(|path| path.is_file())
            && u.button(r(x, y + 302, 210, 34), "Use saved Tauri connection", false)
        {
            api.change(Action::Import);
        }
        let note = if api.state.connected && !api.state.saved {
            "Unlock secure storage and reconnect with your secret to save this connection."
        } else if api.state.saved && !api.state.connected {
            "Offline. Connect to enable automatic reconnection. Forget removes the saved details from this app."
        } else {
            "Saved connections use your OS account and reconnect on startup. Disconnect to stay offline."
        };
        u.note(r(x, y + 346, w, 24), note);
    }
}

fn choose_launcher() -> Option<std::path::PathBuf> {
    let picker = rfd::FileDialog::new();
    #[cfg(windows)]
    let picker = picker.add_filter("osu!", &["exe"]);
    picker.pick_file()
}
