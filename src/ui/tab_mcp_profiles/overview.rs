use super::render_back_header;
use crate::core::mcp::McpProfile;
use crate::core::tunnel::TunnelProvider;
use crate::ui::icons::{
    paint_glyph, paint_provider_logo, paint_two_line_centered, semibold, Icon,
};
use crate::ui::state::{AppState, AppTab, McpRightView};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{
    action_nav_card, info_link_panel_tile_w, paint_divider, paint_status_badge, primary_cta_btn,
    secondary_btn, setting_toggle_row, small_secondary_btn, styled_singleline_input,
    token_copy_tile_w, truncate_text_to_width, McpLinkTileAction, TokenTileAction,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

pub(super) fn render_mcp_overview(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    profile: &McpProfile,
) {
    let srv_running = state.is_server_running();
    let tunnel_running = state.is_tunnel_running();
    let (endpoint_url, panel_local_url, is_public) = state.mcp_urls(profile);
    let w = ui.available_width();

    // Encabezado con nombre editable + estado
    let is_renaming = state.renaming_mcp_id.as_deref() == Some(profile.id.as_str());
    if is_renaming {
        let mut commit = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            let inp_w = (w - 64.0).max(120.0);
            let resp = styled_singleline_input(
                ui,
                pal,
                &mut state.rename_mcp_buf,
                inp_w,
                28.0,
                "Nombre del perfil MCP",
            );
            if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                commit = true;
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
            let next_name = state.rename_mcp_buf.trim().to_string();
            if !next_name.is_empty() {
                if let Ok(mut g) = state.mcp_profiles.write() {
                    if let Some(p) = g.iter_mut().find(|x| x.id == profile.id) {
                        p.name = next_name;
                    }
                }
                state.save_mcp_now();
            }
            state.renaming_mcp_id = None;
        } else if cancel {
            state.renaming_mcp_id = None;
        }
    } else {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&profile.name)
                    .font(semibold(16.0))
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
            if ed_resp.on_hover_text("Renombrar perfil").clicked() {
                state.renaming_mcp_id = Some(profile.id.clone());
                state.rename_mcp_buf = profile.name.clone();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Botón de configuración a la derecha del badge de estado (igual que en Compartidos)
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
                    .on_hover_text("Configuración del perfil MCP")
                    .clicked()
                {
                    state.mcp_right_view = McpRightView::Settings;
                }
                ui.add_space(6.0);
                let badge = if !profile.active {
                    "Inactivo"
                } else if is_public && srv_running {
                    "Público"
                } else if srv_running {
                    "Local"
                } else {
                    "Listo"
                };
                paint_status_badge(ui, badge, profile.active && srv_running, pal);
            });
        });
    }

    let folder_line = profile
        .project_dir
        .as_ref()
        .map(|d| d.display().to_string())
        .unwrap_or_else(|| "Sin carpeta de proyecto asignada".to_string());
    let folder_trunc =
        truncate_text_to_width(ui.painter(), &folder_line, FontId::monospace(11.0), w);
    ui.label(
        RichText::new(folder_trunc)
            .font(FontId::monospace(11.0))
            .color(pal.on_surface_muted),
    );

    ui.add_space(10.0);

    // 1. Dos tarjetas superiores (igual que en Compartidos)
    if action_nav_card(
        ui,
        pal,
        w,
        Icon::BookOpen,
        "Conectar tu IA (Guía)",
        "Pasos para Claude Web, ChatGPT, Gemini / CLI y prompt de prueba",
    ) {
        state.mcp_right_view = McpRightView::ConnectGuide;
    }
    ui.add_space(8.0);
    let sec_sub = format!(
        "{} · Shell: {} · Jail: {}",
        profile.security_preset_label(),
        if profile.enable_shell { "ON" } else { "OFF" },
        if profile.skip_jail { "OFF" } else { "ON" }
    );
    if action_nav_card(
        ui,
        pal,
        w,
        Icon::ShieldCheck,
        "Seguridad y permisos",
        &sec_sub,
    ) {
        state.mcp_right_view = McpRightView::Security;
    }

    if profile.project_dir.is_some() {
        ui.add_space(8.0);
        let hidden_n = profile.hidden_paths.len();
        let tree_sub = if hidden_n == 0 {
            "Ver carpeta y ocultar archivos o subcarpetas al MCP".to_string()
        } else {
            format!("{hidden_n} elemento(s) oculto(s) · Gestionar visibilidad para el MCP")
        };
        if action_nav_card(
            ui,
            pal,
            w,
            Icon::FolderTree,
            "Árbol de archivos",
            &tree_sub,
        ) {
            state.mcp_right_view = McpRightView::FolderTree;
        }
    }

    ui.add_space(10.0);
    paint_divider(ui, pal);
    ui.add_space(10.0);

    // 2. Link MCP para copiar (sin token en la URL)
    let link_lbl = if is_public {
        "Link MCP (público · OAuth 2.1 / Bearer)"
    } else {
        "Link MCP (local · OAuth 2.1 / Bearer)"
    };
    let link_key = format!("mcp_link_{}", profile.id);
    match info_link_panel_tile_w(
        ui,
        pal,
        w,
        link_lbl,
        &endpoint_url,
        state.is_copied(&link_key),
    ) {
        McpLinkTileAction::Copy => state.copy_text(ctx, &link_key, &endpoint_url),
        McpLinkTileAction::Open => {
            let _ = open::that(&endpoint_url);
        }
        McpLinkTileAction::Panel => {
            if !srv_running {
                state.start_server_and_tunnel(false);
            }
            let _ = open::that(&panel_local_url);
        }
        McpLinkTileAction::None => {}
    }

    ui.add_space(8.0);

    // 3. Token MCP separado (con ocultar/mostrar y copiar)
    let tok_key = format!("mcp_tok_{}", profile.id);
    match token_copy_tile_w(
        ui,
        pal,
        w,
        "Token MCP (separado del link)",
        &profile.token,
        state.mcp_show_token,
        state.is_copied(&tok_key),
    ) {
        TokenTileAction::ToggleVisibility => state.mcp_show_token = !state.mcp_show_token,
        TokenTileAction::Copy => state.copy_text(ctx, &tok_key, &profile.token),
        TokenTileAction::None => {}
    }

    ui.add_space(8.0);

    // 4. Botones "Abrir panel web" y "Añadir carpeta" / "Cambiar carpeta"
    ui.horizontal(|ui| {
        let half = ((w - 6.0) * 0.5).floor().max(90.0);
        if small_secondary_btn(ui, pal, "Abrir panel web", half, 32.0) {
            if !srv_running {
                state.start_server_and_tunnel(false);
            }
            let _ = open::that(&panel_local_url);
        }
        ui.add_space(6.0);
        let folder_btn_lbl = if profile.project_dir.is_some() {
            "Cambiar carpeta"
        } else {
            "Añadir carpeta"
        };
        if small_secondary_btn(
            ui,
            pal,
            folder_btn_lbl,
            (w - half - 6.0).max(90.0),
            32.0,
        ) {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                if let Ok(mut guard) = state.mcp_profiles.write() {
                    if let Some(p) = guard.iter_mut().find(|x| x.id == profile.id) {
                        p.project_dir = Some(dir);
                    }
                }
                state.save_mcp_now();
            }
        }
    });

    if let Some(ref err) = state.status_error {
        ui.add_space(6.0);
        ui.label(RichText::new(err).size(11.5).color(pal.red_disconnect));
    }

    // 5. Controles inferiores de servidor y túnel (igual que Compartidos)
    let mut expose_clicked = false;
    let mut expose_anchor: Option<Rect> = None;

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if tunnel_running {
            if primary_cta_btn(ui, pal, Icon::Power, "Detener túnel y servidor", true) {
                state.mcp_expose_menu_open = false;
                state.stop_all();
            }
        } else {
            expose_anchor = Some(Rect::from_min_size(
                Pos2::new(ui.cursor().left(), ui.cursor().bottom() - 40.0),
                Vec2::new(ui.available_width(), 40.0),
            ));
            if primary_cta_btn(ui, pal, Icon::Radio, "Exponer a red", true) {
                expose_clicked = true;
            }
            ui.add_space(6.0);
            if srv_running {
                if secondary_btn(ui, pal, Icon::Power, "Detener servidor local") {
                    state.mcp_expose_menu_open = false;
                    state.stop_all();
                }
            } else if secondary_btn(ui, pal, Icon::Network, "Solo servidor local (sin túnel)") {
                state.mcp_expose_menu_open = false;
                state.start_server_and_tunnel(false);
            }
        }
    });

    if expose_clicked {
        state.mcp_expose_menu_open = !state.mcp_expose_menu_open;
    }

    if state.mcp_expose_menu_open {
        if let Some(anchor) = expose_anchor {
            render_expose_provider_popup(state, ui, pal, anchor, expose_clicked);
        }
    }
}


fn render_expose_provider_popup(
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
        .filter(|p| state.config.is_provider_enabled_for_mcp(p.id()))
        .collect();
    let menu_w = anchor_r.width().max(260.0);
    let row_h = 44.0;
    let max_list_h = 280.0_f32;
    let list_h = ((visible_providers.len().max(1)) as f32 * (row_h + 4.0)).min(max_list_h);
    let est_h = 34.0 + list_h + 16.0;
    let win_r = ui.ctx().content_rect();
    let pos_x = anchor_r
        .left()
        .clamp(win_r.left() + 8.0, (win_r.right() - menu_w - 8.0).max(8.0));
    let pos_y = (anchor_r.top() - est_h - 6.0).max(win_r.top() + 48.0);

    let mut chosen: Option<(TunnelProvider, bool)> = None;
    let mut area_rect = Rect::NOTHING;

    egui::Area::new(egui::Id::unique("mcp_expose_provider_menu"))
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
                        .id_salt("mcp_expose_scroll")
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
                                let (r, resp) = ui
                                    .allocate_exact_size(Vec2::new(item_w, row_h), Sense::click());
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
                                ui.painter().rect(
                                    r,
                                    CornerRadius::same(8),
                                    bg,
                                    stroke,
                                    StrokeKind::Inside,
                                );

                                paint_provider_logo(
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
        state.mcp_expose_menu_open = false;
        if installed {
            state.start_server_and_tunnel(true);
        } else {
            state.active_tab = AppTab::Tunnel;
            state.status_error = Some(format!(
                "'{}' no está instalado. Instálalo desde Túneles.",
                provider.binary_name()
            ));
        }
        return;
    }

    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.mcp_expose_menu_open = false;
        return;
    }

    if !just_toggled
        && ui.input(|i| i.pointer.any_click())
        && ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| !area_rect.contains(p) && !anchor_r.contains(p))
    {
        state.mcp_expose_menu_open = false;
    }
}

pub(super) fn render_mcp_settings(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    profile: &McpProfile,
) {
    if render_back_header(ui, pal, "Configuración del perfil MCP", |_| {}) {
        state.mcp_right_view = McpRightView::Overview;
        return;
    }
    ui.add_space(8.0);
    let stable_label = state
        .config
        .last_stable_tunnel_provider
        .as_deref()
        .and_then(TunnelProvider::from_id)
        .map(|p| p.label())
        .unwrap_or_else(|| state.selected_provider.label());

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
                "Activa este perfil MCP y levanta el túnel automáticamente al abrir la app usando el último proveedor estable.",
                profile.auto_start,
            ) {
                if let Ok(mut guard) = state.mcp_profiles.write() {
                    if let Some(p) = guard.iter_mut().find(|x| x.id == profile.id) {
                        p.auto_start = !p.auto_start;
                    }
                }
                state.save_mcp_now();
            }
            ui.add_space(8.0);
            paint_divider(ui, pal);
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!("Proveedor para auto-inicio: {stable_label}"))
                    .size(11.0)
                    .color(pal.on_surface_muted),
            );
        });
}
