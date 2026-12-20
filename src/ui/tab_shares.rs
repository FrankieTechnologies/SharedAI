use crate::core::shares::{matches_path_or_ancestor, SharedFolder};
use crate::core::tunnel::TunnelProvider;
use crate::ui::icons::{paint_glyph, paint_two_line_centered, semibold, Icon};
use crate::ui::state::{AppState, AppTab, ShareMoveAnim, ShareRightView};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{
    info_link_tile_w, paint_divider, paint_status_badge, primary_cta_btn, secondary_btn,
    setting_toggle_row, small_accent_btn, small_secondary_btn, styled_singleline_input,
    toggle_switch, truncate_text_to_width, LinkTileAction,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};
use std::collections::HashMap;
use std::time::Instant;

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
    let mut new_last_y: HashMap<String, f32> = HashMap::new();

    let anim_snapshot = state.share_move_anim.clone();
    let anim_t = anim_snapshot.as_ref().map(|a| {
        (a.started_at.elapsed().as_secs_f32() / a.duration_secs.max(0.01)).clamp(0.0, 1.0)
    });
    let anim_share_id = match (&anim_snapshot, anim_t) {
        (Some(a), Some(t)) if t < 1.0 => Some(a.share_id.as_str()),
        _ => None,
    };
    let mut flying_card: Option<(SharedFolder, Rect, bool)> = None;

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
                    state.selected_share_id.as_deref(),
                    anim_share_id,
                    &mut new_last_y,
                    &mut flying_card,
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
                    state.selected_share_id.as_deref(),
                    anim_share_id,
                    &mut new_last_y,
                    &mut flying_card,
                    &mut select_req,
                    &mut remove_req,
                    &mut toggle_active_req,
                );
            }

            // Tarjeta animada flotante al cambiar entre ACTIVOS e INACTIVOS
            if let (Some(anim), Some(t), Some((sh, target_rect, selected))) =
                (&anim_snapshot, anim_t, flying_card)
            {
                if t < 1.0 {
                    let ease = 1.0 - (1.0 - t).powi(3);
                    let cur_y = egui::lerp(anim.from_y..=target_rect.top(), ease);
                    let lift = (1.0 - (2.0 * t - 1.0).powi(2)).max(0.0);
                    let fly_rect = Rect::from_min_size(
                        Pos2::new(target_rect.left(), cur_y),
                        target_rect.size(),
                    );
                    paint_flying_share_card(ui, pal, fly_rect, &sh, selected, lift);
                    ui.ctx().request_repaint();
                }
            }
        });

    if matches!(anim_t, Some(t) if t >= 1.0) {
        state.share_move_anim = None;
    }
    state.share_last_y = new_last_y;

    if let Some((id, new_val)) = toggle_active_req {
        let from_y = state.share_last_y.get(&id).copied();
        state.set_share_active(&id, new_val);
        if let Some(fy) = from_y {
            state.share_move_anim = Some(ShareMoveAnim {
                share_id: id,
                from_y: fy,
                started_at: Instant::now(),
                duration_secs: 0.30,
            });
            ui.ctx().request_repaint();
        }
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
    selected_id: Option<&str>,
    anim_share_id: Option<&str>,
    new_last_y: &mut HashMap<String, f32>,
    flying_card: &mut Option<(SharedFolder, Rect, bool)>,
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
        new_last_y.insert(sh.id.clone(), row_rect.top());

        let is_first = idx == 0;
        let is_last = idx + 1 == items.len();
        let selected = selected_id == Some(sh.id.as_str());

        let row_radius = CornerRadius {
            nw: if is_first { 10 } else { 0 },
            ne: if is_first { 10 } else { 0 },
            sw: if is_last { 10 } else { 0 },
            se: if is_last { 10 } else { 0 },
        };

        if anim_share_id == Some(sh.id.as_str()) {
            // Espacio receptor sutil mientras aterriza la tarjeta animada
            ui.painter()
                .rect_filled(row_rect, row_radius, pal.surface);
            if idx > 0 {
                ui.painter().line_segment(
                    [
                        Pos2::new(row_rect.left() + 1.0, row_rect.top()),
                        Pos2::new(row_rect.right() - 1.0, row_rect.top()),
                    ],
                    Stroke::new(1.0, pal.outline),
                );
            }
            *flying_card = Some(((*sh).clone(), row_rect, selected));
            continue;
        }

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
            true,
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

fn paint_flying_share_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    rect: Rect,
    sh: &SharedFolder,
    selected: bool,
    lift: f32,
) {
    let shadow_alpha = ((if pal.is_dark { 95.0 } else { 48.0 }) * lift)
        .round()
        .clamp(0.0, 255.0) as u8;
    if shadow_alpha > 0 {
        let shadow_rect = rect.translate(Vec2::new(0.0, 4.0 * lift)).expand(2.0 * lift);
        ui.painter().rect_filled(
            shadow_rect,
            CornerRadius::same(12),
            Color32::from_rgba_unmultiplied(0, 0, 0, shadow_alpha),
        );
    }

    let bg = if selected {
        pal.accent_card_bg
    } else {
        pal.surface_elevated
    };
    let border_col = if lift > 0.15 {
        pal.accent_border
    } else {
        pal.outline
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(10),
        bg,
        Stroke::new(1.0, border_col),
        StrokeKind::Inside,
    );

    let mut dummy_sel = None;
    let mut dummy_rem = None;
    let mut dummy_tog = None;
    paint_share_row_content(
        ui,
        pal,
        rect,
        sh,
        false,
        false,
        &mut dummy_sel,
        &mut dummy_rem,
        &mut dummy_tog,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_share_row_content(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    rect: Rect,
    sh: &SharedFolder,
    interactive: bool,
    row_clicked: bool,
    select_req: &mut Option<String>,
    remove_req: &mut Option<String>,
    toggle_active_req: &mut Option<(String, bool)>,
) {
    let icon_col = if !sh.active {
        pal.outline_variant
    } else if sh.requires_password() {
        pal.amber_pause
    } else {
        pal.led_green
    };
    paint_glyph(
        ui.painter(),
        Pos2::new(rect.left() + 22.0, rect.center().y),
        Icon::FolderUsers,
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
    ui.scope_builder(egui::UiBuilder::new().max_rect(sw_rect), |ui| {
        if interactive {
            if toggle_switch(ui, pal, sh.active, "Activar shared") {
                sw_clicked = true;
            }
        } else {
            let track_bg = if sh.active {
                pal.accent
            } else {
                pal.surface
            };
            ui.painter().rect(
                sw_rect,
                CornerRadius::same(11),
                track_bg,
                Stroke::new(1.0, if sh.active { pal.accent } else { pal.outline }),
                StrokeKind::Inside,
            );
            let knob_x = if sh.active {
                sw_rect.right() - 11.0
            } else {
                sw_rect.left() + 11.0
            };
            ui.painter().circle_filled(
                Pos2::new(knob_x, sw_rect.center().y),
                7.5,
                if sh.active {
                    Color32::WHITE
                } else {
                    pal.on_surface_muted
                },
            );
        }
    });

    let del_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 16.0, rect.center().y),
        Vec2::splat(22.0),
    );
    let del_clicked = if interactive {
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
        del_resp.clicked()
    } else {
        paint_glyph(
            ui.painter(),
            del_rect.center(),
            Icon::X,
            14.0,
            pal.on_surface_muted,
        );
        false
    };

    if interactive {
        if sw_clicked {
            *toggle_active_req = Some((sh.id.clone(), !sh.active));
        } else if del_clicked {
            *remove_req = Some(sh.id.clone());
        } else if row_clicked {
            *select_req = Some(sh.id.clone());
        }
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
    }
}

fn render_right_overview(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    sel_id: &str,
    share: &SharedFolder,
) {
    let is_renaming = state.renaming_share_id.as_deref() == Some(sel_id);
    ui.horizontal(|ui| {
        if is_renaming {
            let mut commit_rename = false;
            let mut cancel_rename = false;
            let inp_w = (ui.available_width() - 165.0).clamp(110.0, 260.0);
            let resp = styled_singleline_input(
                ui,
                pal,
                &mut state.rename_share_buf,
                inp_w,
                28.0,
                "Nombre del perfil",
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                commit_rename = true;
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                cancel_rename = true;
            }
            ui.add_space(6.0);
            let (ok_r, ok_resp) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), Sense::click());
            if ok_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            ui.painter().rect(
                ok_r,
                CornerRadius::same(6),
                if ok_resp.hovered() {
                    pal.accent.gamma_multiply(1.12)
                } else {
                    pal.accent
                },
                Stroke::NONE,
                StrokeKind::Inside,
            );
            paint_glyph(ui.painter(), ok_r.center(), Icon::Check, 15.0, pal.on_accent);
            if ok_resp.on_hover_text("Guardar nombre").clicked() {
                commit_rename = true;
            }

            ui.add_space(6.0);
            let (cx_r, cx_resp) = ui.allocate_exact_size(Vec2::new(28.0, 28.0), Sense::click());
            if cx_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            ui.painter().rect(
                cx_r,
                CornerRadius::same(6),
                if cx_resp.hovered() {
                    pal.surface_elevated
                } else {
                    Color32::TRANSPARENT
                },
                Stroke::new(1.0, pal.outline),
                StrokeKind::Inside,
            );
            paint_glyph(
                ui.painter(),
                cx_r.center(),
                Icon::X,
                14.5,
                pal.on_surface_muted,
            );
            if cx_resp.on_hover_text("Cancelar").clicked() {
                cancel_rename = true;
            }

            if commit_rename {
                let buf = state.rename_share_buf.clone();
                state.rename_share(sel_id, &buf);
                state.renaming_share_id = None;
            } else if cancel_rename {
                state.renaming_share_id = None;
            }
        } else {
            ui.label(
                RichText::new(&share.session_name)
                    .font(semibold(16.0))
                    .color(pal.on_surface),
            );
            let (ed_r, ed_resp) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), Sense::click());
            if ed_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                ui.painter()
                    .rect_filled(ed_r, CornerRadius::same(6), pal.surface_elevated);
            }
            paint_glyph(
                ui.painter(),
                ed_r.center(),
                Icon::Pencil,
                14.5,
                if ed_resp.hovered() {
                    pal.on_surface
                } else {
                    pal.on_surface_muted
                },
            );
            if ed_resp.on_hover_text("Renombrar perfil").clicked() {
                state.renaming_share_id = Some(sel_id.to_string());
                state.rename_share_buf = share.session_name.clone();
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Botón de configuración a la derecha del badge Activo
            let (cfg_r, cfg_resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
            if cfg_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            ui.painter().rect(
                cfg_r,
                CornerRadius::same(7),
                if cfg_resp.hovered() {
                    pal.surface_elevated
                } else {
                    pal.surface
                },
                Stroke::new(
                    1.0,
                    if cfg_resp.hovered() {
                        pal.accent_border
                    } else {
                        pal.outline
                    },
                ),
                StrokeKind::Inside,
            );
            paint_glyph(
                ui.painter(),
                cfg_r.center(),
                Icon::Settings,
                15.0,
                if cfg_resp.hovered() {
                    pal.on_surface
                } else {
                    pal.on_surface_muted
                },
            );
            if cfg_resp
                .on_hover_text("Configuración del shared")
                .clicked()
            {
                state.share_right_view = ShareRightView::Settings;
            }
            ui.add_space(6.0);
            let lbl = if share.active { "Activo" } else { "Inactivo" };
            paint_status_badge(ui, lbl, share.active, pal);
        });
    });
    if is_renaming {
        ui.add_space(6.0);
    }
    let path_str = truncate_text_to_width(
        ui.painter(),
        &share.root_dir.display().to_string(),
        FontId::monospace(10.5),
        ui.available_width(),
    );
    ui.label(
        RichText::new(path_str)
            .monospace()
            .size(10.5)
            .color(pal.on_surface_muted),
    );
    ui.add_space(10.0);

    let w = ui.available_width();

    // 1) Arriba: Lista de usuarios + Árbol de carpetas y archivos
    let users_sub = {
        let g_lbl = if !share.global_access_enabled {
            "Global desactivado"
        } else if share.global_has_password() {
            "Global con clave"
        } else {
            "Global libre"
        };
        if share.multi_user {
            format!("{g_lbl} · {} usuario(s)", share.passwords.len())
        } else {
            format!("{g_lbl} · Multiusuarios desactivado")
        }
    };
    if action_nav_card(ui, pal, w, Icon::KeyRound, "Lista de usuarios", &users_sub) {
        state.share_right_view = ShareRightView::Users;
    }

    ui.add_space(8.0);

    let hidden_n = share.hidden_paths.len();
    let nodl_n = share.no_download_paths.len();
    let tree_sub = if hidden_n == 0 && nodl_n == 0 {
        "Ocultar archivos o restringir descargas en tiempo real".to_string()
    } else {
        format!("{hidden_n} oculto(s) · {nodl_n} sin descarga (global)")
    };
    if action_nav_card(
        ui,
        pal,
        w,
        Icon::FolderOpen,
        "Árbol de carpetas y archivos",
        &tree_sub,
    ) {
        state.refresh_selected_tree();
        state.share_right_view = ShareRightView::Tree;
    }

    ui.add_space(12.0);
    paint_divider(ui, pal);
    ui.add_space(10.0);

    // 2) Enlaces y acciones rápidas (estilo vista de túnel / img 2)
    if share.active {
        let (arch_url, web_url, is_pub) = state.share_urls(share, None, None);
        let scope_tag = if is_pub { "público" } else { "local" };

        let web_key = format!("sh_web_{sel_id}");
        match info_link_tile_w(
            ui,
            pal,
            w,
            &format!("Vista web '{}' ({scope_tag})", share.session_name),
            &web_url,
            state.is_copied(&web_key),
        ) {
            LinkTileAction::Copy => state.copy_text(ctx, &web_key, &web_url),
            LinkTileAction::Open => {
                let _ = open::that(&web_url);
            }
            LinkTileAction::None => {}
        }
        ui.add_space(8.0);
        let arch_key = format!("sh_arch_{sel_id}");
        match info_link_tile_w(
            ui,
            pal,
            w,
            &format!("Link arquitectura '{}' ({scope_tag})", share.session_name),
            &arch_url,
            state.is_copied(&arch_key),
        ) {
            LinkTileAction::Copy => state.copy_text(ctx, &arch_key, &arch_url),
            LinkTileAction::Open => {
                let _ = open::that(&arch_url);
            }
            LinkTileAction::None => {}
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let half = ((w - 6.0) * 0.5).floor().max(80.0);
            let half_r = (w - 6.0 - half).max(80.0);
            if small_secondary_btn(ui, pal, "Abrir web", half, 32.0) {
                let _ = open::that(&web_url);
            }
            ui.add_space(6.0);
            if small_secondary_btn(ui, pal, "Abrir carpeta", half_r, 32.0) {
                let _ = open::that(&share.root_dir);
            }
        });
    } else {
        egui::Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width((w - 26.0).max(160.0));
                ui.label(
                    RichText::new(
                        "Shared inactivo. Activa su switch en la lista izquierda para habilitar los enlaces.",
                    )
                    .size(11.5)
                    .color(pal.on_surface_muted),
                );
            });
    }

    // 3) Botón inferior de estado del servidor/túnel (igual que en img 2)
    let srv_running = state.is_server_running();
    let tun_running = state.is_tunnel_running();
    let mut expose_btn_rect: Option<Rect> = None;
    let mut expose_btn_clicked = false;
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if tun_running {
            state.expose_provider_menu_open = false;
            if primary_cta_btn(
                ui,
                pal,
                Icon::Power,
                "Detener túnel y servidor",
                true,
            ) {
                state.stop_all();
            }
        } else {
            let btn_top_y = ui.max_rect().bottom() - 38.0;
            expose_btn_rect = Some(Rect::from_min_size(
                Pos2::new(ui.max_rect().left(), btn_top_y),
                Vec2::new(ui.available_width(), 38.0),
            ));
            if primary_cta_btn(ui, pal, Icon::Radio, "Exponer a red", true) {
                expose_btn_clicked = true;
            }
            ui.add_space(6.0);
            if srv_running {
                if secondary_btn(ui, pal, Icon::Power, "Detener servidor local") {
                    state.expose_provider_menu_open = false;
                    state.stop_all();
                }
            } else if secondary_btn(ui, pal, Icon::Network, "Solo servidor local (sin túnel)") {
                state.expose_provider_menu_open = false;
                state.start_server_and_tunnel(false);
            }
        }
    });

    if expose_btn_clicked {
        state.expose_provider_menu_open = !state.expose_provider_menu_open;
    }

    if state.expose_provider_menu_open {
        if let Some(anchor_r) = expose_btn_rect {
            render_expose_provider_popover(state, ui, pal, anchor_r, expose_btn_clicked);
        }
    }
}

fn render_expose_provider_popover(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    anchor_r: Rect,
    just_toggled: bool,
) {
    let menu_w = anchor_r.width().max(260.0);
    let row_h = 44.0;
    let max_list_h = 280.0_f32;
    let list_h = (TunnelProvider::ALL.len() as f32 * (row_h + 4.0)).min(max_list_h);
    let est_h = 34.0 + list_h + 16.0;
    let win_r = ui.ctx().content_rect();
    let pos_x = anchor_r.left().clamp(win_r.left() + 8.0, (win_r.right() - menu_w - 8.0).max(8.0));
    let pos_y = (anchor_r.top() - est_h - 6.0).max(win_r.top() + 48.0);

    let mut chosen: Option<(TunnelProvider, bool)> = None;
    let mut area_rect = Rect::NOTHING;

    egui::Area::new(egui::Id::unique("shares_expose_provider_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(pos_x, pos_y))
        .show(ui.ctx(), |ui| {
            let frame_resp = egui::Frame::new()
                .fill(pal.surface_card)
                .stroke(Stroke::new(1.0, pal.outline_variant))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(10))
                .shadow(egui::Shadow {
                    offset: [0, 6],
                    blur: 18,
                    spread: 0,
                    color: Color32::from_black_alpha(if pal.is_dark { 140 } else { 55 }),
                })
                .show(ui, |ui| {
                    ui.set_width((menu_w - 22.0).max(200.0));
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(
                        RichText::new("Seleccionar proveedor de túnel")
                            .font(semibold(12.0))
                            .color(pal.on_surface_muted),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("shares_expose_provider_scroll")
                        .max_height(max_list_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let item_w = ui.available_width();
                            for provider in TunnelProvider::ALL {
                                let installed = state
                                    .installed_cache
                                    .get(&provider)
                                    .copied()
                                    .unwrap_or(false);
                                let selected = state.selected_provider == provider;
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::new(item_w, row_h), Sense::click());
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let bg = if resp.hovered() {
                                    pal.surface_elevated
                                } else if selected {
                                    pal.accent_card_bg
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let stroke = if selected {
                                    Stroke::new(1.0, pal.accent_border)
                                } else {
                                    Stroke::NONE
                                };
                                ui.painter()
                                    .rect(r, CornerRadius::same(8), bg, stroke, StrokeKind::Inside);

                                crate::ui::icons::paint_provider_logo(
                                    ui,
                                    Pos2::new(r.left() + 18.0, r.center().y),
                                    18.0,
                                    provider,
                                    if installed {
                                        pal.accent
                                    } else {
                                        pal.outline_variant
                                    },
                                );

                                let max_tw = (item_w - 92.0).max(80.0);
                                let t_trunc = truncate_text_to_width(
                                    ui.painter(),
                                    provider.label(),
                                    semibold(12.5),
                                    max_tw,
                                );
                                let s_trunc = truncate_text_to_width(
                                    ui.painter(),
                                    provider.subtitle(),
                                    FontId::proportional(10.5),
                                    max_tw,
                                );
                                paint_two_line_centered(
                                    ui.painter(),
                                    r.left() + 38.0,
                                    r.center().y,
                                    &t_trunc,
                                    semibold(12.5),
                                    if installed {
                                        pal.on_surface
                                    } else {
                                        pal.on_surface_muted
                                    },
                                    &s_trunc,
                                    FontId::proportional(10.5),
                                    pal.on_surface_muted,
                                    4.0,
                                );

                                if installed {
                                    ui.painter().circle_filled(
                                        Pos2::new(r.right() - 14.0, r.center().y),
                                        3.5,
                                        pal.accent,
                                    );
                                } else {
                                    ui.painter().text(
                                        Pos2::new(r.right() - 10.0, r.center().y),
                                        egui::Align2::RIGHT_CENTER,
                                        "Instalar",
                                        FontId::proportional(10.5),
                                        pal.on_surface_muted,
                                    );
                                }

                                if resp.clicked() {
                                    chosen = Some((provider, installed));
                                }
                            }
                        });
                });
            area_rect = frame_resp.response.rect;
        });

    if let Some((provider, installed)) = chosen {
        state.selected_provider = provider;
        state.expose_provider_menu_open = false;
        if installed {
            state.start_server_and_tunnel(true);
        } else {
            state.active_tab = AppTab::Tunnel;
        }
        return;
    }

    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.expose_provider_menu_open = false;
        return;
    }

    if !just_toggled
        && ui.input(|i| i.pointer.any_click())
        && ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| !area_rect.contains(p) && !anchor_r.contains(p))
    {
        state.expose_provider_menu_open = false;
    }
}

fn render_right_settings(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    sel_id: &str,
    share: &SharedFolder,
) {
    if render_back_header(ui, pal, "Configuración del shared", |_| {}) {
        state.share_right_view = ShareRightView::Overview;
        return;
    }
    ui.add_space(8.0);
    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if setting_toggle_row(
                ui,
                pal,
                "Auto-iniciar",
                "Activa este shared automáticamente al abrir la app.",
                share.auto_start,
            ) {
                if let Ok(mut guard) = state.shares.write() {
                    if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                        sh.auto_start = !sh.auto_start;
                    }
                }
                state.save_shares_now();
            }
            ui.add_space(8.0);
            paint_divider(ui, pal);
            ui.add_space(8.0);
            if setting_toggle_row(
                ui,
                pal,
                "Permitir descargas",
                "Habilita o bloquea descargas por defecto en tiempo real.",
                share.allow_downloads,
            ) {
                if let Ok(mut guard) = state.shares.write() {
                    if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                        sh.allow_downloads = !sh.allow_downloads;
                    }
                }
                state.save_shares_now();
            }
            ui.add_space(8.0);
            paint_divider(ui, pal);
            ui.add_space(8.0);
            if setting_toggle_row(
                ui,
                pal,
                "Multiusuarios",
                "Permite crear usuarios adicionales aparte de Global.",
                share.multi_user,
            ) {
                if let Ok(mut guard) = state.shares.write() {
                    if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                        sh.multi_user = !sh.multi_user;
                    }
                }
                state.save_shares_now();
            }
            if share.multi_user {
                ui.add_space(8.0);
                paint_divider(ui, pal);
                ui.add_space(8.0);
                if setting_toggle_row(
                    ui,
                    pal,
                    "Mostrar lista de usuarios",
                    "Muestra los nombres visibles al pulsar 'Cambiar de usuario' en la web.",
                    share.show_user_list,
                ) {
                    if let Ok(mut guard) = state.shares.write() {
                        if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                            sh.show_user_list = !sh.show_user_list;
                        }
                    }
                    state.save_shares_now();
                }
            }
        });
}

fn action_nav_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    width: f32,
    icon: Icon,
    title: &str,
    subtitle: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 58.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let bg = if resp.hovered() {
        pal.surface_elevated
    } else {
        pal.surface
    };
    let stroke = if resp.hovered() {
        Stroke::new(1.0, pal.accent_border)
    } else {
        Stroke::new(1.0, pal.outline)
    };
    ui.painter()
        .rect(rect, CornerRadius::same(8), bg, stroke, StrokeKind::Inside);

    let icon_bg = Rect::from_center_size(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        Vec2::splat(32.0),
    );
    ui.painter()
        .rect_filled(icon_bg, CornerRadius::same(8), pal.accent_soft);
    paint_glyph(ui.painter(), icon_bg.center(), icon, 16.0, pal.accent_on_soft);

    let max_txt_w = (width - 84.0).max(80.0);
    let t_trunc = truncate_text_to_width(ui.painter(), title, semibold(12.5), max_txt_w);
    let s_trunc = truncate_text_to_width(
        ui.painter(),
        subtitle,
        FontId::proportional(10.5),
        max_txt_w,
    );
    paint_two_line_centered(
        ui.painter(),
        rect.left() + 52.0,
        rect.center().y,
        &t_trunc,
        semibold(12.5),
        pal.on_surface,
        &s_trunc,
        FontId::proportional(10.5),
        pal.on_surface_muted,
        6.0,
    );

    paint_glyph(
        ui.painter(),
        Pos2::new(rect.right() - 16.0, rect.center().y),
        Icon::ChevronRight,
        18.0,
        if resp.hovered() {
            pal.accent_on_soft
        } else {
            pal.on_surface_muted
        },
    );

    resp.clicked()
}

fn render_back_header(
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

fn render_right_users(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    sel_id: &str,
    share: &SharedFolder,
) {
    let mut create_new_user = false;
    if render_back_header(ui, pal, "Lista de usuarios", |ui| {
        if share.multi_user && small_accent_btn(ui, pal, "+ Usuario", 82.0, 26.0) {
            create_new_user = true;
        }
    }) {
        state.share_right_view = ShareRightView::Overview;
        return;
    }

    if create_new_user {
        state.editing_user_id = None;
        state.user_label_buf.clear();
        state.user_username_buf.clear();
        state.user_password_buf.clear();
        state.user_req_username = false;
        state.user_req_password = true;
        state.user_allow_downloads = share.allow_downloads;
        state.share_right_view = ShareRightView::EditUser;
        return;
    }

    ui.add_space(8.0);

    let mut open_global_editor = false;
    let mut open_user_editor: Option<String> = None;
    let mut remove_prof: Option<String> = None;
    let mut open_tree_for: Option<Option<String>> = None;
    let mut copy_link_for: Option<(String, Option<String>, Option<String>)> = None;

    egui::ScrollArea::vertical()
        .id_salt(("users_cards_list", sel_id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let row_w = ui.available_width();

            // 1) Tarjeta GLOBAL (mismo estilo que cada usuario)
            {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 56.0), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let bg = if resp.hovered() {
                    pal.surface_elevated
                } else {
                    pal.surface
                };
                let stroke = if resp.hovered() {
                    Stroke::new(1.0, pal.accent_border)
                } else {
                    Stroke::new(1.0, pal.outline)
                };
                ui.painter()
                    .rect(rect, CornerRadius::same(8), bg, stroke, StrokeKind::Inside);

                let ic_bg = Rect::from_center_size(
                    Pos2::new(rect.left() + 24.0, rect.center().y),
                    Vec2::splat(32.0),
                );
                ui.painter()
                    .rect_filled(ic_bg, CornerRadius::same(8), pal.accent_soft);
                paint_glyph(
                    ui.painter(),
                    ic_bg.center(),
                    Icon::Globe,
                    16.0,
                    pal.accent_on_soft,
                );

                let g_auth = if !share.global_access_enabled {
                    "Acceso desactivado (solo reglas/árbol)"
                } else if share.global_has_password() {
                    "Por defecto · Contraseña requerida"
                } else {
                    "Por defecto · Sin contraseña"
                };
                let g_dl = if share.allow_downloads { "DL" } else { "RO" };
                let g_sub = format!("{g_auth} · {g_dl}");
                let max_txt = (row_w - 116.0).max(60.0);
                let sub_t = truncate_text_to_width(
                    ui.painter(),
                    &g_sub,
                    FontId::proportional(10.5),
                    max_txt,
                );
                paint_two_line_centered(
                    ui.painter(),
                    rect.left() + 48.0,
                    rect.center().y,
                    "Global",
                    semibold(13.0),
                    pal.on_surface,
                    &sub_t,
                    FontId::proportional(10.5),
                    pal.on_surface_muted,
                    2.0,
                );

                // Botón rápido árbol global
                let tr_rect = Rect::from_center_size(
                    Pos2::new(rect.right() - 44.0, rect.center().y),
                    Vec2::splat(26.0),
                );
                let tr_resp = ui.interact(
                    tr_rect,
                    ui.scope_id().with(("tr_global", sel_id)),
                    Sense::click(),
                );
                if tr_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter()
                        .rect_filled(tr_rect, CornerRadius::same(6), pal.surface_card);
                }
                paint_glyph(
                    ui.painter(),
                    tr_rect.center(),
                    Icon::FolderOpen,
                    14.0,
                    pal.accent_on_soft,
                );

                paint_glyph(
                    ui.painter(),
                    Pos2::new(rect.right() - 16.0, rect.center().y),
                    Icon::ChevronRight,
                    17.0,
                    pal.on_surface_muted,
                );

                if tr_resp
                    .on_hover_text("Ver árbol de archivos (Global)")
                    .clicked()
                {
                    open_tree_for = Some(None);
                } else if resp.clicked() {
                    open_global_editor = true;
                }
            }

            // 2) Tarjetas de usuarios adicionales (si multi_user está activo)
            if !share.multi_user {
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.outline))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width((row_w - 22.0).max(120.0));
                        ui.label(
                            RichText::new(
                                "Multiusuarios está desactivado. Actívalo en el panel principal para crear usuarios adicionales.",
                            )
                            .size(11.5)
                            .color(pal.on_surface_muted),
                        );
                    });
            } else {
                if !share.passwords.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("USUARIOS ({})", share.passwords.len()))
                            .font(semibold(10.5))
                            .color(pal.on_surface_muted),
                    );
                } else {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Sin usuarios creados todavía. Pulsa '+ Usuario' para añadir uno.")
                            .size(11.5)
                            .color(pal.on_surface_muted),
                    );
                }

                for prof in &share.passwords {
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(row_w, 56.0), Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let bg = if resp.hovered() {
                        pal.surface_elevated
                    } else {
                        pal.surface
                    };
                    let stroke = if resp.hovered() {
                        Stroke::new(1.0, pal.accent_border)
                    } else {
                        Stroke::new(1.0, pal.outline)
                    };
                    ui.painter()
                        .rect(rect, CornerRadius::same(8), bg, stroke, StrokeKind::Inside);

                    let ic_bg = Rect::from_center_size(
                        Pos2::new(rect.left() + 24.0, rect.center().y),
                        Vec2::splat(32.0),
                    );
                    ui.painter()
                        .rect_filled(ic_bg, CornerRadius::same(8), pal.surface_elevated);
                    paint_glyph(
                        ui.painter(),
                        ic_bg.center(),
                        Icon::KeyRound,
                        15.0,
                        pal.amber_pause,
                    );

                    let auth_mode = match (prof.require_username, prof.require_password) {
                        (true, true) => "Username + Contraseña",
                        (true, false) => "Solo Username",
                        (false, true) => "Solo Contraseña",
                        (false, false) => "Acceso directo",
                    };
                    let dl_tag = if prof.allow_downloads { "DL" } else { "RO" };
                    let sub_str = format!("{auth_mode} · {dl_tag}");
                    let max_txt = (row_w - 154.0).max(60.0);
                    let name_t = truncate_text_to_width(
                        ui.painter(),
                        &prof.label,
                        semibold(12.5),
                        max_txt,
                    );
                    let sub_t = truncate_text_to_width(
                        ui.painter(),
                        &sub_str,
                        FontId::proportional(10.5),
                        max_txt,
                    );
                    paint_two_line_centered(
                        ui.painter(),
                        rect.left() + 48.0,
                        rect.center().y,
                        &name_t,
                        semibold(12.5),
                        pal.on_surface,
                        &sub_t,
                        FontId::proportional(10.5),
                        pal.on_surface_muted,
                        2.0,
                    );

                    // Copiar enlace directo
                    let cp_rect = Rect::from_center_size(
                        Pos2::new(rect.right() - 80.0, rect.center().y),
                        Vec2::splat(26.0),
                    );
                    let cp_resp = ui.interact(
                        cp_rect,
                        ui.scope_id().with(("cp_usr", &prof.id)),
                        Sense::click(),
                    );
                    if cp_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter()
                            .rect_filled(cp_rect, CornerRadius::same(6), pal.surface_card);
                    }
                    let cp_key = format!("usr_link_{}", prof.id);
                    let is_cp = state.is_copied(&cp_key);
                    paint_glyph(
                        ui.painter(),
                        cp_rect.center(),
                        if is_cp { Icon::Check } else { Icon::Copy },
                        14.0,
                        if is_cp {
                            pal.led_green
                        } else {
                            pal.on_surface_muted
                        },
                    );

                    // Árbol de este usuario
                    let tr_rect = Rect::from_center_size(
                        Pos2::new(rect.right() - 50.0, rect.center().y),
                        Vec2::splat(26.0),
                    );
                    let tr_resp = ui.interact(
                        tr_rect,
                        ui.scope_id().with(("tr_usr", &prof.id)),
                        Sense::click(),
                    );
                    if tr_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter()
                            .rect_filled(tr_rect, CornerRadius::same(6), pal.surface_card);
                    }
                    paint_glyph(
                        ui.painter(),
                        tr_rect.center(),
                        Icon::FolderOpen,
                        14.0,
                        pal.accent_on_soft,
                    );

                    // Eliminar usuario
                    let del_rect = Rect::from_center_size(
                        Pos2::new(rect.right() - 20.0, rect.center().y),
                        Vec2::splat(24.0),
                    );
                    let del_resp = ui.interact(
                        del_rect,
                        ui.scope_id().with(("del_usr", &prof.id)),
                        Sense::click(),
                    );
                    if del_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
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

                    if cp_resp
                        .on_hover_text("Copiar enlace web con credenciales de este usuario")
                        .clicked()
                    {
                        let u_opt = if prof.require_username {
                            Some(prof.effective_username().to_string())
                        } else {
                            None
                        };
                        let p_opt = if prof.require_password {
                            Some(prof.password.clone())
                        } else {
                            None
                        };
                        copy_link_for = Some((prof.id.clone(), u_opt, p_opt));
                    } else if tr_resp
                        .on_hover_text("Editar árbol de archivos para este usuario")
                        .clicked()
                    {
                        open_tree_for = Some(Some(prof.id.clone()));
                    } else if del_resp.on_hover_text("Eliminar usuario").clicked() {
                        remove_prof = Some(prof.id.clone());
                    } else if resp.clicked() {
                        open_user_editor = Some(prof.id.clone());
                    }
                }
            }
        });

    if open_global_editor {
        state.global_access_enabled = share.global_access_enabled;
        state.global_req_password = share.global_require_password;
        state.global_pw_buf = share.global_password.clone();
        state.share_right_view = ShareRightView::EditGlobal;
        return;
    }
    if let Some(pid) = open_user_editor {
        if let Some(p) = share.passwords.iter().find(|x| x.id == pid) {
            state.editing_user_id = Some(p.id.clone());
            state.user_label_buf = p.label.clone();
            state.user_username_buf = p.username.clone();
            state.user_password_buf = p.password.clone();
            state.user_req_username = p.require_username;
            state.user_req_password = p.require_password;
            state.user_allow_downloads = p.allow_downloads;
            state.share_right_view = ShareRightView::EditUser;
        }
        return;
    }
    if let Some((pid, u_opt, p_opt)) = copy_link_for {
        let (_, web_url, _) = state.share_urls(share, u_opt.as_deref(), p_opt.as_deref());
        state.copy_text(ctx, &format!("usr_link_{pid}"), &web_url);
    }
    if let Some(prof_opt) = open_tree_for {
        state.selected_profile_id = prof_opt;
        state.refresh_selected_tree();
        state.share_right_view = ShareRightView::Tree;
    }
    if let Some(pid) = remove_prof {
        state.remove_password_profile(sel_id, &pid);
    }
}

fn render_right_edit_global(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    sel_id: &str,
    share: &SharedFolder,
) {
    if render_back_header(ui, pal, "Configurar Global", |_| {}) {
        state.share_right_view = ShareRightView::Users;
        return;
    }
    ui.add_space(10.0);

    ui.label(
        RichText::new("PERMISOS")
            .font(semibold(10.5))
            .color(pal.on_surface_muted),
    );
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            if setting_toggle_row(
                ui,
                pal,
                "Permitir descargas",
                "Permite descargar archivos al entrar como Global.",
                share.allow_downloads,
            ) {
                if let Ok(mut guard) = state.shares.write() {
                    if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                        sh.allow_downloads = !sh.allow_downloads;
                    }
                }
                state.save_shares_now();
            }
        });

    ui.add_space(12.0);
    ui.label(
        RichText::new("INICIO DE SESIÓN (GLOBAL)")
            .font(semibold(10.5))
            .color(pal.on_surface_muted),
    );
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            if setting_toggle_row(
                ui,
                pal,
                "Permitir acceso como Global",
                "Si se desactiva, al abrir el link irá directo a la lista de usuarios o al login (el árbol Global sigue aplicando).",
                state.global_access_enabled,
            ) {
                state.global_access_enabled = !state.global_access_enabled;
            }
            if state.global_access_enabled {
                ui.add_space(8.0);
                paint_divider(ui, pal);
                ui.add_space(8.0);
                if setting_toggle_row(
                    ui,
                    pal,
                    "Contraseña",
                    "Solicita contraseña al entrar por defecto como Global.",
                    state.global_req_password,
                ) {
                    state.global_req_password = !state.global_req_password;
                }
                if state.global_req_password {
                    ui.add_space(8.0);
                    let w = ui.available_width();
                    styled_singleline_input(
                        ui,
                        pal,
                        &mut state.global_pw_buf,
                        w,
                        30.0,
                        "Contraseña de acceso Global",
                    );
                }
            }
        });

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 8.0) * 0.5;
            if small_secondary_btn(ui, pal, "Cancelar", half, 32.0) {
                state.share_right_view = ShareRightView::Users;
            }
            ui.add_space(8.0);
            if small_accent_btn(ui, pal, "Guardar Global", half, 32.0) {
                if let Ok(mut guard) = state.shares.write() {
                    if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                        sh.global_access_enabled = state.global_access_enabled;
                        sh.global_require_password = state.global_req_password;
                        sh.global_password = state.global_pw_buf.trim().to_string();
                    }
                }
                state.save_shares_now();
                state.share_right_view = ShareRightView::Users;
            }
        });
    });
}

fn render_right_edit_user(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    sel_id: &str,
) {
    let is_edit = state.editing_user_id.is_some();
    let title = if is_edit {
        "Editar usuario"
    } else {
        "Nuevo usuario"
    };
    if render_back_header(ui, pal, title, |_| {}) {
        state.editing_user_id = None;
        state.share_right_view = ShareRightView::Users;
        return;
    }
    ui.add_space(8.0);

    egui::ScrollArea::vertical()
        .id_salt("user_editor_scroll")
        .max_height((ui.available_height() - 42.0).max(160.0))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let w = ui.available_width();

            ui.label(
                RichText::new("IDENTIDAD Y CREDENCIALES")
                    .font(semibold(10.5))
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("Usuario (nombre visible en la lista web)")
                    .size(11.0)
                    .color(pal.on_surface_muted),
            );
            styled_singleline_input(
                ui,
                pal,
                &mut state.user_label_buf,
                w,
                28.0,
                "Ej. Equipo Dev / Carlos",
            );

            ui.add_space(6.0);
            ui.label(
                RichText::new("Username (credencial oculta para iniciar sesión)")
                    .size(11.0)
                    .color(pal.on_surface_muted),
            );
            styled_singleline_input(
                ui,
                pal,
                &mut state.user_username_buf,
                w,
                28.0,
                "Ej. carlos_dev (nunca se muestra en la lista)",
            );

            ui.add_space(6.0);
            ui.label(
                RichText::new("Contraseña")
                    .size(11.0)
                    .color(pal.on_surface_muted),
            );
            styled_singleline_input(
                ui,
                pal,
                &mut state.user_password_buf,
                w,
                28.0,
                "Contraseña de acceso",
            );

            ui.add_space(10.0);
            ui.label(
                RichText::new("PERMISOS")
                    .font(semibold(10.5))
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(pal.surface_elevated)
                .stroke(Stroke::new(1.0, pal.outline))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    if setting_toggle_row(
                        ui,
                        pal,
                        "Permitir descargas",
                        "Habilita descargas para este usuario.",
                        state.user_allow_downloads,
                    ) {
                        state.user_allow_downloads = !state.user_allow_downloads;
                    }
                });

            ui.add_space(10.0);
            ui.label(
                RichText::new("INICIO DE SESIÓN")
                    .font(semibold(10.5))
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(pal.surface_elevated)
                .stroke(Stroke::new(1.0, pal.outline))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    if setting_toggle_row(
                        ui,
                        pal,
                        "Username",
                        "Solicita ingresar el username para acceder.",
                        state.user_req_username,
                    ) {
                        state.user_req_username = !state.user_req_username;
                    }
                    ui.add_space(6.0);
                    paint_divider(ui, pal);
                    ui.add_space(6.0);
                    if setting_toggle_row(
                        ui,
                        pal,
                        "Contraseña",
                        "Solicita ingresar la contraseña para acceder.",
                        state.user_req_password,
                    ) {
                        state.user_req_password = !state.user_req_password;
                    }
                });
        });

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.horizontal(|ui| {
            let half = (ui.available_width() - 8.0) * 0.5;
            if small_secondary_btn(ui, pal, "Cancelar", half, 32.0) {
                state.editing_user_id = None;
                state.share_right_view = ShareRightView::Users;
            }
            ui.add_space(8.0);
            let save_lbl = if is_edit {
                "Guardar cambios"
            } else {
                "Crear usuario"
            };
            if small_accent_btn(ui, pal, save_lbl, half, 32.0) {
                state.save_user_from_editor(sel_id);
            }
        });
    });
}

fn render_right_tree(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    sel_id: &str,
    share: &SharedFolder,
) {
    let mut do_refresh = false;
    if render_back_header(ui, pal, "Árbol de carpetas y archivos", |ui| {
        let (ref_r, ref_resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
        if ref_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            ui.painter()
                .rect_filled(ref_r, CornerRadius::same(6), pal.surface_elevated);
        }
        paint_glyph(
            ui.painter(),
            ref_r.center(),
            Icon::RotateCw,
            16.0,
            pal.on_surface_muted,
        );
        if ref_resp.on_hover_text("Refrescar árbol ahora").clicked() {
            do_refresh = true;
        }
    }) {
        state.share_right_view = ShareRightView::Overview;
        return;
    }
    if do_refresh {
        state.refresh_selected_tree();
    }

    ui.add_space(8.0);

    // Barra superior de perfiles (SIN botón de agregar)
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
        let global_selected = state.selected_profile_id.is_none();
        let g_clicked = if global_selected {
            small_accent_btn(ui, pal, "Todos (Global)", 98.0, 24.0)
        } else {
            small_secondary_btn(ui, pal, "Todos (Global)", 98.0, 24.0)
        };
        if g_clicked {
            state.selected_profile_id = None;
        }

        if share.multi_user {
            for prof in &share.passwords {
                let is_sel = state.selected_profile_id.as_deref() == Some(prof.id.as_str());
                let w = (prof.label.chars().count() as f32 * 7.2 + 30.0).clamp(72.0, 140.0);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().rect(
                    r,
                    CornerRadius::same(8),
                    if is_sel {
                        pal.accent_soft
                    } else {
                        pal.surface_elevated
                    },
                    Stroke::new(
                        1.0,
                        if is_sel {
                            pal.accent_border
                        } else {
                            pal.outline
                        },
                    ),
                    StrokeKind::Inside,
                );
                let txt = truncate_text_to_width(
                    ui.painter(),
                    &prof.label,
                    FontId::proportional(11.0),
                    (w - 26.0).max(24.0),
                );
                paint_glyph(
                    ui.painter(),
                    Pos2::new(r.left() + 11.0, r.center().y),
                    Icon::KeyRound,
                    12.0,
                    if is_sel {
                        pal.accent_on_soft
                    } else {
                        pal.amber_pause
                    },
                );
                ui.painter().text(
                    Pos2::new(r.left() + 20.0, r.center().y),
                    egui::Align2::LEFT_CENTER,
                    txt,
                    FontId::proportional(11.0),
                    if is_sel {
                        pal.accent_on_soft
                    } else {
                        pal.on_surface
                    },
                );
                if resp.clicked() {
                    state.selected_profile_id = Some(prof.id.clone());
                }
            }
        }
    });

    ui.add_space(6.0);
    let active_prof = if share.multi_user {
        state
            .selected_profile_id
            .as_deref()
            .and_then(|pid| share.passwords.iter().find(|p| p.id == pid))
    } else {
        None
    };
    let scope_hint = match active_prof {
        Some(p) => format!(
            "Editando reglas para '{}' (los archivos nuevos aparecen visibles por defecto)",
            p.label
        ),
        None => {
            if share.multi_user && !share.passwords.is_empty() {
                "Reglas globales (aplican a todos los usuarios)".to_string()
            } else {
                "Reglas globales · Oculta archivos o restringe descargas en el árbol".to_string()
            }
        }
    };
    ui.label(
        RichText::new(scope_hint)
            .size(10.5)
            .color(if active_prof.is_some() {
                pal.amber_pause
            } else {
                pal.on_surface_muted
            }),
    );

    ui.add_space(6.0);
    paint_divider(ui, pal);
    ui.add_space(6.0);

    let mut toggle_expand: Option<String> = None;
    let mut toggle_hide: Option<(String, bool)> = None;
    let mut toggle_nodl: Option<String> = None;

    let selected_prof_id = active_prof.map(|p| p.id.clone());
    // En Global siempre permitimos marcar restricciones de descarga (para que las hereden usuarios con descargas activas);
    // en un usuario individual solo se muestran si ese usuario tiene permiso de descargas.
    let show_dl_col = match active_prof {
        Some(p) => p.allow_downloads,
        None => share.allow_downloads || share.multi_user,
    };

    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            egui::ScrollArea::vertical()
                .id_salt(("share_tree_scroll", sel_id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;

                    let root_name = share
                        .root_dir
                        .file_name()
                        .map(|n| format!("{}/", n.to_string_lossy()))
                        .unwrap_or_else(|| "/".to_string());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 24.0),
                            Sense::hover(),
                        );
                        paint_glyph(
                            ui.painter(),
                            Pos2::new(r.left() + 10.0, r.center().y),
                            Icon::FolderOpen,
                            15.0,
                            pal.accent,
                        );
                        ui.painter().text(
                            Pos2::new(r.left() + 24.0, r.center().y),
                            egui::Align2::LEFT_CENTER,
                            root_name,
                            FontId::monospace(12.0),
                            pal.on_surface,
                        );
                    });

                    let expanded_set = state.expanded_dirs.get(sel_id);
                    let row_w = ui.available_width();
                    let indent_step = 18.0;
                    let line_col = pal.outline_variant;

                    for row in &state.tree_rows_cache {
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::new(row_w, 26.0), Sense::hover());

                        let hidden_global =
                            matches_path_or_ancestor(&share.hidden_paths, &row.rel_posix);
                        let hidden_prof = active_prof.is_some_and(|p| {
                            matches_path_or_ancestor(&p.hidden_paths, &row.rel_posix)
                        });
                        let unhidden_global =
                            matches_path_or_ancestor(&share.unhidden_paths, &row.rel_posix);
                        let unhidden_prof = active_prof.is_some_and(|p| {
                            matches_path_or_ancestor(&p.unhidden_paths, &row.rel_posix)
                        });
                        let hidden_by_exclusion =
                            row.is_excluded_default && !(unhidden_global || unhidden_prof);
                        let is_hidden_effective = share.is_hidden_effective(
                            &row.rel_posix,
                            row.is_excluded_default,
                            active_prof,
                        );

                        let nodl_global =
                            matches_path_or_ancestor(&share.no_download_paths, &row.rel_posix);
                        let nodl_prof = active_prof.is_some_and(|p| {
                            matches_path_or_ancestor(&p.no_download_paths, &row.rel_posix)
                        });

                        if resp.hovered() {
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::same(6),
                                pal.surface_elevated,
                            );
                        }

                        let base_x = r.left() + 10.0;
                        for (lvl, has_next) in row.ancestor_has_next.iter().enumerate() {
                            if *has_next {
                                let lx = base_x + (lvl as f32) * indent_step;
                                ui.painter().line_segment(
                                    [Pos2::new(lx, r.top()), Pos2::new(lx, r.bottom())],
                                    Stroke::new(1.0, line_col),
                                );
                            }
                        }
                        let cur_x = base_x + (row.depth as f32) * indent_step;
                        let cy = r.center().y;
                        let v_bot = if row.is_last { cy } else { r.bottom() };
                        ui.painter().line_segment(
                            [Pos2::new(cur_x, r.top()), Pos2::new(cur_x, v_bot)],
                            Stroke::new(1.0, line_col),
                        );
                        ui.painter().line_segment(
                            [Pos2::new(cur_x, cy), Pos2::new(cur_x + 10.0, cy)],
                            Stroke::new(1.0, line_col),
                        );

                        let mut x = cur_x + 14.0;
                        let is_expanded =
                            expanded_set.is_some_and(|set| set.contains(&row.rel_posix));

                        let actions_w = if show_dl_col { 58.0 } else { 30.0 };
                        let label_rect = Rect::from_min_max(
                            Pos2::new(x, r.top()),
                            Pos2::new((r.right() - actions_w - 4.0).max(x + 20.0), r.bottom()),
                        );
                        if row.is_dir && row.has_children {
                            let dir_resp = ui.interact(
                                label_rect,
                                ui.scope_id().with(("exp", sel_id, &row.rel_posix)),
                                Sense::click(),
                            );
                            if dir_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            paint_glyph(
                                ui.painter(),
                                Pos2::new(x + 5.0, cy),
                                if is_expanded {
                                    Icon::ChevronDown
                                } else {
                                    Icon::ChevronRight
                                },
                                13.0,
                                pal.on_surface_muted,
                            );
                            x += 14.0;
                            if dir_resp.clicked() {
                                toggle_expand = Some(row.rel_posix.clone());
                            }
                        }

                        let icon_col = if is_hidden_effective {
                            pal.outline_variant
                        } else if row.is_dir {
                            pal.accent
                        } else {
                            pal.on_surface_muted
                        };
                        if row.is_dir {
                            paint_glyph(
                                ui.painter(),
                                Pos2::new(x + 7.0, cy),
                                if is_expanded {
                                    Icon::FolderOpen
                                } else {
                                    Icon::Folder
                                },
                                14.0,
                                icon_col,
                            );
                        } else {
                            paint_glyph(
                                ui.painter(),
                                Pos2::new(x + 7.0, cy),
                                file_tree_icon(&row.name),
                                14.0,
                                icon_col,
                            );
                        }
                        x += 18.0;

                        let display_name = if row.is_dir {
                            format!("{}/", row.name)
                        } else {
                            row.name.clone()
                        };
                        let avail_name_w = (label_rect.right() - x).max(24.0);
                        let name_trunc = truncate_text_to_width(
                            ui.painter(),
                            &display_name,
                            FontId::monospace(11.5),
                            avail_name_w,
                        );
                        let name_col = if is_hidden_effective {
                            pal.on_surface_muted.gamma_multiply(0.55)
                        } else {
                            pal.on_surface
                        };
                        let name_gal = ui.painter().layout_no_wrap(
                            name_trunc,
                            FontId::monospace(11.5),
                            name_col,
                        );
                        let name_w = name_gal.size().x;
                        ui.painter().galley(
                            Pos2::new(x, cy - name_gal.size().y * 0.5),
                            name_gal,
                            name_col,
                        );
                        if is_hidden_effective {
                            ui.painter().line_segment(
                                [Pos2::new(x, cy), Pos2::new(x + name_w, cy)],
                                Stroke::new(1.0, pal.on_surface_muted.gamma_multiply(0.6)),
                            );
                        }

                        let hide_rect = Rect::from_center_size(
                            Pos2::new(r.right() - 14.0, cy),
                            Vec2::splat(22.0),
                        );
                        let hide_resp = ui.interact(
                            hide_rect,
                            ui.scope_id().with(("hide", sel_id, &row.rel_posix)),
                            Sense::click(),
                        );
                        if hide_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_filled(
                                hide_rect,
                                CornerRadius::same(5),
                                pal.surface_card,
                            );
                        }
                        let hidden_direct_global = share.hidden_paths.contains(&row.rel_posix);
                        let hidden_direct_prof = active_prof
                            .is_some_and(|p| p.hidden_paths.contains(&row.rel_posix));
                        let hide_locked_by_global = active_prof.is_some() && hidden_global;

                        let (hide_ic, hide_col) = if hidden_global {
                            (Icon::Unlink, pal.red_disconnect)
                        } else if hidden_prof {
                            (Icon::Unlink, pal.amber_pause)
                        } else if hidden_by_exclusion {
                            (Icon::Unlink, pal.on_surface_muted)
                        } else {
                            (Icon::Link, pal.led_green)
                        };
                        paint_glyph(ui.painter(), hide_rect.center(), hide_ic, 14.0, hide_col);
                        let hide_tip = if hide_locked_by_global {
                            "Heredado de Global: oculto para todos (cámbialo en Global)"
                        } else if hidden_global && !hidden_direct_global {
                            "Heredado de carpeta padre (oculta globalmente)"
                        } else if hidden_global {
                            "Oculto globalmente para todos (clic para mostrar)"
                        } else if hidden_prof && !hidden_direct_prof {
                            "Heredado de carpeta padre (oculta para este usuario)"
                        } else if hidden_prof {
                            "Oculto para este usuario (clic para mostrar)"
                        } else if hidden_by_exclusion {
                            if active_prof.is_some() {
                                "Oculto por exclusión por defecto · Clic para mostrar a este usuario"
                            } else {
                                "Oculto por exclusión por defecto · Clic para mostrar globalmente"
                            }
                        } else if row.is_excluded_default {
                            if active_prof.is_some() {
                                "Mostrado manualmente (exclusión) · Clic para volver a ocultar"
                            } else {
                                "Mostrado manualmente en Global (exclusión) · Clic para volver a ocultar"
                            }
                        } else if active_prof.is_some() {
                            "Visible · Clic para ocultar solo a este usuario"
                        } else {
                            "Visible · Clic para ocultar globalmente (lo heredarán todos)"
                        };
                        if hide_resp.on_hover_text(hide_tip).clicked() && !hide_locked_by_global {
                            toggle_hide = Some((row.rel_posix.clone(), row.is_excluded_default));
                        }

                        if show_dl_col {
                            let dl_rect = Rect::from_center_size(
                                Pos2::new(r.right() - 40.0, cy),
                                Vec2::splat(22.0),
                            );
                            let dl_resp = ui.interact(
                                dl_rect,
                                ui.scope_id().with(("nodl", sel_id, &row.rel_posix)),
                                Sense::click(),
                            );
                            if dl_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                ui.painter().rect_filled(
                                    dl_rect,
                                    CornerRadius::same(5),
                                    pal.surface_card,
                                );
                            }
                            let nodl_direct_global =
                                share.no_download_paths.contains(&row.rel_posix);
                            let nodl_direct_prof = active_prof
                                .is_some_and(|p| p.no_download_paths.contains(&row.rel_posix));
                            let nodl_locked_by_global = active_prof.is_some() && nodl_global;

                            let (dl_ic, dl_col) = if nodl_global {
                                (Icon::Lock, pal.red_disconnect)
                            } else if nodl_prof {
                                (Icon::Lock, pal.amber_pause)
                            } else {
                                (Icon::Download, pal.accent_on_soft)
                            };
                            paint_glyph(ui.painter(), dl_rect.center(), dl_ic, 14.0, dl_col);
                            let dl_tip = if nodl_locked_by_global {
                                "Heredado de Global: descarga bloqueada (cámbialo en Global)"
                            } else if nodl_global && !nodl_direct_global {
                                "Heredado de carpeta padre (sin descarga globalmente)"
                            } else if nodl_global {
                                "Descarga bloqueada globalmente para todos (clic para permitir)"
                            } else if nodl_prof && !nodl_direct_prof {
                                "Heredado de carpeta padre (sin descarga para este usuario)"
                            } else if nodl_prof {
                                "Descarga bloqueada para este usuario (clic para permitir)"
                            } else if active_prof.is_some() {
                                "Descargable · Clic para bloquear descarga a este usuario"
                            } else {
                                "Descargable · Clic para bloquear descarga globalmente"
                            };
                            if dl_resp.on_hover_text(dl_tip).clicked() && !nodl_locked_by_global {
                                toggle_nodl = Some(row.rel_posix.clone());
                            }
                        }
                    }

                    if state.tree_rows_cache.is_empty() {
                        ui.label(
                            RichText::new("Carpeta vacía o solo contiene archivos ignorados.")
                                .size(11.5)
                                .color(pal.on_surface_muted),
                        );
                    }
                });
        });

    if let Some(dir_rel) = toggle_expand {
        let set = state.expanded_dirs.entry(sel_id.to_string()).or_default();
        if !set.remove(&dir_rel) {
            set.insert(dir_rel);
        }
        state.refresh_selected_tree();
    }

    if let Some((rel, is_excl)) = toggle_hide {
        if let Ok(mut guard) = state.shares.write() {
            if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                if let Some(ref pid) = selected_prof_id {
                    let unhidden_by_global = matches_path_or_ancestor(&sh.unhidden_paths, &rel);
                    if let Some(prof) = sh.passwords.iter_mut().find(|p| p.id == *pid) {
                        if is_excl {
                            if prof.hidden_paths.remove(&rel) {
                                // Ya vuelve a heredar de global (visible)
                            } else if prof.unhidden_paths.remove(&rel) {
                                // Vuelve a quedar oculto por exclusión por defecto
                            } else if unhidden_by_global {
                                // Global lo desocultó, pero el usuario quiere ocultarlo para sí
                                prof.hidden_paths.insert(rel);
                            } else {
                                // Estaba oculto por exclusión → mostrarlo manualmente para este usuario
                                prof.unhidden_paths.insert(rel);
                            }
                        } else if !prof.hidden_paths.remove(&rel) {
                            prof.hidden_paths.insert(rel);
                        }
                    }
                } else if is_excl {
                    if sh.hidden_paths.remove(&rel) {
                        sh.unhidden_paths.insert(rel);
                    } else if !sh.unhidden_paths.remove(&rel) {
                        sh.unhidden_paths.insert(rel);
                    }
                } else if !sh.hidden_paths.remove(&rel) {
                    sh.hidden_paths.insert(rel);
                }
            }
        }
        state.save_shares_now();
    }

    if let Some(rel) = toggle_nodl {
        if let Ok(mut guard) = state.shares.write() {
            if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                if let Some(ref pid) = selected_prof_id {
                    if let Some(prof) = sh.passwords.iter_mut().find(|p| p.id == *pid) {
                        if !prof.no_download_paths.remove(&rel) {
                            prof.no_download_paths.insert(rel);
                        }
                    }
                } else if !sh.no_download_paths.remove(&rel) {
                    sh.no_download_paths.insert(rel);
                }
            }
        }
        state.save_shares_now();
    }
}

fn file_tree_icon(name: &str) -> Icon {
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" | "bmp" | "svg" | "tif" | "tiff"
        | "avif" | "heic" | "heif" => Icon::FileImage,
        "mp4" | "webm" | "mov" | "m4v" | "ogv" | "avi" | "mkv" | "wmv" | "flv" | "mpg"
        | "mpeg" | "3gp" => Icon::FilePlay,
        "mp3" | "wav" | "ogg" | "m4a" | "flac" | "aac" | "wma" | "opus" | "aiff" | "mid"
        | "midi" => Icon::FileMusic,
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "lz" | "lz4"
        | "cab" | "iso" | "dmg" => Icon::FileArchive,
        "rs" | "py" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "toml" | "json" | "jsonc"
        | "yaml" | "yml" | "html" | "htm" | "css" | "scss" | "sass" | "less" | "c" | "cpp"
        | "cc" | "cxx" | "h" | "hpp" | "cs" | "go" | "java" | "kt" | "kts" | "swift" | "php"
        | "rb" | "lua" | "sh" | "bash" | "zsh" | "ps1" | "bat" | "cmd" | "sql" | "xml" | "vue"
        | "svelte" | "astro" | "dart" | "zig" | "nim" | "md" => Icon::FileCode,
        _ => Icon::FileText,
    }
}
