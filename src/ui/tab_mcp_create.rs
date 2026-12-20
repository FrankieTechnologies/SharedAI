use crate::core::mcp::{generate_mcp_token, generate_uuid_v4, McpProfile};
use crate::core::tunnel::TunnelProvider;
use crate::ui::icons::{paint_glyph, paint_two_line_centered, semibold, Icon};
use crate::ui::state::AppState;
use crate::ui::tab_tunnel::{
    provider_needs_token_setup, render_cf_worker_selector, render_provider_list,
    render_provider_status_card, render_provider_token_section,
};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{
    info_link_panel_tile_w, paint_divider, paint_status_badge, primary_cta_btn, secondary_btn,
    small_accent_btn, small_secondary_btn, small_secondary_icon_btn, styled_singleline_input,
    token_copy_tile_w, truncate_text_to_width, McpLinkTileAction, TokenTileAction,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

pub fn render_mcp_create_tab(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    let avail_w = ui.available_width();
    let col_gap = 12.0;
    let left_w = ((avail_w - col_gap) * (1.16 / 2.20)).floor().max(240.0);
    let right_w = (avail_w - col_gap - left_w).max(240.0);
    let col_h = ui.available_height();

    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, col_h),
            Layout::top_down(Align::Min),
            |ui| {
                render_left_column(state, ui, pal);
            },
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
                            (right_w - 30.0).max(180.0),
                            (col_h - 30.0).max(200.0),
                        ));
                        render_right_panel(state, ctx, ui, pal);
                    });
            },
        );
    });
}

fn render_left_column(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    let active_n = state.active_mcp_count();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Nuevo perfil MCP")
                .font(semibold(15.0))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let lbl = if active_n == 0 {
                "0 activos".to_string()
            } else {
                format!("{active_n} activo(s)")
            };
            ui.label(RichText::new(lbl).size(11.0).color(pal.on_surface_muted));
        });
    });
    ui.add_space(8.0);

    egui::Frame::new()
        .fill(pal.surface_card)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let inner_w = ui.available_width();

            ui.label(
                RichText::new("Nombre del perfil")
                    .size(11.5)
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            styled_singleline_input(
                ui,
                pal,
                &mut state.mcp_name_buf,
                inner_w,
                30.0,
                "Ej: Mi Proyecto Rust (opcional)",
            );

            ui.add_space(8.0);
            ui.label(
                RichText::new("Identificador extra en la URL (opcional)")
                    .size(11.5)
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            styled_singleline_input(
                ui,
                pal,
                &mut state.mcp_extra_buf,
                inner_w,
                30.0,
                "Ej: trabajo → /mcp/trabajo/<uuid>",
            );

            ui.add_space(10.0);
            if small_accent_btn(ui, pal, "+ Añadir MCP", inner_w, 30.0) {
                match state.create_mcp_profile_from_form() {
                    Ok(_) => {
                        state.status_error = None;
                    }
                    Err(e) => {
                        state.mcp_create_status = Some(format!("Error: {e}"));
                        state.status_error = Some(e);
                    }
                }
            }
        });

    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Opciones de exposición")
                .font(semibold(15.0))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new("Selecciona para ver en el panel")
                    .size(11.0)
                    .color(pal.on_surface_muted),
            );
        });
    });
    ui.add_space(8.0);

    render_provider_list(state, ui, pal, "mcp_create_provider_list", true);
}

fn render_right_panel(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    let provider = state.selected_provider;
    let installed = state
        .installed_cache
        .get(&provider)
        .copied()
        .unwrap_or(false);
    let srv_running = state.is_server_running();
    let this_tunnel_running = state
        .running_tunnel
        .as_ref()
        .is_some_and(|t| t.provider == provider);
    let needs_tok = provider_needs_token_setup(state, provider);

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(provider.label())
                .font(semibold(16.0))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let badge = if this_tunnel_running {
                "Activo"
            } else if srv_running {
                "Solo local"
            } else {
                "Detenido"
            };
            paint_status_badge(ui, badge, this_tunnel_running || srv_running, pal);
        });
    });
    ui.add_space(10.0);

    render_provider_status_card(state, ctx, ui, pal, provider, installed);

    // Si el proveedor requiere token y aún no está configurado: mostrar solo token + instrucciones
    if needs_tok {
        render_provider_token_section(state, ui, pal, provider);
        if let Some(ref err) = state.status_error {
            ui.add_space(8.0);
            ui.label(RichText::new(err).size(11.5).color(pal.red_disconnect));
        }
        return;
    }

    if provider == TunnelProvider::CloudflareWorker {
        render_cf_worker_selector(state, ui, pal);
    }

    let active_profile: Option<McpProfile> = if srv_running {
        state.mcp_profiles.read().ok().and_then(|guard| {
            state
                .selected_mcp_id
                .as_deref()
                .and_then(|id| guard.iter().find(|p| p.id == id && p.active))
                .or_else(|| guard.iter().find(|p| p.active))
                .cloned()
        })
    } else {
        None
    };

    if let Some(profile) = active_profile {
        render_active_mcp_body(
            state,
            ctx,
            ui,
            pal,
            &profile,
            provider,
            installed,
            this_tunnel_running,
        );
    } else {
        render_create_mcp_body(state, ui, pal, installed);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_active_mcp_body(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    profile: &McpProfile,
    provider: crate::core::tunnel::TunnelProvider,
    installed: bool,
    this_tunnel_running: bool,
) {
    let w = ui.available_width();
    let (endpoint_url, panel_local_url, is_public) = state.mcp_urls(profile);

    ui.add_space(10.0);
    paint_divider(ui, pal);
    ui.add_space(10.0);

    // Tarjeta desplegable del perfil MCP activo
    let active_profiles: Vec<McpProfile> = state
        .mcp_profiles
        .read()
        .map(|g| g.iter().filter(|p| p.active).cloned().collect())
        .unwrap_or_default();
    let (card_r, card_resp) = ui.allocate_exact_size(Vec2::new(w, 48.0), Sense::click());
    if card_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let card_bg = if card_resp.hovered() || state.mcp_create_picker_open {
        pal.surface
    } else {
        pal.surface_elevated
    };
    let card_stroke = if state.mcp_create_picker_open || card_resp.hovered() {
        pal.accent_border
    } else {
        pal.outline
    };
    ui.painter().rect(
        card_r,
        CornerRadius::same(8),
        card_bg,
        Stroke::new(1.0, card_stroke),
        StrokeKind::Inside,
    );
    let icon_bg = Rect::from_center_size(
        Pos2::new(card_r.left() + 24.0, card_r.center().y),
        Vec2::splat(30.0),
    );
    ui.painter()
        .rect_filled(icon_bg, CornerRadius::same(8), pal.accent_soft);
    paint_glyph(
        ui.painter(),
        icon_bg.center(),
        Icon::Cable,
        16.0,
        pal.accent_on_soft,
    );
    let sub = format!(
        "{} · {} req",
        profile.security_preset_label(),
        profile.req_count
    );
    let max_t = (w - 84.0).max(80.0);
    let t_trunc = truncate_text_to_width(ui.painter(), &profile.name, semibold(13.0), max_t);
    let s_trunc =
        truncate_text_to_width(ui.painter(), &sub, FontId::proportional(10.5), max_t);
    paint_two_line_centered(
        ui.painter(),
        card_r.left() + 48.0,
        card_r.center().y,
        &t_trunc,
        semibold(13.0),
        pal.on_surface,
        &s_trunc,
        FontId::proportional(10.5),
        pal.on_surface_muted,
        3.0,
    );
    paint_glyph(
        ui.painter(),
        Pos2::new(card_r.right() - 16.0, card_r.center().y),
        if state.mcp_create_picker_open {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        },
        15.0,
        if card_resp.hovered() || state.mcp_create_picker_open {
            pal.accent_on_soft
        } else {
            pal.on_surface_muted
        },
    );
    let picker_just_toggled = card_resp.clicked();
    if picker_just_toggled {
        state.mcp_create_picker_open = !state.mcp_create_picker_open;
    }
    if state.mcp_create_picker_open {
        render_active_mcp_picker_popover(
            state,
            ui,
            pal,
            card_r,
            &active_profiles,
            &profile.id,
            picker_just_toggled,
        );
    }

    ui.add_space(8.0);

    // Carpeta activa con opciones para cambiar o quitar
    let has_folder = profile.project_dir.is_some();
    let folder_str = profile
        .project_dir
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "Sin carpeta asignada".to_string());
    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let iw = ui.available_width();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Carpeta activa")
                        .size(11.0)
                        .color(pal.on_surface_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if has_folder
                        && folder_icon_btn(ui, pal, Icon::Trash, "Quitar carpeta", true)
                    {
                        if let Ok(mut guard) = state.mcp_profiles.write() {
                            if let Some(p) = guard.iter_mut().find(|x| x.id == profile.id) {
                                p.project_dir = None;
                            }
                        }
                        state.save_mcp_now();
                    }
                    if has_folder {
                        ui.add_space(4.0);
                    }
                    let tip = if has_folder {
                        "Cambiar carpeta"
                    } else {
                        "Añadir carpeta"
                    };
                    if folder_icon_btn(ui, pal, Icon::FolderPen, tip, false) {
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
            });
            ui.add_space(3.0);
            let f_trunc = truncate_text_to_width(
                ui.painter(),
                &folder_str,
                FontId::monospace(11.5),
                (iw - 4.0).max(60.0),
            );
            ui.label(
                RichText::new(f_trunc)
                    .font(FontId::monospace(11.5))
                    .color(if has_folder {
                        pal.on_surface
                    } else {
                        pal.on_surface_muted
                    }),
            );
        });

    ui.add_space(8.0);

    // Link MCP
    let link_lbl = if is_public {
        format!("Link MCP '{}' (público)", profile.name)
    } else {
        format!("Link MCP '{}' (local)", profile.name)
    };
    let link_key = format!("mcp_create_link_{}", profile.id);
    match info_link_panel_tile_w(
        ui,
        pal,
        w,
        &link_lbl,
        &endpoint_url,
        state.is_copied(&link_key),
    ) {
        McpLinkTileAction::Copy => state.copy_text(ctx, &link_key, &endpoint_url),
        McpLinkTileAction::Open => {
            let _ = open::that(&endpoint_url);
        }
        McpLinkTileAction::Panel => {
            if !state.is_server_running() {
                state.start_server_and_tunnel(false);
            }
            let _ = open::that(&panel_local_url);
        }
        McpLinkTileAction::None => {}
    }

    ui.add_space(8.0);

    // Token MCP
    let tok_key = format!("mcp_create_tok_{}", profile.id);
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

    if let Some(ref err) = state.status_error {
        ui.add_space(6.0);
        ui.label(RichText::new(err).size(11.5).color(pal.red_disconnect));
    }

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if this_tunnel_running {
            if primary_cta_btn(ui, pal, Icon::Power, "Detener túnel y servidor", true) {
                state.stop_all();
            }
        } else {
            if primary_cta_btn(
                ui,
                pal,
                Icon::Radio,
                &format!("Exponer con {}", provider.label()),
                installed,
            ) {
                state.start_server_and_tunnel(true);
            }
            ui.add_space(6.0);
            if secondary_btn(ui, pal, Icon::Power, "Detener servidor local") {
                state.stop_all();
            }
        }
    });
}

fn render_create_mcp_body(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    installed: bool,
) {
    let w = ui.available_width();

    ui.add_space(10.0);
    ui.label(
        RichText::new("UUID del endpoint (parte del link)")
            .size(11.5)
            .color(pal.on_surface_muted),
    );
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let btn_w = 34.0;
        let inp_w = (w - btn_w - 6.0).max(120.0);
        styled_singleline_input(
            ui,
            pal,
            &mut state.mcp_uuid_buf,
            inp_w,
            30.0,
            "UUID v4",
        );
        ui.add_space(6.0);
        if icon_square_btn(ui, pal, Icon::RotateCw, "Generar nuevo UUID", btn_w, 30.0) {
            state.mcp_uuid_buf = generate_uuid_v4();
        }
    });

    ui.add_space(8.0);
    ui.label(
        RichText::new("Token MCP (separado del link)")
            .size(11.5)
            .color(pal.on_surface_muted),
    );
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let btn_w = 34.0;
        let inp_w = (w - btn_w - 6.0).max(120.0);
        styled_singleline_input(
            ui,
            pal,
            &mut state.mcp_token_buf,
            inp_w,
            30.0,
            "Token Bearer / OAuth",
        );
        ui.add_space(6.0);
        if icon_square_btn(ui, pal, Icon::RotateCw, "Generar nuevo token", btn_w, 30.0) {
            state.mcp_token_buf = generate_mcp_token();
        }
    });

    ui.add_space(8.0);
    ui.label(
        RichText::new("Carpeta inicial (opcional — puedes añadirla luego)")
            .size(11.5)
            .color(pal.on_surface_muted),
    );
    ui.add_space(4.0);
    let has_folder = !state.mcp_folder_buf.trim().is_empty();
    let folder_display = if has_folder {
        state.mcp_folder_buf.clone()
    } else {
        "Sin carpeta asignada todavía".to_string()
    };
    let (fr, _) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::hover());
    ui.painter().rect(
        fr,
        CornerRadius::same(6),
        pal.surface_elevated,
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );
    let f_trunc = truncate_text_to_width(
        ui.painter(),
        &folder_display,
        FontId::monospace(11.0),
        (w - 16.0).max(60.0),
    );
    ui.painter().text(
        Pos2::new(fr.left() + 8.0, fr.center().y),
        egui::Align2::LEFT_CENTER,
        f_trunc,
        FontId::monospace(11.0),
        if has_folder {
            pal.on_surface
        } else {
            pal.on_surface_muted
        },
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let half = ((w - 6.0) * 0.5).floor().max(80.0);
        if small_secondary_icon_btn(
            ui,
            pal,
            Icon::FolderPlus,
            if has_folder {
                "Cambiar carpeta"
            } else {
                "Elegir carpeta"
            },
            if has_folder { half } else { w },
            28.0,
        ) {
            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                state.mcp_folder_buf = dir.display().to_string();
            }
        }
        if has_folder {
            ui.add_space(6.0);
            if small_secondary_btn(ui, pal, "Quitar", (w - half - 6.0).max(60.0), 28.0) {
                state.mcp_folder_buf.clear();
            }
        }
    });

    if let Some(ref msg) = state.mcp_create_status {
        if msg.starts_with("Error:") {
            ui.add_space(6.0);
            ui.label(RichText::new(msg).size(11.5).color(pal.red_disconnect));
        }
    }
    if let Some(ref err) = state.status_error {
        ui.add_space(6.0);
        ui.label(RichText::new(err).size(11.5).color(pal.red_disconnect));
    }

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if primary_cta_btn(ui, pal, Icon::Play, "Iniciar MCP y túnel", installed) && installed {
            match state.create_mcp_profile_from_form() {
                Ok(_) => {
                    state.start_server_and_tunnel(true);
                }
                Err(e) => {
                    state.mcp_create_status = Some(format!("Error: {e}"));
                }
            }
        }
        ui.add_space(6.0);
        if secondary_btn(ui, pal, Icon::Network, "Solo servidor local (sin túnel)") {
            match state.create_mcp_profile_from_form() {
                Ok(_) => {
                    state.start_server_and_tunnel(false);
                }
                Err(e) => {
                    state.mcp_create_status = Some(format!("Error: {e}"));
                }
            }
        }
    });
}

fn folder_icon_btn(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    icon: Icon,
    tip: &str,
    danger: bool,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let bg = if danger { pal.red_soft } else { pal.surface };
        ui.painter().rect_filled(r, CornerRadius::same(6), bg);
    }
    let fg = if resp.hovered() && danger {
        pal.red_disconnect
    } else if resp.hovered() {
        pal.accent
    } else {
        pal.on_surface_muted
    };
    paint_glyph(ui.painter(), r.center(), icon, 14.5, fg);
    resp.on_hover_text(tip).clicked()
}

fn icon_square_btn(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    icon: Icon,
    tip: &str,
    w: f32,
    h: f32,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect(
        r,
        CornerRadius::same(8),
        if resp.hovered() {
            pal.surface
        } else {
            pal.surface_elevated
        },
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );
    paint_glyph(
        ui.painter(),
        r.center(),
        icon,
        15.0,
        if resp.hovered() {
            pal.on_surface
        } else {
            pal.on_surface_muted
        },
    );
    resp.on_hover_text(tip).clicked()
}

fn render_active_mcp_picker_popover(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    anchor_r: Rect,
    active_profiles: &[McpProfile],
    current_id: &str,
    just_toggled: bool,
) {
    let menu_w = anchor_r.width().max(220.0);
    let row_h = 44.0;
    let max_list_h = 240.0_f32;
    let win_r = ui.ctx().content_rect();
    let pos_x = anchor_r
        .left()
        .clamp(win_r.left() + 8.0, (win_r.right() - menu_w - 8.0).max(8.0));
    let pos_y = (anchor_r.bottom() + 4.0).min((win_r.bottom() - 120.0).max(40.0));

    let mut chosen_id: Option<String> = None;
    let mut area_rect = Rect::NOTHING;

    egui::Area::new(egui::Id::unique("mcp_create_active_picker"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(pos_x, pos_y))
        .show(ui.ctx(), |ui| {
            let frame_resp = egui::Frame::new()
                .fill(pal.surface_card)
                .stroke(Stroke::new(1.0, pal.outline_variant))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(8))
                .shadow(egui::Shadow {
                    offset: [0, 6],
                    blur: 18,
                    spread: 0,
                    color: Color32::from_black_alpha(if pal.is_dark { 140 } else { 55 }),
                })
                .show(ui, |ui| {
                    ui.set_width((menu_w - 18.0).max(180.0));
                    ui.label(
                        RichText::new(format!("Perfiles MCP activos ({})", active_profiles.len()))
                            .font(semibold(11.5))
                            .color(pal.on_surface_muted),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("mcp_create_picker_scroll")
                        .max_height(max_list_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let item_w = ui.available_width();
                            for p in active_profiles {
                                let selected = p.id == current_id;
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
                                paint_glyph(
                                    ui.painter(),
                                    Pos2::new(r.left() + 18.0, r.center().y),
                                    Icon::Cable,
                                    16.0,
                                    if selected {
                                        pal.accent_on_soft
                                    } else {
                                        pal.on_surface_muted
                                    },
                                );
                                let sub = format!(
                                    "{} · {} req",
                                    p.security_preset_label(),
                                    p.req_count
                                );
                                let max_tw = (item_w - 64.0).max(60.0);
                                let t_tr = truncate_text_to_width(
                                    ui.painter(),
                                    &p.name,
                                    semibold(12.5),
                                    max_tw,
                                );
                                let s_tr = truncate_text_to_width(
                                    ui.painter(),
                                    &sub,
                                    FontId::proportional(10.5),
                                    max_tw,
                                );
                                paint_two_line_centered(
                                    ui.painter(),
                                    r.left() + 36.0,
                                    r.center().y,
                                    &t_tr,
                                    semibold(12.5),
                                    pal.on_surface,
                                    &s_tr,
                                    FontId::proportional(10.5),
                                    pal.on_surface_muted,
                                    3.0,
                                );
                                if selected {
                                    ui.painter().circle_filled(
                                        Pos2::new(r.right() - 12.0, r.center().y),
                                        3.5,
                                        pal.accent,
                                    );
                                }
                                if resp.clicked() {
                                    chosen_id = Some(p.id.clone());
                                }
                            }
                        });
                });
            area_rect = frame_resp.response.rect;
        });

    if let Some(id) = chosen_id {
        state.selected_mcp_id = Some(id);
        state.mcp_create_picker_open = false;
        return;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.mcp_create_picker_open = false;
        return;
    }
    if !just_toggled
        && ui.input(|i| i.pointer.any_click())
        && ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| !area_rect.contains(p) && !anchor_r.contains(p))
    {
        state.mcp_create_picker_open = false;
    }
}
