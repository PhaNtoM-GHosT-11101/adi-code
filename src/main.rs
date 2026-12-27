//! ADI Code — Fast, low-RAM native Rust desktop IDE for LeetCode.

mod ai;
mod api;
mod app;
mod cache;
mod config;
mod editor;
mod html;
mod images;
mod log;
mod models;
mod snippets;
mod syntax;
mod terminal;
mod theme;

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
        // Prevent Wayland/Hyprland eglSwapBuffers frame-callback stalls that trigger ANR dialogs.
        vsync: false,
        ..Default::default()
    };

    eframe::run_native(
        "ADI Code",
        options,
        Box::new(|cc| Ok(Box::new(AdiCodeApp::new(cc)))),
    )
}
