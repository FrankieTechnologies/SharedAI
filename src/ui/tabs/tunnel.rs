use crate::core::shares::SharedFolder;
use crate::core::tunnel::TunnelProvider;
use crate::ui::icons::{
    paint_glyph, paint_provider_logo, paint_two_line_centered, semibold, Icon,
};
use crate::ui::state::{AppState, AppTab};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{
    info_link_tile_w, paint_divider, paint_status_badge, primary_cta_btn, secondary_btn,
    small_accent_btn, small_accent_icon_btn, small_secondary_btn, small_secondary_icon_btn,
    styled_singleline_input, toggle_switch, truncate_text_to_width, LinkTileAction,
};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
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
                    let mut dlg = rfd::FileDialog::new();
                    let cur = PathBuf::from(state.config.last_folder.trim());
                    if cur.exists() {
                        let start_dir = cur
                            .parent()
                            .filter(|p| p.exists() && p.is_dir())
                            .unwrap_or(&cur);
                        dlg = dlg.set_directory(start_dir);
                    }
                    if let Some(dir) = dlg.pick_folder() {
                        state.config.last_folder = dir.display().to_string();
                        state.config.save();
                        state.status_error = None;
                    }
                }
                ui.add_space(btn_gap);
                if small_accent_icon_btn(ui, pal, Icon::Plus, "Añadir", btn_w_right, 30.0) {
                    let folder = PathBuf::from(state.config.last_folder.trim());
                    if folder.exists() && folder.is_dir() {
                        if !state.draft_share_dirs.contains(&folder) {
                            state.draft_share_dirs.push(folder);
                        }
                        if state.is_server_running() {
                            state.tunnel_new_share_mode = true;
                            state.tunnel_share_picker_open = false;
                        }
                        state.status_error = None;
                    } else {
                        state.status_error =
                            Some("Primero elige una carpeta válida con 'Elegir'.".to_string());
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

    render_provider_list(state, ui, pal, "tunnel_provider_list", false);
}

pub(crate) fn render_provider_list(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    scroll_id: &str,
    for_mcp: bool,
) {
    let visible: Vec<TunnelProvider> = state
        .config
        .ordered_providers()
        .into_iter()
        .filter(|p| {
            if for_mcp {
                state.config.is_provider_enabled_for_mcp(p.id())
            } else {
                state.config.is_provider_enabled_for_shared(p.id())
            }
        })
        .collect();

    if !visible.is_empty() && !visible.contains(&state.selected_provider) {
        state.selected_provider = visible[0];
    }

    egui::ScrollArea::vertical()
        .id_salt(scroll_id)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let card_w = ui.available_width();
            if visible.is_empty() {
                egui::Frame::new()
                    .fill(pal.surface_card)
                    .stroke(Stroke::new(1.0, pal.outline))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width((card_w - 26.0).max(120.0));
                        ui.label(
                            RichText::new(
                                "No hay opciones de exposición visibles.\nActívalas en Opciones → Tokens y Filtros.",
                            )
                            .size(11.5)
                            .color(pal.on_surface_muted),
                        );
                    });
                return;
            }
            for provider in visible {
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
        TunnelProvider::CloudflareWorker => {
            state.config.cf_worker_url.trim().is_empty() || state.config.cf_workers.is_empty()
        }
        TunnelProvider::TailscaleMultiNode => state.config.ts_docker_authkey.trim().is_empty(),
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
                Some(("one.dash.cloudflare.com", "https://one.dash.cloudflare.com")),
            );
        }
        TunnelProvider::CloudflareWorker => {
            render_cf_worker_selector(state, ui, pal);
            ui.add_space(10.0);
            ui.label(
                RichText::new("Agrega tu primer Cloudflare Worker (*.workers.dev)")
                    .size(11.5)
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            let w = ui.available_width();
            styled_singleline_input(
                ui,
                pal,
                &mut state.new_cf_worker_name_buf,
                w,
                30.0,
                "Nombre (opcional, ej: Principal)",
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let btn_w = 112.0;
                let url_w = (w - btn_w - 6.0).max(120.0);
                styled_singleline_input(
                    ui,
                    pal,
                    &mut state.new_cf_worker_url_buf,
                    url_w,
                    32.0,
                    "https://mi-worker.subdominio.workers.dev",
                );
                ui.add_space(6.0);
                if small_accent_btn(ui, pal, "Guardar", btn_w, 32.0) {
                    let name = state.new_cf_worker_name_buf.clone();
                    let url = state.new_cf_worker_url_buf.clone();
                    if let Some(norm_url) = state.config.add_or_update_cf_worker(&name, &url) {
                        state.config.cf_worker_url = norm_url;
                        state.config.save();
                        state.new_cf_worker_name_buf.clear();
                        state.new_cf_worker_url_buf.clear();
                    }
                }
            });
            ui.add_space(8.0);
            render_cf_worker_copy_js_btn(state, ui, pal);
            ui.add_space(10.0);
            render_token_instructions_card(
                ui,
                pal,
                "Cómo exponer con Cloudflare Worker + Tailscale Funnel",
                &[
                    "1. Entra a dash.cloudflare.com → Build → Compute → Workers & Pages.",
                    "2. Pulsa '+ Create application' → 'Start with Hello World!', ponle un nombre y pulsa Deploy.",
                    "3. Pulsa 'Edit code', reemplaza el código por el script copiado arriba (revisa :8443 o :443) y pulsa Deploy.",
                    "4. Copia tu URL *.workers.dev y pégala arriba (puedes guardar varios Workers en Configuración → Cloudflare Workers).",
                ],
                Some(("dash.cloudflare.com", "https://dash.cloudflare.com")),
            );
        }
        TunnelProvider::TailscaleMultiNode => {
            ui.add_space(10.0);
            ui.label(
                RichText::new("Auth Key de Tailscale (tskey-auth-...)")
                    .size(11.5)
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            let w = ui.available_width();
            let resp = styled_singleline_input(
                ui,
                pal,
                &mut state.config.ts_docker_authkey,
                w,
                32.0,
                "Pega tu Tailscale Auth Key (reusable/ephemeral)",
            );
            if resp.changed() {
                state.config.save();
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new("Hostname del nodo Docker (genera <hostname>.<tailnet>.ts.net)")
                    .size(11.5)
                    .color(pal.on_surface_muted),
            );
            ui.add_space(4.0);
            let h_resp = styled_singleline_input(
                ui,
                pal,
                &mut state.config.ts_docker_hostname,
                w,
                30.0,
                "Ej: mcp-equipo-a",
            );
            if h_resp.changed() {
                state.config.save();
            }
            ui.add_space(10.0);
            render_token_instructions_card(
                ui,
                pal,
                "Cómo usar Tailscale Multi-Nodo con Docker",
                &[
                    "1. En login.tailscale.com/admin/settings/keys genera una Auth Key (marca Reusable o Ephemeral).",
                    "2. Pega la Auth Key arriba y elige un Hostname único (p. ej. mcp-equipo-a).",
                    "3. Asegúrate de tener Docker Desktop abierto; el contenedor levanta su propio dominio .ts.net.",
                    "4. Cada contenedor tiene su propio hostname .ts.net sin chocar con FxckMcp ni otros nodos.",
                ],
                Some((
                    "login.tailscale.com/admin/settings/keys",
                    "https://login.tailscale.com/admin/settings/keys",
                )),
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
                Some(("dashboard.ngrok.com", "https://dashboard.ngrok.com")),
            );
        }
        _ => {}
    }
}

pub(crate) fn render_cf_worker_selector(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    if state.config.cf_workers.len() <= 1 {
        return;
    }
    ui.add_space(10.0);
    ui.label(
        RichText::new("Worker activo (Cloudflare Workers)")
            .size(11.5)
            .color(pal.on_surface_muted),
    );
    ui.add_space(4.0);

    let active_url = state.config.cf_worker_url.trim().to_string();
    let active_entry = state
        .config
        .cf_workers
        .iter()
        .find(|w| w.url.trim().eq_ignore_ascii_case(&active_url));
    let title_str = active_entry
        .map(|w| w.name.as_str())
        .unwrap_or("Worker personalizado");
    let sub_str = if !active_url.is_empty() {
        active_url.as_str()
    } else {
        "Selecciona un Worker guardado"
    };

    let w = ui.available_width();
    let (card_r, card_resp) = ui.allocate_exact_size(Vec2::new(w, 44.0), Sense::click());
    if card_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let card_bg = if card_resp.hovered() || state.cf_worker_picker_open {
        pal.surface
    } else {
        pal.surface_elevated
    };
    let card_stroke = if state.cf_worker_picker_open || card_resp.hovered() {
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
    let max_t = (w - 42.0).max(80.0);
    let t_trunc = truncate_text_to_width(ui.painter(), title_str, semibold(12.5), max_t);
    let s_trunc = truncate_text_to_width(ui.painter(), sub_str, FontId::monospace(10.5), max_t);
    paint_two_line_centered(
        ui.painter(),
        card_r.left() + 12.0,
        card_r.center().y,
        &t_trunc,
        semibold(12.5),
        pal.on_surface,
        &s_trunc,
        FontId::monospace(10.5),
        pal.on_surface_muted,
        3.0,
    );
    paint_glyph(
        ui.painter(),
        Pos2::new(card_r.right() - 16.0, card_r.center().y),
        if state.cf_worker_picker_open {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        },
        15.0,
        if card_resp.hovered() || state.cf_worker_picker_open {
            pal.accent_on_soft
        } else {
            pal.on_surface_muted
        },
    );
    if card_resp.clicked() {
        state.cf_worker_picker_open = !state.cf_worker_picker_open;
    }

    if state.cf_worker_picker_open {
        ui.add_space(4.0);
        let workers = state.config.cf_workers.clone();
        let mut chosen_url: Option<String> = None;
        egui::Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                ui.set_width((w - 14.0).max(120.0));
                for entry in &workers {
                    let is_sel = entry.url.trim().eq_ignore_ascii_case(&active_url);
                    let row_w = ui.available_width();
                    let (row_r, row_resp) =
                        ui.allocate_exact_size(Vec2::new(row_w, 38.0), Sense::click());
                    if row_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let bg = if is_sel {
                        pal.accent_soft
                    } else if row_resp.hovered() {
                        pal.surface_elevated
                    } else {
                        Color32::TRANSPARENT
                    };
                    if bg != Color32::TRANSPARENT {
                        ui.painter().rect_filled(row_r, CornerRadius::same(6), bg);
                    }
                    let row_max = (row_w - 36.0).max(80.0);
                    let rt =
                        truncate_text_to_width(ui.painter(), &entry.name, semibold(12.0), row_max);
                    let rs = truncate_text_to_width(
                        ui.painter(),
                        &entry.url,
                        FontId::monospace(10.0),
                        row_max,
                    );
                    paint_two_line_centered(
                        ui.painter(),
                        row_r.left() + 10.0,
                        row_r.center().y,
                        &rt,
                        semibold(12.0),
                        if is_sel {
                            pal.accent_on_soft
                        } else {
                            pal.on_surface
                        },
                        &rs,
                        FontId::monospace(10.0),
                        pal.on_surface_muted,
                        2.0,
                    );
                    if is_sel {
                        paint_glyph(
                            ui.painter(),
                            Pos2::new(row_r.right() - 14.0, row_r.center().y),
                            Icon::Check,
                            14.0,
                            pal.accent_on_soft,
                        );
                    }
                    if row_resp.clicked() {
                        chosen_url = Some(entry.url.clone());
                    }
                }
            });
        if let Some(url) = chosen_url {
            state.config.cf_worker_url = url.clone();
            state.config.save();
            state.cf_worker_picker_open = false;
            if state
                .running_tunnel
                .as_ref()
                .is_some_and(|t| t.provider == TunnelProvider::CloudflareWorker)
            {
                state.public_url = Some(url.clone());
                state.mcp_runtime.set_public_url(Some(url));
            }
        }
    }
}

pub(crate) fn render_cf_worker_copy_js_btn(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    if secondary_btn(
        ui,
        pal,
        if state.is_copied("cf_worker_js") {
            Icon::Check
        } else {
            Icon::Copy
        },
        if state.is_copied("cf_worker_js") {
            "Script Worker copiado"
        } else {
            "Copiar script Worker (JS) para Cloudflare"
        },
    ) {
        let ts_host = crate::core::tunnel::detect_tailscale_dns_name()
            .unwrap_or_else(|| "tu-pc.tailnet.ts.net".to_string());
        let app_name = crate::config::APP_NAME;
        let worker_script = format!(
            r#"const OFFLINE_HTML = `<!doctype html><html lang="es"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Servidor sin conexión — {app_name}</title><style>*,*::before,*::after{{box-sizing:border-box}}body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#121212;color:#f3f0ef;font-family:system-ui,-apple-system,sans-serif;padding:20px}}.card{{width:100%;max-width:440px;background:#1e1e1e;border:1px solid #313030;border-radius:14px;padding:28px 26px 22px;text-align:center;box-shadow:0 18px 42px rgba(0,0,0,.45)}}.ic{{width:54px;height:54px;margin:0 auto 14px;border-radius:14px;display:flex;align-items:center;justify-content:center;background:rgba(239,68,68,.14);border:1px solid rgba(239,68,68,.35);color:#f87171}}.ic svg{{width:26px;height:26px}}.badge{{display:inline-block;font-size:11px;font-weight:700;letter-spacing:.06em;padding:3px 10px;border-radius:999px;background:rgba(239,68,68,.14);border:1px solid rgba(239,68,68,.35);color:#f87171;margin-bottom:12px}}h1{{margin:0 0 10px;font-size:20px;line-height:1.25}}p{{margin:0 0 20px;font-size:13.5px;line-height:1.55;color:#adabaa}}.btn{{display:inline-flex;align-items:center;justify-content:center;width:100%;background:#3b82f6;color:#fff;border:none;border-radius:9px;padding:10px 16px;font-size:13.5px;font-weight:600;cursor:pointer}}.btn:hover{{background:#2563eb}}.foot{{margin-top:20px;padding-top:14px;border-top:1px solid #2b2a2a;display:flex;align-items:center;justify-content:space-between;font-size:11.5px;color:#787574}}.code{{font-family:ui-monospace,Consolas,monospace;background:#161616;border:1px solid #2b2a2a;padding:2px 7px;border-radius:6px;color:#adabaa}}</style></head><body><div class="card"><div class="ic"><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h.01"/><path d="M8.5 16.429a5 5 0 0 1 7 0"/><path d="M5 12.859a10 10 0 0 1 5.17-2.69"/><path d="M19 12.859a10 10 0 0 0-2.007-1.523"/><path d="M2 8.82a15 15 0 0 1 4.177-2.643"/><path d="M22 8.82a15 15 0 0 0-11.288-3.764"/><path d="m2 2 20 20"/></svg></div><div class="badge">SIN CONEXIÓN</div><h1>Servidor sin conexión</h1><p>El equipo que comparte esta carpeta está apagado o con el túnel detenido en este momento. Vuelve a intentarlo más tarde.</p><button class="btn" onclick="location.reload()">Reintentar</button><div class="foot"><span>{app_name}</span><span class="code">HTTP 503</span></div></div></body></html>`;

function offlineResponse(request) {{
  const accept = request.headers.get("accept") || "";
  if (request.method === "GET" && accept.includes("text/html")) {{
    return new Response(OFFLINE_HTML, {{
      status: 503,
      headers: {{ "content-type": "text/html; charset=utf-8", "cache-control": "no-store" }}
    }});
  }}
  return new Response(JSON.stringify({{ error: "offline", message: "Servidor sin conexión" }}), {{
    status: 503,
    headers: {{ "content-type": "application/json; charset=utf-8", "cache-control": "no-store" }}
  }});
}}

export default {{
  async fetch(request) {{
    const upstream = "https://{ts_host}:8443";
    const inUrl = new URL(request.url);
    const target = upstream + inUrl.pathname + inUrl.search;
    const headers = new Headers(request.headers);
    headers.set("X-Public-Origin", inUrl.origin);
    try {{
      const res = await fetch(new Request(target, {{
        method: request.method,
        headers,
        body: request.method === "GET" || request.method === "HEAD" ? undefined : request.body,
        redirect: "manual"
      }}));
      if (!res.headers.has("x-sharedxai-page") && (res.status === 502 || res.status === 503 || (res.status >= 520 && res.status <= 530))) {{
        return offlineResponse(request);
      }}
      return res;
    }} catch {{
      return offlineResponse(request);
    }}
  }}
}};"#
        );
        state.copy_text(&ui.ctx().clone(), "cf_worker_js", &worker_script);
    }
}

pub(crate) fn render_token_instructions_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    title: &str,
    steps: &[&str],
    link: Option<(&str, &str)>,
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
                let split_match = link.and_then(|(needle, url)| {
                    step.split_once(needle).map(|(b, a)| (b, needle, url, a))
                });
                if let Some((before, needle, url, after)) = split_match {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(3.5, 2.0);
                        for word in before.split_whitespace() {
                            ui.label(
                                RichText::new(word)
                                    .size(11.0)
                                    .color(pal.on_surface_muted),
                            );
                        }
                        let link_resp = ui
                            .add(
                                egui::Label::new(
                                    RichText::new(needle)
                                        .size(11.0)
                                        .color(pal.accent)
                                        .underline(),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(url);
                        if link_resp.clicked() {
                            let _ = open::that(url);
                        }
                        for word in after.split_whitespace() {
                            ui.label(
                                RichText::new(word)
                                    .size(11.0)
                                    .color(pal.on_surface_muted),
                            );
                        }
                    });
                } else {
                    ui.label(
                        RichText::new(*step)
                            .size(11.0)
                            .color(pal.on_surface_muted),
                    );
                }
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
    } else if provider == TunnelProvider::CloudflareWorker {
        render_cf_worker_selector(state, ui, pal);
    }

    if let Some(ref err) = state.status_error {
        ui.add_space(8.0);
        ui.label(RichText::new(err).size(12.0).color(pal.red_disconnect));
    }

    // Mostrar selector de compartido activo + enlaces cuando el servidor está activo
    // (salvo cuando el usuario pulsó "Nuevo compartido" para armar una lista en la derecha)
    if srv_running && !state.tunnel_new_share_mode {
        let (active_shares, active_share) = {
            let guard = state.shares.read().unwrap_or_else(|e| e.into_inner());
            let actives: Vec<SharedFolder> =
                guard.iter().filter(|s| s.active).cloned().collect();
            let sel = state
                .selected_share_id
                .as_deref()
                .and_then(|id| actives.iter().find(|s| s.id == id))
                .or_else(|| actives.first())
                .cloned()
                .or_else(|| guard.first().cloned());
            (actives, sel)
        };

        if let Some(sh) = active_share {
            ui.add_space(10.0);
            paint_divider(ui, pal);
            ui.add_space(10.0);

            let w = ui.available_width();
            let (card_r, card_resp) = ui.allocate_exact_size(Vec2::new(w, 48.0), Sense::click());
            if card_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let card_bg = if card_resp.hovered() || state.tunnel_share_picker_open {
                pal.surface
            } else {
                pal.surface_elevated
            };
            let card_stroke = if state.tunnel_share_picker_open || card_resp.hovered() {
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
                Icon::FolderOpen,
                16.0,
                pal.accent_on_soft,
            );
            let mode_tag = if sh.allow_downloads { "DL" } else { "RO" };
            let sub = format!("{mode_tag} · {} req", sh.req_count);
            let max_t = (w - 84.0).max(80.0);
            let t_trunc =
                truncate_text_to_width(ui.painter(), &sh.session_name, semibold(13.0), max_t);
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
                if state.tunnel_share_picker_open {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                },
                15.0,
                if card_resp.hovered() || state.tunnel_share_picker_open {
                    pal.accent_on_soft
                } else {
                    pal.on_surface_muted
                },
            );
            let picker_just_toggled = card_resp.clicked();
            if picker_just_toggled {
                state.tunnel_share_picker_open = !state.tunnel_share_picker_open;
            }
            if state.tunnel_share_picker_open {
                render_active_share_picker_popover(
                    state,
                    ui,
                    pal,
                    card_r,
                    &active_shares,
                    &sh.id,
                    picker_just_toggled,
                );
            }

            ui.add_space(8.0);

            let (arch_url, web_url, is_public) = state.share_urls(&sh, None, None);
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
    } else {
        // Vista de armado de carpetas a compartir (detenido o en modo "Nuevo compartido")
        ui.add_space(10.0);
        paint_divider(ui, pal);
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Carpetas a compartir")
                    .font(semibold(13.0))
                    .color(pal.on_surface),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let count_txt = if state.draft_share_dirs.is_empty() {
                    "0 añadidas".to_string()
                } else if state.draft_share_dirs.len() == 1 {
                    "1 carpeta".to_string()
                } else {
                    format!("{} carpetas", state.draft_share_dirs.len())
                };
                ui.label(
                    RichText::new(count_txt)
                        .size(11.0)
                        .color(pal.on_surface_muted),
                );
            });
        });
        ui.add_space(6.0);

        // Reservamos espacio abajo para los 2 botones de acción (~94px)
        let list_max_h = (ui.available_height() - 102.0).max(72.0);
        let mut remove_idx: Option<usize> = None;

        egui::Frame::new()
            .fill(pal.surface_elevated)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if state.draft_share_dirs.is_empty() {
                    ui.label(
                        RichText::new(
                            "Elige una carpeta a la izquierda y pulsa '+ Añadir' para agregarla aquí.",
                        )
                        .size(11.5)
                        .color(pal.on_surface_muted),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("tunnel_draft_dirs_scroll")
                        .max_height(list_max_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let row_w = ui.available_width();
                            for (idx, dir) in state.draft_share_dirs.iter().enumerate() {
                                let name = dir
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_else(|| dir.display().to_string());
                                let full_str = dir.display().to_string();
                                let (row_r, _) = ui.allocate_exact_size(
                                    Vec2::new(row_w, 38.0),
                                    Sense::hover(),
                                );
                                paint_glyph(
                                    ui.painter(),
                                    Pos2::new(row_r.left() + 10.0, row_r.center().y),
                                    Icon::Folder,
                                    15.0,
                                    pal.accent,
                                );
                                let txt_max = (row_w - 58.0).max(80.0);
                                let name_t = truncate_text_to_width(
                                    ui.painter(),
                                    &name,
                                    semibold(12.0),
                                    txt_max,
                                );
                                let path_t = truncate_text_to_width(
                                    ui.painter(),
                                    &full_str,
                                    FontId::monospace(10.0),
                                    txt_max,
                                );
                                paint_two_line_centered(
                                    ui.painter(),
                                    row_r.left() + 26.0,
                                    row_r.center().y,
                                    &name_t,
                                    semibold(12.0),
                                    pal.on_surface,
                                    &path_t,
                                    FontId::monospace(10.0),
                                    pal.on_surface_muted,
                                    2.0,
                                );

                                let del_r = Rect::from_center_size(
                                    Pos2::new(row_r.right() - 12.0, row_r.center().y),
                                    Vec2::splat(22.0),
                                );
                                let del_resp = ui.interact(
                                    del_r,
                                    ui.scope_id().with(("draft_dir_rm", idx)),
                                    Sense::click(),
                                );
                                if del_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    ui.painter().rect_filled(
                                        del_r,
                                        CornerRadius::same(5),
                                        pal.red_soft,
                                    );
                                }
                                paint_glyph(
                                    ui.painter(),
                                    del_r.center(),
                                    Icon::X,
                                    12.0,
                                    if del_resp.hovered() {
                                        pal.red_disconnect
                                    } else {
                                        pal.on_surface_muted
                                    },
                                );
                                if del_resp.on_hover_text("Quitar de la lista").clicked() {
                                    remove_idx = Some(idx);
                                }
                                if idx + 1 < state.draft_share_dirs.len() {
                                    paint_divider(ui, pal);
                                }
                            }
                        });
                }
            });

        if let Some(idx) = remove_idx
            && idx < state.draft_share_dirs.len() {
                state.draft_share_dirs.remove(idx);
            }
    }

    let has_draft_folder =
        !state.draft_share_dirs.is_empty() || !state.config.last_folder.trim().is_empty();
    let can_start = installed && !needs_tok && (state.active_shares_count() > 0 || has_draft_folder);

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if srv_running && state.tunnel_new_share_mode {
            if primary_cta_btn(
                ui,
                pal,
                Icon::Play,
                "Crear y compartir",
                has_draft_folder,
            ) {
                match state.add_share_from_draft() {
                    Ok(_) => state.status_error = None,
                    Err(e) => state.status_error = Some(e),
                }
            }
            ui.add_space(6.0);
            if secondary_btn(ui, pal, Icon::X, "Volver al compartido activo") {
                state.tunnel_new_share_mode = false;
                state.status_error = None;
            }
        } else if this_tunnel_running {
            if primary_cta_btn(
                ui,
                pal,
                Icon::Power,
                "Detener túnel y servidor",
                true,
            ) {
                state.stop_all();
            }
            ui.add_space(6.0);
            if secondary_btn(ui, pal, Icon::FolderOpen, "Nuevo compartido") {
                state.tunnel_new_share_mode = true;
                state.tunnel_share_picker_open = false;
                state.status_error = None;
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
            ui.add_space(6.0);
            if secondary_btn(ui, pal, Icon::FolderOpen, "Nuevo compartido") {
                state.tunnel_new_share_mode = true;
                state.tunnel_share_picker_open = false;
                state.status_error = None;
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

fn render_active_share_picker_popover(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    anchor_r: Rect,
    active_shares: &[SharedFolder],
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

    egui::Area::new(egui::Id::unique("tunnel_active_share_picker"))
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
                        RichText::new(format!("Compartidos activos ({})", active_shares.len()))
                            .font(semibold(11.5))
                            .color(pal.on_surface_muted),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("tunnel_share_picker_scroll")
                        .max_height(max_list_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            let item_w = ui.available_width();
                            for sh in active_shares {
                                let selected = sh.id == current_id;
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
                                    Icon::FolderOpen,
                                    16.0,
                                    if selected {
                                        pal.accent_on_soft
                                    } else {
                                        pal.on_surface_muted
                                    },
                                );
                                let mode_tag = if sh.allow_downloads { "DL" } else { "RO" };
                                let sub = format!("{mode_tag} · {} req", sh.req_count);
                                let max_tw = (item_w - 64.0).max(60.0);
                                let t_tr = truncate_text_to_width(
                                    ui.painter(),
                                    &sh.session_name,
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
                                    chosen_id = Some(sh.id.clone());
                                }
                            }
                        });
                });
            area_rect = frame_resp.response.rect;
        });

    if let Some(id) = chosen_id {
        state.selected_share_id = Some(id);
        state.refresh_selected_tree();
        state.tunnel_share_picker_open = false;
        return;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.tunnel_share_picker_open = false;
        return;
    }
    if !just_toggled
        && ui.input(|i| i.pointer.any_click())
        && ui
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|p| !area_rect.contains(p) && !anchor_r.contains(p))
    {
        state.tunnel_share_picker_open = false;
    }
}
