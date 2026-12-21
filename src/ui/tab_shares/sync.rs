use super::render_back_header;
use crate::core::shares::SharedFolder;
use crate::ui::icons::{file_tree_icon, paint_glyph, semibold, Icon};
use crate::ui::state::{AppState, ShareRightView};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{
    paint_divider, paint_status_badge, setting_toggle_row, small_danger_btn,
    styled_password_input, truncate_text_to_width,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

pub(super) fn render_right_sync(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    sel_id: &str,
    share: &SharedFolder,
) {
    let mut open_settings = false;
    if render_back_header(ui, pal, "Sincronización", |ui| {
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
            .on_hover_text("Configuración de sincronización y dispositivos")
            .clicked()
        {
            open_settings = true;
        }
        ui.add_space(6.0);
        let mode_lbl = if share.sync_read_only {
            "Solo lectura"
        } else {
            "Lectura y escritura"
        };
        paint_status_badge(ui, mode_lbl, !share.sync_read_only, pal);
    }) {
        state.share_right_view = ShareRightView::Overview;
        return;
    }

    if open_settings {
        state.share_sync_pw_buf = share.sync_password.clone();
        state.share_right_view = ShareRightView::SyncSettings;
        return;
    }

    ui.add_space(8.0);
    let w = ui.available_width();

    // Bloque superior para copiar o regenerar el Token de sincronización
    let tok_key = format!("sync_tok_{sel_id}");
    match sync_token_tile_w(
        ui,
        pal,
        w,
        "Token de sincronización (pégalo en la pestaña Sync del equipo receptor)",
        &share.sync_token,
        state.is_copied(&tok_key),
    ) {
        SyncTokenTileAction::Copy => {
            state.copy_text(ctx, &tok_key, &share.sync_token);
        }
        SyncTokenTileAction::Regenerate => {
            state.regenerate_share_sync_token(sel_id);
        }
        SyncTokenTileAction::None => {}
    }

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Árbol exclusivo de sincronización")
                .font(semibold(12.5))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let (ref_r, ref_resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
            if ref_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                ui.painter()
                    .rect_filled(ref_r, CornerRadius::same(6), pal.surface_elevated);
            }
            paint_glyph(
                ui.painter(),
                ref_r.center(),
                Icon::RotateCw,
                13.5,
                pal.on_surface_muted,
            );
            if ref_resp.on_hover_text("Refrescar árbol").clicked() {
                state.refresh_selected_tree();
            }
        });
    });
    ui.add_space(2.0);
    ui.label(
        RichText::new("Controla qué carpetas o archivos son visibles solo para Sync sin afectar la vista web.")
            .size(11.0)
            .color(pal.on_surface_muted),
    );
    ui.add_space(6.0);

    let expanded_set = state
        .expanded_dirs
        .get(sel_id)
        .cloned()
        .unwrap_or_default();
    let rows_snapshot = state.tree_rows_cache.clone();

    let mut toggle_expand: Option<String> = None;
    let mut toggle_hide: Option<(String, bool)> = None;

    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_size(Vec2::new(
                ui.available_width(),
                ui.available_height().max(120.0),
            ));
            egui::ScrollArea::vertical()
                .id_salt("share_sync_tree_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let rw = ui.available_width();

                    if rows_snapshot.is_empty() {
                        ui.label(
                            RichText::new("Carpeta vacía o sin elementos.")
                                .size(11.5)
                                .color(pal.on_surface_muted),
                        );
                        return;
                    }

                    for row in &rows_snapshot {
                        let is_hidden = share
                            .is_sync_hidden_effective(&row.rel_posix, row.is_excluded_default);
                        let is_expanded = row.is_dir && expanded_set.contains(&row.rel_posix);

                        let (r, _) =
                            ui.allocate_exact_size(Vec2::new(rw, 26.0), Sense::hover());
                        let cy = r.center().y;

                        let hide_rect =
                            Rect::from_center_size(Pos2::new(r.right() - 14.0, cy), Vec2::splat(22.0));
                        let label_rect = Rect::from_min_max(
                            r.min,
                            Pos2::new(hide_rect.left() - 6.0, r.bottom()),
                        );

                        if ui.rect_contains_pointer(r) {
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::same(5),
                                pal.surface_elevated,
                            );
                        }

                        let mut x = r.left() + 6.0 + row.depth as f32 * 14.0;
                        if row.is_dir && row.has_children {
                            let dir_resp = ui.interact(
                                label_rect,
                                ui.scope_id().with(("sync_exp", sel_id, &row.rel_posix)),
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
                        } else if row.is_dir {
                            x += 14.0;
                        }

                        let icon_col = if is_hidden {
                            pal.outline_variant
                        } else if row.is_dir {
                            pal.accent
                        } else {
                            pal.on_surface_muted
                        };
                        let item_ic = if row.is_dir {
                            if is_expanded {
                                Icon::FolderOpen
                            } else {
                                Icon::Folder
                            }
                        } else {
                            file_tree_icon(&row.name)
                        };
                        paint_glyph(ui.painter(), Pos2::new(x + 7.0, cy), item_ic, 14.0, icon_col);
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
                        let name_col = if is_hidden {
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
                        if is_hidden {
                            ui.painter().line_segment(
                                [Pos2::new(x, cy), Pos2::new(x + name_w, cy)],
                                Stroke::new(1.0, pal.on_surface_muted.gamma_multiply(0.6)),
                            );
                        }

                        let hide_resp = ui.interact(
                            hide_rect,
                            ui.scope_id().with(("sync_hide", sel_id, &row.rel_posix)),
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
                        let (hide_ic, hide_col, tip) = if is_hidden {
                            (
                                Icon::EyeOff,
                                pal.red_disconnect,
                                "Oculto en Sync (clic para mostrar)",
                            )
                        } else {
                            (
                                Icon::Eye,
                                pal.led_green,
                                "Visible en Sync (clic para ocultar)",
                            )
                        };
                        paint_glyph(ui.painter(), hide_rect.center(), hide_ic, 14.0, hide_col);
                        if hide_resp.on_hover_text(tip).clicked() {
                            toggle_hide = Some((row.rel_posix.clone(), row.is_excluded_default));
                        }
                    }
                });
        });

    if let Some(rel) = toggle_expand {
        let entry = state.expanded_dirs.entry(sel_id.to_string()).or_default();
        if !entry.remove(&rel) {
            entry.insert(rel);
        }
        state.refresh_selected_tree();
    }

    if let Some((rel, is_excl)) = toggle_hide {
        if let Ok(mut guard) = state.shares.write() {
            if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                let currently_hidden = sh.is_sync_hidden_effective(&rel, is_excl);
                if currently_hidden {
                    sh.sync_hidden_paths.remove(&rel);
                    if is_excl {
                        sh.sync_unhidden_paths.insert(rel);
                    }
                } else {
                    sh.sync_unhidden_paths.remove(&rel);
                    if !is_excl {
                        sh.sync_hidden_paths.insert(rel);
                    }
                }
            }
        }
        state.save_shares_now();
    }
}

pub(super) fn render_right_sync_settings(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    sel_id: &str,
    share: &SharedFolder,
) {
    if render_back_header(ui, pal, "Configuración de sincronización", |_| {}) {
        state.share_right_view = ShareRightView::Sync;
        return;
    }

    ui.add_space(8.0);
    let mut revoke_client_id: Option<String> = None;

    egui::ScrollArea::vertical()
        .id_salt("share_sync_settings_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // 1) Permisos y seguridad de Sync
            egui::Frame::new()
                .fill(pal.surface_elevated)
                .stroke(Stroke::new(1.0, pal.outline))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());

                    let rw_enabled = !share.sync_read_only;
                    if setting_toggle_row(
                        ui,
                        pal,
                        "Permitir escritura en tiempo real",
                        "Activado: los equipos sincronizados pueden crear, editar y borrar archivos. Desactivado: solo lectura.",
                        rw_enabled,
                    ) {
                        if let Ok(mut guard) = state.shares.write() {
                            if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                                sh.sync_read_only = !sh.sync_read_only;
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
                        "Requerir contraseña adicional",
                        "Además del token de sincronización, exige una contraseña para conectar.",
                        share.sync_require_password,
                    ) {
                        if let Ok(mut guard) = state.shares.write() {
                            if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                                sh.sync_require_password = !sh.sync_require_password;
                            }
                        }
                        state.save_shares_now();
                    }

                    if share.sync_require_password {
                        ui.add_space(6.0);
                        let iw = ui.available_width();
                        if styled_password_input(
                            ui,
                            pal,
                            &mut state.share_sync_pw_buf,
                            iw,
                            30.0,
                            "Contraseña de sincronización",
                        )
                        .changed()
                        {
                            if let Ok(mut guard) = state.shares.write() {
                                if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                                    sh.sync_password = state.share_sync_pw_buf.trim().to_string();
                                }
                            }
                            state.save_shares_now();
                        }
                    }
                });

            ui.add_space(12.0);

            // 2) Lista de computadoras conectadas
            let clients = state.sync_server_runtime.list_clients(sel_id);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Computadoras conectadas ({})", clients.len()))
                        .font(semibold(13.0))
                        .color(pal.on_surface),
                );
            });
            ui.add_space(6.0);

            egui::Frame::new()
                .fill(pal.surface_elevated)
                .stroke(Stroke::new(1.0, pal.outline))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if clients.is_empty() {
                        ui.label(
                            RichText::new("Ninguna computadora se ha conectado a este Sync todavía.")
                                .size(11.5)
                                .color(pal.on_surface_muted),
                        );
                    } else {
                        for (idx, c) in clients.iter().enumerate() {
                            if idx > 0 {
                                ui.add_space(6.0);
                                paint_divider(ui, pal);
                                ui.add_space(6.0);
                            }
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    ui.label(
                                        RichText::new(format!("{} · {}", c.computer_name, c.os))
                                            .font(semibold(12.5))
                                            .color(pal.on_surface),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {} · Última act: {}",
                                            c.ip, c.location, c.last_seen_str
                                        ))
                                        .size(11.0)
                                        .color(pal.on_surface_muted),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if small_danger_btn(ui, pal, "Revocar", 70.0, 26.0) {
                                        revoke_client_id = Some(c.client_id.clone());
                                    }
                                });
                            });
                        }
                    }
                });
        });

    if let Some(cid) = revoke_client_id {
        state.sync_server_runtime.revoke_client(sel_id, &cid);
    }
    let _ = Color32::TRANSPARENT;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SyncTokenTileAction {
    None,
    Copy,
    Regenerate,
}

/// Tarjeta del token de sincronización con botón de regenerar (solo icono) a la izquierda de copiar.
fn sync_token_tile_w(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    w: f32,
    label: &str,
    value: &str,
    copied: bool,
) -> SyncTokenTileAction {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::click());

    let btn_sz = Vec2::splat(24.0);
    let copy_r = Rect::from_center_size(Pos2::new(r.right() - 18.0, r.top() + 31.0), btn_sz);
    let regen_r = Rect::from_center_size(Pos2::new(r.right() - 46.0, r.top() + 31.0), btn_sz);

    let pointer_pos = ui.input(|i| i.pointer.hover_pos());
    let hover_regen = resp.hovered() && pointer_pos.is_some_and(|p| regen_r.contains(p));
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

    // Botón Regenerar token (solo icono, a la izquierda de Copiar)
    if hover_regen {
        ui.painter()
            .rect_filled(regen_r, CornerRadius::same(6), pal.surface);
    }
    paint_glyph(
        ui.painter(),
        regen_r.center(),
        Icon::RotateCw,
        14.0,
        if hover_regen {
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
        } else if hover_copy || (resp.hovered() && !hover_regen) {
            pal.accent
        } else {
            pal.on_surface_muted
        },
    );

    if hover_regen {
        resp.clone()
            .on_hover_text("Regenerar token (desconecta todos los equipos)");
    } else if hover_copy {
        resp.clone().on_hover_text("Copiar token");
    }

    if resp.clicked() {
        let click_pos = resp.interact_pointer_pos();
        if click_pos.is_some_and(|p| regen_r.contains(p)) {
            SyncTokenTileAction::Regenerate
        } else {
            SyncTokenTileAction::Copy
        }
    } else {
        SyncTokenTileAction::None
    }
}
