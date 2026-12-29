//! ZMK Forge — Pure-Rust GUI ZMK config editor, compiler, flasher, and Studio live client.

mod app;
mod theme;
mod undo;
mod views;

use std::path::PathBuf;

use app::ZmkForgeApp;
use eframe::{NativeOptions, Renderer};
use egui::ViewportBuilder;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let startup_path = std::env::args().nth(1).map(PathBuf::from).or_else(|| {
        let bundled = PathBuf::from("fixtures/corne-split");
        bundled.is_dir().then_some(bundled)
    });

    let options = NativeOptions {
        renderer: Renderer::Glow,
        viewport: ViewportBuilder::default()
            .with_title("ZMK Forge")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1024.0, 680.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ZMK Forge",
        options,
        Box::new(move |cc| Ok(Box::new(ZmkForgeApp::new(cc, startup_path)))),
    )
}
