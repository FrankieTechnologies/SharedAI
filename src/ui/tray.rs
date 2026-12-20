use crate::platform::{
    apply_win32_dwm_to_title, configure_tray_popup_win32, hide_tray_popup_win32, hide_window_win32,
    is_cursor_in_window_win32, poll_tray_input_edges_win32, restore_main_window_win32,
    show_tray_popup_at_win32, uncloak_window_win32,
};
use crate::ui::icons::{cap_center_offset_y, paint_glyph, Icon};
use crate::ui::settings_modal::OPTIONS_WIN_TITLE;
use crate::ui::state::{AppState, AppTab};
use crate::ui::theme::{apply_egui_visuals, ThemePalette};
use crate::ui::widgets::{paint_divider, paint_status_badge};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Pos2, RichText, Sense, Stroke,
    StrokeKind, Vec2, ViewportCommand, ViewportId,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const TRAY_POPUP_WIDTH: f32 = 296.0;
pub const TRAY_VIEWPORT_ID: &str = "sharedxai_tray_popup_viewport";

pub fn estimate_tray_height(g: &AppState) -> f32 {
    let has_copy_row = g.is_server_running();
    if let Some((hc, measured)) = g.tray_measured_height {
        if hc == has_copy_row {
            return measured;
        }
    }
    if has_copy_row {
        344.0_f32
    } else {
        310.0_f32
    }
}

pub fn close_tray_popup(core: &Arc<Mutex<AppState>>, tray_title: &str) {
    let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
    g.tray_open = false;
    g.tray_paint_stage = 0;
    g.tray_closed_at = Some(Instant::now());
    drop(g);
    hide_tray_popup_win32(tray_title);
}

pub fn render_tray_viewport(
    core: &Arc<Mutex<AppState>>,
    main_title: &str,
    tray_title: &str,
    ui: &mut egui::Ui,
) {
    let ctx = ui.ctx().clone();
    let esc_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let close_req = ctx.input(|i| i.viewport().close_requested());
    let mut closing_now = false;

    let stage_was = {
        let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
        if !g.tray_open || g.should_quit {
            drop(g);
            close_tray_popup(core, tray_title);
            return;
        }
        let stg = g.tray_paint_stage;
        if stg == 2 {
            g.tray_paint_stage = 0;
        }
        let in_main =
            ctx.input(|i| i.pointer.hover_pos().is_some()) || is_cursor_in_window_win32(tray_title);
        let (mouse_edge, esc_edge) = poll_tray_input_edges_win32(&mut g.tray_input_mask);
        let past_grace = g
            .tray_opened_at
            .is_some_and(|t| t.elapsed() > Duration::from_millis(180));
        if esc_pressed
            || esc_edge
            || close_req
            || (stg == 0 && !in_main && past_grace && mouse_edge)
        {
            closing_now = true;
        }
        stg
    };

    if closing_now {
        close_tray_popup(core, tray_title);
        ctx.request_repaint_of(ViewportId::ROOT);
        return;
    }

    if stage_was == 2 {
        uncloak_window_win32(tray_title, false);
    }
    ctx.request_repaint_after(Duration::from_millis(25));

    let (
        pal,
        srv_running,
        tunnel_running,
        provider_label,
        port,
        public_url,
        active_shares_count,
        first_share_url,
    ) = {
        let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
        let pal = g.palette();
        if g.last_tray_visuals_pal != Some(pal) {
            apply_egui_visuals(&ctx, &pal);
            g.last_tray_visuals_pal = Some(pal);
        }
        let dwm_key = (pal.is_dark, pal.outline);
        if g.last_dwm_tray_key != Some(dwm_key) {
            g.last_dwm_tray_key = Some(dwm_key);
            apply_win32_dwm_to_title(
                tray_title,
                (pal.outline.r(), pal.outline.g(), pal.outline.b()),
                pal.is_dark,
            );
            configure_tray_popup_win32(tray_title);
        }

        let srv_running = g.is_server_running();
        let tunnel_running = g.is_tunnel_running();
        let provider_label = g
            .running_tunnel
            .as_ref()
            .map(|t| t.provider.label())
            .unwrap_or_else(|| g.selected_provider.label())
            .to_string();
        let port = g
            .running_server
            .as_ref()
            .map(|s| s.port)
            .unwrap_or(g.config.port);
        let public_url = g.public_url.clone();

        let (active_count, first_share_url) = {
            let guard = g.shares.read().unwrap_or_else(|e| e.into_inner());
            let active_count = guard.iter().filter(|s| s.active).count();
            let first = guard
                .iter()
                .find(|s| s.active)
                .or_else(|| guard.first())
                .map(|sh| {
                    let (_, browse_url, _) = g.share_urls(sh, None, None);
                    browse_url
                });
            (active_count, first)
        };

        (
            pal,
            srv_running,
            tunnel_running,
            provider_label,
            port,
            public_url,
            active_count,
            first_share_url,
        )
    };

    let led_color = if public_url.is_some() {
        pal.led_green
    } else if tunnel_running {
        pal.amber_pause
    } else if srv_running {
        pal.accent
    } else {
        pal.on_surface_muted
    };

    let status_text = if public_url.is_some() {
        format!("Público · {provider_label}")
    } else if tunnel_running {
        format!("Conectando · {provider_label}")
    } else if srv_running {
        format!("Local · 127.0.0.1:{port}")
    } else {
        "Servidor detenido".to_string()
    };

    let badge_text = if public_url.is_some() {
        "ONLINE".to_string()
    } else if srv_running {
        format!(":{port}")
    } else {
        "OFF".to_string()
    };

    let copy_url = first_share_url.or_else(|| {
        public_url
            .clone()
            .or_else(|| srv_running.then(|| format!("http://127.0.0.1:{port}/")))
    });

    egui::Frame::new()
        .fill(pal.surface_card)
        .stroke(Stroke::new(1.0, pal.outline))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
            let content_resp = ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);

                // Encabezado con icono en caja redondeada, estado con LED y cápsula a la derecha
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), 38.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                let (ic_r, _) =
                                    ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                                let (ic_bg, ic_bd, ic_fg) = if srv_running {
                                    (pal.accent_soft, pal.accent_border, pal.accent)
                                } else {
                                    (pal.surface_elevated, pal.outline, pal.on_surface_muted)
                                };
                                ui.painter().rect(
                                    ic_r,
                                    CornerRadius::same(8),
                                    ic_bg,
                                    Stroke::new(1.0, ic_bd),
                                    StrokeKind::Inside,
                                );
                                paint_glyph(
                                    ui.painter(),
                                    ic_r.center(),
                                    if tunnel_running {
                                        Icon::Globe
                                    } else {
                                        Icon::Share2
                                    },
                                    18.0,
                                    ic_fg,
                                );

                                ui.add_space(9.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
                                    ui.label(
                                        RichText::new(main_title)
                                            .size(13.0)
                                            .strong()
                                            .color(pal.on_surface),
                                    );
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
                                        let (lr, _) =
                                            ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                        ui.painter().circle_filled(lr.center(), 3.2, led_color);
                                        ui.label(
                                            RichText::new(&status_text)
                                                .size(11.0)
                                                .color(pal.on_surface_muted),
                                        );
                                    });
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    paint_status_badge(
                                        ui,
                                        &badge_text,
                                        srv_running || public_url.is_some(),
                                        &pal,
                                    );
                                });
                            },
                        );
                    });

                paint_divider(ui, &pal);

                // Abrir ventana principal
                if tray_menu_item(
                    ui,
                    &pal,
                    Icon::ExternalLink,
                    pal.accent,
                    concat!("Abrir ", crate::app_name!()),
                    pal.on_surface,
                    true,
                    None,
                    false,
                ) {
                    close_tray_popup(core, tray_title);
                    let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
                    g.main_visible = true;
                    g.main_want_focus = true;
                    drop(g);
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
                    restore_main_window_win32(main_title);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }

                // Iniciar / Detener servidor
                let (srv_ic, srv_ic_col, srv_lbl) = if srv_running {
                    (Icon::Power, pal.amber_pause, "Detener servidor")
                } else {
                    (Icon::Play, pal.led_green, "Iniciar servidor local")
                };
                if tray_menu_item(
                    ui,
                    &pal,
                    srv_ic,
                    srv_ic_col,
                    srv_lbl,
                    pal.on_surface,
                    false,
                    None,
                    false,
                ) {
                    let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
                    if srv_running {
                        g.stop_all();
                    } else {
                        g.start_server_and_tunnel(false);
                    }
                    drop(g);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }

                // Exponer a red / Detener túnel
                let (tun_ic, tun_ic_col, tun_lbl, tun_right) = if tunnel_running {
                    (
                        Icon::Unlink,
                        pal.amber_pause,
                        "Detener túnel público",
                        Some((Icon::Check, pal.led_green)),
                    )
                } else {
                    (
                        Icon::Globe,
                        pal.on_surface_muted,
                        "Exponer a red (túnel)",
                        None,
                    )
                };
                if tray_menu_item(
                    ui,
                    &pal,
                    tun_ic,
                    tun_ic_col,
                    tun_lbl,
                    pal.on_surface,
                    false,
                    tun_right,
                    false,
                ) {
                    let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
                    if tunnel_running {
                        g.stop_tunnel_only();
                    } else {
                        g.start_server_and_tunnel(true);
                    }
                    drop(g);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }

                // Copiar enlace activo (cuando el servidor está corriendo)
                if srv_running {
                    if let Some(ref url) = copy_url {
                        let copy_lbl = if public_url.is_some() {
                            "Copiar enlace público"
                        } else {
                            "Copiar enlace local"
                        };
                        if tray_menu_item(
                            ui,
                            &pal,
                            Icon::Copy,
                            pal.accent,
                            copy_lbl,
                            pal.on_surface,
                            false,
                            None,
                            false,
                        ) {
                            ctx.copy_text(url.clone());
                            close_tray_popup(core, tray_title);
                            ctx.request_repaint_of(ViewportId::ROOT);
                        }
                    }
                }

                paint_divider(ui, &pal);

                // Carpetas compartidas
                let shares_lbl = if active_shares_count > 0 {
                    format!("Carpetas compartidas ({active_shares_count})")
                } else {
                    "Carpetas compartidas".to_string()
                };
                if tray_menu_item(
                    ui,
                    &pal,
                    Icon::FolderNetwork,
                    pal.on_surface_muted,
                    &shares_lbl,
                    pal.on_surface,
                    false,
                    None,
                    false,
                ) {
                    close_tray_popup(core, tray_title);
                    let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
                    g.active_tab = AppTab::Shares;
                    g.main_visible = true;
                    g.main_want_focus = true;
                    drop(g);
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
                    restore_main_window_win32(main_title);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }

                // Registros (Logs)
                if tray_menu_item(
                    ui,
                    &pal,
                    Icon::Terminal,
                    pal.on_surface_muted,
                    "Registros (Logs)",
                    pal.on_surface,
                    false,
                    None,
                    false,
                ) {
                    close_tray_popup(core, tray_title);
                    let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
                    g.active_tab = AppTab::Logs;
                    g.main_visible = true;
                    g.main_want_focus = true;
                    drop(g);
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
                    restore_main_window_win32(main_title);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }

                // Opciones
                if tray_menu_item(
                    ui,
                    &pal,
                    Icon::Settings,
                    pal.on_surface_muted,
                    "Opciones",
                    pal.on_surface,
                    false,
                    None,
                    false,
                ) {
                    close_tray_popup(core, tray_title);
                    let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
                    g.settings_open = true;
                    g.options_want_focus = true;
                    drop(g);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }

                paint_divider(ui, &pal);

                // Salir
                if tray_menu_item(
                    ui,
                    &pal,
                    Icon::Power,
                    pal.red_disconnect,
                    "Salir",
                    pal.red_disconnect,
                    false,
                    None,
                    true,
                ) {
                    close_tray_popup(core, tray_title);
                    let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
                    g.should_quit = true;
                    g.settings_open = false;
                    g.stop_all();
                    drop(g);
                    hide_window_win32(OPTIONS_WIN_TITLE);
                    ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
                    ctx.request_repaint_of(ViewportId::ROOT);
                }
            });

            let measured_h = (content_resp.response.rect.height() + 15.0)
                .ceil()
                .clamp(220.0, 520.0);
            let cur_h = ctx.input(|i| {
                i.viewport()
                    .inner_rect
                    .map(|r| r.height())
                    .unwrap_or(0.0)
            });
            if measured_h > 100.0 && (cur_h - measured_h).abs() > 1.0 {
                let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
                if g.tray_measured_height
                    .is_none_or(|(hc, h)| hc != srv_running || (h - measured_h).abs() > 1.0)
                {
                    g.tray_measured_height = Some((srv_running, measured_h));
                    if let Some((ax, ay)) = g.tray_anchor_px {
                        let ppp = ctx.pixels_per_point().max(1.0);
                        if let Some((lx, ly)) = show_tray_popup_at_win32(
                            tray_title,
                            ax,
                            ay,
                            TRAY_POPUP_WIDTH,
                            measured_h,
                            ppp,
                            false,
                        ) {
                            g.tray_pos = Some(Pos2::new(lx, ly));
                        }
                    }
                    drop(g);
                    ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(
                        TRAY_POPUP_WIDTH,
                        measured_h,
                    )));
                }
            }

            if stage_was == 1 {
                core.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .tray_paint_stage = 2;
                ctx.request_repaint();
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn tray_menu_item(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    ic: Icon,
    ic_col: Color32,
    label: &str,
    lbl_col: Color32,
    strong: bool,
    right_ic: Option<(Icon, Color32)>,
    danger_hover: bool,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 32.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        let hover_bg = if danger_hover {
            pal.red_soft
        } else {
            pal.surface_elevated
        };
        ui.painter().rect_filled(r, CornerRadius::same(8), hover_bg);
    }
    paint_glyph(
        ui.painter(),
        Pos2::new(r.left() + 18.0, r.center().y),
        ic,
        16.0,
        ic_col,
    );
    let font = FontId::proportional(if strong { 13.0 } else { 12.5 });
    let dy = cap_center_offset_y(ui.painter(), &font);
    let gal = ui.painter().layout_no_wrap(label.to_string(), font, lbl_col);
    ui.painter()
        .galley(Pos2::new(r.left() + 36.0, r.center().y - dy), gal, lbl_col);
    if let Some((ric, rcol)) = right_ic {
        paint_glyph(
            ui.painter(),
            Pos2::new(r.right() - 14.0, r.center().y),
            ric,
            16.0,
            rcol,
        );
    }
    resp.clicked()
}
