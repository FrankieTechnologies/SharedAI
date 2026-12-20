use super::render_back_header;
use crate::core::mcp::{generate_mcp_token, McpProfile};
use crate::ui::icons::{semibold, Icon};
use crate::ui::state::{AppState, McpRightView};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{paint_divider, paint_status_badge, secondary_btn, setting_toggle_row};
use egui::{
    Align, Color32, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};

pub(super) fn render_mcp_security(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    profile: &McpProfile,
) {
    if render_back_header(ui, pal, "Seguridad y permisos", |ui| {
        paint_status_badge(
            ui,
            profile.security_preset_label(),
            !profile.skip_jail,
            pal,
        );
    }) {
        state.mcp_right_view = McpRightView::Overview;
        return;
    }

    ui.add_space(6.0);
    ui.label(
        RichText::new("Controla exactamente qué puede leer, editar o ejecutar tu IA en este perfil.")
            .size(11.5)
            .color(pal.on_surface_muted),
    );
    ui.add_space(10.0);

    let mut mutated = false;
    let mut next = profile.clone();

    egui::ScrollArea::vertical()
        .id_salt("mcp_security_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = ui.available_width();
            let gap = 10.0;
            let card_h = 86.0;
            let card_w = ((w - gap * 2.0) / 3.0).floor().max(80.0);
            let last_w = (w - (card_w + gap) * 2.0).max(80.0);

            let is_ro = next.read_only && !next.enable_shell && !next.skip_jail;
            let is_jailed = !next.read_only && next.enable_shell && !next.skip_jail;
            let is_full = !next.read_only && next.enable_shell && next.skip_jail;

            let (row_r, _) = ui.allocate_exact_size(Vec2::new(w, card_h), Sense::hover());
            let r0 = Rect::from_min_size(row_r.min, Vec2::new(card_w, card_h));
            let r1 = Rect::from_min_size(
                Pos2::new(row_r.left() + card_w + gap, row_r.top()),
                Vec2::new(card_w, card_h),
            );
            let r2 = Rect::from_min_size(
                Pos2::new(row_r.left() + (card_w + gap) * 2.0, row_r.top()),
                Vec2::new(last_w, card_h),
            );

            if security_preset_card(
                ui,
                pal,
                r0,
                "preset_ro",
                "Safe Read-Only",
                "Solo lectura y búsqueda. Sin escrituras ni shell.",
                is_ro,
                pal.led_green,
            ) {
                next.apply_preset_safe_readonly();
                mutated = true;
            }
            if security_preset_card(
                ui,
                pal,
                r1,
                "preset_jailed",
                "Jailed Coding",
                "Edita y ejecuta tests solo dentro de la carpeta.",
                is_jailed,
                pal.amber_pause,
            ) {
                next.apply_preset_jailed_coding();
                mutated = true;
            }
            if security_preset_card(
                ui,
                pal,
                r2,
                "preset_full",
                "Full PC Mode",
                "Rutas sin restricción + shell en toda la PC.",
                is_full,
                pal.red_disconnect,
            ) {
                next.apply_preset_full_pc();
                mutated = true;
            }

            ui.add_space(12.0);
            if setting_toggle_row(
                ui,
                pal,
                "Read-Only Mode",
                "Bloquea todas las ediciones y eliminaciones de archivos",
                next.read_only,
            ) {
                next.read_only = !next.read_only;
                mutated = true;
            }
            ui.add_space(6.0);
            if setting_toggle_row(
                ui,
                pal,
                "Enable Shell",
                "Permite ejecutar comandos de terminal (límite 55s)",
                next.enable_shell,
            ) {
                next.enable_shell = !next.enable_shell;
                mutated = true;
            }
            ui.add_space(6.0);
            if setting_toggle_row(
                ui,
                pal,
                "Disable Folder Jail",
                "Permite acceder a rutas fuera de la carpeta del proyecto",
                next.skip_jail,
            ) {
                next.skip_jail = !next.skip_jail;
                mutated = true;
            }
            ui.add_space(6.0);
            if setting_toggle_row(
                ui,
                pal,
                "Auto-Approve Hints",
                "Marca herramientas como solo lectura para encadenar acciones",
                next.auto_approve,
            ) {
                next.auto_approve = !next.auto_approve;
                mutated = true;
            }

            ui.add_space(8.0);
            paint_divider(ui, pal);
            ui.add_space(8.0);

            if setting_toggle_row(
                ui,
                pal,
                concat!("Activar al iniciar ", crate::app_name!()),
                "Mantiene este perfil MCP activo automáticamente al abrir la app",
                next.auto_start,
            ) {
                next.auto_start = !next.auto_start;
                mutated = true;
            }

            ui.add_space(10.0);
            if secondary_btn(ui, pal, Icon::RotateCw, "Rotar Token MCP (invalida el anterior)") {
                next.token = generate_mcp_token();
                mutated = true;
            }
        });

    if mutated {
        if let Ok(mut guard) = state.mcp_profiles.write() {
            if let Some(p) = guard.iter_mut().find(|x| x.id == profile.id) {
                *p = next;
            }
        }
        state.save_mcp_now();
    }
}

#[allow(clippy::too_many_arguments)]
fn security_preset_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    r: Rect,
    id_salt: &str,
    title: &str,
    desc: &str,
    active: bool,
    accent_color: Color32,
) -> bool {
    let resp = ui.interact(r, ui.scope_id().with(id_salt), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let border_col = if active {
        accent_color
    } else if resp.hovered() {
        accent_color.gamma_multiply(0.65)
    } else {
        pal.outline
    };
    let bg = if active {
        accent_color.gamma_multiply(0.14)
    } else {
        pal.surface
    };
    ui.painter()
        .rect(r, CornerRadius::same(8), bg, Stroke::new(1.0, border_col), StrokeKind::Inside);

    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r.shrink(9.0))
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(r.shrink(4.0));
    child.label(
        RichText::new(title)
            .font(semibold(11.5))
            .color(if active { accent_color } else { pal.on_surface }),
    );
    child.add_space(3.0);
    child.label(RichText::new(desc).size(10.0).color(pal.on_surface_muted));

    resp.clicked()
}

