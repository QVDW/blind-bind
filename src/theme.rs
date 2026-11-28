use egui::{Color32, CornerRadius, Stroke, Theme, Visuals};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub key: Color32,
    pub key_face: Color32,
    pub key_lip: Color32,
    pub key_line: Color32,
    pub key_text: Color32,
    pub key_hover: Color32,
    pub selected: Color32,
    pub deck: Color32,
}

impl Palette {
    pub fn dark() -> Self {
        Self {
            bg: Color32::from_rgb(0x0E, 0x0E, 0x10),
            panel: Color32::from_rgb(0x17, 0x17, 0x1A),
            line: Color32::from_rgb(0x2A, 0x2A, 0x2E),
            text: Color32::from_rgb(0xF2, 0xF2, 0xF2),
            muted: Color32::from_rgb(0x9A, 0x9A, 0xA2),
            accent: Color32::from_rgb(0xF5, 0xC4, 0x00),
            on_accent: Color32::from_rgb(0x1A, 0x14, 0x00),
            key: Color32::from_rgb(0x22, 0x22, 0x26),
            key_face: Color32::from_rgb(0x2C, 0x2C, 0x32),
            key_lip: Color32::from_rgb(0x10, 0x10, 0x12),
            key_line: Color32::from_rgb(0x3A, 0x3A, 0x40),
            key_text: Color32::from_rgb(0xE8, 0xE8, 0xEA),
            key_hover: Color32::from_rgb(0x38, 0x38, 0x40),
            selected: Color32::from_rgb(0x3A, 0x34, 0x14),
            deck: Color32::from_rgb(0x0A, 0x0A, 0x0C),
        }
    }

    pub fn light() -> Self {
        Self {
            bg: Color32::from_rgb(0xE8, 0xE8, 0xEC),
            panel: Color32::from_rgb(0xF7, 0xF7, 0xF8),
            line: Color32::from_rgb(0xD0, 0xD0, 0xD6),
            text: Color32::from_rgb(0x16, 0x16, 0x1A),
            muted: Color32::from_rgb(0x5E, 0x5E, 0x66),
            accent: Color32::from_rgb(0xC9, 0xA0, 0x00),
            on_accent: Color32::from_rgb(0x1A, 0x14, 0x00),
            key: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            key_face: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            key_lip: Color32::from_rgb(0xC4, 0xC4, 0xCC),
            key_line: Color32::from_rgb(0xD0, 0xD0, 0xD6),
            key_text: Color32::from_rgb(0x16, 0x16, 0x1A),
            key_hover: Color32::from_rgb(0xF3, 0xF1, 0xE6),
            selected: Color32::from_rgb(0xF3, 0xE7, 0xA8),
            deck: Color32::from_rgb(0xD4, 0xD4, 0xDC),
        }
    }

    pub fn from_dark(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }
}

pub fn install(ctx: &egui::Context) {
    for (theme, dark) in [(Theme::Dark, true), (Theme::Light, false)] {
        let palette = Palette::from_dark(dark);
        let mut visuals = if dark { Visuals::dark() } else { Visuals::light() };
        visuals.window_fill = palette.panel;
        visuals.panel_fill = palette.bg;
        visuals.extreme_bg_color = palette.bg;
        visuals.faint_bg_color = palette.panel;
        visuals.code_bg_color = palette.key;
        visuals.override_text_color = Some(palette.text);
        visuals.hyperlink_color = palette.accent;
        visuals.selection.bg_fill = palette.accent;
        visuals.selection.stroke = Stroke::new(1.0, palette.accent);
        visuals.window_stroke = Stroke::new(1.0, palette.line);
        visuals.window_corner_radius = CornerRadius::same(8);
        visuals.menu_corner_radius = CornerRadius::same(8);
        visuals.widgets.noninteractive.bg_fill = palette.panel;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, palette.text);
        visuals.widgets.inactive.bg_fill = palette.key;
        visuals.widgets.inactive.weak_bg_fill = palette.key;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, palette.text);
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, palette.key_line);
        visuals.widgets.hovered.bg_fill = palette.key_hover;
        visuals.widgets.hovered.weak_bg_fill = palette.key_hover;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, palette.text);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, palette.accent);
        visuals.widgets.active.bg_fill = palette.accent;
        visuals.widgets.active.weak_bg_fill = palette.selected;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, palette.on_accent);
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, palette.accent);
        for widget in [
            &mut visuals.widgets.noninteractive,
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
            &mut visuals.widgets.open,
        ] {
            widget.corner_radius = CornerRadius::same(4);
        }
        ctx.set_visuals_of(theme, visuals);
        ctx.style_mut_of(theme, |style| {
            style.spacing.item_spacing = egui::vec2(6.0, 6.0);
            style.spacing.button_padding = egui::vec2(6.0, 4.0);
            style.spacing.menu_margin = egui::Margin::same(8);
            style.spacing.window_margin = egui::Margin::same(0);
            #[cfg(debug_assertions)]
            {
                style.debug.show_unaligned = false;
            }
        });
    }
}

pub fn system_is_dark() -> bool {
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ,
    };
    use windows::core::w;

    unsafe {
        let mut key = Default::default();
        let opened = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            Some(0),
            KEY_READ,
            &mut key,
        );
        if opened.0 != 0 {
            return false;
        }
        let mut data = [0u8; 4];
        let mut len = 4u32;
        let mut kind = Default::default();
        let queried = RegQueryValueExW(
            key,
            w!("AppsUseLightTheme"),
            None,
            Some(&mut kind),
            Some(data.as_mut_ptr()),
            Some(&mut len),
        );
        let _ = RegCloseKey(key);
        if queried.0 != 0 {
            return false;
        }
        u32::from_le_bytes(data) == 0
    }
}
