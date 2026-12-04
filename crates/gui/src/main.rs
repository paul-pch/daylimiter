#![cfg_attr(windows, windows_subsystem = "windows")]
//! daypoints desktop app.

mod app;
mod color;
mod fmt;
mod icons;
mod theme;
mod views;
mod watch;

use daypoints_core::Store;

fn main() -> eframe::Result {
    let store = match Store::from_env() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("daypoints: {e}");
            std::process::exit(1);
        }
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("daypoints")
            .with_inner_size([440.0, 760.0])
            .with_min_inner_size([360.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "daypoints",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::App::new(store, &cc.egui_ctx)))
        }),
    )
}
