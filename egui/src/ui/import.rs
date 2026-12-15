use super::{Advanced, Explorer, Ui};
use crate::migration::{self, Mode};
use std::path::Path;

impl Explorer {
    pub(super) fn import_controls(&mut self, ui: &mut Ui, blocked: bool) {
        if self.custom || !cfg!(windows) || self.prefs.path.is_none() {
            return;
        }
        if let Some(installed) = migration::installed_root() {
            self.import_panel(ui, blocked, &installed);
        }
    }

    pub(crate) fn import_panel(&mut self, ui: &mut Ui, blocked: bool, installed: &Path) {
        let mut request = None;
        ui.collapsing("Import from the installed Tauri app", |ui| {
            if let Some(report) = &self.prefs.migration {
                ui.label(format!("Last import · {}", report.summary()));
            }
            ui.label("Merge new saved searches and retry goals from the installed app. Your native names, notes and progress take priority.");
            ui.add_enabled_ui(!blocked, |ui| {
                if self.desk.confirm_import {
                    ui.label("Replace native filters, display and replay settings? A backup will be saved beside your native settings. Searches and retries will still be merged.");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Back up and import").clicked() {
                            request = Some(Mode::UseInstalled);
                        }
                        if ui.button("Cancel").clicked() {
                            self.desk.confirm_import = false;
                        }
                    });
                } else {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Merge searches and retries").clicked() {
                            request = Some(Mode::Merge);
                        }
                        if ui.button("Use Tauri settings too…").clicked() {
                            self.desk.confirm_import = true;
                        }
                    });
                }
            });
            if self.prefs.recovery_suggested {
                ui.label("Automatic downloads were enabled in Tauri. Check the destination under Missing beatmaps before enabling them here.");
            }
        });
        if let Some(mode) = request {
            self.desk.confirm_import = false;
            if let Err(error) = self.import_installed(installed, mode) {
                self.desk.message = Some(format!("Import paused. {error}"));
            }
        }
    }

    fn import_installed(&mut self, installed: &Path, mode: Mode) -> Result<(), String> {
        self.try_save_preferences()?;
        let home = self
            .prefs
            .path
            .as_deref()
            .and_then(Path::parent)
            .ok_or("No native settings folder is available.")?;
        let imported = migration::manual(home, installed, mode)?;
        self.prefs = imported.prefs;
        self.retries = imported.retries;
        self.desk.reassign = true;
        self.desk.message = self.prefs.migration.as_ref().map(|r| r.summary());
        if mode == Mode::UseInstalled {
            self.media.apply_preferences(imported.media);
            self.tools.set_recovery_folder(&self.prefs.recovery_folder);
            self.romanized = self.prefs.romanized;
            self.analysis.metric = self.prefs.metric;
            if let Some(search) = &self.prefs.current
                && let Some(r) = &self.results
            {
                match search.apply(&r.data) {
                    Ok(filter) => self.filter = filter,
                    Err(_) => {
                        self.filter = search.filter.clone();
                        self.filter.account = None;
                        let name = self.prefs.keep_unavailable(search.clone());
                        self.desk.message = Some(format!(
                            "Player missing or ambiguous. Showing all players. Find “{name}” in Saved searches."
                        ));
                        self.try_save_preferences()?;
                    }
                }
                self.desk.advanced = self.filter.extra != Advanced::default();
            }
        }
        Ok(())
    }
}
