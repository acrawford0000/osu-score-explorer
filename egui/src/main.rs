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

fn launch_args(
    args: impl Iterator<Item = std::ffi::OsString>,
) -> (Option<PathBuf>, bool, Option<bool>) {
    let mut path = None;
    let mut retry = false;
    let mut cards = None;
    for arg in args {
        if arg == "--retry-list" {
            retry = true;
        } else if arg == "--cards" {
            cards = Some(true);
        } else if arg == "--table" {
            cards = Some(false);
        } else if path.is_none() {
            path = Some(PathBuf::from(arg));
        }
    }
    (path, retry, cards)
}

fn launch_options() -> (PathBuf, Preferences, bool, bool, Option<String>) {
    let (path, retry, cards) = launch_args(std::env::args_os().skip(1));
    if let Some(path) = path {
        let prefs = Preferences {
            cards: cards.unwrap_or_default(),
            ..Default::default()
        };
        return (path, prefs, true, retry, None);
    }
    let (mut prefs, warning) = match Preferences::home().map(|root| {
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
    if let Some(cards) = cards {
        prefs.cards = cards;
    }
    let path = library_tools::native_path()
        .filter(|p| prefs.native && p.is_file())
        .or_else(library_tools::installed_path)
        .unwrap_or_default();
    (path, prefs, false, retry, warning)
}

fn main() -> eframe::Result {
    // Exercise the packaged GUI without reading profiles, migration data or real scores.
    let smoke_test = std::env::args_os().skip(1).any(|arg| arg == "--smoke-test");
    let (path, prefs, custom, retry, warning) = if smoke_test {
        (PathBuf::new(), Preferences::default(), true, false, None)
    } else {
        launch_options()
    };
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
            app.smoke_test = smoke_test;
            app.desk.message = warning;
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests;
