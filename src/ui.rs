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
    picker_query: String,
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
    logo: Option<egui::TextureHandle>,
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
            picker_query: String::new(),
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
            logo: None,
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
        if crate::detect::session_ending() {
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if ctx.input(|input| input.viewport().close_requested()) && !self.allow_close {
            self.hide_to_background(ctx);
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
        if let Ok(hwnd) = unsafe { FindWindowW(PCWSTR::null(), w!("Blind-Binder")) } {
            self.hwnd = hwnd.0 as isize;
            crate::detect::arm_session_watch(self.hwnd);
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
        self.picker_query.clear();
        self.picker_open = true;
        if changed {
            self.save();
        }
    }

    fn ensure_tray(&mut self) {
        if self.tray.is_some() {
            return;
        }
        let Ok(icon) = tray_icon::Icon::from_rgba(self.icon.clone(), 64, 64) else {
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
            .with_menu_on_left_click(false)
            .build()
            .ok();
    }

    fn tray_tip(enabled: bool) -> &'static str {
        if enabled {
            "Blind-Binder"
        } else {
            "Blind-Binder off"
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
                self.reveal(ctx);
            } else if event.id == "bindings" {
                if let Some(item) = &self.tray_bindings {
                    self.config.enabled = item.is_checked();
                    self.save();
                    self.sync_tray();
                }
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            let open = match event {
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: tray_icon::MouseButton::Left,
                    ..
                } => true,
                _ => false,
            };
            if open {
                self.reveal(ctx);
            }
        }
    }

    fn hide_to_background(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        set_hwnd_visible(self.hwnd, false);
    }

    fn reveal(&mut self, ctx: &egui::Context) {
        self.hide_on_start = false;
        set_hwnd_visible(self.hwnd, true);
        show_window(ctx);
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
        self.picker_query.clear();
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
        self.picker_query.clear();
        self.picker_open = true;
    }

    fn on_board(&mut self, source: Source) {
        if self.capturing {
            self.accept_source(source);
            return;
        }
        if self.picker_open {
            return;
        }
        if let Some(index) = self
            .config
            .bindings
            .iter()
            .position(|binding| binding.source == source)
        {
            self.start_edit(index);
            return;
        }
        if source_taken(source, &self.config.bindings) {
            return;
        }
        self.pending = Some(source);
        self.editing = None;
        self.picker_query.clear();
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
                ui.add_space(10.0);
                if let Some(source) = self.board(ui, &palette) {
                    self.on_board(source);
                }
                ui.add_space(10.0);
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
    fn board(&self, ui: &mut egui::Ui, palette: &Palette) -> Option<Source> {
        let family = self.layout();
        let rows = layout::rows(family, self.config.size);
        let pad = 14.0;
        let avail = ui.available_width();
        let inner = (avail - pad * 2.0).max(160.0);
        let probe = 40.0;
        let probe_gap = probe * 0.125;
        let natural = layout::keyboard_width(&rows, probe, probe_gap).max(1.0);
        let unit = (probe * (inner / natural)).clamp(16.0, 40.0);
        let gap = unit * 0.125;
        let board_w = layout::keyboard_width(&rows, unit, gap);
        let key_h = unit;
        let row_gap = gap;
        let rows_h = rows.len() as f32 * key_h + rows.len().saturating_sub(1) as f32 * row_gap;
        let deck_w = (board_w + pad * 2.0).min(avail);
        let deck_h = rows_h + pad * 2.0;
        let hint_h = 20.0;
        let block_h = deck_h + 8.0 + hint_h;

        let top = ui.cursor().min;
        ui.add_space(block_h);
        let area = Rect::from_min_size(top, vec2(avail, block_h));
        let deck = Rect::from_center_size(
            pos2(area.center().x, area.top() + deck_h * 0.5),
            vec2(deck_w, deck_h),
        );
        let stroke = if self.capturing {
            let wave = (ui.input(|input| input.time) as f32 * 2.8).sin() * 0.5 + 0.5;
            let alpha = (120.0 + 135.0 * wave) as u8;
            Stroke::new(
                1.6,
                Color32::from_rgba_unmultiplied(
                    palette.accent.r(),
                    palette.accent.g(),
                    palette.accent.b(),
                    alpha,
                ),
            )
        } else {
            Stroke::new(1.0, palette.line)
        };
        ui.painter().rect(
            deck,
            CornerRadius::same(12),
            palette.deck,
            stroke,
            StrokeKind::Inside,
        );

        let origin = pos2(deck.center().x - board_w * 0.5, deck.top() + pad);
        let mut clicked = None;
        let mut y = origin.y;
        for row in &rows {
            let mut x = origin.x;
            for slot in row {
                let w = layout::slot_width(*slot, unit, gap);
                if let Some(key) = slot.key {
                    let rect = Rect::from_min_size(pos2(x, y), vec2(w, key_h));
                    let source = Source::Key(key);
                    let (mut legend, tip, sub, kind) = self.cap_for(source, family);
                    if sub.is_none() {
                        if let Some(longer) = wide_legend(key, w) {
                            legend = longer;
                        }
                    }
                    let sense = if kind == CapKind::Dim {
                        Sense::hover()
                    } else {
                        Sense::click()
                    };
                    let response = ui.interact(rect, ui.scope_id().with(("board", key)), sense);
                    paint_cap(
                        ui.painter(),
                        rect,
                        &legend,
                        sub.as_deref(),
                        kind,
                        response.hovered(),
                        palette,
                    );
                    if response.clicked() {
                        clicked = Some(source);
                    }
                    response.on_hover_text(tip);
                }
                x += w + gap;
            }
            y += key_h + row_gap;
        }

        let hint = if self.capturing {
            "Press a key or mouse button"
        } else if self.config.bindings.is_empty() {
            "Click a key to choose what it types"
        } else {
            "Gold letters are what that key types"
        };
        let galley = ui.painter().layout_no_wrap(
            hint.to_owned(),
            FontId::proportional(12.0),
            palette.muted,
        );
        ui.painter().galley(
            pos2(
                area.center().x - galley.size().x * 0.5,
                deck.bottom() + 8.0,
            ),
            galley,
            palette.muted,
        );

        ui.add_space(2.0);
        if let Some(source) = self.mouse_row(ui, palette) {
            clicked = Some(source);
        }
        clicked
    }

    fn mouse_buttons(&self) -> Vec<MouseButton> {
        let mut buttons = MouseButton::standard().to_vec();
        for extra in &self.config.extra_buttons {
            let button = MouseButton::Extra(*extra);
            if !buttons.contains(&button) {
                buttons.push(button);
            }
        }
        buttons
    }

    fn mouse_row(&self, ui: &mut egui::Ui, palette: &Palette) -> Option<Source> {
        let family = self.layout();
        let mut specs = Vec::new();
        for button in self.mouse_buttons() {
            let source = Source::Mouse(button);
            let (legend, tip, sub, kind) = self.cap_for(source, family);
            let width = chip_width(&legend)
                .max(sub.as_deref().map(chip_width).unwrap_or(0.0))
                .max(44.0);
            specs.push((source, legend, tip, sub, kind, width));
        }
        let total = 58.0 + specs.iter().map(|spec| spec.5 + 6.0).sum::<f32>();
        let avail = ui.available_width();
        let mut chosen = None;
        ui.allocate_ui_with_layout(
            vec2(avail, 38.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add_space(((avail - total).max(0.0)) * 0.5);
                ui.label(RichText::new("Mouse").color(palette.muted).size(12.0));
                for (source, legend, tip, sub, kind, width) in &specs {
                    if keycap(ui, legend, tip, *width, 36.0, *kind, sub.as_deref(), palette).clicked()
                    {
                        chosen = Some(*source);
                    }
                }
            },
        );
        chosen
    }

    fn cap_for(
        &self,
        source: Source,
        family: LayoutFamily,
    ) -> (String, String, Option<String>, CapKind) {
        let (own_legend, own_tip) = source_text(source, family);
        let picked = self.picker_open && self.pending == Some(source);
        if let Some(binding) = self
            .config
            .bindings
            .iter()
            .find(|binding| binding.source == source)
        {
            let (legend, tip) = output_text(binding.target, family);
            let hover = format!("{own_tip} types {tip}");
            let kind = if picked {
                CapKind::Selected
            } else {
                CapKind::Bound
            };
            return (legend, hover, Some(own_legend), kind);
        }
        let blocked = source_taken(source, &self.config.bindings);
        let kind = if blocked {
            CapKind::Dim
        } else if picked {
            CapKind::Selected
        } else {
            CapKind::Plain
        };
        let tip = if blocked {
            format!("{own_tip} is already used")
        } else {
            own_tip
        };
        (own_legend, tip, None, kind)
    }

    fn header(&mut self, ui: &mut egui::Ui, palette: &Palette) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let side = 36.0;
            let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
            let texture = self.logo_texture(ui.ctx());
            ui.painter().image(
                texture.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            ui.vertical(|ui| {
                ui.label(RichText::new("Blind-Binder").color(palette.text).strong().size(18.0));
                let meta = format!(
                    "{}   ·   {}   ·   {}",
                    ellipsize(&self.product_name, 22),
                    self.layout().label(),
                    self.config.size.label()
                );
                ui.label(RichText::new(meta).color(palette.muted).size(12.0))
                    .on_hover_text(&self.product_name);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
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
                if status_pill(ui, self.config.enabled, palette).clicked() {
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
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let count = self.config.bindings.len();
                    let summary = if !self.config.enabled {
                        "Off".to_string()
                    } else if count == 1 {
                        "1 binding".to_string()
                    } else {
                        format!("{count} bindings")
                    };
                    ui.label(RichText::new(summary).color(palette.muted).size(12.0));
                });
            });
            ui.add_space(10.0);
            let bindings = self.config.bindings.clone();
            let layout = self.layout();
            let width = ui.available_width();
            let mut edit = None;
            let mut remove = None;
            let list_h = (ui.available_height() - 4.0).max(72.0);
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(list_h)
                .show(ui, |ui| {
                    ui.set_width(width);
                    if bindings.is_empty() && !self.capturing {
                        ui.label(
                            RichText::new("Bindings show up here.")
                                .color(palette.muted)
                                .size(13.0),
                        );
                        return;
                    }
                    for (index, binding) in bindings.iter().enumerate() {
                        match binding_row(ui, binding, layout, self.editing == Some(index), palette) {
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
                ui.set_min_size(vec2(520.0, 300.0));
                ui.set_max_width(680.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if let Some(source) = self.pending {
                        let (legend, tip) = source_text(source, layout);
                        let _ = keycap(
                            ui,
                            &legend,
                            &tip,
                            chip_width(&legend),
                            32.0,
                            CapKind::Selected,
                            None,
                            palette,
                        );
                        icon_label(ui, regular::ARROW_RIGHT, palette.accent, 16.0);
                        ui.label(
                            RichText::new("Choose what it types")
                                .color(palette.muted)
                                .size(13.0),
                        );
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
                ui.add(
                    egui::TextEdit::singleline(&mut self.picker_query)
                        .hint_text("Search")
                        .desired_width(ui.available_width()),
                );
                ui.add_space(8.0);
                let query = self.picker_query.trim().to_lowercase();
                let width = ui.available_width();
                let mut any = false;
                ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    ui.set_width(width);
                    for group in Group::all() {
                        let group_keys: Vec<Key> = keys
                            .iter()
                            .copied()
                            .filter(|key| key.group() == *group && key_matches(*key, layout, &query))
                            .collect();
                        if group_keys.is_empty() {
                            continue;
                        }
                        any = true;
                        ui.add_space(4.0);
                        section_heading(ui, group_icon(*group), group.tip(), palette);
                        ui.add_space(4.0);
                        if let Some(rows) = group_cluster(*group) {
                            for row in rows {
                                if !row.iter().any(|cell| match cell {
                                    Cell::Key(key, _) => group_keys.contains(key),
                                    Cell::Gap(_) => false,
                                }) {
                                    continue;
                                }
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    for cell in row {
                                        match cell {
                                            Cell::Gap(units) => {
                                                ui.add_space(units_px(units));
                                            }
                                            Cell::Key(key, units) => {
                                                let width = units_px(units);
                                                if !group_keys.contains(&key) {
                                                    ui.add_space(width);
                                                    continue;
                                                }
                                                let legend = layout::legend(key, layout);
                                                let tip = layout::tip(key, layout);
                                                let kind = if current == Some(Output::Key(key)) {
                                                    CapKind::Selected
                                                } else {
                                                    CapKind::Plain
                                                };
                                                if keycap(ui, legend, tip, width, 34.0, kind, None, palette)
                                                    .clicked()
                                                {
                                                    chosen = Some(Output::Key(key));
                                                }
                                            }
                                        }
                                    }
                                });
                                ui.add_space(4.0);
                            }
                        } else {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                for key in group_keys {
                                    let legend = layout::legend(key, layout);
                                    let tip = layout::tip(key, layout);
                                    let kind = if current == Some(Output::Key(key)) {
                                        CapKind::Selected
                                    } else {
                                        CapKind::Plain
                                    };
                                    if keycap(ui, legend, tip, 52.0, 34.0, kind, None, palette).clicked()
                                    {
                                        chosen = Some(Output::Key(key));
                                    }
                                }
                            });
                        }
                    }
                    let shown_chars: Vec<char> = characters
                        .iter()
                        .copied()
                        .filter(|ch| char_matches(*ch, &query))
                        .collect();
                    if !shown_chars.is_empty() {
                        any = true;
                        ui.add_space(6.0);
                        section_heading(
                            ui,
                            regular::TRANSLATE,
                            "Characters from other layouts",
                            palette,
                        );
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                            for ch in shown_chars {
                                let legend = ch.to_string();
                                let tip = character_tip(ch);
                                let kind = if current == Some(Output::Char(ch)) {
                                    CapKind::Selected
                                } else {
                                    CapKind::Plain
                                };
                                if keycap(ui, &legend, tip, 40.0, 36.0, kind, None, palette).clicked()
                                {
                                    chosen = Some(Output::Char(ch));
                                }
                            }
                        });
                    }
                });
                if !any {
                    ui.label(RichText::new("No matches").color(palette.muted).size(13.0));
                }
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
    active: bool,
    palette: &Palette,
) -> RowAction {
    let mut action = RowAction::None;
    let stroke = if active {
        Stroke::new(1.5, palette.accent)
    } else {
        Stroke::new(1.0, palette.key_line)
    };
    egui::Frame::new()
        .fill(palette.key)
        .stroke(stroke)
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.x = 8.0;
                let (legend, tip) = source_text(binding.source, layout);
                let _ = keycap(
                    ui,
                    &legend,
                    &tip,
                    chip_width(&legend),
                    32.0,
                    CapKind::Plain,
                    None,
                    palette,
                );
                ui.label(RichText::new(&tip).color(palette.text).size(13.0));
                icon_label(ui, regular::ARROW_RIGHT, palette.accent, 16.0);
                let (legend, tip) = output_text(binding.target, layout);
                let _ = keycap(
                    ui,
                    &legend,
                    &tip,
                    chip_width(&legend),
                    32.0,
                    CapKind::Accent,
                    None,
                    palette,
                );
                ui.label(RichText::new(&tip).color(palette.text).size(13.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if icon_button(ui, regular::TRASH, "Remove binding", false, palette).clicked() {
                        action = RowAction::Delete;
                    }
                    if icon_button(ui, regular::PENCIL_SIMPLE, "Change what it types", false, palette)
                        .clicked()
                    {
                        action = RowAction::Edit;
                    }
                });
            });
        });
    action
}

fn add_button(ui: &mut egui::Ui, listening: bool, palette: &Palette) -> egui::Response {
    let label = if listening { "Listening" } else { "Listen" };
    let icon = if listening {
        regular::CROSSHAIR
    } else {
        regular::PLUS
    };
    let tip = if listening {
        "Cancel"
    } else {
        "Press a key or mouse button"
    };
    let (rect, response) = ui.allocate_exact_size(vec2(128.0, 34.0), Sense::click());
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

fn status_pill(ui: &mut egui::Ui, enabled: bool, palette: &Palette) -> egui::Response {
    let label = if enabled { "On" } else { "Off" };
    let tip = if enabled {
        "Turn bindings off"
    } else {
        "Turn bindings on"
    };
    let (rect, response) = ui.allocate_exact_size(vec2(68.0, 30.0), Sense::click());
    let fill = if enabled { palette.accent } else { palette.key };
    let text_color = if enabled { palette.on_accent } else { palette.muted };
    let stroke = if enabled {
        Stroke::NONE
    } else {
        Stroke::new(1.0, palette.key_line)
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(15),
        fill,
        stroke,
        StrokeKind::Inside,
    );
    icon_in(
        ui,
        regular::POWER,
        Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(16.0, 16.0)),
        text_color,
        14.0,
    );
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(13.0), text_color);
    ui.painter().galley(
        pos2(rect.left() + 30.0, rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );
    response.on_hover_text(tip)
}

fn wide_legend(key: Key, width: f32) -> Option<String> {
    if width < 54.0 {
        return None;
    }
    Some(
        match key {
            Key::Backspace => "Bksp",
            Key::Caps => "Caps",
            Key::Enter => "Enter",
            Key::LShift | Key::RShift => "Shift",
            Key::LCtrl | Key::RCtrl => "Ctrl",
            Key::LAlt | Key::RAlt => "Alt",
            Key::LWin | Key::RWin => "Win",
            Key::Tab => "Tab",
            Key::Menu => "Menu",
            _ => return None,
        }
        .to_string(),
    )
}

fn chip_width(legend: &str) -> f32 {
    (legend.chars().count() as f32 * 9.0 + 20.0).clamp(48.0, 120.0)
}

fn show_window(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}

fn set_hwnd_visible(hwnd: isize, visible: bool) {
    if hwnd == 0 {
        return;
    }
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetForegroundWindow, ShowWindow, SW_HIDE, SW_RESTORE,
    };
    let hwnd = HWND(hwnd as *mut std::ffi::c_void);
    unsafe {
        if visible {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        } else {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum CapKind {
    Plain,
    Accent,
    Selected,
    Bound,
    Dim,
}

enum Cell {
    Gap(f32),
    Key(Key, f32),
}

fn keycap(
    ui: &mut egui::Ui,
    legend: &str,
    tip: &str,
    width: f32,
    height: f32,
    kind: CapKind,
    sub: Option<&str>,
    palette: &Palette,
) -> egui::Response {
    let width = width.round().max(1.0);
    let height = height.round().max(1.0);
    let sense = if kind == CapKind::Dim {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    paint_cap(
        ui.painter(),
        rect,
        legend,
        sub,
        kind,
        response.hovered(),
        palette,
    );
    response.on_hover_text(tip)
}

fn paint_cap(
    painter: &egui::Painter,
    rect: Rect,
    legend: &str,
    sub: Option<&str>,
    kind: CapKind,
    hovered: bool,
    palette: &Palette,
) {
    let lip = if rect.height() >= 26.0 { 3.0 } else { 2.0 };
    let radius = (rect.height() * 0.16).clamp(4.0, 7.0) as u8;
    painter.rect_filled(rect, CornerRadius::same(radius), palette.key_lip);
    let face = Rect::from_min_max(
        rect.min,
        pos2(rect.max.x, (rect.max.y - lip).max(rect.min.y + 1.0)),
    );
    let face_radius = CornerRadius {
        nw: radius,
        ne: radius,
        sw: 2,
        se: 2,
    };
    let face_fill = match kind {
        CapKind::Selected => palette.selected,
        CapKind::Bound => mix(palette.key_face, palette.selected, 0.72),
        CapKind::Dim => palette.key,
        CapKind::Plain | CapKind::Accent => {
            if hovered {
                palette.key_hover
            } else {
                palette.key_face
            }
        }
    };
    painter.rect_filled(face, face_radius, face_fill);
    if kind != CapKind::Dim {
        let sheen = Rect::from_min_max(face.min, pos2(face.max.x, face.min.y + 1.0));
        let alpha = if matches!(kind, CapKind::Selected | CapKind::Bound) {
            32
        } else {
            20
        };
        painter.rect_filled(sheen, 0.0, Color32::from_white_alpha(alpha));
    }
    let stroke = match kind {
        CapKind::Selected => Stroke::new(1.8, palette.accent),
        CapKind::Bound | CapKind::Accent => Stroke::new(1.5, palette.accent),
        CapKind::Dim => Stroke::new(1.0, palette.key_line),
        CapKind::Plain => {
            if hovered {
                Stroke::new(1.4, palette.accent)
            } else {
                Stroke::new(1.0, palette.key_line)
            }
        }
    };
    painter.rect(
        rect,
        CornerRadius::same(radius),
        Color32::TRANSPARENT,
        stroke,
        StrokeKind::Inside,
    );

    let show_sub = sub.is_some() && rect.height() >= 30.0;
    if let Some(sub) = sub.filter(|_| show_sub) {
        let galley =
            painter.layout_no_wrap(sub.to_owned(), FontId::proportional(9.0), palette.muted);
        painter.galley(
            pos2(face.left() + 4.0, face.top() + 1.0),
            galley,
            palette.muted,
        );
    }

    let text_top = if show_sub { face.top() + 9.0 } else { face.top() };
    let text_rect = Rect::from_min_max(pos2(face.left() + 2.0, text_top), pos2(face.right() - 2.0, face.bottom()));
    let chars = legend.chars().count().max(1);
    let font_size = match chars {
        1 => text_rect.height() * 0.52,
        2 => text_rect.height() * 0.42,
        3 => text_rect.height() * 0.34,
        _ => fit_range(
            text_rect.width() * 0.72 / chars as f32,
            8.0,
            text_rect.height() * 0.36,
        ),
    };
    let color = match kind {
        CapKind::Bound => remap_color(palette),
        CapKind::Dim => palette.muted,
        _ => palette.key_text,
    };
    let galley =
        painter.layout_no_wrap(legend.to_owned(), FontId::proportional(font_size), color);
    painter.galley(text_rect.center() - galley.size() * 0.5, galley, color);
}

fn mix(from: Color32, to: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    Color32::from_rgb(
        (from.r() as f32 * inv + to.r() as f32 * t) as u8,
        (from.g() as f32 * inv + to.g() as f32 * t) as u8,
        (from.b() as f32 * inv + to.b() as f32 * t) as u8,
    )
}

fn remap_color(palette: &Palette) -> Color32 {
    if palette.bg.r() > 180 {
        Color32::from_rgb(0x8C, 0x68, 0x00)
    } else {
        palette.accent
    }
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
    let kind = if selected {
        CapKind::Selected
    } else {
        CapKind::Plain
    };
    keycap(ui, text, text, width, 28.0, kind, None, palette)
}

fn units_px(units: f32) -> f32 {
    let unit = 36.0;
    let gap = 4.0;
    if units <= 1.0 {
        (unit * units).round().max(1.0)
    } else {
        (units * unit + (units - 1.0) * gap).round()
    }
}

fn key_matches(key: Key, layout: LayoutFamily, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let legend = layout::legend(key, layout).to_lowercase();
    let tip = layout::tip(key, layout).to_lowercase();
    legend.contains(query) || tip.contains(query)
}

fn char_matches(ch: char, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let legend = ch.to_string().to_lowercase();
    let tip = character_tip(ch).to_lowercase();
    legend.contains(query) || tip.contains(query)
}

fn group_cluster(group: Group) -> Option<Vec<Vec<Cell>>> {
    match group {
        Group::Function => Some(vec![f_band(1, 12), f_band(13, 24)]),
        Group::Nav => Some(vec![
            vec![
                Cell::Key(Key::Print, 1.0),
                Cell::Key(Key::Scroll, 1.0),
                Cell::Key(Key::Pause, 1.0),
            ],
            vec![
                Cell::Key(Key::Insert, 1.0),
                Cell::Key(Key::Home, 1.0),
                Cell::Key(Key::PageUp, 1.0),
            ],
            vec![
                Cell::Key(Key::Delete, 1.0),
                Cell::Key(Key::End, 1.0),
                Cell::Key(Key::PageDown, 1.0),
            ],
        ]),
        Group::Arrows => Some(vec![
            vec![Cell::Gap(1.0), Cell::Key(Key::Up, 1.0), Cell::Gap(1.0)],
            vec![
                Cell::Key(Key::Left, 1.0),
                Cell::Key(Key::Down, 1.0),
                Cell::Key(Key::Right, 1.0),
            ],
        ]),
        Group::Numpad => Some(vec![
            vec![
                Cell::Key(Key::NumLock, 1.0),
                Cell::Key(Key::NumDivide, 1.0),
                Cell::Key(Key::NumMultiply, 1.0),
                Cell::Key(Key::NumMinus, 1.0),
            ],
            vec![
                Cell::Key(Key::Num7, 1.0),
                Cell::Key(Key::Num8, 1.0),
                Cell::Key(Key::Num9, 1.0),
                Cell::Key(Key::NumPlus, 1.0),
            ],
            vec![
                Cell::Key(Key::Num4, 1.0),
                Cell::Key(Key::Num5, 1.0),
                Cell::Key(Key::Num6, 1.0),
                Cell::Gap(1.0),
            ],
            vec![
                Cell::Key(Key::Num1, 1.0),
                Cell::Key(Key::Num2, 1.0),
                Cell::Key(Key::Num3, 1.0),
                Cell::Key(Key::NumEnter, 1.0),
            ],
            vec![
                Cell::Key(Key::Num0, 2.0),
                Cell::Key(Key::NumDot, 1.0),
                Cell::Gap(1.0),
            ],
        ]),
        Group::Extended | Group::Media => None,
    }
}

fn f_band(from: u8, to: u8) -> Vec<Cell> {
    let mut cells = Vec::new();
    for n in from..=to {
        if n > from && (n - from) % 4 == 0 {
            cells.push(Cell::Gap(0.35));
        }
        cells.push(Cell::Key(fkey_key(n), 1.0));
    }
    cells
}

fn fkey_key(n: u8) -> Key {
    match n {
        1 => Key::F1,
        2 => Key::F2,
        3 => Key::F3,
        4 => Key::F4,
        5 => Key::F5,
        6 => Key::F6,
        7 => Key::F7,
        8 => Key::F8,
        9 => Key::F9,
        10 => Key::F10,
        11 => Key::F11,
        12 => Key::F12,
        13 => Key::F13,
        14 => Key::F14,
        15 => Key::F15,
        16 => Key::F16,
        17 => Key::F17,
        18 => Key::F18,
        19 => Key::F19,
        20 => Key::F20,
        21 => Key::F21,
        22 => Key::F22,
        23 => Key::F23,
        24 => Key::F24,
        _ => Key::F1,
    }
}

fn section_heading(ui: &mut egui::Ui, icon: &str, label: &str, palette: &Palette) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        marker(ui, icon, label, 18.0, palette);
        ui.label(RichText::new(label).color(palette.muted).size(12.0));
    });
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

fn logo_source() -> &'static image::RgbaImage {
    use std::sync::OnceLock;
    static LOGO: OnceLock<image::RgbaImage> = OnceLock::new();
    LOGO.get_or_init(|| {
        image::load_from_memory(include_bytes!("../assets/logo.png"))
            .expect("assets/logo.png")
            .to_rgba8()
    })
}

fn logo_rgba(size: u32) -> Vec<u8> {
    image::imageops::resize(
        logo_source(),
        size,
        size,
        image::imageops::FilterType::Lanczos3,
    )
    .into_raw()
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
    logo_rgba(size)
}

impl BlindBind {
    fn logo_texture(&mut self, ctx: &egui::Context) -> egui::TextureHandle {
        if let Some(texture) = &self.logo {
            return texture.clone();
        }
        let size = 256;
        let image = egui::ColorImage::from_rgba_unmultiplied([size, size], &logo_rgba(size as u32));
        let texture = ctx.load_texture("logo", image, egui::TextureOptions::LINEAR);
        self.logo = Some(texture.clone());
        texture
    }
}
