#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod effects;
mod engine;
mod io;
mod tools;
mod ui;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    env_logger::init();

    let mut startup_files: Vec<PathBuf> = Vec::new();
    let mut auto_screenshot: Option<PathBuf> = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--screenshot" {
            if let Some(out) = args.next() {
                auto_screenshot = Some(PathBuf::from(out));
            }
        } else {
            let p = PathBuf::from(arg);
            if p.exists() {
                startup_files.push(p);
            }
        }
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("PaintIt — TPX")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([900.0, 600.0])
        .with_drag_and_drop(true);

    if let Some(icon) = ui::load_window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "PaintIt",
        options,
        Box::new(move |cc| Ok(Box::new(app::PaintItApp::new(cc, startup_files, auto_screenshot)))),
    )
}
