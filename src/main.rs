#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod browser;
mod diagram;
mod document;
mod frame;
mod instance;
mod launch;
mod markdown;
mod settings;
mod ui;
mod update;

fn main() -> eframe::Result {
    if launch::version_requested() {
        println!("ikmdview {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let launch = launch::from_args();
    let incoming = match instance::attach(&launch) {
        instance::Role::Forwarded => return Ok(()),
        instance::Role::Primary(incoming) => incoming,
    };
    let icon = std::sync::Arc::new(egui::IconData {
        rgba: include_bytes!("../assets/icon-64.rgba").to_vec(),
        width: 64,
        height: 64,
    });
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("IkMdView")
            .with_app_id("IkMdView")
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([480.0, 320.0])
            .with_decorations(false)
            .with_icon(icon),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "IkMdView",
        options,
        Box::new(move |cc| {
            Ok(Box::new(app::App::new(
                cc,
                launch.files,
                launch.notice,
                incoming,
            )))
        }),
    )
}
