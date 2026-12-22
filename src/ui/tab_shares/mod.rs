mod overview;
mod sync;
mod tree;
mod users;

use crate::core::shares::SharedFolder;
use crate::ui::icons::{paint_glyph, paint_two_line_centered, semibold, Icon};
use crate::ui::state::{AppState, ShareRightView};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{small_accent_btn, toggle_switch, truncate_text_to_width};
use egui::{
    Align, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    Vec2,
};
use overview::{render_right_overview, render_right_settings};
use sync::{render_right_sync, render_right_sync_settings};
use tree::render_right_tree;
use users::{render_right_edit_global, render_right_edit_user, render_right_users};

pub fn render_shares_tab(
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
            |ui| render_shares_left(state, ui, pal),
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
                        render_shares_right(state, ctx, ui, pal);
                    });
            },
        );
    });
}

fn render_shares_left(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    let shares_snapshot: Vec<SharedFolder> = state
        .shares
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();

    let active_list: Vec<&SharedFolder> = shares_snapshot.iter().filter(|s| s.active).collect();
    let inactive_list: Vec<&SharedFolder> = shares_snapshot.iter().filter(|s| !s.active).collect();

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("Shareds ({} activos)", active_list.len()))
                .font(semibold(15.0))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if small_accent_btn(ui, pal, "+ Carpeta", 84.0, 26.0) {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    let allow_dl = state.config.allow_downloads;
                    if state.add_share(dir, "", "", allow_dl).is_ok() {
                        state.share_right_view = ShareRightView::Overview;
                    }
                }
            }
        });
    });
    ui.add_space(8.0);

    let mut select_req: Option<String> = None;
    let mut remove_req: Option<String> = None;
    let mut toggle_active_req: Option<(String, bool)> = None;

    egui::ScrollArea::vertical()
        .id_salt("active_shares_list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let card_w = ui.available_width();

            if shares_snapshot.is_empty() {
                egui::Frame::new()
                    .fill(pal.surface_card)
                    .stroke(Stroke::new(1.0, pal.outline))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width((card_w - 30.0).max(120.0));
                        ui.label(
                            RichText::new(
                                "Aún no hay carpetas guardadas.\nPulsa '+ Carpeta' o arrastra una carpeta aquí.",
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
                render_shares_group_container(
                    ui,
                    pal,
                    card_w,
                    &active_list,
                    is_exposed,
                    state.selected_share_id.as_deref(),
                    &mut select_req,
                    &mut remove_req,
                    &mut toggle_active_req,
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
                render_shares_group_container(
                    ui,
                    pal,
                    card_w,
                    &inactive_list,
                    is_exposed,
                    state.selected_share_id.as_deref(),
                    &mut select_req,
                    &mut remove_req,
                    &mut toggle_active_req,
                );
            }
        });

    if let Some((id, new_val)) = toggle_active_req {
        state.set_share_active(&id, new_val);
        return;
    }
    if let Some(id) = remove_req {
        state.remove_share(&id);
        state.share_right_view = ShareRightView::Overview;
        return;
    }
    if let Some(id) = select_req {
        if state.selected_share_id.as_deref() != Some(id.as_str()) {
            state.selected_share_id = Some(id);
            state.selected_profile_id = None;
            state.share_right_view = ShareRightView::Overview;
            state.editing_user_id = None;
            state.renaming_share_id = None;
            state.refresh_selected_tree();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_shares_group_container(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    card_w: f32,
    items: &[&SharedFolder],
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

    // Fondo unificado del contenedor (estilo lista agrupada de NFC Bridge)
    ui.painter()
        .rect_filled(container_rect, CornerRadius::same(10), pal.surface_card);

    for (idx, sh) in items.iter().enumerate() {
        let row_rect = Rect::from_min_size(
            Pos2::new(container_rect.left(), container_rect.top() + idx as f32 * ROW_H),
            Vec2::new(card_w, ROW_H),
        );

        let is_first = idx == 0;
        let is_last = idx + 1 == items.len();
        let selected = selected_id == Some(sh.id.as_str());

        let row_radius = CornerRadius {
            nw: if is_first { 10 } else { 0 },
            ne: if is_first { 10 } else { 0 },
            sw: if is_last { 10 } else { 0 },
            se: if is_last { 10 } else { 0 },
        };

        let resp = ui.interact(
            row_rect,
            ui.scope_id().with(("share_row", &sh.id)),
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

        paint_share_row_content(
            ui,
            pal,
            row_rect,
            sh,
            is_exposed,
            resp.clicked(),
            select_req,
            remove_req,
            toggle_active_req,
        );
    }

    // Borde exterior limpio del contenedor unificado
    ui.painter().rect_stroke(
        container_rect,
        CornerRadius::same(10),
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_share_row_content(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    rect: Rect,
    sh: &SharedFolder,
    is_exposed: bool,
    row_clicked: bool,
    select_req: &mut Option<String>,
    remove_req: &mut Option<String>,
    toggle_active_req: &mut Option<(String, bool)>,
) {
    let icon_col = if !sh.active {
        pal.outline_variant
    } else if is_exposed {
        pal.led_green
    } else {
        pal.amber_pause
    };
    let share_icon = if sh.sync_enabled {
        Icon::CloudSync
    } else {
        Icon::FolderUsers
    };
    paint_glyph(
        ui.painter(),
        Pos2::new(rect.left() + 22.0, rect.center().y),
        share_icon,
        18.0,
        icon_col,
    );

    let dl_tag = if sh.allow_downloads { "DL" } else { "RO" };
    let auto_tag = if sh.auto_start { " · Auto" } else { "" };
    let usr_tag = if sh.multi_user && !sh.passwords.is_empty() {
        format!(" · {} usr", sh.passwords.len())
    } else {
        String::new()
    };
    let sub = format!("{dl_tag}{auto_tag}{usr_tag} · {} req", sh.req_count);
    let max_txt_w = (rect.width() - 130.0).max(50.0);
    let title_trunc = truncate_text_to_width(
        ui.painter(),
        &sh.session_name,
        semibold(13.0),
        max_txt_w,
    );
    let sub_trunc = truncate_text_to_width(
        ui.painter(),
        &sub,
        FontId::proportional(10.5),
        max_txt_w,
    );
    let title_col = if sh.active {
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
            .id_salt(("share_sw", &sh.id))
            .max_rect(sw_rect),
        |ui| {
            if toggle_switch(ui, pal, sh.active, "Activar shared") {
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
        ui.scope_id().with(("del_share", &sh.id)),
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
    let del_clicked = del_resp.clicked();

    if sw_clicked {
        *toggle_active_req = Some((sh.id.clone(), !sh.active));
    } else if del_clicked {
        *remove_req = Some(sh.id.clone());
    } else if row_clicked {
        *select_req = Some(sh.id.clone());
    }
}

fn render_shares_right(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    let Some(sel_id) = state.selected_share_id.clone() else {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new(
                    "Selecciona o agrega una carpeta compartida para gestionar permisos, usuarios y el árbol de archivos en tiempo real.",
                )
                .size(12.5)
                .color(pal.on_surface_muted),
            );
        });
        return;
    };

    let Some(share) = state
        .shares
        .read()
        .ok()
        .and_then(|g| g.iter().find(|s| s.id == sel_id).cloned())
    else {
        return;
    };

    match state.share_right_view {
        ShareRightView::Overview => render_right_overview(state, ctx, ui, pal, &sel_id, &share),
        ShareRightView::Settings => render_right_settings(state, ui, pal, &sel_id, &share),
        ShareRightView::Users => render_right_users(state, ctx, ui, pal, &sel_id, &share),
        ShareRightView::EditGlobal => render_right_edit_global(state, ui, pal, &sel_id, &share),
        ShareRightView::EditUser => render_right_edit_user(state, ui, pal, &sel_id),
        ShareRightView::Tree => render_right_tree(state, ui, pal, &sel_id, &share),
        ShareRightView::Sync => render_right_sync(state, ctx, ui, pal, &sel_id, &share),
        ShareRightView::SyncSettings => {
            render_right_sync_settings(state, ui, pal, &sel_id, &share)
        }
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

