use super::render_back_header;
use crate::core::shares::{SharedFolder, USER_COLOR_OPTIONS, USER_ICON_OPTIONS};
use crate::ui::icons::{
    paint_glyph, paint_two_line_centered, semibold, user_profile_icon, Icon,
};
use crate::ui::state::{AppState, ShareRightView};
use crate::ui::theme::{parse_hex_rgb, ThemePalette};
use crate::ui::widgets::{
    paint_divider, setting_toggle_row, small_accent_btn, small_accent_icon_btn,
    small_secondary_btn, styled_singleline_input, truncate_text_to_width,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

pub(super) fn resolve_user_icon_color(hex: &str, pal: &ThemePalette) -> Color32 {
    let trimmed = hex.trim();
    if trimmed.is_empty() {
        return pal.amber_pause;
    }
    let (r, g, b) = parse_hex_rgb(trimmed);
    Color32::from_rgb(r, g, b)
}

pub(super) fn render_right_users(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    sel_id: &str,
    share: &SharedFolder,
) {
    let mut create_new_user = false;
    if render_back_header(ui, pal, "Lista de usuarios", |ui| {
        if share.multi_user
            && small_accent_icon_btn(ui, pal, Icon::Plus, "Usuario", 88.0, 26.0)
        {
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
        state.user_icon_buf = "user".to_string();
        state.user_color_buf.clear();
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
    let mut icon_picker_toggle: Option<(String, Rect)> = None;
    let picker_state_id = egui::Id::unique("sharedxai_user_icon_picker_state");
    let active_picker: Option<(String, Rect)> =
        ctx.data_mut(|d| d.get_temp::<Option<(String, Rect)>>(picker_state_id).flatten());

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
                    let ic_resp = ui.interact(
                        ic_bg,
                        ui.scope_id().with(("ic_usr", &prof.id)),
                        Sense::click(),
                    );
                    let ic_open = active_picker
                        .as_ref()
                        .is_some_and(|(pid, _)| pid == &prof.id);
                    if ic_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    ui.painter().rect(
                        ic_bg,
                        CornerRadius::same(8),
                        if ic_open {
                            pal.accent_soft
                        } else if ic_resp.hovered() {
                            pal.surface_card
                        } else {
                            pal.surface_elevated
                        },
                        Stroke::new(
                            1.0,
                            if ic_open || ic_resp.hovered() {
                                pal.accent_border
                            } else {
                                egui::Color32::TRANSPARENT
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    let usr_col = resolve_user_icon_color(&prof.icon_color, pal);
                    paint_glyph(
                        ui.painter(),
                        ic_bg.center(),
                        user_profile_icon(&prof.icon),
                        15.0,
                        if ic_open || ic_resp.hovered() {
                            pal.accent_on_soft
                        } else {
                            usr_col
                        },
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

                    if ic_resp
                        .on_hover_text("Cambiar icono del usuario")
                        .clicked()
                    {
                        icon_picker_toggle = Some((prof.id.clone(), ic_bg));
                    } else if cp_resp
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

    let mut next_picker = active_picker;
    let mut just_toggled_picker = false;
    if let Some((pid, anchor)) = icon_picker_toggle {
        just_toggled_picker = true;
        if next_picker.as_ref().is_some_and(|(cur, _)| cur == &pid) {
            next_picker = None;
        } else {
            next_picker = Some((pid, anchor));
        }
    }

    let mut set_user_icon: Option<(String, String)> = None;
    if let Some((ref target_pid, anchor_rect)) = next_picker.clone() {
        let cur_icon = share
            .passwords
            .iter()
            .find(|p| p.id == *target_pid)
            .map(|p| p.icon.as_str())
            .unwrap_or("user");
        let screen = ctx.content_rect();
        let popup_w = 152.0;
        let popup_h = 116.0;
        let popup_x = anchor_rect
            .left()
            .min(screen.right() - popup_w - 8.0)
            .max(screen.left() + 8.0);
        let space_below = screen.bottom() - anchor_rect.bottom() - 8.0;
        let popup_y = if space_below >= popup_h {
            anchor_rect.bottom() + 4.0
        } else {
            (anchor_rect.top() - popup_h - 4.0).max(screen.top() + 8.0)
        };

        let area_resp = egui::Area::new(egui::Id::unique("sharedxai_user_icon_picker_area"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(popup_x, popup_y))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.surface_card)
                    .stroke(Stroke::new(1.0, pal.outline_variant))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                        for row in USER_ICON_OPTIONS.chunks(4) {
                            ui.horizontal(|ui| {
                                for (icon_id, label) in row {
                                    let is_sel = cur_icon == *icon_id
                                        || (cur_icon.is_empty() && *icon_id == "user");
                                    let (ir, iresp) = ui.allocate_exact_size(
                                        Vec2::splat(30.0),
                                        Sense::click(),
                                    );
                                    if iresp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    let bg = if is_sel {
                                        pal.accent_soft
                                    } else if iresp.hovered() {
                                        pal.surface_elevated
                                    } else {
                                        egui::Color32::TRANSPARENT
                                    };
                                    let border = if is_sel {
                                        Stroke::new(1.0, pal.accent_border)
                                    } else {
                                        Stroke::NONE
                                    };
                                    ui.painter().rect(
                                        ir,
                                        CornerRadius::same(6),
                                        bg,
                                        border,
                                        StrokeKind::Inside,
                                    );
                                    paint_glyph(
                                        ui.painter(),
                                        ir.center(),
                                        user_profile_icon(icon_id),
                                        15.0,
                                        if is_sel {
                                            pal.accent_on_soft
                                        } else if iresp.hovered() {
                                            pal.on_surface
                                        } else {
                                            pal.on_surface_muted
                                        },
                                    );
                                    if iresp.on_hover_text(*label).clicked() {
                                        set_user_icon =
                                            Some((target_pid.clone(), (*icon_id).to_string()));
                                        next_picker = None;
                                    }
                                }
                            });
                        }
                    });
            });

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            next_picker = None;
        } else if !just_toggled_picker && ctx.input(|i| i.pointer.any_pressed()) {
            let ppos = ctx.input(|i| i.pointer.interact_pos());
            if let Some(p) = ppos {
                if !area_resp.response.rect.contains(p) && !anchor_rect.contains(p) {
                    next_picker = None;
                }
            }
        }
    }
    ctx.data_mut(|d| d.insert_temp(picker_state_id, next_picker));

    if let Some((pid, new_icon)) = set_user_icon {
        if let Ok(mut guard) = state.shares.write() {
            if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                if let Some(p) = sh.passwords.iter_mut().find(|x| x.id == pid) {
                    p.icon = new_icon;
                }
            }
        }
        state.save_shares_now();
    }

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
            state.user_icon_buf = if p.icon.trim().is_empty() {
                "user".to_string()
            } else {
                p.icon.clone()
            };
            state.user_color_buf = p.icon_color.clone();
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

pub(super) fn render_right_edit_global(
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

pub(super) fn render_right_edit_user(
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
                RichText::new("ICONO Y COLOR")
                    .font(semibold(10.5))
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            let preview_col = resolve_user_icon_color(&state.user_color_buf, pal);
            egui::Frame::new()
                .fill(pal.surface_elevated)
                .stroke(Stroke::new(1.0, pal.outline))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());

                    // Vista previa del icono + nombre
                    ui.horizontal(|ui| {
                        let (pv_r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                        let pv_bg = Color32::from_rgba_unmultiplied(
                            preview_col.r(),
                            preview_col.g(),
                            preview_col.b(),
                            if pal.is_dark { 36 } else { 28 },
                        );
                        let pv_border = Color32::from_rgba_unmultiplied(
                            preview_col.r(),
                            preview_col.g(),
                            preview_col.b(),
                            120,
                        );
                        ui.painter().rect(
                            pv_r,
                            CornerRadius::same(8),
                            pv_bg,
                            Stroke::new(1.0, pv_border),
                            StrokeKind::Inside,
                        );
                        paint_glyph(
                            ui.painter(),
                            pv_r.center(),
                            user_profile_icon(&state.user_icon_buf),
                            17.0,
                            preview_col,
                        );
                        ui.add_space(8.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            let preview_name = if state.user_label_buf.trim().is_empty() {
                                "Vista previa"
                            } else {
                                state.user_label_buf.trim()
                            };
                            ui.label(
                                RichText::new(preview_name)
                                    .font(semibold(12.5))
                                    .color(pal.on_surface),
                            );
                            let icon_lbl = USER_ICON_OPTIONS
                                .iter()
                                .find(|(id, _)| *id == state.user_icon_buf)
                                .map(|(_, l)| *l)
                                .unwrap_or("Usuario");
                            ui.label(
                                RichText::new(format!("Icono: {icon_lbl}"))
                                    .size(10.5)
                                    .color(pal.on_surface_muted),
                            );
                        });
                    });

                    ui.add_space(8.0);
                    paint_divider(ui, pal);
                    ui.add_space(8.0);

                    // Selector de icono (2 filas de 6)
                    for row in USER_ICON_OPTIONS.chunks(6) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for (icon_id, label) in row {
                                let is_sel = state.user_icon_buf == *icon_id
                                    || (state.user_icon_buf.is_empty() && *icon_id == "user");
                                let (ir, iresp) =
                                    ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                                if iresp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let bg = if is_sel {
                                    Color32::from_rgba_unmultiplied(
                                        preview_col.r(),
                                        preview_col.g(),
                                        preview_col.b(),
                                        if pal.is_dark { 40 } else { 28 },
                                    )
                                } else if iresp.hovered() {
                                    pal.surface_card
                                } else {
                                    pal.surface
                                };
                                let border = if is_sel {
                                    Stroke::new(1.0, preview_col)
                                } else {
                                    Stroke::new(1.0, pal.outline)
                                };
                                ui.painter().rect(
                                    ir,
                                    CornerRadius::same(7),
                                    bg,
                                    border,
                                    StrokeKind::Inside,
                                );
                                paint_glyph(
                                    ui.painter(),
                                    ir.center(),
                                    user_profile_icon(icon_id),
                                    15.0,
                                    if is_sel {
                                        preview_col
                                    } else if iresp.hovered() {
                                        pal.on_surface
                                    } else {
                                        pal.on_surface_muted
                                    },
                                );
                                if iresp.on_hover_text(*label).clicked() {
                                    state.user_icon_buf = (*icon_id).to_string();
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }

                    ui.add_space(4.0);
                    paint_divider(ui, pal);
                    ui.add_space(8.0);

                    // Selector de color
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let cur_hex = if state.user_color_buf.trim().is_empty() {
                            "#F59E0B".to_string()
                        } else {
                            state.user_color_buf.trim().to_string()
                        };
                        for (hex, name) in USER_COLOR_OPTIONS {
                            let (cr, cg, cb) = parse_hex_rgb(hex);
                            let swatch = Color32::from_rgb(cr, cg, cb);
                            let is_sel = cur_hex.eq_ignore_ascii_case(hex);
                            let (sr, sresp) =
                                ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                            if sresp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if is_sel {
                                ui.painter().circle_stroke(
                                    sr.center(),
                                    11.5,
                                    Stroke::new(1.5, pal.on_surface),
                                );
                            } else if sresp.hovered() {
                                ui.painter().circle_stroke(
                                    sr.center(),
                                    11.5,
                                    Stroke::new(1.0, pal.outline_variant),
                                );
                            }
                            ui.painter().circle_filled(sr.center(), 9.0, swatch);
                            if is_sel {
                                paint_glyph(
                                    ui.painter(),
                                    sr.center(),
                                    Icon::Check,
                                    11.0,
                                    Color32::WHITE,
                                );
                            }
                            if sresp.on_hover_text(*name).clicked() {
                                state.user_color_buf = (*hex).to_string();
                            }
                        }
                    });
                });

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

