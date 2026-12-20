use crate::ui::icons::{paint_glyph, Icon};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::truncate_text_to_width;
use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkTileAction {
    None,
    Copy,
    Open,
}

/// Tarjeta de enlace con dos botones a la derecha: Abrir en nueva pestaña (`Open In New`) y Copiar.
/// Hacer clic en el cuerpo de la tarjeta también copia el enlace.
pub fn info_link_tile_w(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    w: f32,
    label: &str,
    value: &str,
    copied: bool,
) -> LinkTileAction {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::click());

    let btn_sz = Vec2::splat(24.0);
    let copy_r = Rect::from_center_size(Pos2::new(r.right() - 18.0, r.top() + 31.0), btn_sz);
    let open_r = Rect::from_center_size(Pos2::new(r.right() - 46.0, r.top() + 31.0), btn_sz);

    let pointer_pos = ui.input(|i| i.pointer.hover_pos());
    let hover_open = resp.hovered() && pointer_pos.is_some_and(|p| open_r.contains(p));
    let hover_copy = resp.hovered() && pointer_pos.is_some_and(|p| copy_r.contains(p));

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    ui.painter().rect(
        r,
        CornerRadius::same(8),
        pal.surface_elevated,
        Stroke::new(
            1.0,
            if resp.hovered() {
                pal.accent_border
            } else {
                pal.outline
            },
        ),
        StrokeKind::Inside,
    );
    ui.painter().text(
        Pos2::new(r.left() + 12.0, r.top() + 8.0),
        egui::Align2::LEFT_TOP,
        label,
        FontId::proportional(11.0),
        pal.on_surface_muted,
    );
    let shown = truncate_text_to_width(
        ui.painter(),
        value,
        FontId::monospace(12.0),
        (w - 76.0).max(40.0),
    );
    ui.painter().text(
        Pos2::new(r.left() + 12.0, r.top() + 25.0),
        egui::Align2::LEFT_TOP,
        shown,
        FontId::monospace(12.0),
        pal.on_surface,
    );

    // Botón Open In New
    if hover_open {
        ui.painter().rect_filled(open_r, CornerRadius::same(6), pal.surface);
    }
    paint_glyph(
        ui.painter(),
        open_r.center(),
        Icon::ExternalLink,
        14.0,
        if hover_open {
            pal.accent
        } else {
            pal.on_surface_muted
        },
    );

    // Botón Copiar
    if hover_copy {
        ui.painter().rect_filled(copy_r, CornerRadius::same(6), pal.surface);
    }
    paint_glyph(
        ui.painter(),
        copy_r.center(),
        if copied {
            Icon::Check
        } else {
            Icon::Copy
        },
        14.0,
        if copied {
            pal.led_green
        } else if hover_copy || (resp.hovered() && !hover_open) {
            pal.accent
        } else {
            pal.on_surface_muted
        },
    );

    let _ = Color32::TRANSPARENT;
    if resp.clicked() {
        let click_pos = resp.interact_pointer_pos();
        if click_pos.is_some_and(|p| open_r.contains(p)) {
            LinkTileAction::Open
        } else {
            LinkTileAction::Copy
        }
    } else {
        LinkTileAction::None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpLinkTileAction {
    None,
    Copy,
    Open,
    Panel,
}

/// Tarjeta de enlace MCP con tres botones a la derecha: Panel (`/mcp-panel/`),
/// Abrir enlace (`ExternalLink`) y Copiar (`Copy`).
pub fn info_link_panel_tile_w(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    w: f32,
    label: &str,
    value: &str,
    copied: bool,
) -> McpLinkTileAction {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::click());

    let btn_sz = Vec2::splat(24.0);
    let copy_r = Rect::from_center_size(Pos2::new(r.right() - 18.0, r.top() + 31.0), btn_sz);
    let open_r = Rect::from_center_size(Pos2::new(r.right() - 46.0, r.top() + 31.0), btn_sz);
    let panel_r = Rect::from_center_size(Pos2::new(r.right() - 74.0, r.top() + 31.0), btn_sz);

    let pointer_pos = ui.input(|i| i.pointer.hover_pos());
    let hover_panel = resp.hovered() && pointer_pos.is_some_and(|p| panel_r.contains(p));
    let hover_open = resp.hovered() && pointer_pos.is_some_and(|p| open_r.contains(p));
    let hover_copy = resp.hovered() && pointer_pos.is_some_and(|p| copy_r.contains(p));

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    ui.painter().rect(
        r,
        CornerRadius::same(8),
        pal.surface_elevated,
        Stroke::new(
            1.0,
            if resp.hovered() {
                pal.accent_border
            } else {
                pal.outline
            },
        ),
        StrokeKind::Inside,
    );
    ui.painter().text(
        Pos2::new(r.left() + 12.0, r.top() + 8.0),
        egui::Align2::LEFT_TOP,
        label,
        FontId::proportional(11.0),
        pal.on_surface_muted,
    );
    let shown = truncate_text_to_width(
        ui.painter(),
        value,
        FontId::monospace(12.0),
        (w - 104.0).max(40.0),
    );
    ui.painter().text(
        Pos2::new(r.left() + 12.0, r.top() + 25.0),
        egui::Align2::LEFT_TOP,
        shown,
        FontId::monospace(12.0),
        pal.on_surface,
    );

    // Botón Panel (/mcp-panel/)
    if hover_panel {
        ui.painter()
            .rect_filled(panel_r, CornerRadius::same(6), pal.surface);
    }
    paint_glyph(
        ui.painter(),
        panel_r.center(),
        Icon::SlidersHorizontal,
        14.0,
        if hover_panel {
            pal.accent
        } else {
            pal.on_surface_muted
        },
    );

    // Botón Open In New
    if hover_open {
        ui.painter()
            .rect_filled(open_r, CornerRadius::same(6), pal.surface);
    }
    paint_glyph(
        ui.painter(),
        open_r.center(),
        Icon::ExternalLink,
        14.0,
        if hover_open {
            pal.accent
        } else {
            pal.on_surface_muted
        },
    );

    // Botón Copiar
    if hover_copy {
        ui.painter()
            .rect_filled(copy_r, CornerRadius::same(6), pal.surface);
    }
    paint_glyph(
        ui.painter(),
        copy_r.center(),
        if copied {
            Icon::Check
        } else {
            Icon::Copy
        },
        14.0,
        if copied {
            pal.led_green
        } else if hover_copy || (resp.hovered() && !hover_open && !hover_panel) {
            pal.accent
        } else {
            pal.on_surface_muted
        },
    );

    let clicked = resp.clicked();
    let click_pos = resp.interact_pointer_pos();
    if hover_panel {
        resp.on_hover_text("Abrir panel web (/mcp-panel/)");
    } else if hover_open {
        resp.on_hover_text("Abrir enlace en el navegador");
    }

    if clicked {
        if click_pos.is_some_and(|p| panel_r.contains(p)) {
            McpLinkTileAction::Panel
        } else if click_pos.is_some_and(|p| open_r.contains(p)) {
            McpLinkTileAction::Open
        } else {
            McpLinkTileAction::Copy
        }
    } else {
        McpLinkTileAction::None
    }
}

pub fn info_copy_tile_w(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    w: f32,
    label: &str,
    value: &str,
    copied: bool,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect(
        r,
        CornerRadius::same(8),
        pal.surface_elevated,
        Stroke::new(
            1.0,
            if resp.hovered() {
                pal.accent_border
            } else {
                pal.outline
            },
        ),
        StrokeKind::Inside,
    );
    ui.painter().text(
        Pos2::new(r.left() + 12.0, r.top() + 8.0),
        egui::Align2::LEFT_TOP,
        label,
        FontId::proportional(11.0),
        pal.on_surface_muted,
    );
    let shown = truncate_text_to_width(
        ui.painter(),
        value,
        FontId::monospace(12.0),
        (w - 44.0).max(40.0),
    );
    ui.painter().text(
        Pos2::new(r.left() + 12.0, r.top() + 25.0),
        egui::Align2::LEFT_TOP,
        shown,
        FontId::monospace(12.0),
        pal.on_surface,
    );
    paint_glyph(
        ui.painter(),
        Pos2::new(r.right() - 16.0, r.top() + 32.0),
        if copied {
            Icon::Check
        } else {
            Icon::Copy
        },
        14.0,
        if copied {
            pal.led_green
        } else if resp.hovered() {
            pal.accent
        } else {
            pal.on_surface_muted
        },
    );
    resp.clicked()
}
