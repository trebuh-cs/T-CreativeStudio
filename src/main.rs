#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod effects;
mod engine;
mod io;
mod studio3d;
mod tools;
mod ui;
mod video;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    env_logger::init();

    let mut startup_files: Vec<PathBuf> = Vec::new();
    let mut auto_screenshot: Option<PathBuf> = None;
    let mut startup_overlays: Vec<String> = Vec::new();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--screenshot" {
            if let Some(out) = args.next() {
                auto_screenshot = Some(PathBuf::from(out));
            }
        } else if arg == "--studio" {
            if let Some(s) = args.next() {
                startup_overlays.push(s.to_string_lossy().to_ascii_lowercase());
            }
        } else {
            let p = PathBuf::from(arg);
            if p.exists() {
                startup_files.push(p);
            }
        }
    }

    // Open on the Main / Primary Monitor the first time, then reopen on the exact monitor & position last used!
    let startup_cfg = io::AppConfig::load();
    let (win_pos, win_size, win_max) = io::resolve_initial_window_rect(&startup_cfg);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("T-CreativeStudio — TPX")
        .with_position(win_pos)
        .with_inner_size(win_size)
        .with_min_inner_size([900.0, 600.0])
        .with_maximized(win_max)
        .with_drag_and_drop(true);

    if let Some(icon) = ui::load_window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        persist_window: false, // Managed cleanly by AppConfig with monitor-disconnect safety!
        ..Default::default()
    };

    eframe::run_native(
        "T-CreativeStudio",
        options,
        Box::new(move |cc| {
            let mut app = app::PaintItApp::new(cc, startup_files, auto_screenshot);
            for ov in startup_overlays {
                match ov.as_str() {
                    "video" => app.toggle_video_overlay(),
                    "3d" => app.toggle_3d_overlay(),
                    "audio" => app.show_audio_popout = true,
                    "all" => {
                        app.toggle_video_overlay();
                        app.toggle_3d_overlay();
                    }
                    _ => {}
                }
            }
            Ok(Box::new(app))
        }),
    )
}
