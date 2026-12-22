use super::render_back_header;
use crate::core::shares::SharedFolder;
use crate::core::sync::generate_sync_token;
use crate::core::tunnel::TunnelProvider;
use crate::ui::icons::{paint_glyph, paint_two_line_centered, semibold, Icon};
use crate::ui::state::{AppState, AppTab, ShareRightView};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{
    action_nav_card, info_link_tile_w, paint_divider, paint_status_badge, primary_cta_btn,
    secondary_btn, setting_toggle_row, small_secondary_btn, styled_singleline_input,
    truncate_text_to_width, LinkTileAction,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

pub(super) fn render_right_overview(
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
    let raw_path_lbl = if share.is_multi_root() {
        format!(
            "{} (+{} más)",
            share.root_dir.display(),
            share.extra_dirs.len()
        )
    } else {
        share.root_dir.display().to_string()
    };
    let path_str = truncate_text_to_width(
        ui.painter(),
        &raw_path_lbl,
        FontId::monospace(10.5),
        ui.available_width(),
    );
    let path_resp = ui.label(
        RichText::new(path_str)
            .monospace()
            .size(10.5)
            .color(pal.on_surface_muted),
    );
    if share.is_multi_root() {
        let all_dirs = share
            .mounted_roots()
            .into_iter()
            .map(|(n, p)| format!("{n}: {}", p.display()))
            .collect::<Vec<_>>()
            .join("\n");
        path_resp.on_hover_text(all_dirs);
    }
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

    if share.sync_enabled {
        ui.add_space(8.0);
        let clients_n = state.sync_server_runtime.client_count(sel_id);
        let mode_lbl = if share.sync_read_only {
            "Solo lectura"
        } else {
            "Lectura y escritura"
        };
        let sync_sub = if clients_n == 0 {
            format!("{mode_lbl} · Sin dispositivos conectados")
        } else {
            format!("{mode_lbl} · {clients_n} equipo(s) conectado(s)")
        };
        if action_nav_card(ui, pal, w, Icon::RefreshCw, "Sincronización", &sync_sub) {
            state.refresh_selected_tree();
            state.share_right_view = ShareRightView::Sync;
        }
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
    let visible_providers: Vec<TunnelProvider> = state
        .config
        .ordered_providers()
        .into_iter()
        .filter(|p| state.config.is_provider_enabled_for_shared(p.id()))
        .collect();
    let menu_w = anchor_r.width().max(260.0);
    let row_h = 44.0;
    let max_list_h = 280.0_f32;
    let list_h = ((visible_providers.len().max(1)) as f32 * (row_h + 4.0)).min(max_list_h);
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
                            if visible_providers.is_empty() {
                                ui.label(
                                    RichText::new("Sin opciones visibles (configúralas en Opciones).")
                                        .size(11.5)
                                        .color(pal.on_surface_muted),
                                );
                            }
                            for provider in visible_providers {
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

pub(super) fn render_right_settings(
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
                "Activa este shared y levanta el túnel automáticamente al abrir la app usando el último proveedor estable.",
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
            ui.add_space(8.0);
            paint_divider(ui, pal);
            ui.add_space(8.0);
            if setting_toggle_row(
                ui,
                pal,
                "Sincronización",
                "Permite sincronizar esta carpeta directamente como disco virtual en otras computadoras.",
                share.sync_enabled,
            ) {
                if let Ok(mut guard) = state.shares.write() {
                    if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                        sh.sync_enabled = !sh.sync_enabled;
                        if sh.sync_enabled && sh.sync_token.trim().is_empty() {
                            sh.sync_token = generate_sync_token();
                        }
                    }
                }
                state.save_shares_now();
            }
        });
}

