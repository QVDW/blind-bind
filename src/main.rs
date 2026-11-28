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
    let icon = ui::app_icon(64);
    let window_icon = ui::app_icon(256);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Blind-Binder")
            .with_visible(false)
            .with_inner_size([980.0, 740.0])
            .with_min_inner_size([720.0, 560.0])
            .with_icon(std::sync::Arc::new(egui::IconData {
                rgba: window_icon,
                width: 256,
                height: 256,
            })),
        ..Default::default()
    };
    eframe::run_native(
        "Blind-Binder",
        options,
        Box::new(|cc| Ok(Box::new(ui::BlindBind::new(cc, icon)))),
    )
}
