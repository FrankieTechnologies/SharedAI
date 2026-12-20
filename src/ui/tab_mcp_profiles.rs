use crate::core::mcp::{generate_mcp_token, McpProfile};
use crate::core::tunnel::TunnelProvider;
use crate::ui::icons::{
    paint_glyph, paint_provider_logo, paint_two_line_centered, semibold, Icon,
};
use crate::ui::state::{AppState, AppTab, McpClientTab, McpRightView};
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
    row_clicked: bool,
    select_req: &mut Option<String>,
    remove_req: &mut Option<String>,
    toggle_active_req: &mut Option<(String, bool)>,
) {
    let icon_col = if !p.active {
        pal.outline_variant
    } else if p.enable_shell {
        pal.amber_pause
    } else {
        pal.led_green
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
    let sub = format!("{} · {} · {} req", p.security_preset_label(), folder_tag, p.req_count);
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
    ui.scope_builder(egui::UiBuilder::new().max_rect(sw_rect), |ui| {
        if toggle_switch(ui, pal, p.active, "Activar perfil MCP") {
            sw_clicked = true;
        }
    });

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
    }
}

fn render_mcp_overview(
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
    match info_link_tile_w(
        ui,
        pal,
        w,
        link_lbl,
        &endpoint_url,
        state.is_copied(&link_key),
    ) {
        LinkTileAction::Copy => state.copy_text(ctx, &link_key, &endpoint_url),
        LinkTileAction::Open => {
            let _ = open::that(&endpoint_url);
        }
        LinkTileAction::None => {}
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
            render_expose_provider_popup(state, ctx, pal, anchor);
        }
    }
}

fn render_mcp_connect_guide(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    profile: &McpProfile,
) {
    if render_back_header(ui, pal, "Conectar tu IA", |ui| {
        let (_, _, is_public) = state.mcp_urls(profile);
        let badge = if is_public && state.is_tunnel_running() {
            "Túnel activo"
        } else if state.is_server_running() {
            "Solo local"
        } else {
            "Servidor detenido"
        };
        paint_status_badge(ui, badge, state.is_server_running(), pal);
    }) {
        state.mcp_right_view = McpRightView::Overview;
        return;
    }

    ui.add_space(8.0);
    let (endpoint_url, _, _) = state.mcp_urls(profile);

    // Selector de cliente IA (Claude Web, ChatGPT, Gemini / CLI, Local Stdio, Tailscale)
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        let tabs = [
            (McpClientTab::ClaudeWeb, "Claude Web"),
            (McpClientTab::ChatGpt, "ChatGPT"),
            (McpClientTab::GeminiCli, "Gemini / CLI"),
            (McpClientTab::LocalStdio, "Cursor / IDE"),
            (McpClientTab::TailscaleSetup, "Tailscale"),
        ];
        for (tab, lbl) in tabs {
            let active = state.mcp_client_tab == tab;
            if client_tab_pill(ui, pal, lbl, active) {
                state.mcp_client_tab = tab;
            }
        }
    });

    ui.add_space(10.0);

    egui::ScrollArea::vertical()
        .id_salt("mcp_guide_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let (summary, steps): (&str, Vec<String>) = match state.mcp_client_tab {
                McpClientTab::ClaudeWeb => (
                    "Funciona con Claude Web (claude.ai) y Claude Desktop mediante Streamable HTTP + OAuth 2.1 (PKCE).",
                    vec![
                        "1. Abre claude.ai → Perfil → Settings → Connectors → Add custom connector.".into(),
                        format!("2. Pon el nombre '{}' y pega el Link MCP limpio (sin token en la URL).", profile.name),
                        "3. Deja OAuth Client ID / Secret vacíos y pulsa Add / Connect.".into(),
                        "4. En la ventana de autorización OAuth 2.1, pega tu Token MCP una sola vez y aprueba.".into(),
                    ],
                ),
                McpClientTab::ChatGpt => (
                    "Compatible con ChatGPT Connectors (Streamable HTTP + OAuth 2.1 PKCE).",
                    vec![
                        "1. Abre ChatGPT → Settings → Connectors → Create / Add MCP Connector.".into(),
                        format!("2. Pega el Link MCP: {endpoint_url}"),
                        "3. Selecciona autenticación OAuth 2.1 (autodescubrimiento automático) y autoriza con tu Token MCP.".into(),
                        "4. Activa el conector en un chat nuevo y envía el prompt de prueba.".into(),
                    ],
                ),
                McpClientTab::GeminiCli => (
                    "Funciona con Gemini Web / CLI y clientes MCP que aceptan cabeceras Bearer.",
                    vec![
                        format!("1. Configura la URL remota del servidor MCP: {endpoint_url}"),
                        "2. Añade la cabecera HTTP: Authorization: Bearer <Token MCP> (o usa OAuth 2.1 si el cliente lo solicita).".into(),
                        "3. Verifica la conexión ejecutando la herramienta get_current_project.".into(),
                    ],
                ),
                McpClientTab::LocalStdio => (
                    "Para Cursor, Windsurf o Claude Desktop usando Streamable HTTP local o remoto.",
                    vec![
                        format!("1. Agrega el servidor remoto con url: \"{endpoint_url}\""),
                        "2. En headers incluye \"Authorization\": \"Bearer <Token MCP>\".".into(),
                        "3. Recarga las herramientas MCP del editor y prueba list_directory.".into(),
                    ],
                ),
                McpClientTab::TailscaleSetup => (
                    "Recomendado para tener una URL HTTPS permanente (*.ts.net) sin cambios ni advertencias.",
                    vec![
                        "1. Instala Tailscale y activa Funnel en tu cuenta gratuita.".into(),
                        "2. Pulsa 'Exponer a red' y elige Tailscale Funnel.".into(),
                        "3. Tu Link MCP cambiará automáticamente a https://<tu-pc>.ts.net/mcp/... manteniendo el mismo UUID y Token.".into(),
                    ],
                ),
            };

            egui::Frame::new()
                .fill(pal.surface_elevated)
                .stroke(Stroke::new(1.0, pal.outline))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(summary).size(11.5).color(pal.on_surface_muted));
                });

            ui.add_space(10.0);
            for step in steps {
                ui.label(RichText::new(step).size(12.0).color(pal.on_surface));
                ui.add_space(6.0);
            }

            ui.add_space(8.0);
            let test_prompt =
                "Lista los archivos en mi carpeta de proyecto activa y resume qué hace este proyecto.";
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.accent_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("Primer prompt de prueba:")
                            .font(semibold(11.5))
                            .color(pal.accent_on_soft),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("“{test_prompt}”"))
                            .size(11.5)
                            .color(pal.on_surface),
                    );
                    ui.add_space(8.0);
                    let cp_key = format!("mcp_prompt_{}", profile.id);
                    let copied = state.is_copied(&cp_key);
                    if small_secondary_btn(
                        ui,
                        pal,
                        if copied {
                            "Prompt copiado"
                        } else {
                            "Copiar prompt"
                        },
                        120.0,
                        28.0,
                    ) {
                        state.copy_text(ctx, &cp_key, test_prompt);
                    }
                });
        });
}

fn render_mcp_security(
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
            let gap = 6.0;
            let card_w = ((w - gap * 2.0) / 3.0).floor().max(80.0);

            let is_ro = next.read_only && !next.enable_shell && !next.skip_jail;
            let is_jailed = !next.read_only && next.enable_shell && !next.skip_jail;
            let is_full = !next.read_only && next.enable_shell && next.skip_jail;

            ui.horizontal(|ui| {
                if security_preset_card(
                    ui,
                    pal,
                    card_w,
                    "Safe Read-Only",
                    "Solo lectura y búsqueda. Sin escrituras ni shell.",
                    is_ro,
                    false,
                ) {
                    next.apply_preset_safe_readonly();
                    mutated = true;
                }
                ui.add_space(gap);
                if security_preset_card(
                    ui,
                    pal,
                    card_w,
                    "Jailed Coding",
                    "Edita y ejecuta tests solo dentro de la carpeta.",
                    is_jailed,
                    true,
                ) {
                    next.apply_preset_jailed_coding();
                    mutated = true;
                }
                ui.add_space(gap);
                if security_preset_card(
                    ui,
                    pal,
                    card_w,
                    "Full PC Mode",
                    "Rutas sin restricción + shell en toda la PC.",
                    is_full,
                    false,
                ) {
                    next.apply_preset_full_pc();
                    mutated = true;
                }
            });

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
                "Activar al iniciar SharedAI",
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

fn security_preset_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    w: f32,
    title: &str,
    desc: &str,
    active: bool,
    amber_highlight: bool,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 82.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let border_col = if active {
        if amber_highlight {
            pal.amber_pause
        } else {
            pal.accent_border
        }
    } else if resp.hovered() {
        pal.accent_border
    } else {
        pal.outline
    };
    let bg = if active {
        pal.surface_elevated
    } else {
        pal.surface
    };
    ui.painter()
        .rect(r, CornerRadius::same(8), bg, Stroke::new(1.0, border_col), StrokeKind::Inside);

    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(r.shrink(8.0))
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            ui.label(
                RichText::new(title)
                    .font(semibold(11.5))
                    .color(pal.on_surface),
            );
            ui.add_space(3.0);
            ui.label(RichText::new(desc).size(10.0).color(pal.on_surface_muted));
        },
    );
    resp.clicked()
}

fn client_tab_pill(ui: &mut egui::Ui, pal: &ThemePalette, label: &str, active: bool) -> bool {
    let gal = ui.painter().layout_no_wrap(
        label.to_string(),
        semibold(11.5),
        if active {
            pal.accent_on_soft
        } else {
            pal.on_surface_muted
        },
    );
    let (r, resp) = ui.allocate_exact_size(Vec2::new(gal.size().x + 20.0, 26.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let bg = if active {
        pal.accent_soft
    } else if resp.hovered() {
        pal.surface_elevated
    } else {
        pal.surface
    };
    let border = if active { pal.accent_border } else { pal.outline };
    ui.painter()
        .rect(r, CornerRadius::same(8), bg, Stroke::new(1.0, border), StrokeKind::Inside);
    ui.painter().galley(
        Pos2::new(r.center().x - gal.size().x * 0.5, r.center().y - gal.size().y * 0.5),
        gal,
        if active {
            pal.accent_on_soft
        } else {
            pal.on_surface_muted
        },
    );
    resp.clicked()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenTileAction {
    None,
    ToggleVisibility,
    Copy,
}

pub(crate) fn token_copy_tile_w(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    w: f32,
    label: &str,
    token: &str,
    visible: bool,
    copied: bool,
) -> TokenTileAction {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::click());
    let btn_sz = Vec2::splat(24.0);
    let copy_r = Rect::from_center_size(Pos2::new(r.right() - 18.0, r.top() + 31.0), btn_sz);
    let eye_r = Rect::from_center_size(Pos2::new(r.right() - 46.0, r.top() + 31.0), btn_sz);

    let pointer_pos = ui.input(|i| i.pointer.hover_pos());
    let hover_eye = resp.hovered() && pointer_pos.is_some_and(|p| eye_r.contains(p));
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

    let display_val = if visible {
        token.to_string()
    } else {
        "•".repeat(token.len().clamp(16, 36))
    };
    let shown = truncate_text_to_width(
        ui.painter(),
        &display_val,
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

    if hover_eye {
        ui.painter()
            .rect_filled(eye_r, CornerRadius::same(6), pal.surface);
    }
    paint_glyph(
        ui.painter(),
        eye_r.center(),
        if visible { Icon::EyeOff } else { Icon::Eye },
        14.0,
        if hover_eye {
            pal.accent
        } else {
            pal.on_surface_muted
        },
    );

    if hover_copy {
        ui.painter()
            .rect_filled(copy_r, CornerRadius::same(6), pal.surface);
    }
    paint_glyph(
        ui.painter(),
        copy_r.center(),
        if copied { Icon::Check } else { Icon::Copy },
        14.0,
        if copied {
            pal.led_green
        } else if hover_copy || (resp.hovered() && !hover_eye) {
            pal.accent
        } else {
            pal.on_surface_muted
        },
    );

    if resp.clicked() {
        let click_pos = resp.interact_pointer_pos();
        if click_pos.is_some_and(|p| eye_r.contains(p)) {
            TokenTileAction::ToggleVisibility
        } else {
            TokenTileAction::Copy
        }
    } else {
        TokenTileAction::None
    }
}

fn action_nav_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    width: f32,
    icon: Icon,
    title: &str,
    subtitle: &str,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 54.0), Sense::click());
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
    let s_trunc =
        truncate_text_to_width(ui.painter(), subtitle, FontId::proportional(10.5), max_txt_w);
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
        5.0,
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

fn render_expose_provider_popup(
    state: &mut AppState,
    ctx: &egui::Context,
    pal: &ThemePalette,
    anchor: Rect,
) {
    let menu_w = anchor.width().clamp(260.0, 360.0);
    let row_h = 34.0;
    let list_h = (TunnelProvider::ALL.len() as f32 * (row_h + 4.0)).min(260.0);
    let menu_h = list_h + 40.0;
    let menu_pos = Pos2::new(
        (anchor.right() - menu_w).max(12.0),
        (anchor.top() - menu_h - 6.0).max(12.0),
    );

    let mut chosen: Option<(TunnelProvider, bool)> = None;
    let area_resp = egui::Area::new(egui::Id::unique("mcp_expose_provider_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(menu_pos)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(pal.surface_card)
                .stroke(Stroke::new(1.0, pal.outline))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(menu_w - 20.0);
                    ui.label(
                        RichText::new("Elegir túnel para exponer MCP")
                            .font(semibold(12.0))
                            .color(pal.on_surface),
                    );
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .id_salt("mcp_expose_scroll")
                        .max_height(list_h)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let rw = ui.available_width();
                            for provider in TunnelProvider::ALL {
                                let installed = state
                                    .installed_cache
                                    .get(&provider)
                                    .copied()
                                    .unwrap_or(false);
                                let (r, resp) =
                                    ui.allocate_exact_size(Vec2::new(rw, row_h), Sense::click());
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    ui.painter().rect_filled(
                                        r,
                                        CornerRadius::same(7),
                                        pal.surface_elevated,
                                    );
                                }
                                paint_provider_logo(
                                    ui,
                                    Pos2::new(r.left() + 14.0, r.center().y),
                                    16.0,
                                    provider,
                                    if installed {
                                        pal.accent
                                    } else {
                                        pal.on_surface_muted
                                    },
                                );
                                ui.painter().text(
                                    Pos2::new(r.left() + 30.0, r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    provider.label(),
                                    FontId::proportional(12.0),
                                    if installed {
                                        pal.on_surface
                                    } else {
                                        pal.on_surface_muted
                                    },
                                );
                                ui.painter().circle_filled(
                                    Pos2::new(r.right() - 10.0, r.center().y),
                                    3.2,
                                    if installed {
                                        pal.led_green
                                    } else {
                                        pal.outline_variant
                                    },
                                );
                                if resp.clicked() {
                                    chosen = Some((provider, installed));
                                }
                            }
                        });
                });
        });

    if let Some((provider, installed)) = chosen {
        state.mcp_expose_menu_open = false;
        state.selected_provider = provider;
        if installed {
            state.start_server_and_tunnel(true);
        } else {
            state.active_tab = AppTab::Tunnel;
            state.status_error = Some(format!(
                "'{}' no está instalado. Instálalo desde Túneles.",
                provider.binary_name()
            ));
        }
    } else if ctx.input(|i| i.pointer.primary_pressed()) {
        if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
            if !area_resp.response.rect.contains(pos) && !anchor.contains(pos) {
                state.mcp_expose_menu_open = false;
            }
        }
    }
    let _ = Color32::TRANSPARENT;
}
