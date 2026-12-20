use crate::core::tunnel::TunnelProvider;
use crate::ui::icons::{
    paint_glyph, paint_provider_logo, paint_two_line_centered, semibold, Icon,
};
use crate::ui::state::{AppState, AppTab};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{
    info_link_tile_w, paint_divider, paint_status_badge, primary_cta_btn, secondary_btn,
    small_accent_btn, small_secondary_btn, small_secondary_icon_btn, styled_singleline_input,
    toggle_switch, truncate_text_to_width, LinkTileAction,
};
use egui::{
    Align, CornerRadius, FontId, Layout, Margin, Pos2, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use std::path::PathBuf;

pub fn render_tunnel_tab(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    let avail_w = ui.available_width();
    let col_gap = 12.0;
    let left_w = ((avail_w - col_gap) * (1.16 / 2.20)).floor();
    let right_w = avail_w - col_gap - left_w;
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
    let shares_n = state.active_shares_count();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Agregar carpeta y puerto")
                .font(semibold(15.0))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let lbl = if shares_n == 0 {
                "0 activas".to_string()
            } else {
                format!("{shares_n} activa(s)")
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

            let folder_txt = if state.config.last_folder.is_empty() {
                "Arrastra una carpeta aquí o pulsa Elegir...".to_string()
            } else {
                truncate_text_to_width(
                    ui.painter(),
                    &state.config.last_folder,
                    FontId::monospace(11.5),
                    inner_w,
                )
            };
            ui.label(
                RichText::new(folder_txt)
                    .monospace()
                    .size(11.5)
                    .color(if state.config.last_folder.is_empty() {
                        pal.on_surface_muted
                    } else {
                        pal.on_surface
                    }),
            );

            ui.add_space(8.0);
            let port_w = 68.0;
            let gap = 8.0;
            let half_w = ((inner_w - port_w - gap * 2.0) * 0.5).floor().max(70.0);
            let right_inp_w = (inner_w - port_w - half_w - gap * 2.0).max(70.0);
            ui.horizontal(|ui| {
                styled_singleline_input(ui, pal, &mut state.port_buf, port_w, 30.0, "8000");
                ui.add_space(gap);
                styled_singleline_input(
                    ui,
                    pal,
                    &mut state.session_buf,
                    half_w,
                    30.0,
                    "Sesión (auto)",
                );
                ui.add_space(gap);
                styled_singleline_input(
                    ui,
                    pal,
                    &mut state.token_buf,
                    right_inp_w,
                    30.0,
                    "Token (auto)",
                );
            });

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Permitir descargar por defecto")
                        .size(12.0)
                        .color(pal.on_surface_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(
                        ui,
                        pal,
                        state.config.allow_downloads,
                        "Permitir descargas",
                    ) {
                        state.config.allow_downloads = !state.config.allow_downloads;
                        state.config.save();
                    }
                });
            });

            ui.add_space(10.0);
            let btn_gap = 8.0;
            let btn_w = ((inner_w - btn_gap) * 0.5).floor().max(80.0);
            let btn_w_right = (inner_w - btn_gap - btn_w).max(80.0);
            ui.horizontal(|ui| {
                if small_secondary_icon_btn(ui, pal, Icon::FolderOpen, "Elegir", btn_w, 30.0) {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        state.config.last_folder = dir.display().to_string();
                        state.config.save();
                    }
                }
                ui.add_space(btn_gap);
                if small_accent_btn(ui, pal, "+ Añadir", btn_w_right, 30.0) {
                    let folder = PathBuf::from(state.config.last_folder.trim());
                    let s_in = state.session_buf.clone();
                    let t_in = state.token_buf.clone();
                    let dl = state.config.allow_downloads;
                    match state.add_share(folder, &s_in, &t_in, dl) {
                        Ok(_) => {
                            state.session_buf.clear();
                            state.token_buf.clear();
                            state.status_error = None;
                        }
                        Err(e) => state.status_error = Some(e),
                    }
                }
            });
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

    render_provider_list(state, ui, pal, "tunnel_provider_list");
}

pub(crate) fn render_provider_list(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    scroll_id: &str,
) {
    egui::ScrollArea::vertical()
        .id_salt(scroll_id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let card_w = ui.available_width();
            for provider in TunnelProvider::ALL {
                let selected = state.selected_provider == provider;
                let installed = state
                    .installed_cache
                    .get(&provider)
                    .copied()
                    .unwrap_or(false);
                let active_this = state
                    .running_tunnel
                    .as_ref()
                    .is_some_and(|t| t.provider == provider);

                let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, 50.0), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let bg = if selected {
                    pal.accent_card_bg
                } else if resp.hovered() {
                    pal.surface_elevated
                } else {
                    pal.surface_card
                };
                let stroke = if selected {
                    Stroke::new(1.0, pal.accent_border)
                } else {
                    Stroke::new(1.0, pal.outline)
                };
                ui.painter()
                    .rect(rect, CornerRadius::same(8), bg, stroke, StrokeKind::Inside);

                let icon_col = if active_this {
                    pal.led_green
                } else if selected {
                    pal.accent
                } else {
                    pal.on_surface_muted
                };
                paint_provider_logo(
                    ui,
                    Pos2::new(rect.left() + 22.0, rect.center().y),
                    19.0,
                    provider,
                    icon_col,
                );

                paint_two_line_centered(
                    ui.painter(),
                    rect.left() + 44.0,
                    rect.center().y,
                    provider.label(),
                    semibold(13.0),
                    pal.on_surface,
                    provider.subtitle(),
                    FontId::proportional(11.0),
                    pal.on_surface_muted,
                    4.0,
                );

                let status_dot_col = if active_this {
                    pal.led_green
                } else if installed {
                    pal.accent
                } else {
                    pal.outline_variant
                };
                ui.painter().circle_filled(
                    Pos2::new(rect.right() - 28.0, rect.center().y),
                    3.5,
                    status_dot_col,
                );
                paint_glyph(
                    ui.painter(),
                    Pos2::new(rect.right() - 14.0, rect.center().y),
                    Icon::ChevronRight,
                    16.0,
                    if selected {
                        pal.accent
                    } else {
                        pal.on_surface_muted
                    },
                );

                if resp.clicked() {
                    state.selected_provider = provider;
                }
            }
        });
}

pub(crate) fn render_provider_status_card(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    provider: TunnelProvider,
    installed: bool,
) {
    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (box_r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                ui.painter().rect(
                    box_r,
                    CornerRadius::same(8),
                    pal.accent_soft,
                    Stroke::new(1.0, pal.accent_border),
                    StrokeKind::Inside,
                );
                paint_provider_logo(
                    ui,
                    box_r.center(),
                    19.0,
                    provider,
                    pal.accent_on_soft,
                );
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    let st_title = if installed {
                        format!("'{}' detectado en el sistema", provider.binary_name())
                    } else {
                        format!("'{}' no instalado", provider.binary_name())
                    };
                    ui.label(
                        RichText::new(st_title)
                            .font(semibold(13.0))
                            .color(pal.on_surface),
                    );
                    ui.label(
                        RichText::new(provider.subtitle())
                            .size(11.0)
                            .color(pal.on_surface_muted),
                    );
                });
            });

            if !installed && provider.winget_id().is_some() {
                ui.add_space(10.0);
                let busy = state.installing_provider == Some(provider);
                let lbl = if busy {
                    "Instalando via winget..."
                } else {
                    "Instalar con winget"
                };
                if secondary_btn(ui, pal, Icon::Download, lbl) && !busy {
                    state.trigger_winget_install(provider, ctx.clone());
                }
            }
        });
}

pub(crate) fn provider_needs_token_setup(state: &AppState, provider: TunnelProvider) -> bool {
    match provider {
        TunnelProvider::CloudflareNamed => state.cf_named_buf.trim().is_empty(),
        TunnelProvider::Ngrok => state.config.ngrok_authtoken.trim().is_empty(),
        _ => false,
    }
}

pub(crate) fn render_provider_token_section(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    provider: TunnelProvider,
) {
    let port = state
        .running_server
        .as_ref()
        .map(|s| s.port)
        .unwrap_or(state.config.port);

    match provider {
        TunnelProvider::CloudflareNamed => {
            ui.add_space(10.0);
            ui.label(
                RichText::new("Token o nombre del túnel (Cloudflare Zero Trust)")
                    .size(11.5)
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            let w = ui.available_width();
            let resp = styled_singleline_input(
                ui,
                pal,
                &mut state.cf_named_buf,
                w,
                32.0,
                "Pega el token o nombre del túnel",
            );
            if resp.changed() {
                state.config.cf_named_token = state.cf_named_buf.trim().to_string();
                state.config.save();
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new("Dominio público (Public Hostname en Zero Trust)")
                    .size(11.5)
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            let dom_resp = styled_singleline_input(
                ui,
                pal,
                &mut state.cf_named_domain_buf,
                w,
                30.0,
                "Public Hostname configurado en Zero Trust",
            );
            if dom_resp.changed() {
                state.config.cf_named_domain = state.cf_named_domain_buf.trim().to_string();
                state.config.save();
            }
            ui.add_space(10.0);
            render_token_instructions_card(
                ui,
                pal,
                "Cómo obtener el token de Cloudflare Named Tunnel",
                &[
                    "1. Entra a one.dash.cloudflare.com → Networks → Tunnels → Create a tunnel.",
                    "2. Selecciona Cloudflared, asigna un nombre y copia el token del comando (empieza por eyJ...).",
                    &format!(
                        "3. En Public Hostname vincula tu dominio al servicio HTTP http://127.0.0.1:{port}."
                    ),
                    "4. Pega el token arriba; se guarda cifrado automáticamente para iniciar el túnel.",
                ],
            );
        }
        TunnelProvider::Ngrok => {
            ui.add_space(10.0);
            ui.label(
                RichText::new("Authtoken de ngrok")
                    .size(11.5)
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            let w = ui.available_width();
            let resp = styled_singleline_input(
                ui,
                pal,
                &mut state.config.ngrok_authtoken,
                w,
                32.0,
                "Pega tu Authtoken de ngrok",
            );
            if resp.changed() {
                state.config.save();
            }
            ui.add_space(10.0);
            render_token_instructions_card(
                ui,
                pal,
                "Cómo obtener tu Authtoken de ngrok",
                &[
                    "1. Inicia sesión o crea una cuenta gratuita en dashboard.ngrok.com.",
                    "2. Abre la sección 'Your Authtoken' en el menú lateral y copia el token.",
                    "3. Pégalo en el campo de arriba (se guarda cifrado automáticamente).",
                    "4. Con el token configurado ya podrás iniciar y exponer el túnel con ngrok.",
                ],
            );
        }
        _ => {}
    }
}

fn render_token_instructions_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    title: &str,
    steps: &[&str],
) {
    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .font(semibold(11.5))
                    .color(pal.on_surface),
            );
            ui.add_space(6.0);
            for step in steps {
                ui.label(
                    RichText::new(*step)
                        .size(11.0)
                        .color(pal.on_surface_muted),
                );
                ui.add_space(3.0);
            }
        });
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

    let needs_tok = provider_needs_token_setup(state, provider);
    if needs_tok {
        render_provider_token_section(state, ui, pal, provider);
    }

    if let Some(ref err) = state.status_error {
        ui.add_space(8.0);
        ui.label(RichText::new(err).size(12.0).color(pal.red_disconnect));
    }

    // Mostrar enlaces del shared seleccionado (o primero) cuando el servidor está activo
    if srv_running {
        let active_share = {
            let guard = state.shares.read().unwrap_or_else(|e| e.into_inner());
            let sel = state
                .selected_share_id
                .as_deref()
                .and_then(|id| guard.iter().find(|s| s.id == id))
                .or_else(|| guard.first());
            sel.cloned()
        };

        if let Some(sh) = active_share {
            ui.add_space(12.0);
            paint_divider(ui, pal);
            ui.add_space(10.0);

            let (arch_url, web_url, is_public) = state.share_urls(&sh, None, None);
            let w = ui.available_width();
            let web_label = if is_public {
                format!("Vista web '{}' (público)", sh.session_name)
            } else {
                format!("Vista web '{}' (local)", sh.session_name)
            };
            match info_link_tile_w(ui, pal, w, &web_label, &web_url, state.is_copied("web_url")) {
                LinkTileAction::Copy => state.copy_text(ctx, "web_url", &web_url),
                LinkTileAction::Open => {
                    let _ = open::that(&web_url);
                }
                LinkTileAction::None => {}
            }
            ui.add_space(8.0);
            let arch_label = if is_public {
                format!("Link arquitectura '{}' (público)", sh.session_name)
            } else {
                format!("Link arquitectura '{}' (local)", sh.session_name)
            };
            match info_link_tile_w(ui, pal, w, &arch_label, &arch_url, state.is_copied("ai_url")) {
                LinkTileAction::Copy => state.copy_text(ctx, "ai_url", &arch_url),
                LinkTileAction::Open => {
                    let _ = open::that(&arch_url);
                }
                LinkTileAction::None => {}
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let half = (w - 6.0) * 0.5;
                if small_secondary_btn(ui, pal, "Abrir web", half, 32.0) {
                    let _ = open::that(&web_url);
                }
                ui.add_space(6.0);
                if small_secondary_btn(ui, pal, "Ver compartidos", half, 32.0) {
                    state.active_tab = AppTab::Shares;
                    state.refresh_selected_tree();
                }
            });
        }
    }

    let can_start = installed
        && !needs_tok
        && (state.active_shares_count() > 0 || !state.config.last_folder.is_empty());

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if this_tunnel_running {
            if primary_cta_btn(
                ui,
                pal,
                Icon::Power,
                "Detener túnel y servidor",
                true,
            ) {
                state.stop_all();
            }
        } else if srv_running {
            if primary_cta_btn(
                ui,
                pal,
                Icon::Radio,
                &format!("Exponer con {}", provider.label()),
                installed && !needs_tok,
            ) {
                state.start_server_and_tunnel(true);
            }
            ui.add_space(6.0);
            if secondary_btn(ui, pal, Icon::Power, "Detener servidor local") {
                state.stop_all();
            }
        } else {
            if primary_cta_btn(
                ui,
                pal,
                Icon::Play,
                "Iniciar servidor y túnel",
                can_start,
            ) {
                state.start_server_and_tunnel(true);
            }
            ui.add_space(6.0);
            if secondary_btn(ui, pal, Icon::Network, "Solo servidor local (sin túnel)") {
                state.start_server_and_tunnel(false);
            }
        }
    });
}
