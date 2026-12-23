use crate::core::sync::drive::{available_drive_letters, open_sync_drive};
use crate::core::sync::{
    format_bytes, SyncMountEntry, SyncStatus, TransferDirection, TransferStatus,
};
use crate::ui::icons::{paint_glyph, paint_two_line_centered, semibold, Icon};
use crate::ui::state::{AppState, SyncRightView};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{
    action_nav_card, paint_divider, paint_status_badge, primary_cta_btn, secondary_btn,
    small_accent_btn, small_accent_icon_btn, small_secondary_btn, styled_password_input,
    styled_singleline_input, toggle_switch, truncate_text_to_width,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

pub fn render_sync_tab(
    state: &mut AppState,
    _ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    if cfg!(windows) && !state.is_winfsp_available() {
        let installing = state.winfsp_installing;
        let status_msg = state.winfsp_install_msg.clone();
        egui::Frame::new()
            .fill(pal.amber_pause.gamma_multiply(0.14))
            .stroke(Stroke::new(1.0, pal.amber_pause.gamma_multiply(0.45)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(
                                "WinFsp no está instalado. Instálalo en 1 clic para montar discos virtuales bajo demanda.",
                            )
                            .size(11.5)
                            .color(pal.on_surface),
                        );
                        if let Some(ref msg) = status_msg {
                            ui.label(
                                RichText::new(msg)
                                    .size(10.5)
                                    .color(if installing {
                                        pal.on_surface_muted
                                    } else {
                                        pal.red_disconnect
                                    }),
                            );
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if installing {
                            ui.add_enabled_ui(false, |ui| {
                                let _ = small_secondary_btn(ui, pal, "Instalando…", 118.0, 26.0);
                            });
                        } else if small_accent_btn(ui, pal, "Instalar WinFsp", 118.0, 26.0) {
                            state.start_install_winfsp();
                        }
                    });
                });
            });
        ui.add_space(8.0);
    }

    let avail_w = ui.available_width();
    let col_gap = 12.0;
    // Panel derecho más delgado (~42%) y lista izquierda más amplia (~58%)
    let right_w = ((avail_w - col_gap) * 0.42).floor().clamp(260.0, 380.0);
    let left_w = (avail_w - col_gap - right_w).max(240.0);
    let col_h = ui.available_height();

    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, col_h),
            Layout::top_down(Align::Min),
            |ui| render_sync_left(state, ui, pal),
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
                            (right_w - 28.0).max(200.0),
                            (col_h - 28.0).max(200.0),
                        ));
                        render_sync_right(state, ui, pal);
                    });
            },
        );
    });
}

fn render_sync_left(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    let mounts: Vec<SyncMountEntry> = state
        .sync_mounts
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let active_list: Vec<&SyncMountEntry> = mounts.iter().filter(|m| m.active).collect();
    let inactive_list: Vec<&SyncMountEntry> = mounts.iter().filter(|m| !m.active).collect();

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("Sync ({} activos)", active_list.len()))
                .font(semibold(15.0))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if small_accent_icon_btn(ui, pal, Icon::Plus, "Agregar", 88.0, 26.0) {
                state.sync_right_view = SyncRightView::Add;
                state.sync_add_error = None;
            }
        });
    });
    ui.add_space(8.0);

    if mounts.is_empty() {
        egui::Frame::new()
            .fill(pal.surface_card)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(24))
            .show(ui, |ui| {
                let avail_h = ui.available_height().max(180.0);
                ui.set_min_size(Vec2::new(ui.available_width(), avail_h));
                let content_h = 148.0;
                let top_pad = ((avail_h - content_h) * 0.5).max(8.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(top_pad);
                    let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                    ui.painter().rect(
                        ic_r,
                        CornerRadius::same(12),
                        pal.accent_soft,
                        Stroke::new(1.0, pal.accent_border),
                        StrokeKind::Inside,
                    );
                    paint_glyph(
                        ui.painter(),
                        ic_r.center(),
                        Icon::HardDrive,
                        22.0,
                        pal.accent_on_soft,
                    );
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("Sin discos sincronizados")
                            .font(semibold(14.0))
                            .color(pal.on_surface),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "Conecta el enlace y token de un shared para montarlo como disco virtual con caché.",
                        )
                        .size(11.5)
                        .color(pal.on_surface_muted),
                    );
                    ui.add_space(14.0);
                    if small_accent_icon_btn(
                        ui,
                        pal,
                        Icon::Plus,
                        "Agregar sincronización",
                        184.0,
                        32.0,
                    ) {
                        state.sync_right_view = SyncRightView::Add;
                        state.sync_add_error = None;
                    }
                });
            });
        return;
    }

    let mut select_req: Option<String> = None;
    let mut toggle_req: Option<(String, bool)> = None;
    let mut remove_req: Option<String> = None;

    egui::ScrollArea::vertical()
        .id_salt("sync_mounts_list_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let card_w = ui.available_width();

            if !active_list.is_empty() {
                ui.label(
                    RichText::new(format!("ACTIVOS ({})", active_list.len()))
                        .font(semibold(10.5))
                        .color(pal.led_green),
                );
                ui.add_space(6.0);
                render_sync_group(
                    ui,
                    pal,
                    card_w,
                    &active_list,
                    state.selected_sync_id.as_deref(),
                    &mut select_req,
                    &mut remove_req,
                    &mut toggle_req,
                );
            }

            if !inactive_list.is_empty() {
                if !active_list.is_empty() {
                    ui.add_space(16.0);
                }
                ui.label(
                    RichText::new(format!("INACTIVOS ({})", inactive_list.len()))
                        .font(semibold(10.5))
                        .color(pal.on_surface_muted),
                );
                ui.add_space(6.0);
                render_sync_group(
                    ui,
                    pal,
                    card_w,
                    &inactive_list,
                    state.selected_sync_id.as_deref(),
                    &mut select_req,
                    &mut remove_req,
                    &mut toggle_req,
                );
            }
        });

    if let Some((id, next_active)) = toggle_req {
        state.set_sync_mount_active(&id, next_active);
        return;
    }
    if let Some(id) = remove_req {
        state.remove_sync_mount(&id);
        return;
    }
    if let Some(id) = select_req {
        state.selected_sync_id = Some(id);
        state.sync_right_view = SyncRightView::Overview;
        state.renaming_sync_id = None;
    }
}

#[allow(clippy::too_many_arguments)]
fn render_sync_group(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    card_w: f32,
    items: &[&SyncMountEntry],
    selected_id: Option<&str>,
    select_req: &mut Option<String>,
    remove_req: &mut Option<String>,
    toggle_req: &mut Option<(String, bool)>,
) {
    const ROW_H: f32 = 62.0;
    let total_h = items.len() as f32 * ROW_H;
    let (container_rect, _) =
        ui.allocate_exact_size(Vec2::new(card_w, total_h), Sense::hover());

    ui.painter()
        .rect_filled(container_rect, CornerRadius::same(10), pal.surface_card);

    for (idx, m) in items.iter().enumerate() {
        let row_rect = Rect::from_min_size(
            Pos2::new(container_rect.left(), container_rect.top() + idx as f32 * ROW_H),
            Vec2::new(card_w, ROW_H),
        );
        let is_first = idx == 0;
        let is_last = idx + 1 == items.len();
        let selected = selected_id == Some(m.id.as_str());

        let row_radius = CornerRadius {
            nw: if is_first { 10 } else { 0 },
            ne: if is_first { 10 } else { 0 },
            sw: if is_last { 10 } else { 0 },
            se: if is_last { 10 } else { 0 },
        };

        let resp = ui.interact(
            row_rect,
            ui.scope_id().with(("sync_row", &m.id)),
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

        let st = m.status_ref();
        let icon_col = match st {
            SyncStatus::Synced => pal.led_green,
            SyncStatus::Syncing | SyncStatus::Connecting => pal.amber_pause,
            SyncStatus::Revoked | SyncStatus::Error(_) => pal.red_disconnect,
            SyncStatus::Paused | SyncStatus::Idle => pal.outline_variant,
        };
        paint_glyph(
            ui.painter(),
            Pos2::new(row_rect.left() + 22.0, row_rect.center().y),
            Icon::HardDrive,
            18.0,
            icon_col,
        );

        let drive_tag = m
            .drive_letter
            .map(|c| format!("{}:\\", c.to_ascii_uppercase()))
            .unwrap_or_else(|| "Caché".to_string());
        let mode_tag = if m.remote_read_only { "RO" } else { "RW" };
        let sub = format!(
            "{drive_tag} · {mode_tag} · {} · {}",
            st.label(),
            format_bytes(m.cache_bytes)
        );
        let max_txt_w = (row_rect.width() - 130.0).max(50.0);
        let title_trunc =
            truncate_text_to_width(ui.painter(), &m.display_name, semibold(13.0), max_txt_w);
        let sub_trunc =
            truncate_text_to_width(ui.painter(), &sub, FontId::proportional(10.5), max_txt_w);
        paint_two_line_centered(
            ui.painter(),
            row_rect.left() + 44.0,
            row_rect.center().y,
            &title_trunc,
            semibold(13.0),
            if m.active {
                pal.on_surface
            } else {
                pal.on_surface_muted
            },
            &sub_trunc,
            FontId::proportional(10.5),
            pal.on_surface_muted,
            6.0,
        );

        let sw_rect = Rect::from_center_size(
            Pos2::new(row_rect.right() - 52.0, row_rect.center().y),
            Vec2::new(40.0, 22.0),
        );
        let mut sw_clicked = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(sw_rect), |ui| {
            if toggle_switch(ui, pal, m.active, "Activar / Pausar sincronización") {
                sw_clicked = true;
            }
        });

        let del_rect = Rect::from_center_size(
            Pos2::new(row_rect.right() - 16.0, row_rect.center().y),
            Vec2::splat(22.0),
        );
        let del_resp = ui.interact(
            del_rect,
            ui.scope_id().with(("del_sync", &m.id)),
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

        if sw_clicked {
            *toggle_req = Some((m.id.clone(), !m.active));
        } else if del_resp.clicked() {
            *remove_req = Some(m.id.clone());
        } else if resp.clicked() {
            *select_req = Some(m.id.clone());
        }
    }

    ui.painter().rect_stroke(
        container_rect,
        CornerRadius::same(10),
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );
}

fn render_sync_right(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    if state.sync_right_view == SyncRightView::Add {
        render_sync_add_form(state, ui, pal);
        return;
    }

    let Some(sel_id) = state.selected_sync_id.clone() else {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Selecciona un Sync o pulsa '+ Agregar' para montar un disco virtual.")
                    .size(12.0)
                    .color(pal.on_surface_muted),
            );
        });
        return;
    };

    let Some(mount) = state
        .sync_mounts
        .read()
        .ok()
        .and_then(|g| g.iter().find(|m| m.id == sel_id).cloned())
    else {
        return;
    };

    match state.sync_right_view {
        SyncRightView::Overview => render_sync_overview(state, ui, pal, &mount),
        SyncRightView::History => render_sync_history(state, ui, pal, &mount),
        SyncRightView::Add => render_sync_add_form(state, ui, pal),
    }
}

fn render_sync_add_form(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Conectar nuevo Sync")
                .font(semibold(15.0))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if state.selected_sync_id.is_some()
                && small_secondary_btn(ui, pal, "Cancelar", 72.0, 24.0)
            {
                state.sync_right_view = SyncRightView::Overview;
            }
        });
    });
    ui.add_space(4.0);
    ui.label(
        RichText::new("Monta un shared remoto como disco virtual local con caché.")
            .size(11.0)
            .color(pal.on_surface_muted),
    );
    ui.add_space(12.0);

    let w = ui.available_width();
    ui.label(
        RichText::new("Link de Vista web")
            .size(11.5)
            .color(pal.on_surface_muted),
    );
    ui.add_space(4.0);
    styled_singleline_input(
        ui,
        pal,
        &mut state.sync_add_url_buf,
        w,
        30.0,
        "https://.../mi-carpeta/token/",
    );

    ui.add_space(10.0);
    ui.label(
        RichText::new("Token de sincronización")
            .size(11.5)
            .color(pal.on_surface_muted),
    );
    ui.add_space(4.0);
    styled_singleline_input(
        ui,
        pal,
        &mut state.sync_add_token_buf,
        w,
        30.0,
        "sync_...",
    );

    ui.add_space(10.0);
    ui.label(
        RichText::new("Contraseña (solo si el emisor la exige)")
            .size(11.5)
            .color(pal.on_surface_muted),
    );
    ui.add_space(4.0);
    styled_password_input(
        ui,
        pal,
        &mut state.sync_add_pass_buf,
        w,
        30.0,
        "Opcional",
    );

    ui.add_space(10.0);
    ui.label(
        RichText::new("Letra del disco virtual")
            .size(11.5)
            .color(pal.on_surface_muted),
    );
    ui.add_space(4.0);
    let free = available_drive_letters();
    render_drive_letter_select(ui, pal, w, &mut state.sync_add_letter, &free);

    if let Some(ref err) = state.sync_add_error {
        ui.add_space(8.0);
        ui.label(RichText::new(err).size(11.5).color(pal.red_disconnect));
    }

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if primary_cta_btn(ui, pal, Icon::RefreshCw, "Sincronizar", true)
            && let Err(e) = state.add_sync_mount_from_form() {
                state.sync_add_error = Some(e);
            }
    });
}

/// Selector de letra de disco virtual estilizado igual que el selector de país de RenderCV Studio.
fn render_drive_letter_select(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    width: f32,
    selected: &mut Option<char>,
    free: &[char],
) {
    let menu_id = ui.make_persistent_id("sync_drive_letter_select_menu");
    let open_id = menu_id.with("open");
    let mut is_open = ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(open_id).unwrap_or(false));

    let (trigger_rect, trigger_resp) =
        ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
    let hovered = trigger_resp.hovered();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let mut just_toggled = false;
    if trigger_resp.clicked() {
        is_open = !is_open;
        just_toggled = true;
    }

    let stroke_col = if is_open {
        pal.accent
    } else if hovered {
        pal.outline_variant
    } else {
        pal.outline
    };
    ui.painter().rect(
        trigger_rect,
        CornerRadius::same(8),
        pal.surface,
        Stroke::new(1.0, stroke_col),
        StrokeKind::Inside,
    );

    let cy = trigger_rect.center().y;
    paint_glyph(
        ui.painter(),
        Pos2::new(trigger_rect.left() + 16.0, cy),
        Icon::HardDrive,
        14.0,
        if is_open {
            pal.accent
        } else {
            pal.on_surface_muted
        },
    );

    let cur_lbl = selected
        .map(|c| format!("{c}:\\"))
        .unwrap_or_else(|| "Auto".to_string());
    ui.painter().text(
        Pos2::new(trigger_rect.left() + 30.0, cy),
        egui::Align2::LEFT_CENTER,
        cur_lbl,
        FontId::monospace(12.0),
        pal.on_surface,
    );

    paint_glyph(
        ui.painter(),
        Pos2::new(trigger_rect.right() - 14.0, cy),
        if is_open {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        },
        14.0,
        pal.on_surface_muted,
    );

    if is_open {
        let screen = ui.ctx().content_rect();
        let row_h = 30.0;
        let visible_items: Vec<char> = free.iter().copied().take(12).collect();
        let max_list_h = 200.0;
        let list_h = if visible_items.is_empty() {
            row_h
        } else {
            (visible_items.len() as f32 * (row_h + 2.0)).min(max_list_h)
        };
        let popup_h = list_h + 12.0;
        let popup_w = width.max(160.0);

        let space_below = screen.bottom() - trigger_rect.bottom() - 8.0;
        let popup_y = if space_below >= popup_h || space_below >= 120.0 {
            trigger_rect.bottom() + 4.0
        } else {
            (trigger_rect.top() - popup_h - 4.0).max(screen.top() + 8.0)
        };
        let popup_x = trigger_rect
            .left()
            .min(screen.right() - popup_w - 8.0)
            .max(screen.left() + 8.0);

        let area_resp = egui::Area::new(menu_id)
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(popup_x, popup_y))
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(pal.surface_card)
                    .stroke(Stroke::new(1.0, pal.outline_variant))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        let inner_w = (popup_w - 12.0).max(120.0);
                        ui.set_min_width(inner_w);
                        ui.set_max_width(inner_w);

                        if visible_items.is_empty() {
                            ui.label(
                                RichText::new("Sin letras disponibles")
                                    .size(11.5)
                                    .color(pal.on_surface_muted),
                            );
                            return;
                        }

                        egui::ScrollArea::vertical()
                            .id_salt("sync_drive_letter_scroll")
                            .max_height(max_list_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                let row_w = ui.available_width();
                                for ch in visible_items {
                                    let is_sel = *selected == Some(ch);
                                    let (rr, rresp) = ui.allocate_exact_size(
                                        Vec2::new(row_w, row_h),
                                        Sense::click(),
                                    );
                                    let r_hov = rresp.hovered();
                                    if r_hov {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }

                                    let bg = if is_sel {
                                        pal.accent_soft
                                    } else if r_hov {
                                        pal.surface_elevated
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    if bg != Color32::TRANSPARENT {
                                        ui.painter().rect_filled(rr, CornerRadius::same(7), bg);
                                    }

                                    let rcy = rr.center().y;
                                    paint_glyph(
                                        ui.painter(),
                                        Pos2::new(rr.left() + 14.0, rcy),
                                        Icon::HardDrive,
                                        13.5,
                                        if is_sel {
                                            pal.accent_on_soft
                                        } else {
                                            pal.on_surface_muted
                                        },
                                    );
                                    ui.painter().text(
                                        Pos2::new(rr.left() + 28.0, rcy),
                                        egui::Align2::LEFT_CENTER,
                                        format!("{ch}:\\"),
                                        FontId::monospace(12.0),
                                        if is_sel {
                                            pal.accent_on_soft
                                        } else {
                                            pal.on_surface
                                        },
                                    );
                                    if is_sel {
                                        paint_glyph(
                                            ui.painter(),
                                            Pos2::new(rr.right() - 14.0, rcy),
                                            Icon::Check,
                                            13.5,
                                            pal.accent,
                                        );
                                    }

                                    if rresp.clicked() {
                                        *selected = Some(ch);
                                        is_open = false;
                                    }
                                }
                            });
                    });
            });

        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            is_open = false;
        } else if !just_toggled && is_open && ui.input(|i| i.pointer.any_pressed()) {
            let pointer_pos = ui.input(|i| i.pointer.interact_pos());
            if let Some(p) = pointer_pos
                && !area_resp.response.rect.contains(p) && !trigger_rect.contains(p) {
                    is_open = false;
                }
        }
    }

    ui.ctx().data_mut(|d| d.insert_temp(open_id, is_open));
}

fn render_sync_overview(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    mount: &SyncMountEntry,
) {
    let w = ui.available_width();
    let is_renaming = state.renaming_sync_id.as_deref() == Some(mount.id.as_str());

    if is_renaming {
        let mut commit = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            let inp_w = (w - 64.0).max(100.0);
            let resp = styled_singleline_input(
                ui,
                pal,
                &mut state.rename_sync_buf,
                inp_w,
                28.0,
                "Nombre del disco",
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                commit = true;
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                cancel = true;
            }
            ui.add_space(4.0);
            let (ok_r, ok_resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
            ui.painter()
                .rect_filled(ok_r, CornerRadius::same(6), pal.accent);
            paint_glyph(ui.painter(), ok_r.center(), Icon::Check, 14.0, pal.on_accent);
            if ok_resp.clicked() {
                commit = true;
            }
            ui.add_space(4.0);
            let (cx_r, cx_resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
            ui.painter()
                .rect_filled(cx_r, CornerRadius::same(6), pal.surface_elevated);
            paint_glyph(
                ui.painter(),
                cx_r.center(),
                Icon::X,
                14.0,
                pal.on_surface_muted,
            );
            if cx_resp.clicked() {
                cancel = true;
            }
        });
        if commit {
            let buf = state.rename_sync_buf.clone();
            state.rename_sync_mount(&mount.id, &buf);
            state.renaming_sync_id = None;
        } else if cancel {
            state.renaming_sync_id = None;
        }
    } else {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&mount.display_name)
                    .font(semibold(15.5))
                    .color(pal.on_surface),
            );
            let (ed_r, ed_resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
            if ed_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                ui.painter()
                    .rect_filled(ed_r, CornerRadius::same(6), pal.surface_elevated);
            }
            paint_glyph(
                ui.painter(),
                ed_r.center(),
                Icon::Pencil,
                14.0,
                if ed_resp.hovered() {
                    pal.on_surface
                } else {
                    pal.on_surface_muted
                },
            );
            if ed_resp
                .on_hover_text("Cambiar nombre del disco virtual")
                .clicked()
            {
                state.renaming_sync_id = Some(mount.id.clone());
                state.rename_sync_buf = mount.display_name.clone();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let st = mount.status_ref();
                paint_status_badge(ui, st.label(), matches!(st, SyncStatus::Synced), pal);
            });
        });
    }

    let drive_label = mount
        .drive_letter
        .map(|c| format!("Unidad {}:\\", c.to_ascii_uppercase()))
        .unwrap_or_else(|| "Solo carpeta caché".to_string());
    ui.label(
        RichText::new(format!(
            "{drive_label} · {}",
            if mount.remote_read_only {
                "Solo lectura"
            } else {
                "Lectura y escritura"
            }
        ))
        .size(11.5)
        .color(pal.on_surface_muted),
    );

    if let SyncStatus::Error(ref err) = mount.status_ref() {
        ui.add_space(6.0);
        ui.label(RichText::new(err).size(11.0).color(pal.red_disconnect));
    } else if matches!(mount.status_ref(), SyncStatus::Revoked) {
        ui.add_space(6.0);
        ui.label(
            RichText::new("El emisor revocó este dispositivo o regeneró el token.")
                .size(11.0)
                .color(pal.red_disconnect),
        );
    }

    ui.add_space(10.0);

    // Botón / tarjeta de Historial de carga y descarga (tipo Google Drive)
    let hist_sub = if mount.transfers.is_empty() {
        "Sin movimientos recientes".to_string()
    } else {
        format!("{} transferencia(s) registradas", mount.transfers.len())
    };
    if action_nav_card(
        ui,
        pal,
        w,
        Icon::ArrowUpDown,
        "Historial de carga y descarga",
        &hist_sub,
    ) {
        state.sync_right_view = SyncRightView::History;
    }

    ui.add_space(10.0);
    paint_divider(ui, pal);
    ui.add_space(10.0);

    // Detalles de caché y estado
    let mut new_cache_dir_to_apply: Option<std::path::PathBuf> = None;
    let mut new_policy_to_apply: Option<(Option<u64>, Option<u64>)> = None;
    let mut clear_temp_cache_clicked = false;
    let is_editing_cache = state.editing_sync_cache_id.as_deref() == Some(mount.id.as_str());
    let is_editing_policy = state.editing_sync_policy_id.as_deref() == Some(mount.id.as_str());
    let global_max_mb = state.config.sync_cache_max_mb;
    let global_ttl_h = state.config.sync_cache_ttl_hours;

    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Remotos: {} · En caché: {} ({})",
                        mount.remote_file_count,
                        mount.file_count,
                        format_bytes(mount.cache_bytes)
                    ))
                    .size(11.5)
                    .color(pal.on_surface),
                );
                if mount.file_count > 0 {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (cl_r, cl_resp) =
                            ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        if cl_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter()
                                .rect_filled(cl_r, CornerRadius::same(5), pal.surface);
                        }
                        paint_glyph(
                            ui.painter(),
                            cl_r.center(),
                            Icon::Trash2,
                            12.5,
                            if cl_resp.hovered() {
                                pal.red_disconnect
                            } else {
                                pal.on_surface_muted
                            },
                        );
                        if cl_resp
                            .on_hover_text("Liberar caché temporal (conserva archivos offline)")
                            .clicked()
                        {
                            clear_temp_cache_clicked = true;
                        }
                    });
                }
            });
            if !mount.pinned_paths.is_empty() {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(format!(
                        "Fijados en offline: {}",
                        mount.pinned_paths.len()
                    ))
                    .size(11.0)
                    .color(pal.accent),
                );
            }
            ui.add_space(3.0);
            let last_str = mount.last_sync.as_deref().unwrap_or("Pendiente");
            ui.label(
                RichText::new(format!("Última sincronización: {last_str}"))
                    .size(11.0)
                    .color(pal.on_surface_muted),
            );
            ui.add_space(3.0);
            let url_trunc = truncate_text_to_width(
                ui.painter(),
                &mount.remote_url,
                FontId::monospace(10.5),
                (ui.available_width() - 4.0).max(60.0),
            );
            ui.label(
                RichText::new(url_trunc)
                    .font(FontId::monospace(10.5))
                    .color(pal.on_surface_muted),
            );

            ui.add_space(6.0);
            paint_divider(ui, pal);
            ui.add_space(6.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Ruta del caché")
                        .size(11.0)
                        .color(pal.on_surface_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (pick_r, pick_resp) =
                        ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    if pick_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter()
                            .rect_filled(pick_r, CornerRadius::same(5), pal.surface);
                    }
                    paint_glyph(
                        ui.painter(),
                        pick_r.center(),
                        Icon::FolderOpen,
                        13.0,
                        if pick_resp.hovered() {
                            pal.accent
                        } else {
                            pal.on_surface_muted
                        },
                    );
                    if pick_resp
                        .on_hover_text("Elegir carpeta de caché")
                        .clicked()
                    {
                        let mut dlg = rfd::FileDialog::new();
                        if mount.cache_dir.exists() {
                            dlg = dlg.set_directory(&mount.cache_dir);
                        }
                        if let Some(dir) = dlg.pick_folder() {
                            new_cache_dir_to_apply = Some(dir);
                            state.editing_sync_cache_id = None;
                        }
                    }

                    if !is_editing_cache {
                        let (ed_r, ed_resp) =
                            ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        if ed_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter()
                                .rect_filled(ed_r, CornerRadius::same(5), pal.surface);
                        }
                        paint_glyph(
                            ui.painter(),
                            ed_r.center(),
                            Icon::Pencil,
                            12.5,
                            if ed_resp.hovered() {
                                pal.on_surface
                            } else {
                                pal.on_surface_muted
                            },
                        );
                        if ed_resp
                            .on_hover_text("Editar ruta manualmente")
                            .clicked()
                        {
                            state.editing_sync_cache_id = Some(mount.id.clone());
                            state.edit_sync_cache_buf = mount.cache_dir.display().to_string();
                        }
                    }
                });
            });

            ui.add_space(3.0);
            if is_editing_cache {
                let mut commit = false;
                let mut cancel = false;
                let cw = ui.available_width();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let inp_w = (cw - 56.0).max(80.0);
                    let resp = styled_singleline_input(
                        ui,
                        pal,
                        &mut state.edit_sync_cache_buf,
                        inp_w,
                        24.0,
                        "Ruta del caché",
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        commit = true;
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        cancel = true;
                    }

                    let (ok_r, ok_resp) =
                        ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                    if ok_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    ui.painter()
                        .rect_filled(ok_r, CornerRadius::same(5), pal.accent);
                    paint_glyph(ui.painter(), ok_r.center(), Icon::Check, 13.0, pal.on_accent);
                    if ok_resp.on_hover_text("Guardar ruta").clicked() {
                        commit = true;
                    }

                    let (cx_r, cx_resp) =
                        ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                    if cx_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    ui.painter()
                        .rect_filled(cx_r, CornerRadius::same(5), pal.surface);
                    paint_glyph(
                        ui.painter(),
                        cx_r.center(),
                        Icon::X,
                        13.0,
                        pal.on_surface_muted,
                    );
                    if cx_resp.on_hover_text("Cancelar").clicked() {
                        cancel = true;
                    }
                });
                if commit {
                    let trimmed = state.edit_sync_cache_buf.trim().to_string();
                    if !trimmed.is_empty() {
                        new_cache_dir_to_apply = Some(std::path::PathBuf::from(trimmed));
                    }
                    state.editing_sync_cache_id = None;
                } else if cancel {
                    state.editing_sync_cache_id = None;
                }
            } else {
                let cache_full = mount.cache_dir.display().to_string();
                let cache_trunc = truncate_text_to_width(
                    ui.painter(),
                    &cache_full,
                    FontId::monospace(10.5),
                    (ui.available_width() - 4.0).max(60.0),
                );
                ui.label(
                    RichText::new(cache_trunc)
                        .font(FontId::monospace(10.5))
                        .color(pal.on_surface),
                )
                .on_hover_text(cache_full);
            }

            // Política de caché temporal (Global o personalizado por Sync)
            ui.add_space(6.0);
            paint_divider(ui, pal);
            ui.add_space(6.0);

            let has_custom_policy =
                mount.cache_max_mb.is_some() || mount.cache_ttl_hours.is_some();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Caché temporal")
                        .size(11.0)
                        .color(pal.on_surface_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if has_custom_policy && !is_editing_policy {
                        let (rs_r, rs_resp) =
                            ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        if rs_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter()
                                .rect_filled(rs_r, CornerRadius::same(5), pal.surface);
                        }
                        paint_glyph(
                            ui.painter(),
                            rs_r.center(),
                            Icon::RotateCcw,
                            12.0,
                            if rs_resp.hovered() {
                                pal.on_surface
                            } else {
                                pal.on_surface_muted
                            },
                        );
                        if rs_resp
                            .on_hover_text("Volver a valores globales")
                            .clicked()
                        {
                            new_policy_to_apply = Some((None, None));
                        }
                    }

                    if !is_editing_policy {
                        let (ep_r, ep_resp) =
                            ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        if ep_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter()
                                .rect_filled(ep_r, CornerRadius::same(5), pal.surface);
                        }
                        paint_glyph(
                            ui.painter(),
                            ep_r.center(),
                            Icon::Pencil,
                            12.5,
                            if ep_resp.hovered() {
                                pal.on_surface
                            } else {
                                pal.on_surface_muted
                            },
                        );
                        if ep_resp
                            .on_hover_text("Personalizar tamaño y duración del caché temporal")
                            .clicked()
                        {
                            state.editing_sync_policy_id = Some(mount.id.clone());
                            state.edit_sync_max_mb_buf = mount
                                .cache_max_mb
                                .unwrap_or(global_max_mb)
                                .to_string();
                            state.edit_sync_ttl_hours_buf = mount
                                .cache_ttl_hours
                                .unwrap_or(global_ttl_h)
                                .to_string();
                        }
                    }
                });
            });

            ui.add_space(3.0);
            if is_editing_policy {
                let mut commit = false;
                let mut cancel = false;
                let cw = ui.available_width();
                let field_w = ((cw - 64.0) * 0.5).max(58.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let r1 = styled_singleline_input(
                        ui,
                        pal,
                        &mut state.edit_sync_max_mb_buf,
                        field_w,
                        24.0,
                        "MB (0=∞)",
                    );
                    let r2 = styled_singleline_input(
                        ui,
                        pal,
                        &mut state.edit_sync_ttl_hours_buf,
                        field_w,
                        24.0,
                        "Horas (0=∞)",
                    );
                    if (r1.lost_focus() || r2.lost_focus())
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        commit = true;
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        cancel = true;
                    }

                    let (ok_r, ok_resp) =
                        ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                    if ok_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    ui.painter()
                        .rect_filled(ok_r, CornerRadius::same(5), pal.accent);
                    paint_glyph(ui.painter(), ok_r.center(), Icon::Check, 13.0, pal.on_accent);
                    if ok_resp.on_hover_text("Guardar límites").clicked() {
                        commit = true;
                    }

                    let (cx_r, cx_resp) =
                        ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                    if cx_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    ui.painter()
                        .rect_filled(cx_r, CornerRadius::same(5), pal.surface);
                    paint_glyph(
                        ui.painter(),
                        cx_r.center(),
                        Icon::X,
                        13.0,
                        pal.on_surface_muted,
                    );
                    if cx_resp.on_hover_text("Cancelar").clicked() {
                        cancel = true;
                    }
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new("Izq: Máx. MB · Der: Duración en horas (0 = sin límite)")
                        .size(10.0)
                        .color(pal.on_surface_muted),
                );
                if commit {
                    let parsed_mb = state.edit_sync_max_mb_buf.trim().parse::<u64>().ok();
                    let parsed_h = state.edit_sync_ttl_hours_buf.trim().parse::<u64>().ok();
                    new_policy_to_apply = Some((parsed_mb, parsed_h));
                    state.editing_sync_policy_id = None;
                } else if cancel {
                    state.editing_sync_policy_id = None;
                }
            } else {
                let eff_mb = mount.cache_max_mb.unwrap_or(global_max_mb);
                let eff_h = mount.cache_ttl_hours.unwrap_or(global_ttl_h);
                let mb_str = if eff_mb == 0 {
                    "Sin límite".to_string()
                } else {
                    format!("{eff_mb} MB")
                };
                let ttl_str = if eff_h == 0 {
                    "Sin expiración".to_string()
                } else if eff_h.is_multiple_of(24) {
                    format!("{} día(s)", eff_h / 24)
                } else {
                    format!("{eff_h} h")
                };
                let scope_tag = if has_custom_policy {
                    "Personalizado"
                } else {
                    "Global"
                };
                ui.label(
                    RichText::new(format!("{scope_tag} · {mb_str} · {ttl_str}"))
                        .size(11.0)
                        .color(pal.on_surface),
                );
            }
        });

    if let Some(new_dir) = new_cache_dir_to_apply {
        state.update_sync_mount_cache_dir(&mount.id, new_dir);
    }
    if let Some((max_mb, ttl_h)) = new_policy_to_apply {
        state.update_sync_cache_policy(&mount.id, max_mb, ttl_h);
    }
    if clear_temp_cache_clicked {
        state.clear_sync_temp_cache(&mount.id);
    }

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if primary_cta_btn(ui, pal, Icon::FolderOpen, "Abrir disco en Explorador", true) {
            open_sync_drive(mount.drive_letter, &mount.cache_dir);
        }
        ui.add_space(6.0);
        let pause_lbl = if mount.active {
            "Pausar sincronización"
        } else {
            "Reanudar sincronización"
        };
        let pause_ic = if mount.active { Icon::Power } else { Icon::Play };
        if secondary_btn(ui, pal, pause_ic, pause_lbl) {
            state.set_sync_mount_active(&mount.id, !mount.active);
        }
    });
}

fn render_sync_history(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    mount: &SyncMountEntry,
) {
    let mut go_back = false;
    let mut clear_hist = false;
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
            RichText::new("Carga y descarga")
                .font(semibold(14.5))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !mount.transfers.is_empty() && small_secondary_btn(ui, pal, "Limpiar", 62.0, 24.0) {
                clear_hist = true;
            }
        });
    });

    if go_back {
        state.sync_right_view = SyncRightView::Overview;
        return;
    }
    if clear_hist {
        if let Ok(mut g) = state.sync_mounts.write()
            && let Some(m) = g.iter_mut().find(|x| x.id == mount.id) {
                m.transfers.clear();
            }
        return;
    }

    ui.add_space(8.0);

    egui::ScrollArea::vertical()
        .id_salt("sync_transfer_history_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if mount.transfers.is_empty() {
                ui.label(
                    RichText::new("Aún no hay descargas ni subidas registradas.")
                        .size(11.5)
                        .color(pal.on_surface_muted),
                );
                return;
            }
            for tr in &mount.transfers {
                egui::Frame::new()
                    .fill(pal.surface_elevated)
                    .stroke(Stroke::new(1.0, pal.outline))
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        let (dir_ic, dir_col, dir_txt) = match tr.direction {
                            TransferDirection::Download => (Icon::ArrowDown, pal.accent, "Descarga"),
                            TransferDirection::Upload => (Icon::ArrowUp, pal.led_green, "Subida"),
                            TransferDirection::DeleteLocal => {
                                (Icon::Trash, pal.on_surface_muted, "Eliminado local")
                            }
                            TransferDirection::DeleteRemote => {
                                (Icon::Trash, pal.amber_pause, "Eliminado remoto")
                            }
                        };
                        ui.horizontal(|ui| {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            paint_glyph(ui.painter(), ir.center(), dir_ic, 13.0, dir_col);
                            let name_trunc = truncate_text_to_width(
                                ui.painter(),
                                &tr.rel_path,
                                FontId::monospace(11.0),
                                (ui.available_width() - 56.0).max(60.0),
                            );
                            ui.label(
                                RichText::new(name_trunc)
                                    .font(FontId::monospace(11.0))
                                    .color(pal.on_surface),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {dir_txt} · {}",
                                    tr.time,
                                    format_bytes(tr.bytes)
                                ))
                                .size(10.0)
                                .color(pal.on_surface_muted),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (st_txt, st_col) = match &tr.status {
                                    TransferStatus::Completed => ("OK", pal.led_green),
                                    TransferStatus::BlockedReadOnly => {
                                        ("Solo lectura", pal.amber_pause)
                                    }
                                    TransferStatus::Error(_) => ("Error", pal.red_disconnect),
                                };
                                ui.label(RichText::new(st_txt).font(semibold(10.0)).color(st_col));
                            });
                        });
                    });
            }
        });
    let _ = Color32::TRANSPARENT;
}
