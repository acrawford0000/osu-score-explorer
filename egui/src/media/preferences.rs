use super::{Done, Media, pick_folder};
use eframe::egui::{Button, ComboBox, Label, TextEdit, Ui};
use score_explorer::{
    api_settings,
    online_replays::Credentials,
    replay_actions::{Client, Destination, Launchers, verified_launcher},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub folder: Option<PathBuf>,
    pub remember_folder: bool,
    pub reveal: bool,
    pub launchers: Launchers,
    pub volume: f32,
    pub check_online: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            folder: None,
            remember_folder: true,
            reveal: false,
            launchers: Launchers::default(),
            volume: 0.5,
            check_online: true,
        }
    }
}

impl Preferences {
    pub fn read(dir: &Path) -> Result<Self, String> {
        let text = match fs::read(dir.join("media.json")) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(format!("Could not read media preferences: {error}")),
        };
        let mut settings: Self = serde_json::from_slice(&text)
            .map_err(|error| format!("Could not read media preferences: {error}"))?;
        settings.volume = settings.volume.clamp(0.0, 1.0);
        Ok(settings)
    }

    pub fn write(&self, dir: &Path) -> Result<(), String> {
        let write = || -> io::Result<()> {
            fs::create_dir_all(dir)?;
            let mut file = tempfile::NamedTempFile::new_in(dir)?;
            serde_json::to_writer(file.as_file_mut(), self)?;
            file.flush()?;
            file.as_file().sync_all()?;
            file.persist(dir.join("media.json"))?;
            Ok(())
        };
        write().map_err(|error| format!("Could not save media preferences: {error}"))
    }
}

impl Media {
    pub fn settings(&mut self, ui: &mut Ui, _path: &Path, _writable: bool) {
        ui.heading("Replay actions");
        ui.label("Export stable and lazer replays as .osr files. A replay needs the exact beatmap revision and a compatible client to play.");
        let ready = !self.busy();
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            ui.label("Replay export folder");
            if ui
                .add_enabled(ready, Button::new("Choose folder"))
                .clicked()
            {
                self.start(&ctx, || Ok(Done::Folder(pick_folder())));
            }
            if ui
                .add_enabled(
                    ready && self.prefs.folder.is_some(),
                    Button::new("Clear default"),
                )
                .clicked()
            {
                self.prefs.folder = None;
                self.save();
            }
        });
        if let Some(folder) = &self.prefs.folder {
            ui.add(Label::new(folder.display().to_string()).truncate())
                .on_hover_text(folder.display().to_string());
        } else {
            ui.label("Ask on next export");
        }
        if ui
            .checkbox(
                &mut self.prefs.remember_folder,
                "Remember the folder picked on export",
            )
            .changed()
        {
            self.save();
        }
        if ui
            .checkbox(&mut self.prefs.reveal, "Show in folder after exporting")
            .changed()
        {
            self.save();
        }

        if ui.checkbox(&mut self.prefs.check_online, "Check online when a local replay is missing")
            .on_hover_text("Check visible cards automatically when connected to osu!. You can still check individual scores manually.")
            .changed() {
            self.clear_cards();
            self.save();
        }

        let name = |target| match target {
            Destination::Default => "System default (.osr)",
            Destination::Stable => "osu!stable",
            Destination::Lazer => "osu!lazer",
        };
        let mut preferred = self.prefs.launchers.preferred();
        ui.horizontal(|ui| {
            ui.label("Open in osu!");
            ComboBox::from_id_salt("replay-launch-default")
                .selected_text(name(preferred))
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut preferred,
                        Destination::Default,
                        name(Destination::Default),
                    );
                    for (client, target) in [
                        (Client::Stable, Destination::Stable),
                        (Client::Lazer, Destination::Lazer),
                    ] {
                        ui.add_enabled_ui(self.prefs.launchers.launcher(client).is_some(), |ui| {
                            ui.selectable_value(&mut preferred, target, name(target));
                        });
                    }
                })
                .response
                .on_hover_text("Preferred replay launcher");
        });
        if preferred != self.prefs.launchers.preferred() {
            match self.prefs.launchers.prefer(preferred) {
                Ok(()) => self.save(),
                Err(error) => self.feedback = error,
            }
        }
        for client in [Client::Stable, Client::Lazer] {
            ui.push_id(client.label(), |ui| {
                ui.horizontal(|ui| {
                    ui.label(client.label());
                    if ui
                        .add_enabled(ready, Button::new("Choose launcher"))
                        .clicked()
                    {
                        self.start(&ctx, move || {
                            let dialog = rfd::FileDialog::new()
                                .set_title(format!("Choose the {} launcher", client.label()));
                            #[cfg(windows)]
                            let dialog = dialog.add_filter("Windows applications", &["exe"]);
                            let file = dialog
                                .pick_file()
                                .map(|file| verified_launcher(&file))
                                .transpose()?;
                            Ok(Done::Launcher(client, file))
                        });
                    }
                    if ui
                        .add_enabled(
                            ready && self.prefs.launchers.launcher(client).is_some(),
                            Button::new("Clear launcher"),
                        )
                        .clicked()
                    {
                        self.prefs.launchers.set_launcher(client, None);
                        self.save();
                    }
                });
                if let Some(file) = self.prefs.launchers.launcher(client) {
                    ui.add(Label::new(file.display().to_string()).truncate())
                        .on_hover_text(file.display().to_string());
                }
            });
        }
        ui.separator();
        self.api_settings(ui);
        if self.busy() {
            ui.spinner();
        }
        if !self.feedback.is_empty() {
            ui.label(&self.feedback);
        }
    }

    fn api_settings(&mut self, ui: &mut Ui) {
        ui.heading("osu! API connection");
        ui.label("One connection for online replays and missing beatmap lookup. Your friends do not need to sign in.");
        if cfg!(windows)
            && self.settings_dir.is_some()
            && !self.api.saved
            && !self.api.connected
            && let Some(source) = crate::library_tools::installed_path()
        {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(!self.busy(), Button::new("Use saved Tauri connection"))
                    .clicked()
                {
                    match self.cache_path() {
                        Ok(cache) => {
                            self.secret.clear();
                            self.start(ui.ctx(), move || {
                                api_settings::import_connection(&source, &cache).map(Done::Api)
                            });
                        }
                        Err(error) => self.feedback = error,
                    }
                }
                ui.label("Copy encrypted details for this Windows account. You'll stay offline until you connect.");
            });
        }
        ui.label("1. Sign in to the osu! website.");
        ui.horizontal_wrapped(|ui| {
            ui.label("2. Open");
            ui.hyperlink_to(
                "osu! account settings",
                "https://osu.ppy.sh/home/account/edit#new-oauth-application",
            );
            ui.label("and choose New OAuth Application.");
        });
        ui.label("3. Enter osu! Score Explorer as the application name. Leave Application Callback URLs blank.");
        ui.label("4. Click Register application.");
        ui.label("5. Paste the Client ID and choose Show client secret. Copy the full secret before you leave the page.");
        ui.label("6. Paste the Client Secret here and choose Connect osu! API. Keep these values private.");
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            let label = ui.label("Client ID");
            ui.add(TextEdit::singleline(&mut self.client_id).desired_width(100.0))
                .labelled_by(label.id);
            let label = ui.label("Client Secret");
            let hint = if self.api.saved {
                "Saved client secret"
            } else {
                "Paste your client secret"
            };
            ui.add(
                TextEdit::singleline(&mut self.secret)
                    .password(true)
                    .hint_text(hint)
                    .desired_width(220.0),
            )
            .labelled_by(label.id);
        });
        let ready = !self.busy();
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            let label = if self.api.connected {
                "Reconnect API"
            } else {
                "Connect osu! API"
            };
            if ui
                .add_enabled(
                    ready
                        && !self.client_id.trim().is_empty()
                        && (self.api.saved || !self.secret.trim().is_empty()),
                    Button::new(label),
                )
                .clicked()
            {
                let credentials = Credentials {
                    client_id: self.client_id.trim().into(),
                    client_secret: std::mem::take(&mut self.secret),
                };
                let service = self.service();
                match self.cache_path() {
                    Ok(cache) => self.start(&ctx, move || {
                        if cfg!(windows) {
                            api_settings::connect(&cache, &service, credentials).map(Done::Api)
                        } else {
                            let id = credentials.client_id.clone();
                            service.connect(credentials)?;
                            Ok(Done::Api(api_settings::State {
                                connected: true,
                                client_id: id,
                                ..Default::default()
                            }))
                        }
                    }),
                    Err(error) => self.feedback = error,
                }
            }
            for (label, enabled, forget) in [
                ("Disconnect", self.api.connected, false),
                ("Forget saved connection", self.api.saved, true),
            ] {
                if ui
                    .add_enabled(ready && enabled, Button::new(label))
                    .clicked()
                {
                    let service = self.service();
                    match self.cache_path() {
                        Ok(cache) => self.start(&ctx, move || {
                            if !cfg!(windows) {
                                service.disconnect();
                                Ok(Done::Api(api_settings::State::default()))
                            } else if forget {
                                api_settings::forget(&cache, &service).map(Done::Api)
                            } else {
                                api_settings::disconnect(&cache, &service).map(Done::Api)
                            }
                        }),
                        Err(error) => self.feedback = error,
                    }
                }
            }
        });
        let status = if self.api.connected {
            "Connected for this session."
        } else {
            "Offline. Local replay and song features are available."
        };
        ui.label(status);
        if !self.api.message.is_empty() {
            ui.label(&self.api.message);
        }
        if cfg!(windows) {
            ui.label("Successful connections are encrypted for this Windows account. The native app reconnects automatically when you reopen it.");
        } else {
            ui.label("Enter your credentials each session to use online features.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_are_local_and_preserve_export_settings_across_sessions() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!Preferences::read(dir.path()).unwrap().reveal);
        let new = Preferences {
            folder: Some(dir.path().join("replays")),
            reveal: true,
            volume: 0.25,
            ..Preferences::default()
        };
        new.write(dir.path()).unwrap();
        let saved = Preferences::read(dir.path()).unwrap();
        assert_eq!(saved.folder, new.folder);
        assert!(saved.reveal);
        assert_eq!(saved.volume, 0.25);
    }
}
