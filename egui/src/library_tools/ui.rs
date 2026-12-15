use super::*;
use eframe::egui::{Button, ComboBox, Label, ProgressBar, TextEdit, Ui};

impl LibraryTools {
    pub fn show(&mut self, ui: &mut Ui, path: &Path, writable: bool) -> Option<PathBuf> {
        ui.heading("Library & settings");
        ui.add_space(6.0);
        if writable {
            self.watch(path, ui.ctx());
            ui.label("Native library");
            if !self.busy()
                && let Some(installed) = installed_path().filter(|p| p.is_file())
                && ui.button("View installed library").clicked()
            {
                return Some(installed);
            }
            self.show_errors(ui);
            if self.settings.is_some() {
                self.source_panel(ui, path);
                self.calculator_panel(ui, path);
                self.account_panel(ui, path);
                self.recovery_panel(ui, path);
            } else if self.task.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Reading library settings…");
                });
            } else if ui.button("Retry reading settings").clicked() {
                self.watched = None;
                self.watch(path, ui.ctx());
            }
        } else {
            ui.label("This view reads your saved scores. Create a separate native library to import scores, calculate PP, or edit account links.");
            self.show_errors(ui);
            let busy = self.busy();
            if busy {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Preparing the native library…");
                });
            }
            return ui.add_enabled_ui(!busy, |ui| {
                let existing = native_path().is_some_and(|p| p.is_file());
                if existing && path != native_path().as_deref().unwrap_or(Path::new("")) {
                    if ui.button("Open native library").clicked() {
                        return native_path();
                    }
                } else if !existing {
                    ui.horizontal(|ui| {
                        if path.is_file() && ui.button("Copy saved library").clicked() {
                            self.bootstrap(Some(path.to_path_buf()), ui.ctx());
                        }
                        if ui.button("Create empty native library").clicked() {
                            self.bootstrap(None, ui.ctx());
                        }
                    });
                    ui.weak("A copy preserves scores, linked accounts, and source folders. The native app has its own osu! API connection.");
                } else if self.lock_error.is_some() && ui.button("Retry writer access").clicked() {
                    self.next_lock_try = None;
                    ui.ctx().request_repaint();
                }
                None
            }).inner;
        }
        None
    }

    fn show_errors(&self, ui: &mut Ui) {
        if let Some(message) = self.error.as_ref().or(self.lock_error.as_ref()) {
            ui.colored_label(ui.visuals().error_fg_color, message);
        } else if let Some(message) = &self.note {
            ui.label(message);
        }
    }

    fn source_panel(&mut self, ui: &mut Ui, path: &Path) {
        ui.separator();
        ui.strong("Game sources");
        ui.label("Use a folder with scores.db for stable or client.realm for lazer. Configure a separate Songs folder when needed.");
        let busy = self.busy();
        let sources_dirty = self
            .settings
            .as_ref()
            .is_some_and(|settings| settings.sources != self.sources);
        let mut rescan = None;
        let mut remove = None;
        ui.add_enabled_ui(!busy, |ui| {
            for (index, source) in self.sources.iter_mut().enumerate() {
                ui.push_id(index, |ui| {
                    ui.horizontal(|ui| {
                        let center = ui.available_width().max(390.0);
                        ui.label(if source.kind == "stable" {
                            "Stable"
                        } else {
                            "Lazer"
                        });
                        ui.add(
                            TextEdit::singleline(&mut source.root)
                                .desired_width((center - 350.0).max(120.0))
                                .hint_text("Game folder"),
                        )
                        .on_hover_text("Game folder path");
                        if ui.button("Choose folder").clicked()
                            && let Some(root) = rfd::FileDialog::new().pick_folder()
                        {
                            source.root = root.to_string_lossy().into_owned();
                        }
                        if ui
                            .add_enabled(!sources_dirty, Button::new("Rescan"))
                            .on_disabled_hover_text(
                                "Save the source folders before rescanning this row.",
                            )
                            .clicked()
                        {
                            rescan = Some(source.clone());
                        }
                        if ui.button("Remove").clicked() {
                            remove = Some(index);
                        }
                    });
                    if source.kind == "stable" {
                        ui.horizontal(|ui| {
                            let songs = source.songs.get_or_insert_with(String::new);
                            ui.add(TextEdit::singleline(songs).hint_text("Optional Songs folder"))
                                .on_hover_text("Custom Songs path");
                            if ui.button("Choose Songs").clicked()
                                && let Some(folder) = rfd::FileDialog::new().pick_folder()
                            {
                                *songs = folder.to_string_lossy().into_owned();
                            }
                        });
                        if source.songs.as_ref().is_some_and(|s| s.trim().is_empty()) {
                            source.songs = None;
                        }
                    }
                });
            }
            if let Some(index) = remove {
                self.sources.remove(index);
            }
            ui.horizontal(|ui| {
                for (kind, label) in [
                    ("stable", "Add stable folder"),
                    ("lazer", "Add lazer folder"),
                ] {
                    if ui.button(label).clicked() {
                        self.sources.push(sources::GameSource {
                            kind: kind.into(),
                            root: String::new(),
                            songs: None,
                        });
                    }
                }
                if ui.button("Save folders").clicked() {
                    self.save_sources(path, ui.ctx());
                }
            });
            if let Some(source) = rescan {
                self.scan(path, Some(vec![source]), false, ui.ctx());
            }
            let configured = self
                .settings
                .as_ref()
                .map(|s| s.sources.clone())
                .unwrap_or_default();
            if !configured.is_empty() {
                ui.horizontal(|ui| {
                    if ui.button("Rescan all").clicked() {
                        self.scan(path, Some(configured.clone()), false, ui.ctx());
                    }
                    if ui.button("Recheck all map files").clicked() {
                        self.scan(path, Some(configured), true, ui.ctx());
                    }
                });
            }
        });

        if let Ok(progress) = self.scan.status() {
            match progress.phase {
                scan::Phase::Idle => {}
                scan::Phase::Interrupted => {
                    ui.label(format!(
                        "An interrupted scan has {} remaining folders.",
                        progress.folders
                    ));
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!busy, Button::new("Resume interrupted scan"))
                            .clicked()
                        {
                            self.scan(path, None, false, ui.ctx());
                        }
                        if ui
                            .add_enabled(!busy, Button::new("Discard interrupted scan"))
                            .clicked()
                        {
                            self.discard_scan(path, ui.ctx());
                        }
                    });
                }
                scan::Phase::Running | scan::Phase::Paused | scan::Phase::Cancelling => {
                    ui.label(format!(
                        "Folder {} of {} · {}",
                        progress.folder, progress.folders, progress.stage
                    ));
                    progress_bar(ui, progress.processed, progress.total);
                    ui.horizontal(|ui| {
                        if progress.phase == scan::Phase::Paused {
                            if ui.button("Resume import").clicked() {
                                self.import_action(scan::Action::Resume);
                            }
                        } else if progress.phase == scan::Phase::Running
                            && ui.button("Pause import").clicked()
                        {
                            self.import_action(scan::Action::Pause);
                        }
                        if ui
                            .add_enabled(
                                progress.phase != scan::Phase::Cancelling,
                                Button::new("Cancel import"),
                            )
                            .clicked()
                        {
                            self.import_action(scan::Action::Cancel);
                        }
                    });
                }
            }
        }
    }

    fn import_action(&mut self, action: scan::Action) {
        if let Err(error) = self.scan.control(action) {
            self.error = Some(error);
        }
    }

    fn calculator_panel(&mut self, ui: &mut Ui, path: &Path) {
        ui.separator();
        ui.strong("PP calculation");
        let selected = self
            .settings
            .as_ref()
            .map(|s| s.calculator.as_str())
            .unwrap_or("lazer");
        let mut chosen = if selected == "lazer" { "lazer" } else { "rosu" };
        ui.add_enabled_ui(!self.busy(), |ui| {
            ComboBox::from_id_salt("calculator-engine")
                .selected_text(if chosen == "lazer" {
                    "lazer 2026"
                } else {
                    "rosu-pp"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, "lazer", "lazer 2026");
                    ui.selectable_value(&mut chosen, "rosu", "rosu-pp");
                })
                .response
                .on_hover_text("PP engine");
        });
        if chosen != selected {
            self.select_calculator(path, chosen.into(), ui.ctx());
        }
        if chosen == "lazer" {
            let status = &self.calculation_status;
            if status.running {
                progress_bar(ui, status.processed, status.total);
            }
            if status.running {
                ui.weak("Explorer refreshes the displayed PP when this run ends.");
            }
            if !status.message.is_empty() {
                ui.label(&status.message);
            }
            ui.horizontal(|ui| {
                if self.calculating {
                    let can_control = self.task.is_none()
                        && self.calculation_status.running
                        && matches!(
                            self.calculation_status.phase,
                            calculators::Phase::Preparing | calculators::Phase::Running
                        );
                    if ui
                        .add_enabled(can_control, Button::new("Pause calculations"))
                        .clicked()
                    {
                        self.calculation(path, calculators::Action::Pause, ui.ctx());
                    }
                    if ui
                        .add_enabled(can_control, Button::new("Cancel calculations"))
                        .clicked()
                    {
                        self.calculation(path, calculators::Action::Cancel, ui.ctx());
                    }
                } else if ui
                    .add_enabled(!self.busy(), Button::new("Calculate remaining PP"))
                    .clicked()
                {
                    self.calculation(path, calculators::Action::Resume, ui.ctx());
                }
            });
        }
    }

    fn account_panel(&mut self, ui: &mut Ui, path: &Path) {
        ui.separator();
        ui.strong("Account links");
        ui.label("Changed your osu! username? Link your earlier names to one account so you can browse that history together.");
        ui.add_enabled_ui(!self.busy(), |ui| {
            let mut edit = None;
            let mut remove = None;
            let mut refresh = None;
            if let Some(settings) = &self.settings {
                for account in &settings.accounts {
                    ui.push_id(account.id, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [(ui.available_width() - 302.0).max(145.0), 28.0],
                                Label::new(format!(
                                    "{} ({})  ·  {}",
                                    account.name,
                                    account.id,
                                    account.aliases.join(", ")
                                ))
                                .truncate(),
                            );
                            if ui.button("Edit link").clicked() {
                                edit = Some(account.clone());
                            }
                            if ui.button("Remove link").clicked() {
                                remove = Some(account.id);
                            }
                            if ui.button("Refresh profile").clicked() {
                                refresh = Some(account.id);
                            }
                        });
                    });
                }
            }
            if let Some(account) = edit {
                self.editing = Some(account.id);
                self.account_id = account.id.to_string();
                self.account_name = account.name;
                self.aliases = account.aliases.join("\n");
            }
            if let Some(id) = remove {
                self.account_change(path, LinkChange::Remove(id), true, ui.ctx());
            }
            if let Some(id) = refresh {
                self.refresh_account(path, id, ui.ctx());
            }
            ui.horizontal(|ui| {
                ui.add_enabled(
                    self.editing.is_none(),
                    TextEdit::singleline(&mut self.account_id)
                        .hint_text("osu! ID or profile URL")
                        .desired_width(195.0),
                )
                .on_hover_text("osu! account ID");
                ui.add(
                    TextEdit::singleline(&mut self.account_name)
                        .hint_text("Current username")
                        .desired_width(150.0),
                )
                .on_hover_text("Current username");
            });
            ui.add(
                TextEdit::multiline(&mut self.aliases)
                    .hint_text("Previous usernames, one per line")
                    .desired_width(355.0)
                    .desired_rows(2),
            )
            .on_hover_text("Previous usernames");
            ui.horizontal(|ui| {
                if ui.button("Save account link").clicked() {
                    if let Some(id) = account_id(&self.account_id) {
                        let account = players::Account {
                            id,
                            name: self.account_name.clone(),
                            aliases: self.aliases.lines().map(str::to_owned).collect(),
                        };
                        self.account_change(path, LinkChange::Save(account), true, ui.ctx());
                    } else {
                        self.error =
                            Some("Enter a numeric osu! account ID or a profile URL.".into());
                    }
                }
                if self.editing.is_some() && ui.button("Stop editing").clicked() {
                    self.clear_account_editor();
                }
                if ui
                    .add_enabled(self.undo.is_some(), Button::new("Undo link change"))
                    .clicked()
                    && let Some(change) = self.undo.clone()
                {
                    self.account_change(path, change, false, ui.ctx());
                }
            });
        });
    }

    fn recovery_panel(&mut self, ui: &mut Ui, path: &Path) {
        ui.separator();
        ui.strong("Missing beatmaps");
        ui.label("Download available sets without video. PP is calculated when the exact beatmap revision is found.");
        if !self.download_status.message.is_empty() {
            ui.label(&self.download_status.message);
        }
        if self.download_status.running {
            progress_bar(
                ui,
                self.download_status.completed + self.download_status.unavailable,
                self.download_status.total,
            );
            if ui.button("Pause download batch").clicked() {
                self.download.pause();
            }
        }
        if let Some(batch) = &self.download_status.batch {
            ui.label(format!(
                "Saved batch · {} · {}",
                batch
                    .player_label
                    .as_deref()
                    .or(batch.player.as_deref())
                    .unwrap_or("All players"),
                batch.songs
            ));
        }
        for issue in self.download_status.issues.iter().take(5) {
            ui.colored_label(ui.visuals().warn_fg_color, issue);
        }
        ui.add_enabled_ui(!self.busy(), |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.target_folder)
                        .hint_text("Destination Songs folder"),
                )
                .on_hover_text("Recovery destination");
                if ui.button("Choose destination").clicked()
                    && let Some(path) = rfd::FileDialog::new().pick_folder()
                {
                    self.target_folder = path.to_string_lossy().into_owned();
                }
            });
            if let Some((_, player)) = &self.player_filter {
                ui.checkbox(
                    &mut self.download_one_player,
                    format!("Only recover maps for {player}"),
                );
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.target_folder.trim().is_empty(),
                        Button::new("Start new batch"),
                    )
                    .clicked()
                {
                    let selection = self.recovery_selection();
                    self.recover(path, downloads::Request::New(selection), ui.ctx());
                }
                let resumable = self
                    .download_status
                    .batch
                    .as_ref()
                    .is_some_and(|b| b.resumable);
                if ui
                    .add_enabled(resumable, Button::new("Resume saved batch"))
                    .clicked()
                {
                    self.recover(path, downloads::Request::Resume, ui.ctx());
                }
            });
            let automatic = self
                .settings
                .as_ref()
                .and_then(|s| s.auto_recovery.as_ref());
            if let Some(selection) = automatic {
                ui.weak(format!(
                    "Automatic after import · {} · {}",
                    selection.player_label.as_deref().unwrap_or("All players"),
                    selection.songs
                ));
            }
            let has_automatic = automatic.is_some();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.target_folder.trim().is_empty(),
                        Button::new("Use these settings after each import"),
                    )
                    .clicked()
                {
                    self.automatic_recovery(path, Some(self.recovery_selection()), ui.ctx());
                }
                if ui
                    .add_enabled(has_automatic, Button::new("Turn off automatic recovery"))
                    .clicked()
                {
                    self.automatic_recovery(path, None, ui.ctx());
                }
            });
        });
    }
}

fn progress_bar(ui: &mut Ui, current: usize, total: usize) {
    if total > 0 {
        ui.add(
            ProgressBar::new(current as f32 / total as f32).text(format!("{current} / {total}")),
        );
    } else {
        ui.spinner();
    }
}

fn account_id(input: &str) -> Option<u64> {
    let input = input.trim();
    let id = input
        .strip_prefix("https://osu.ppy.sh/users/")
        .map(|route| route.split(['/', '?', '#']).next().unwrap_or_default())
        .unwrap_or(input)
        .parse::<u64>()
        .ok()?;
    (id > 1).then_some(id)
}
