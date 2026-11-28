use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use eframe::egui::{
    self, pos2, vec2, Align, Color32, CornerRadius, FontId, Layout, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Theme,
};
use egui_phosphor::regular;

use crate::hook::{self, Snapshot};
use crate::layout;
use crate::model::{
    available_characters, available_targets, character_tip, output_taken, source_taken, Binding,
    BoardSize, Config, Group, Key, LayoutFamily, Output,
    MouseButton, Source, ThemePref,
};
use crate::store;
use crate::theme::{self, Palette};

pub struct BlindBind {
    config: Config,
    detected_layout: LayoutFamily,
    product_name: String,
    pending: Option<Source>,
    editing: Option<usize>,
    picker_open: bool,
    capturing: bool,
    snapshot: Arc<ArcSwap<Snapshot>>,
    capture_rx: Receiver<Source>,
    tray: Option<tray_icon::TrayIcon>,
    tray_bindings: Option<tray_icon::menu::CheckMenuItem>,
    allow_close: bool,
    paint_while_hidden: bool,
    hide_on_start: bool,
    hwnd: isize,
    dark: bool,
    applied_dark: Option<bool>,
    last_poll: Instant,
    icon: Vec<u8>,
    deferred_key: Option<(Source, Instant)>,
}

impl BlindBind {
    pub fn new(cc: &eframe::CreationContext<'_>, icon: Vec<u8>) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
        cc.egui_ctx.set_fonts(fonts);
        theme::install(&cc.egui_ctx);
        let config = store::load();
        let detected = crate::detect::detect();
        let dark = match config.theme {
            ThemePref::Dark => true,
            ThemePref::Light => false,
            ThemePref::Auto => theme::system_is_dark(),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let snapshot = Arc::new(ArcSwap::from_pointee(Snapshot::default()));
        hook::start(snapshot.clone(), tx);
        let app = Self {
            config,
            detected_layout: detected.layout,
            product_name: detected.name,
            pending: None,
            editing: None,
            picker_open: false,
            capturing: false,
            snapshot,
            capture_rx: rx,
            tray: None,
            tray_bindings: None,
            allow_close: false,
            paint_while_hidden: false,
            hide_on_start: true,
            hwnd: 0,
            dark,
            applied_dark: None,
            last_poll: Instant::now(),
            icon,
            deferred_key: None,
        };
        app.publish();
        app
    }

    fn layout(&self) -> LayoutFamily {
        self.config.layout_override.unwrap_or(self.detected_layout)
    }

    fn palette(&self) -> Palette {
        Palette::from_dark(self.dark)
    }

    fn publish(&self) {
        self.snapshot.store(Arc::new(Snapshot {
            enabled: self.config.enabled,
            capturing: self.capturing,
            hwnd: self.hwnd,
            bindings: self
                .config
                .bindings
                .iter()
                .map(|binding| (binding.source, binding.target))
                .collect(),
        }));
    }

    fn save(&mut self) {
        store::save(&self.config);
        self.publish();
    }

    fn tick(&mut self, ctx: &egui::Context) {
        self.refresh_hwnd();
        self.ensure_tray();
        self.poll_tray(ctx);
        self.poll_capture();
        self.capture_from_window(ctx);
        self.take_deferred();
        self.follow_theme(ctx);
        if self.hide_on_start {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if !self.paint_while_hidden {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            self.paint_while_hidden = true;
        }
        if ctx.input(|input| input.viewport().close_requested()) && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if self.capturing {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        self.publish();
    }

    fn refresh_hwnd(&mut self) {
        if self.hwnd != 0 {
            return;
        }
        use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
        use windows::core::{w, PCWSTR};
        if let Ok(hwnd) = unsafe { FindWindowW(PCWSTR::null(), w!("Blind Bind")) } {
            self.hwnd = hwnd.0 as isize;
        }
    }

    fn follow_theme(&mut self, ctx: &egui::Context) {
        if self.config.theme == ThemePref::Auto && self.last_poll.elapsed() > Duration::from_secs(1)
        {
            self.dark = theme::system_is_dark();
            self.last_poll = Instant::now();
        }
        if self.applied_dark != Some(self.dark) {
            ctx.set_theme(if self.dark { Theme::Dark } else { Theme::Light });
            self.applied_dark = Some(self.dark);
        }
    }

    fn poll_capture(&mut self) {
        while let Ok(source) = self.capture_rx.try_recv() {
            if self.capturing {
                // The hook sees the real scan code. Numpad 3 and the number-row 3
                // are the same egui key, so a hook report replaces that guess.
                self.deferred_key = None;
                self.accept_source(source);
            }
        }
    }

    fn capture_from_window(&mut self, ctx: &egui::Context) {
        if !self.capturing {
            return;
        }
        let mut mouse = None;
        let mut key = None;
        ctx.input(|input| {
            for event in &input.events {
                match event {
                    egui::Event::Key {
                        physical_key,
                        key: logical,
                        pressed: true,
                        repeat: false,
                        ..
                    } => {
                        if key.is_none() {
                            key = source_from_egui(*physical_key, *logical);
                        }
                    }
                    egui::Event::PointerButton {
                        button,
                        pressed: true,
                        ..
                    } => {
                        let source = match button {
                            egui::PointerButton::Middle => Some(Source::Mouse(MouseButton::Middle)),
                            egui::PointerButton::Extra1 => Some(Source::Mouse(MouseButton::Back)),
                            egui::PointerButton::Extra2 => Some(Source::Mouse(MouseButton::Forward)),
                            _ => None,
                        };
                        if source.is_some() {
                            mouse = source;
                            break;
                        }
                    }
                    egui::Event::MouseWheel { delta, .. } => {
                        let source = if delta.y > 0.0 {
                            Some(Source::Mouse(MouseButton::WheelUp))
                        } else if delta.y < 0.0 {
                            Some(Source::Mouse(MouseButton::WheelDown))
                        } else if delta.x > 0.0 {
                            Some(Source::Mouse(MouseButton::WheelRight))
                        } else if delta.x < 0.0 {
                            Some(Source::Mouse(MouseButton::WheelLeft))
                        } else {
                            None
                        };
                        if source.is_some() {
                            mouse = source;
                            break;
                        }
                    }
                    _ => {}
                }
            }
        });
        if let Some(source) = mouse {
            self.deferred_key = None;
            self.accept_source(source);
            return;
        }
        if let Some(source) = key {
            let source = match source {
                Source::Key(key) => Source::Key(prefer_numpad(key)),
                other => other,
            };
            if matches!(source, Source::Key(key) if is_numpad(key)) {
                self.deferred_key = None;
                self.accept_source(source);
            } else if self.deferred_key.is_none() {
                self.deferred_key = Some((source, Instant::now()));
            }
        }
    }

    fn take_deferred(&mut self) {
        let Some((source, at)) = self.deferred_key else {
            return;
        };
        if !self.capturing {
            self.deferred_key = None;
            return;
        }
        if at.elapsed() < Duration::from_millis(80) {
            return;
        }
        self.deferred_key = None;
        self.accept_source(source);
    }

    fn accept_source(&mut self, source: Source) {
        if !self.capturing || source_taken(source, &self.config.bindings) {
            return;
        }
        let mut changed = false;
        if let Source::Mouse(MouseButton::Extra(button)) = source {
            if !self.config.extra_buttons.contains(&button) {
                self.config.extra_buttons.push(button);
                self.config.extra_buttons.sort_unstable();
                changed = true;
            }
        }
        self.pending = Some(source);
        self.editing = None;
        self.capturing = false;
        self.deferred_key = None;
        self.picker_open = true;
        if changed {
            self.save();
        }
    }

    fn ensure_tray(&mut self) {
        if self.tray.is_some() {
            return;
        }
        let Ok(icon) = tray_icon::Icon::from_rgba(self.icon.clone(), 32, 32) else {
            return;
        };
        let menu = tray_icon::menu::Menu::new();
        let bindings = tray_icon::menu::CheckMenuItem::with_id(
            "bindings",
            "Bindings",
            true,
            self.config.enabled,
            None,
        );
        let show = tray_icon::menu::MenuItem::with_id("show", "Show", true, None);
        let quit = tray_icon::menu::MenuItem::with_id("quit", "Quit", true, None);
        let _ = menu.append(&bindings);
        let _ = menu.append(&tray_icon::menu::PredefinedMenuItem::separator());
        let _ = menu.append(&show);
        let _ = menu.append(&quit);
        self.tray_bindings = Some(bindings);
        self.tray = tray_icon::TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip(Self::tray_tip(self.config.enabled))
            .with_menu(Box::new(menu))
            .build()
            .ok();
    }

    fn tray_tip(enabled: bool) -> &'static str {
        if enabled {
            "Blind Bind"
        } else {
            "Blind Bind off"
        }
    }

    fn sync_tray(&self) {
        if let Some(item) = &self.tray_bindings {
            item.set_checked(self.config.enabled);
        }
        if let Some(tray) = &self.tray {
            let _ = tray.set_tooltip(Some(Self::tray_tip(self.config.enabled)));
        }
    }

    fn poll_tray(&mut self, ctx: &egui::Context) {
        use tray_icon::menu::MenuEvent;
        use tray_icon::TrayIconEvent;

        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == "quit" {
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if event.id == "show" {
                self.hide_on_start = false;
                show_window(ctx);
            } else if event.id == "bindings" {
                if let Some(item) = &self.tray_bindings {
                    self.config.enabled = item.is_checked();
                    self.save();
                    self.sync_tray();
                }
            }
        }
        while TrayIconEvent::receiver().try_recv().is_ok() {}
    }

    fn choose_target(&mut self, target: Output) {
        let skip = self.editing;
        if output_taken(target, &self.config.bindings, skip) {
            return;
        }
        if let Some(index) = self.editing {
            if let Some(binding) = self.config.bindings.get_mut(index) {
                binding.target = target;
            }
            self.save();
            self.close_picker();
            return;
        }
        let Some(source) = self.pending else {
            return;
        };
        if source_taken(source, &self.config.bindings) {
            return;
        }
        self.config.bindings.push(Binding { source, target });
        self.save();
        self.close_picker();
    }

    fn remove_binding(&mut self, index: usize) {
        if index < self.config.bindings.len() {
            self.config.bindings.remove(index);
            if self.editing == Some(index) {
                self.close_picker();
            } else if let Some(editing) = self.editing.as_mut() {
                if *editing > index {
                    *editing -= 1;
                }
            }
            self.save();
        }
    }

    fn close_picker(&mut self) {
        self.picker_open = false;
        self.pending = None;
        self.editing = None;
    }

    fn start_add(&mut self) {
        self.capturing = true;
        self.deferred_key = None;
        self.picker_open = false;
        self.pending = None;
        self.editing = None;
        self.publish();
    }

    fn start_edit(&mut self, index: usize) {
        let Some(binding) = self.config.bindings.get(index) else {
            return;
        };
        self.pending = Some(binding.source);
        self.editing = Some(index);
        self.capturing = false;
        self.deferred_key = None;
        self.picker_open = true;
    }
}

impl eframe::App for BlindBind {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let palette = self.palette();
        let full = ui.max_rect();
        ui.painter().rect_filled(
            Rect::from_min_size(full.min, vec2(full.width(), 2.0)),
            0.0,
            palette.accent,
        );
        egui::Frame::new()
            .fill(palette.bg)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                self.header(ui, &palette);
                ui.add_space(8.0);
                self.binding_list(ui, &palette);
            });
        if self.picker_open {
            self.target_popup(ui.ctx(), &palette);
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.palette().bg.to_normalized_gamma_f32()
    }
}

impl BlindBind {
    fn header(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
            paint_mark(ui.painter(), rect, palette.accent);
            ui.label(RichText::new("Blind Bind").color(palette.text).strong().size(16.0));
            ui.label(
                RichText::new(ellipsize(&self.product_name, 28))
                    .color(palette.muted)
                    .size(13.0),
            )
            .on_hover_text(&self.product_name);
            ui.label(
                RichText::new(format!("{}   {}", self.layout().label(), self.config.size.label()))
                    .color(palette.text)
                    .size(13.0),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let theme_icon = match self.config.theme {
                    ThemePref::Auto => regular::MONITOR,
                    ThemePref::Dark => regular::MOON,
                    ThemePref::Light => regular::SUN,
                };
                let theme_tip = match self.config.theme {
                    ThemePref::Auto => "Match Windows theme",
                    ThemePref::Dark => "Dark theme",
                    ThemePref::Light => "Light theme",
                };
                if icon_button(ui, theme_icon, theme_tip, false, palette).clicked() {
                    self.config.theme = match self.config.theme {
                        ThemePref::Auto => ThemePref::Dark,
                        ThemePref::Dark => ThemePref::Light,
                        ThemePref::Light => ThemePref::Auto,
                    };
                    self.dark = match self.config.theme {
                        ThemePref::Dark => true,
                        ThemePref::Light => false,
                        ThemePref::Auto => theme::system_is_dark(),
                    };
                    self.last_poll = Instant::now();
                    self.save();
                }
                let power_tip = if self.config.enabled {
                    "Turn bindings off"
                } else {
                    "Turn bindings on"
                };
                if icon_button(ui, regular::POWER, power_tip, self.config.enabled, palette).clicked()
                {
                    self.config.enabled = !self.config.enabled;
                    self.save();
                    self.sync_tray();
                }
                let keyboard = icon_button(ui, regular::KEYBOARD, "Keyboard", false, palette);
                egui::Popup::menu(&keyboard).show(|ui| {
                    ui.set_min_width(220.0);
                    self.layout_popup(ui, palette);
                });
            });
        });
    }

    fn layout_popup(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let auto = self.config.layout_override.is_none();
            if text_chip(ui, "Auto", auto, palette).on_hover_text("Use the Windows layout").clicked()
            {
                self.config.layout_override = None;
                self.save();
            }
            for layout in LayoutFamily::all() {
                let selected = self.config.layout_override == Some(*layout);
                if text_chip(ui, layout.label(), selected, palette).clicked() {
                    self.config.layout_override = Some(*layout);
                    self.save();
                }
            }
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for size in BoardSize::all() {
                let selected = self.config.size == *size;
                if text_chip(ui, size.label(), selected, palette)
                    .on_hover_text(size.tip())
                    .clicked()
                {
                    self.config.size = *size;
                    self.save();
                }
            }
        });
    }

    fn binding_list(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        card(palette).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(ui.available_height());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if add_button(ui, self.capturing, palette).clicked() {
                    if self.capturing {
                        self.capturing = false;
                        self.deferred_key = None;
                    } else {
                        self.start_add();
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                }
                if self.capturing {
                    ui.label(
                        RichText::new("Press a key or mouse button")
                            .color(palette.text)
                            .size(14.0),
                    );
                }
            });
            ui.add_space(10.0);
            let bindings = self.config.bindings.clone();
            let layout = self.layout();
            let width = ui.available_width();
            let mut edit = None;
            let mut remove = None;
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(width);
                    if bindings.is_empty() && !self.capturing {
                        ui.label(
                            RichText::new("No bindings yet")
                                .color(palette.muted)
                                .size(13.0),
                        );
                        return;
                    }
                    for (index, binding) in bindings.iter().enumerate() {
                        match binding_row(ui, binding, layout, palette) {
                            RowAction::Edit => edit = Some(index),
                            RowAction::Delete => remove = Some(index),
                            RowAction::None => {}
                        }
                        ui.add_space(6.0);
                    }
                });
            if let Some(index) = remove {
                self.remove_binding(index);
            } else if let Some(index) = edit {
                self.start_edit(index);
            }
        });
    }

    fn target_popup(&mut self, ctx: &egui::Context, palette: &Palette) {
        let layout = self.layout();
        let current = self.editing.and_then(|index| {
            self.config
                .bindings
                .get(index)
                .map(|binding| binding.target)
        });
        let keys = self.picker_keys();
        let characters = self.picker_characters();
        let mut chosen = None;
        let mut dismiss = false;
        let response = egui::Modal::new(egui::Id::unique("blind-bind-targets"))
            .frame(card(palette))
            .show(ctx, |ui| {
                ui.set_min_size(vec2(460.0, 280.0));
                ui.set_max_width(620.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if let Some(source) = self.pending {
                        let (legend, tip) = source_text(source, layout);
                        let _ = keycap(ui, &legend, &tip, chip_width(&legend), 32.0, true, palette);
                        icon_label(ui, regular::ARROW_RIGHT, palette.accent, 16.0);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, regular::X, "Close", false, palette).clicked() {
                            dismiss = true;
                        }
                    });
                });
                ui.add_space(8.0);
                if keys.is_empty() && characters.is_empty() {
                    ui.label(RichText::new("No keys left").color(palette.muted).size(13.0));
                    return;
                }
                let width = ui.available_width();
                ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    ui.set_width(width);
                    if !characters.is_empty() {
                        ui.horizontal(|ui| {
                            marker(ui, regular::TRANSLATE, "Characters from other layouts", 22.0, palette);
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                            for ch in &characters {
                                let legend = ch.to_string();
                                let tip = character_tip(*ch);
                                let selected = current == Some(Output::Char(*ch));
                                if keycap(ui, &legend, tip, 40.0, 40.0, selected, palette).clicked() {
                                    chosen = Some(Output::Char(*ch));
                                }
                            }
                        });
                        ui.add_space(8.0);
                    }
                    for group in Group::all() {
                        let group_keys: Vec<Key> = keys
                            .iter()
                            .copied()
                            .filter(|key| key.group() == *group)
                            .collect();
                        if group_keys.is_empty() {
                            continue;
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            marker(ui, group_icon(*group), group.tip(), 22.0, palette);
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                            for key in group_keys {
                                let legend = layout::legend(key, layout);
                                let tip = layout::tip(key, layout);
                                let selected = current == Some(Output::Key(key));
                                if keycap(ui, legend, tip, 52.0, 40.0, selected, palette).clicked() {
                                    chosen = Some(Output::Key(key));
                                }
                            }
                        });
                    }
                });
            });
        if let Some(target) = chosen {
            self.choose_target(target);
        } else if dismiss || response.should_close() {
            self.close_picker();
        }
    }

    fn picker_keys(&self) -> Vec<Key> {
        let editing = self.editing;
        let bindings: Vec<Binding> = self
            .config
            .bindings
            .iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != editing)
            .map(|(_, binding)| binding.clone())
            .collect();
        available_targets(self.layout(), self.config.size, &bindings)
    }

    fn picker_characters(&self) -> Vec<char> {
        let editing = self.editing;
        let bindings: Vec<Binding> = self
            .config
            .bindings
            .iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != editing)
            .map(|(_, binding)| binding.clone())
            .collect();
        available_characters(self.layout(), &bindings)
    }

}

enum RowAction {
    None,
    Edit,
    Delete,
}

fn binding_row(
    ui: &mut egui::Ui,
    binding: &Binding,
    layout: LayoutFamily,
    palette: &Palette,
) -> RowAction {
    let mut action = RowAction::None;
    egui::Frame::new()
        .fill(palette.key)
        .stroke(Stroke::new(1.0, palette.key_line))
        .corner_radius(6)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.vertical(|ui| {
                    ui.add_space(1.0);
                    let (legend, tip) = source_text(binding.source, layout);
                    let _ = keycap(ui, &legend, &tip, chip_width(&legend), 32.0, false, palette);
                });
                ui.vertical(|ui| {
                    ui.add_space(9.0);
                    icon_label(ui, regular::ARROW_RIGHT, palette.accent, 16.0);
                });
                ui.vertical(|ui| {
                    ui.add_space(1.0);
                    let (legend, tip) = output_text(binding.target, layout);
                    let _ = keycap(ui, &legend, &tip, chip_width(&legend), 32.0, false, palette);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if icon_button(ui, regular::TRASH, "Remove binding", false, palette).clicked() {
                        action = RowAction::Delete;
                    }
                    if icon_button(ui, regular::PENCIL_SIMPLE, "Change key", false, palette).clicked()
                    {
                        action = RowAction::Edit;
                    }
                });
            });
        });
    action
}

fn add_button(ui: &mut egui::Ui, listening: bool, palette: &Palette) -> egui::Response {
    let label = if listening { "Listening" } else { "Add a key" };
    let icon = if listening {
        regular::CROSSHAIR
    } else {
        regular::PLUS
    };
    let tip = if listening { "Cancel" } else { "Add a key" };
    let (rect, response) = ui.allocate_exact_size(vec2(148.0, 34.0), Sense::click());
    let hot = listening || response.hovered();
    let fill = if hot { palette.accent } else { palette.key };
    let text_color = if hot { palette.on_accent } else { palette.text };
    let stroke = if hot {
        Stroke::NONE
    } else {
        Stroke::new(1.0, palette.key_line)
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(7),
        fill,
        stroke,
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(18.0, 18.0));
    icon_in(ui, icon, icon_rect, text_color, 16.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(14.0), text_color);
    ui.painter().galley(
        pos2(rect.left() + 36.0, rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
    response.on_hover_text(tip)
}

fn chip_width(legend: &str) -> f32 {
    (legend.chars().count() as f32 * 9.0 + 20.0).clamp(48.0, 120.0)
}

fn show_window(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}

fn fit_range(value: f32, min: f32, max: f32) -> f32 {
    if !value.is_finite() {
        return min;
    }
    let lo = min.min(max);
    let hi = min.max(max);
    value.clamp(lo, hi)
}

fn card(palette: &Palette) -> egui::Frame {
    egui::Frame::new()
        .fill(palette.panel)
        .stroke(Stroke::new(1.0, palette.line))
        .corner_radius(8)
        .inner_margin(egui::Margin::same(10))
}

fn keycap(
    ui: &mut egui::Ui,
    legend: &str,
    tip: &str,
    width: f32,
    height: f32,
    selected: bool,
    palette: &Palette,
) -> egui::Response {
    let width = width.round().max(1.0);
    let height = height.round().max(1.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let fill = if selected {
        palette.selected
    } else if response.hovered() {
        palette.key_hover
    } else {
        palette.key
    };
    let stroke = if selected || response.hovered() {
        Stroke::new(1.6, palette.accent)
    } else {
        Stroke::new(1.0, palette.key_line)
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(5),
        fill,
        stroke,
        StrokeKind::Inside,
    );
    let chars = legend.chars().count().max(1);
    let font_size = match chars {
        1 => height * 0.46,
        2 => height * 0.36,
        3 => height * 0.30,
        _ => fit_range(height * 0.42 / (chars as f32 * 0.28), 8.0, height * 0.34),
    };
    let color = palette.key_text;
    let galley = ui.painter().layout_no_wrap(legend.to_owned(), FontId::proportional(font_size), color);
    ui.painter().galley(rect.center() - galley.size() * 0.5, galley, color);
    response.on_hover_text(tip)
}

fn icon_button(
    ui: &mut egui::Ui,
    icon: &str,
    tip: &str,
    active: bool,
    palette: &Palette,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    if active || response.hovered() {
        let fill = if active { palette.accent } else { palette.key_hover };
        ui.painter().rect(
            rect,
            CornerRadius::same(7),
            fill,
            Stroke::NONE,
            StrokeKind::Inside,
        );
    }
    let color = if active { palette.on_accent } else { palette.text };
    icon_in(ui, icon, rect, color, 18.0);
    response.on_hover_text(tip)
}

fn marker(ui: &mut egui::Ui, icon: &str, tip: &str, size: f32, palette: &Palette) {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    icon_in(ui, icon, rect, palette.muted, size * 0.55);
    response.on_hover_text(tip);
}

fn icon_label(ui: &mut egui::Ui, icon: &str, color: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    icon_in(ui, icon, rect, color, size);
}

fn icon_in(ui: &mut egui::Ui, icon: &str, rect: Rect, color: Color32, size: f32) {
    let galley = ui.painter().layout_no_wrap(icon.to_owned(), FontId::proportional(size), color);
    ui.painter().galley(rect.center() - galley.size() * 0.5, galley, color);
}

fn text_chip(ui: &mut egui::Ui, text: &str, selected: bool, palette: &Palette) -> egui::Response {
    let width = (text.len() as f32 * 7.4 + 18.0).max(42.0);
    keycap(ui, text, text, width, 28.0, selected, palette)
}

fn is_numpad(key: Key) -> bool {
    matches!(
        key,
        Key::Num0
            | Key::Num1
            | Key::Num2
            | Key::Num3
            | Key::Num4
            | Key::Num5
            | Key::Num6
            | Key::Num7
            | Key::Num8
            | Key::Num9
            | Key::NumPlus
            | Key::NumMinus
            | Key::NumMultiply
            | Key::NumDivide
            | Key::NumDot
            | Key::NumEnter
            | Key::NumLock
    )
}

fn prefer_numpad(key: Key) -> Key {
    let down = |vk: i32| unsafe {
        windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk) as u16 & 0x8000 != 0
    };
    match key {
        Key::D0 if down(0x60) => Key::Num0,
        Key::D1 if down(0x61) => Key::Num1,
        Key::D2 if down(0x62) => Key::Num2,
        Key::D3 if down(0x63) => Key::Num3,
        Key::D4 if down(0x64) => Key::Num4,
        Key::D5 if down(0x65) => Key::Num5,
        Key::D6 if down(0x66) => Key::Num6,
        Key::D7 if down(0x67) => Key::Num7,
        Key::D8 if down(0x68) => Key::Num8,
        Key::D9 if down(0x69) => Key::Num9,
        Key::Minus if down(0x6D) => Key::NumMinus,
        Key::Slash if down(0x6F) => Key::NumDivide,
        Key::Period if down(0x6E) => Key::NumDot,
        other => other,
    }
}

fn source_from_egui(physical: Option<egui::Key>, logical: egui::Key) -> Option<Source> {
    let key = physical.unwrap_or(logical);
    from_egui_key(key).map(Source::Key)
}

fn from_egui_key(key: egui::Key) -> Option<Key> {
    use egui::Key as G;
    Some(match key {
        G::ArrowDown => Key::Down,
        G::ArrowLeft => Key::Left,
        G::ArrowRight => Key::Right,
        G::ArrowUp => Key::Up,
        G::Escape => Key::Escape,
        G::Tab => Key::Tab,
        G::Backspace => Key::Backspace,
        G::Enter => Key::Enter,
        G::Space => Key::Space,
        G::Insert => Key::Insert,
        G::Delete => Key::Delete,
        G::Home => Key::Home,
        G::End => Key::End,
        G::PageUp => Key::PageUp,
        G::PageDown => Key::PageDown,
        G::Comma => Key::Comma,
        G::Backslash => Key::Backslash,
        G::Slash => Key::Slash,
        G::OpenBracket => Key::LBracket,
        G::CloseBracket => Key::RBracket,
        G::Backtick => Key::Grave,
        G::Minus => Key::Minus,
        G::Period => Key::Period,
        G::Plus => Key::NumPlus,
        G::Equals => Key::Equal,
        G::Semicolon => Key::Semicolon,
        G::Quote => Key::Quote,
        G::Num0 => Key::D0,
        G::Num1 => Key::D1,
        G::Num2 => Key::D2,
        G::Num3 => Key::D3,
        G::Num4 => Key::D4,
        G::Num5 => Key::D5,
        G::Num6 => Key::D6,
        G::Num7 => Key::D7,
        G::Num8 => Key::D8,
        G::Num9 => Key::D9,
        G::A => Key::A,
        G::B => Key::B,
        G::C => Key::C,
        G::D => Key::D,
        G::E => Key::E,
        G::F => Key::F,
        G::G => Key::G,
        G::H => Key::H,
        G::I => Key::I,
        G::J => Key::J,
        G::K => Key::K,
        G::L => Key::L,
        G::M => Key::M,
        G::N => Key::N,
        G::O => Key::O,
        G::P => Key::P,
        G::Q => Key::Q,
        G::R => Key::R,
        G::S => Key::S,
        G::T => Key::T,
        G::U => Key::U,
        G::V => Key::V,
        G::W => Key::W,
        G::X => Key::X,
        G::Y => Key::Y,
        G::Z => Key::Z,
        G::F1 => Key::F1,
        G::F2 => Key::F2,
        G::F3 => Key::F3,
        G::F4 => Key::F4,
        G::F5 => Key::F5,
        G::F6 => Key::F6,
        G::F7 => Key::F7,
        G::F8 => Key::F8,
        G::F9 => Key::F9,
        G::F10 => Key::F10,
        G::F11 => Key::F11,
        G::F12 => Key::F12,
        G::F13 => Key::F13,
        G::F14 => Key::F14,
        G::F15 => Key::F15,
        G::F16 => Key::F16,
        G::F17 => Key::F17,
        G::F18 => Key::F18,
        G::F19 => Key::F19,
        G::F20 => Key::F20,
        G::F21 => Key::F21,
        G::F22 => Key::F22,
        G::F23 => Key::F23,
        G::F24 => Key::F24,
        G::BrowserBack => Key::BrowserBack,
        G::BrowserForward => Key::BrowserForward,
        G::BrowserRefresh => Key::BrowserRefresh,
        G::BrowserSearch => Key::BrowserSearch,
        G::BrowserHome => Key::BrowserHome,
        G::BrowserFavorites => Key::BrowserFavorites,
        G::BrowserStop => Key::BrowserStop,
        G::MediaPlayPause => Key::MediaPlay,
        G::MediaTrackNext => Key::MediaNext,
        G::MediaTrackPrevious => Key::MediaPrev,
        G::MediaStop => Key::MediaStop,
        G::AudioVolumeMute => Key::VolumeMute,
        G::AudioVolumeDown => Key::VolumeDown,
        G::AudioVolumeUp => Key::VolumeUp,
        G::LaunchMail => Key::Mail,
        G::LaunchApp1 => Key::App1,
        G::LaunchApp2 => Key::App2,
        G::ShiftLeft => Key::LShift,
        G::ShiftRight => Key::RShift,
        G::ControlLeft => Key::LCtrl,
        G::ControlRight => Key::RCtrl,
        G::AltLeft => Key::LAlt,
        G::AltRight => Key::RAlt,
        G::SuperLeft => Key::LWin,
        G::SuperRight => Key::RWin,
        G::IntlBackslash => Key::IntlBackslash,
        G::CapsLock => Key::Caps,
        G::NumLock => Key::NumLock,
        G::ScrollLock => Key::Scroll,
        G::PrintScreen => Key::Print,
        G::Pause => Key::Pause,
        G::Menu => Key::Menu,
        _ => return None,
    })
}

fn output_text(output: Output, layout: LayoutFamily) -> (String, String) {
    match output {
        Output::Key(key) => (
            layout::legend(key, layout).to_string(),
            layout::tip(key, layout).to_string(),
        ),
        Output::Char(ch) => (ch.to_string(), character_tip(ch).to_string()),
    }
}

fn source_text(source: Source, layout: LayoutFamily) -> (String, String) {
    match source {
        Source::Key(key) => (
            layout::legend(key, layout).to_string(),
            layout::tip(key, layout).to_string(),
        ),
        Source::Mouse(button) => (button.legend(), button.tip()),
    }
}

fn group_icon(group: Group) -> &'static str {
    match group {
        Group::Function => regular::FUNCTION,
        Group::Nav => regular::COMPASS,
        Group::Arrows => regular::ARROWS_OUT_CARDINAL,
        Group::Numpad => regular::GRID_FOUR,
        Group::Extended => regular::SPARKLE,
        Group::Media => regular::SPEAKER_HIGH,
    }
}

fn paint_mark(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(2.1, color);
    let center = rect.center();
    let span = rect.height() * 0.22;
    for shift in [0.0, span * 0.9] {
        let x = center.x - span * 0.15 + shift;
        painter.line_segment([pos2(x - span, center.y - span), pos2(x, center.y)], stroke);
        painter.line_segment([pos2(x, center.y), pos2(x - span, center.y + span)], stroke);
    }
}

fn ellipsize(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    let trimmed: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{trimmed}…")
}

pub fn app_icon(size: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let side = size as i32;
    let radius = side / 6;
    let margin = side / 12;
    for y in 0..side {
        for x in 0..side {
            if !inside_round_rect(x, y, margin, side - margin, radius) {
                continue;
            }
            let index = ((y as u32 * size + x as u32) * 4) as usize;
            pixels[index] = 0x17;
            pixels[index + 1] = 0x17;
            pixels[index + 2] = 0x1A;
            pixels[index + 3] = 255;
            if chevron(x, y, side, side / 2 - side / 14) || chevron(x, y, side, side / 2 + side / 10) {
                pixels[index] = 0xF5;
                pixels[index + 1] = 0xC4;
                pixels[index + 2] = 0x00;
            }
        }
    }
    pixels
}

fn inside_round_rect(x: i32, y: i32, min: i32, max: i32, radius: i32) -> bool {
    if x < min || y < min || x >= max || y >= max {
        return false;
    }
    let cx = if x < min + radius {
        min + radius
    } else if x >= max - radius {
        max - radius - 1
    } else {
        x
    };
    let cy = if y < min + radius {
        min + radius
    } else if y >= max - radius {
        max - radius - 1
    } else {
        y
    };
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= radius * radius
}

fn chevron(x: i32, y: i32, side: i32, origin_x: i32) -> bool {
    let mid = side / 2;
    let arm = side / 5;
    let thickness = (side / 18).max(2);
    let dx = x - origin_x;
    let dy = (y - mid).abs();
    dy <= arm && (dx - (arm - dy)).abs() <= thickness && dx >= -thickness
}
