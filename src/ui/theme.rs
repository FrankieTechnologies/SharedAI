use crate::platform::detect_windows_dark_mode;
use egui::{Color32, CornerRadius, Stroke, Visuals};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub surface: Color32,
    pub surface_card: Color32,
    pub surface_elevated: Color32,
    pub on_surface: Color32,
    pub on_surface_muted: Color32,
    pub outline: Color32,
    pub outline_variant: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub accent_soft: Color32,
    pub accent_card_bg: Color32,
    pub accent_on_soft: Color32,
    pub accent_border: Color32,
    pub build_badge_bg: Color32,
    pub led_green: Color32,
    pub amber_pause: Color32,
    pub red_disconnect: Color32,
    pub red_soft: Color32,
    pub red_border: Color32,
}

impl ThemePalette {
    pub fn from_config(theme_mode: &str, accent_hex: &str) -> Self {
        let is_dark = match theme_mode {
            "light" => false,
            "system" => detect_windows_dark_mode(),
            _ => true,
        };

        let (r, g, b) = parse_hex_rgb(accent_hex);
        let rel_lum = relative_luminance(r, g, b);
        let accent = Color32::from_rgb(r, g, b);
        let on_accent = smart_on_accent(r, g, b);

        let accent_soft = if is_dark {
            Color32::from_rgba_unmultiplied(r, g, b, 46)
        } else {
            Color32::from_rgba_unmultiplied(r, g, b, 31)
        };
        let accent_card_bg = if is_dark {
            Color32::from_rgb(
                (30.0 + (r as f32 - 30.0) * 0.065).round() as u8,
                (30.0 + (g as f32 - 30.0) * 0.065).round() as u8,
                (30.0 + (b as f32 - 30.0) * 0.065).round() as u8,
            )
        } else {
            Color32::from_rgb(
                (255.0 + (r as f32 - 255.0) * 0.045).round() as u8,
                (255.0 + (g as f32 - 255.0) * 0.045).round() as u8,
                (255.0 + (b as f32 - 255.0) * 0.045).round() as u8,
            )
        };
        let build_badge_bg = if is_dark {
            Color32::from_rgb(35, 35, 35)
        } else {
            Color32::from_rgb(242, 244, 247)
        };
        let accent_border = if is_dark {
            Color32::from_rgba_unmultiplied(r, g, b, 128)
        } else {
            Color32::from_rgba_unmultiplied(r, g, b, 108)
        };
        let accent_on_soft = if is_dark {
            Color32::from_rgb(
                ((r as f32) + (255.0 - r as f32) * 0.45).round().min(255.0) as u8,
                ((g as f32) + (255.0 - g as f32) * 0.45).round().min(255.0) as u8,
                ((b as f32) + (255.0 - b as f32) * 0.45).round().min(255.0) as u8,
            )
        } else {
            let factor = if rel_lum > 0.55 { 0.48 } else { 0.72 };
            Color32::from_rgb(
                ((r as f32) * factor).round() as u8,
                ((g as f32) * factor).round() as u8,
                ((b as f32) * factor).round() as u8,
            )
        };

        if is_dark {
            Self {
                is_dark: true,
                surface: Color32::from_rgb(18, 18, 18),
                surface_card: Color32::from_rgb(30, 30, 30),
                surface_elevated: Color32::from_rgb(38, 38, 38),
                on_surface: Color32::from_rgb(243, 240, 239),
                on_surface_muted: Color32::from_rgb(173, 171, 170),
                outline: Color32::from_rgb(49, 48, 48),
                outline_variant: Color32::from_rgb(71, 70, 70),
                accent,
                on_accent,
                accent_soft,
                accent_card_bg,
                accent_on_soft,
                accent_border,
                build_badge_bg,
                led_green: Color32::from_rgb(34, 197, 94),
                amber_pause: Color32::from_rgb(245, 158, 11),
                red_disconnect: Color32::from_rgb(255, 137, 130),
                red_soft: Color32::from_rgb(36, 20, 20),
                red_border: Color32::from_rgb(127, 41, 41),
            }
        } else {
            Self {
                is_dark: false,
                surface: Color32::from_rgb(245, 246, 248),
                surface_card: Color32::WHITE,
                surface_elevated: Color32::from_rgb(236, 238, 242),
                on_surface: Color32::from_rgb(20, 22, 26),
                on_surface_muted: Color32::from_rgb(91, 98, 112),
                outline: Color32::from_rgb(217, 222, 231),
                outline_variant: Color32::from_rgb(194, 200, 212),
                accent,
                on_accent,
                accent_soft,
                accent_card_bg,
                accent_on_soft,
                accent_border,
                build_badge_bg,
                led_green: Color32::from_rgb(34, 197, 94),
                amber_pause: Color32::from_rgb(217, 119, 6),
                red_disconnect: Color32::from_rgb(220, 38, 38),
                red_soft: Color32::from_rgb(254, 226, 226),
                red_border: Color32::from_rgb(252, 165, 165),
            }
        }
    }
}

pub fn parse_hex_rgb(hex: &str) -> (u8, u8, u8) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        ) {
            return (r, g, b);
        }
    }
    (59, 130, 246)
}

pub fn build_egui_visuals(pal: &ThemePalette) -> Visuals {
    let mut visuals = if pal.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    // Mantener constante `text_options` (alpha/gamma de texto) entre modo claro y oscuro evita
    // que egui invalide y reconstruya el atlas de fuentes a mitad de un frame multi-viewport
    // (lo que causaba letras faltantes temporales en la ventana principal al cambiar de tema).
    visuals.text_options = Visuals::dark().text_options;

    visuals.panel_fill = pal.surface;
    visuals.window_fill = pal.surface_card;
    visuals.faint_bg_color = pal.surface_elevated;
    visuals.extreme_bg_color = pal.surface;
    visuals.override_text_color = Some(pal.on_surface);
    visuals.selection.bg_fill = pal.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, pal.accent);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0, pal.outline);

    visuals.widgets.noninteractive.bg_fill = pal.surface_card;
    visuals.widgets.noninteractive.weak_bg_fill = pal.surface_elevated;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, pal.outline);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, pal.on_surface);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = pal.surface_elevated;
    visuals.widgets.inactive.weak_bg_fill = pal.surface_elevated;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, pal.outline);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.on_surface);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = pal.surface_elevated;
    visuals.widgets.hovered.weak_bg_fill = pal.surface_elevated;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, pal.outline_variant);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.on_surface);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = pal.accent_soft;
    visuals.widgets.active.weak_bg_fill = pal.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, pal.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, pal.on_surface);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    visuals
}

pub fn default_scroll_style() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        floating: false,
        bar_width: 6.0,
        handle_min_length: 24.0,
        bar_inner_margin: 4.0,
        bar_outer_margin: 2.0,
        floating_width: 5.0,
        floating_allocated_width: 8.0,
        dormant_background_opacity: 0.0,
        dormant_handle_opacity: 0.35,
        active_background_opacity: 0.14,
        active_handle_opacity: 0.65,
        interact_background_opacity: 0.25,
        interact_handle_opacity: 0.85,
        foreground_color: false,
        ..Default::default()
    }
}

pub fn apply_egui_visuals(ctx: &egui::Context, pal: &ThemePalette) {
    let visuals = build_egui_visuals(pal);
    let scroll = default_scroll_style();

    ctx.set_theme(if pal.is_dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });

    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.spacing.scroll = scroll;
    });
}

/// Sincroniza `ui.style_mut()` en el mismo pase actual para que `ScrollArea` y widgets nativos
/// reflejen el cambio de tema/acento sin esperar al siguiente `begin_pass()`.
pub fn sync_ui_visuals(ui: &mut egui::Ui, pal: &ThemePalette) {
    let needs_sync = {
        let vis = &ui.style().visuals;
        vis.dark_mode != pal.is_dark
            || vis.panel_fill != pal.surface
            || vis.selection.stroke.color != pal.accent
    };
    if needs_sync {
        let style = ui.style_mut();
        style.visuals = build_egui_visuals(pal);
        style.spacing.scroll = default_scroll_style();
    }
}

fn srgb_to_linear(c: u8) -> f32 {
    let s = (c as f32) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(r: u8, g: u8, b: u8) -> f32 {
    0.2126 * srgb_to_linear(r) + 0.7152 * srgb_to_linear(g) + 0.0722 * srgb_to_linear(b)
}

fn smart_on_accent(r: u8, g: u8, b: u8) -> Color32 {
    let rel_lum = relative_luminance(r, g, b);
    if rel_lum > 0.62 {
        Color32::from_rgb(17, 24, 39)
    } else if rel_lum > 0.46 {
        Color32::from_rgb(31, 41, 55)
    } else {
        Color32::WHITE
    }
}
