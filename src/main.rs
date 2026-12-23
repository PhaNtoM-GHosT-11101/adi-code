mod api;
mod app;
mod cache;
mod config;
mod editor;
mod html;
mod images;
mod models;
mod syntax;
mod theme;
mod terminal;

use app::AdiCodeApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("ADI Code")
            .with_app_id("adi-code")
            .with_transparent(true)
            .with_inner_size([1460.0, 900.0])
            .with_min_inner_size([720.0, 480.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "ADI Code",
        options,
        Box::new(|cc| Ok(Box::new(AdiCodeApp::new(cc)))),
    )
}
