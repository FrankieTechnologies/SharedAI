mod guide;
mod overview;
mod security;
mod tree;

use crate::core::mcp::McpProfile;
use crate::ui::icons::{paint_glyph, paint_two_line_centered, semibold, Icon};
use crate::ui::state::{AppState, AppTab, McpRightView};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{small_accent_btn, toggle_switch, truncate_text_to_width};
use egui::{
    Align, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    Vec2,
};
use guide::render_mcp_connect_guide;
use overview::{render_mcp_overview, render_mcp_settings};
use security::render_mcp_security;
use tree::render_mcp_folder_tree_view;

pub fn render_mcp_profiles_tab(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    let avail_w = ui.available_width();
    let col_gap = 12.0;
    let left_w = ((avail_w - col_gap) * 0.40).floor();
    let right_w = avail_w - col_gap - left_w;
    let col_h = ui.available_height();

    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, col_h),
            Layout::top_down(Align::Min),
            |ui| render_mcp_list_left(state, ui, pal),
        );
        ui.add_space(col_gap);
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, col_h),
            Layout::top_down(Align::Min),
            |ui| {
                egui::Frame::new()
                    .fill(pal.surface_card)
                    .stroke(Stroke::new(1.0, pal.outline))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(
                            (right_w - 30.0).max(200.0),
                            (col_h - 30.0).max(200.0),
                        ));
                        render_mcp_detail_right(state, ctx, ui, pal);
                    });
            },
        );
    });
}

fn render_mcp_list_left(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    let profiles: Vec<McpProfile> = state
        .mcp_profiles
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();

    let active_list: Vec<&McpProfile> = profiles.iter().filter(|p| p.active).collect();
    let inactive_list: Vec<&McpProfile> = profiles.iter().filter(|p| !p.active).collect();

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("Perfiles MCP ({} activos)", active_list.len()))
                .font(semibold(15.0))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if small_accent_btn(ui, pal, "+ Nuevo", 76.0, 26.0) {
                state.active_tab = AppTab::McpCreate;
            }
        });
    });
    ui.add_space(8.0);

    let mut select_req: Option<String> = None;
    let mut toggle_req: Option<(String, bool)> = None;
    let mut remove_req: Option<String> = None;

    egui::ScrollArea::vertical()
        .id_salt("mcp_profiles_list_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let card_w = ui.available_width();

            if profiles.is_empty() {
                egui::Frame::new()
                    .fill(pal.surface_card)
                    .stroke(Stroke::new(1.0, pal.outline))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width((card_w - 30.0).max(120.0));
                        ui.label(
                            RichText::new(
                                "Aún no hay perfiles MCP guardados.\nPulsa '+ Nuevo' para crear uno.",
                            )
                            .size(12.0)
                            .color(pal.on_surface_muted),
                        );
                    });
            }

            let is_exposed = state.is_tunnel_running() && state.public_url.is_some();

            if !active_list.is_empty() {
                ui.label(
                    RichText::new(format!("ACTIVOS ({})", active_list.len()))
                        .font(semibold(10.5))
                        .color(pal.led_green),
                );
                ui.add_space(6.0);
                render_mcp_group_container(
                    ui,
                    pal,
                    card_w,
                    &active_list,
                    is_exposed,
                    state.selected_mcp_id.as_deref(),
                    &mut select_req,
                    &mut remove_req,
                    &mut toggle_req,
                );
            }

            if !inactive_list.is_empty() {
                if !active_list.is_empty() {
                    ui.add_space(18.0);
                }
                ui.label(
                    RichText::new(format!("INACTIVOS ({})", inactive_list.len()))
                        .font(semibold(10.5))
                        .color(pal.on_surface_muted),
                );
                ui.add_space(6.0);
                render_mcp_group_container(
                    ui,
                    pal,
                    card_w,
                    &inactive_list,
                    is_exposed,
                    state.selected_mcp_id.as_deref(),
                    &mut select_req,
                    &mut remove_req,
                    &mut toggle_req,
                );
            }
        });

    if let Some((id, next_active)) = toggle_req {
        if let Ok(mut guard) = state.mcp_profiles.write() {
            if let Some(p) = guard.iter_mut().find(|x| x.id == id) {
                p.active = next_active;
            }
        }
        state.save_mcp_now();
        return;
    }
    if let Some(id) = remove_req {
        state.remove_mcp_profile(&id);
        return;
    }
    if let Some(id) = select_req {
        if state.selected_mcp_id.as_deref() != Some(id.as_str()) {
            state.selected_mcp_id = Some(id);
            state.mcp_right_view = McpRightView::Overview;
            state.renaming_mcp_id = None;
            state.mcp_expose_menu_open = false;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_mcp_group_container(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    card_w: f32,
    items: &[&McpProfile],
    is_exposed: bool,
    selected_id: Option<&str>,
    select_req: &mut Option<String>,
    remove_req: &mut Option<String>,
    toggle_active_req: &mut Option<(String, bool)>,
) {
    const ROW_H: f32 = 62.0;
    let total_h = items.len() as f32 * ROW_H;
    let (container_rect, _) =
        ui.allocate_exact_size(Vec2::new(card_w, total_h), Sense::hover());

    ui.painter()
        .rect_filled(container_rect, CornerRadius::same(10), pal.surface_card);

    for (idx, p) in items.iter().enumerate() {
        let row_rect = Rect::from_min_size(
            Pos2::new(container_rect.left(), container_rect.top() + idx as f32 * ROW_H),
            Vec2::new(card_w, ROW_H),
        );
        let is_first = idx == 0;
        let is_last = idx + 1 == items.len();
        let selected = selected_id == Some(p.id.as_str());

        let row_radius = CornerRadius {
            nw: if is_first { 10 } else { 0 },
            ne: if is_first { 10 } else { 0 },
            sw: if is_last { 10 } else { 0 },
            se: if is_last { 10 } else { 0 },
        };

        let resp = ui.interact(
            row_rect,
            ui.scope_id().with(("mcp_row", &p.id)),
            Sense::click(),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        if selected {
            ui.painter()
                .rect_filled(row_rect, row_radius, pal.accent_card_bg);
            let bar_rect = Rect::from_min_max(
                Pos2::new(row_rect.left() + 1.0, row_rect.top() + 10.0),
                Pos2::new(row_rect.left() + 4.0, row_rect.bottom() - 10.0),
            );
            ui.painter()
                .rect_filled(bar_rect, CornerRadius::same(2), pal.accent);
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(row_rect, row_radius, pal.surface_elevated);
        }

        if idx > 0 {
            ui.painter().line_segment(
                [
                    Pos2::new(row_rect.left() + 1.0, row_rect.top()),
                    Pos2::new(row_rect.right() - 1.0, row_rect.top()),
                ],
                Stroke::new(1.0, pal.outline),
            );
        }

        paint_mcp_row_content(
            ui,
            pal,
            row_rect,
            p,
            is_exposed,
            resp.clicked(),
            select_req,
            remove_req,
            toggle_active_req,
        );
    }

    ui.painter().rect_stroke(
        container_rect,
        CornerRadius::same(10),
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_mcp_row_content(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    rect: Rect,
    p: &McpProfile,
    is_exposed: bool,
    row_clicked: bool,
    select_req: &mut Option<String>,
    remove_req: &mut Option<String>,
    toggle_active_req: &mut Option<(String, bool)>,
) {
    let icon_col = if !p.active {
        pal.outline_variant
    } else if is_exposed {
        pal.led_green
    } else {
        pal.amber_pause
    };
    paint_glyph(
        ui.painter(),
        Pos2::new(rect.left() + 22.0, rect.center().y),
        Icon::Cable,
        18.0,
        icon_col,
    );

    let folder_tag = p
        .project_dir
        .as_ref()
        .and_then(|d| d.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Sin carpeta".to_string());
    let auto_tag = if p.auto_start { " · Auto" } else { "" };
    let sub = format!(
        "{} · {} · {} req{auto_tag}",
        p.security_preset_label(),
        folder_tag,
        p.req_count
    );
    let max_txt_w = (rect.width() - 130.0).max(50.0);
    let title_trunc = truncate_text_to_width(ui.painter(), &p.name, semibold(13.0), max_txt_w);
    let sub_trunc =
        truncate_text_to_width(ui.painter(), &sub, FontId::proportional(10.5), max_txt_w);
    let title_col = if p.active {
        pal.on_surface
    } else {
        pal.on_surface_muted
    };
    paint_two_line_centered(
        ui.painter(),
        rect.left() + 44.0,
        rect.center().y,
        &title_trunc,
        semibold(13.0),
        title_col,
        &sub_trunc,
        FontId::proportional(10.5),
        pal.on_surface_muted,
        6.0,
    );

    let sw_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 52.0, rect.center().y),
        Vec2::new(40.0, 22.0),
    );
    let mut sw_clicked = false;
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt(("mcp_sw", &p.id))
            .max_rect(sw_rect),
        |ui| {
            if toggle_switch(ui, pal, p.active, "Activar perfil MCP") {
                sw_clicked = true;
            }
        },
    );

    let del_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 16.0, rect.center().y),
        Vec2::splat(22.0),
    );
    let del_resp = ui.interact(
        del_rect,
        ui.scope_id().with(("del_mcp", &p.id)),
        Sense::click(),
    );
    if del_resp.hovered() {
        ui.painter()
            .rect_filled(del_rect, CornerRadius::same(6), pal.red_soft);
    }
    paint_glyph(
        ui.painter(),
        del_rect.center(),
        Icon::X,
        14.0,
        if del_resp.hovered() {
            pal.red_disconnect
        } else {
            pal.on_surface_muted
        },
    );

    if sw_clicked {
        *toggle_active_req = Some((p.id.clone(), !p.active));
    } else if del_resp.clicked() {
        *remove_req = Some(p.id.clone());
    } else if row_clicked {
        *select_req = Some(p.id.clone());
    }
}

fn render_mcp_detail_right(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    let Some(sel_id) = state.selected_mcp_id.clone() else {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Selecciona un perfil MCP de la lista o crea uno nuevo.")
                    .size(12.5)
                    .color(pal.on_surface_muted),
            );
        });
        return;
    };

    let Some(profile) = state
        .mcp_profiles
        .read()
        .ok()
        .and_then(|g| g.iter().find(|p| p.id == sel_id).cloned())
    else {
        return;
    };

    match state.mcp_right_view {
        McpRightView::Overview => render_mcp_overview(state, ctx, ui, pal, &profile),
        McpRightView::ConnectGuide => render_mcp_connect_guide(state, ctx, ui, pal, &profile),
        McpRightView::Security => render_mcp_security(state, ui, pal, &profile),
        McpRightView::FolderTree => render_mcp_folder_tree_view(state, ui, pal, &profile),
        McpRightView::Settings => render_mcp_settings(state, ui, pal, &profile),
    }
}


pub(super) fn render_back_header(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    title: &str,
    right_extra: impl FnOnce(&mut egui::Ui),
) -> bool {
    let mut go_back = false;
    ui.horizontal(|ui| {
        let (back_r, back_resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
        if back_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            ui.painter()
                .rect_filled(back_r, CornerRadius::same(6), pal.surface_elevated);
        }
        paint_glyph(
            ui.painter(),
            back_r.center(),
            Icon::ArrowLeft,
            16.0,
            pal.on_surface,
        );
        if back_resp.on_hover_text("Volver").clicked() {
            go_back = true;
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new(title)
                .font(semibold(14.5))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            right_extra(ui);
        });
    });
    go_back
}

