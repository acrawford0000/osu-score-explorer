#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod analysis;
mod catalog;
mod library_tools;
mod media;
mod migration;
mod preferences;
mod query;
mod retry;
mod session;
mod ui;

use eframe::egui;
use std::path::PathBuf;

use preferences::Preferences;

fn launch_options() -> (PathBuf, Preferences, bool, bool, Option<String>) {
    let retry = std::env::args_os().skip(1).any(|s| s == "--retry-list");
    if let Some(path) = std::env::args_os().skip(1).find(|s| s != "--retry-list") {
        return (path.into(), Preferences::default(), true, retry, None);
    }
    let (prefs, warning) = match Preferences::home().map(|root| {
        if cfg!(windows)
            && let Some(installed) = migration::installed_root()
        {
            migration::first_launch(&root, &installed)
        } else {
            Preferences::open(&root.join("settings.json")).map(|prefs| (prefs, None))
        }
    }) {
        Some(Ok(loading)) => loading,
        Some(Err(e)) => (Preferences::default(), Some(e)),
        None => (
            Preferences::default(),
            Some("No user data directory is available.".into()),
        ),
    };
    let path = library_tools::native_path()
        .filter(|p| prefs.native && p.is_file())
        .or_else(library_tools::installed_path)
        .unwrap_or_default();
    (path, prefs, false, retry, warning)
}

fn main() -> eframe::Result {
    let (path, prefs, custom, retry, warning) = launch_options();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1320.0, 830.0])
            .with_min_inner_size([1000.0, 660.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../src-tauri/icons/icon.png"))
                    .unwrap_or_default(),
            ),
        ..Default::default()
    };
    eframe::run_native(
        "Score Explorer  ·  Native preview",
        options,
        Box::new(move |cc| {
            ui::apply_theme(&cc.egui_ctx, prefs.theme);
            let mut app = session::Explorer::start(path, &cc.egui_ctx, prefs, custom, retry);
            app.desk.message = warning;
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests;
