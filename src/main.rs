#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod detect;
mod hook;
mod layout;
mod model;
mod store;
mod theme;
mod ui;

fn main() -> eframe::Result {
    if !detect::claim_single_instance() {
        return Ok(());
    }
    let icon = ui::app_icon(32);
    let window_icon = ui::app_icon(64);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Blind Bind")
            .with_visible(false)
            .with_inner_size([720.0, 560.0])
            .with_min_inner_size([520.0, 400.0])
            .with_icon(std::sync::Arc::new(egui::IconData {
                rgba: window_icon,
                width: 64,
                height: 64,
            })),
        ..Default::default()
    };
    eframe::run_native(
        "Blind Bind",
        options,
        Box::new(|cc| Ok(Box::new(ui::BlindBind::new(cc, icon)))),
    )
}
