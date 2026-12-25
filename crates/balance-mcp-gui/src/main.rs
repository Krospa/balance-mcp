//! The balance-mcp desktop app.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod builder;
mod document;
mod jobs;
mod king;
mod liquid;
mod notch;
mod quips;
mod soft;
mod stage;
mod text;
mod theme;
mod titlebar;
mod views;

use eframe::egui;

fn main() -> eframe::Result {
    let icon = egui::IconData {
        rgba: stage::icon(64),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([900.0, 600.0])
            .with_decorations(titlebar::NATIVE)
            .with_icon(icon),
        ..Default::default()
    };
    let start = |cc: &eframe::CreationContext<'_>| -> Result<Box<dyn eframe::App>, _> {
        theme::apply(&cc.egui_ctx);
        let prefs = cc
            .storage
            .and_then(|s| eframe::get_value(s, eframe::APP_KEY))
            .unwrap_or_default();
        let file = std::env::args_os().nth(1).map(Into::into);
        Ok(Box::new(app::App::new(prefs, file)))
    };
    eframe::run_native("balance-mcp", options, Box::new(start))
}
