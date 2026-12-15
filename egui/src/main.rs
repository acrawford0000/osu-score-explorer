#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod catalog;
mod query;
mod session;
mod ui;

use eframe::egui;
use std::path::PathBuf;

fn library_path() -> PathBuf {
    std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            directories::BaseDirs::new()
                .map(|base| base.data_local_dir().to_path_buf())
                .unwrap_or_default()
                .join("dev.score-explorer.desktop/library.sqlite")
        })
}

fn main() -> eframe::Result {
    let path = library_path();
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
            ui::style(&cc.egui_ctx);
            Ok(Box::new(session::Explorer::new(path, &cc.egui_ctx)))
        }),
    )
}

#[cfg(test)]
mod tests;
