use crate::ui::icons::{
    cap_center_offset_y, paint_custom_icon, paint_glyph, semibold, CustomIcon, Icon,
};
use crate::ui::settings_modal::render_settings_screenshot_overlay;
use crate::ui::state::{AppState, AppTab};
use crate::ui::tab_gist::render_gist_tab;
use crate::ui::tab_logs::render_logs_tab;
use crate::ui::tab_mcp_create::render_mcp_create_tab;
use crate::ui::tab_mcp_profiles::render_mcp_profiles_tab;
use crate::ui::tab_shares::render_shares_tab;
use crate::ui::tab_sync::render_sync_tab;
use crate::ui::tab_tunnel::render_tunnel_tab;
use crate::ui::theme::{sync_ui_visuals, ThemePalette};
use crate::ui::widgets::{paint_chrome_btn, paint_pill};
use egui::{
    Align, Color32, CornerRadius, FontId, Id, Layout, Margin, Pos2, Rect, Sense, Stroke,
    StrokeKind, Vec2, ViewportCommand,
};

const SIDEBAR_COLLAPSED_W: f32 = 52.0;
const SIDEBAR_EXPANDED_W: f32 = 188.0;

#[derive(Clone, Copy)]
enum NavIcon {
    Lucide(Icon),
    Custom(CustomIcon),
}

struct NavItem {
    tab: AppTab,
    icon: NavIcon,
    label: &'static str,
}

const NAV_ITEMS: [NavItem; 7] = [
    NavItem {
        tab: AppTab::Tunnel,
        icon: NavIcon::Custom(CustomIcon::FolderNetwork),
        label: "Túneles",
    },
    NavItem {
        tab: AppTab::Shares,
        icon: NavIcon::Custom(CustomIcon::BookBookmark),
        label: "Compartidos",
    },
    NavItem {
        tab: AppTab::Sync,
        icon: NavIcon::Lucide(Icon::RefreshCw),
        label: "Sync",
    },
    NavItem {
        tab: AppTab::McpCreate,
        icon: NavIcon::Lucide(Icon::Plug),
        label: "Nuevo MCP",
    },
    NavItem {
        tab: AppTab::McpProfiles,
        icon: NavIcon::Custom(CustomIcon::BookPlug),
        label: "Perfiles MCP",
    },
    NavItem {
        tab: AppTab::Gist,
        icon: NavIcon::Lucide(Icon::Code),
        label: "GitHub Gist",
    },
    NavItem {
        tab: AppTab::Logs,
        icon: NavIcon::Lucide(Icon::Terminal),
        label: "Actividad",
    },
];

pub fn render_main_viewport(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    screenshot_mode: bool,
) {
    let pal = state.palette();
    sync_ui_visuals(ui, &pal);

    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.outline))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.spacing_mut().item_spacing = Vec2::ZERO;

            render_titlebar(state, ctx, ui, &pal);

            let body_rect = ui.available_rect_before_wrap();
            let content_rect = Rect::from_min_max(
                Pos2::new(
                    (body_rect.left() + SIDEBAR_COLLAPSED_W).min(body_rect.right()),
                    body_rect.top(),
                ),
                body_rect.max,
            );

            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(content_rect)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    egui::Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
                        match state.active_tab {
                            AppTab::Tunnel => render_tunnel_tab(state, ctx, ui, &pal),
                            AppTab::Shares => render_shares_tab(state, ctx, ui, &pal),
                            AppTab::Sync => render_sync_tab(state, ctx, ui, &pal),
                            AppTab::McpCreate => render_mcp_create_tab(state, ctx, ui, &pal),
                            AppTab::McpProfiles => render_mcp_profiles_tab(state, ctx, ui, &pal),
                            AppTab::Gist => render_gist_tab(state, ctx, ui, &pal),
                            AppTab::Logs => render_logs_tab(state, ui, &pal),
                        }
                    });
                },
            );

            render_sidebar_overlay(state, ctx, ui, &pal, body_rect);

            if screenshot_mode && state.settings_open {
                render_settings_screenshot_overlay(state, ctx, &pal, body_rect);
            }
        });
}

fn render_titlebar(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    let (titlebar_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
    ui.painter()
        .rect_filled(titlebar_rect, CornerRadius::ZERO, pal.surface_card);
    ui.painter().line_segment(
        [
            Pos2::new(titlebar_rect.left(), titlebar_rect.bottom() - 0.5),
            Pos2::new(titlebar_rect.right(), titlebar_rect.bottom() - 0.5),
        ],
        Stroke::new(1.0, pal.outline),
    );

    let logo_center = Pos2::new(titlebar_rect.left() + 26.0, titlebar_rect.center().y);
    paint_glyph(ui.painter(), logo_center, Icon::Share2, 20.0, pal.accent);

    let mut x_cur = titlebar_rect.left() + 44.0;
    let title_gal =
        ui.painter()
            .layout_no_wrap(crate::config::APP_NAME.to_string(), semibold(16.0), pal.on_surface);
    let title_w = title_gal.size().x;
    ui.painter().galley(
        Pos2::new(x_cur, titlebar_rect.center().y - title_gal.size().y * 0.5),
        title_gal,
        pal.on_surface,
    );
    x_cur += title_w + 10.0;

    let n_shares = state.active_shares_count();
    let shares_pill = if n_shares == 0 {
        "SIN CARPETAS".to_string()
    } else if n_shares == 1 {
        "1 COMPARTIDA".to_string()
    } else {
        format!("{n_shares} COMPARTIDAS")
    };
    x_cur = paint_pill(
        ui,
        Pos2::new(x_cur, titlebar_rect.center().y),
        &shares_pill,
        11.0,
        false,
        false,
        pal,
    );
    x_cur += 8.0;
    let ver_pill = format!("v{} · Rust/egui", env!("CARGO_PKG_VERSION"));
    let _ = paint_pill(
        ui,
        Pos2::new(x_cur, titlebar_rect.center().y),
        &ver_pill,
        10.0,
        true,
        true,
        pal,
    );

    let right = titlebar_rect.right() - 16.0;
    let cy = titlebar_rect.center().y;
    let close_rect = Rect::from_center_size(Pos2::new(right - 16.0, cy), Vec2::splat(32.0));
    let min_rect = Rect::from_center_size(Pos2::new(close_rect.left() - 20.0, cy), Vec2::splat(32.0));
    let opt_rect = Rect::from_center_size(Pos2::new(min_rect.left() - 20.0, cy), Vec2::splat(32.0));
    let power_rect =
        Rect::from_center_size(Pos2::new(opt_rect.left() - 20.0, cy), Vec2::splat(32.0));
    let zap_rect =
        Rect::from_center_size(Pos2::new(power_rect.left() - 20.0, cy), Vec2::splat(32.0));

    let drag_rect = Rect::from_min_max(
        titlebar_rect.min,
        Pos2::new(zap_rect.left() - 6.0, titlebar_rect.bottom()),
    );
    let drag_resp = ui.interact(drag_rect, Id::unique("tb_drag"), Sense::drag());
    if drag_resp.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let zap_resp = ui.interact(zap_rect, Id::unique("tb_zap"), Sense::click());
    let power_resp = ui.interact(power_rect, Id::unique("tb_power"), Sense::click());
    let opt_resp = ui.interact(opt_rect, Id::unique("tb_opt"), Sense::click());
    let min_resp = ui.interact(min_rect, Id::unique("tb_min"), Sense::click());
    let close_resp = ui.interact(close_rect, Id::unique("tb_close"), Sense::click());

    if zap_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(zap_rect, CornerRadius::same(8), pal.surface_elevated);
    }
    let mcp_active_count = state.active_mcp_count();
    let mcp_on = mcp_active_count > 0;
    let is_exposed = state.is_tunnel_running() && state.public_url.is_some();
    let zap_col = if mcp_on && is_exposed {
        pal.led_green
    } else if mcp_on {
        pal.amber_pause
    } else if zap_resp.hovered() {
        pal.on_surface
    } else {
        pal.on_surface_muted
    };
    paint_glyph(
        ui.painter(),
        zap_rect.center(),
        Icon::Zap,
        18.0,
        zap_col,
    );
    if zap_resp.clicked() {
        state.toggle_all_mcp_active();
    }
    zap_resp.on_hover_text(if mcp_on {
        format!("Apagar perfiles MCP activos ({mcp_active_count})")
    } else {
        "Activar perfiles MCP".to_string()
    });

    if power_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .rect_filled(power_rect, CornerRadius::same(8), pal.surface_elevated);
    }
    let srv_on = state.is_server_running();
    let power_col = if srv_on {
        pal.led_green
    } else if power_resp.hovered() {
        pal.on_surface
    } else {
        pal.on_surface_muted
    };
    paint_glyph(
        ui.painter(),
        power_rect.center(),
        Icon::Power,
        18.0,
        power_col,
    );
    if power_resp.clicked() {
        if srv_on {
            state.stop_all();
        } else {
            state.start_server_and_tunnel(false);
        }
    }
    power_resp.on_hover_text(if srv_on {
        "Detener servidor y túnel"
    } else {
        "Iniciar servidor local"
    });

    paint_chrome_btn(ui.painter(), opt_rect, &opt_resp, Icon::Settings, false, pal);
    paint_chrome_btn(ui.painter(), min_rect, &min_resp, Icon::Minus, false, pal);
    paint_chrome_btn(ui.painter(), close_rect, &close_resp, Icon::X, true, pal);

    if opt_resp.clicked() {
        if !state.settings_open {
            state.options_reveal_frames = 2;
        }
        state.settings_open = true;
        state.options_want_focus = true;
    }
    if min_resp.clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
    }
    if close_resp.clicked() {
        if state.config.minimize_to_tray_on_close {
            state.main_visible = false;
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        } else {
            state.should_quit = true;
            state.stop_all();
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
    close_resp.on_hover_text(if state.config.minimize_to_tray_on_close {
        "Ocultar en la bandeja del sistema"
    } else {
        "Cerrar aplicación"
    });
}

fn paint_projected_right_shadow(
    painter: &egui::Painter,
    sb_rect: Rect,
    body_rect: Rect,
    t_anim: f32,
    is_dark: bool,
) {
    if t_anim <= 0.01 {
        return;
    }
    let layers = 7usize;
    let max_spread = 18.0 * t_anim;
    let base_alpha = if is_dark { 62.0 } else { 36.0 } * t_anim;
    let x0 = sb_rect.right();
    let max_x = body_rect.right();

    for i in 0..layers {
        let frac = (i as f32 + 1.0) / layers as f32;
        let w = (max_spread * frac).min((max_x - x0).max(0.0));
        if w <= 0.5 {
            continue;
        }
        let alpha = (base_alpha * (1.0 - frac).powi(2))
            .round()
            .clamp(0.0, 255.0) as u8;
        if alpha == 0 {
            continue;
        }
        let r = Rect::from_min_max(
            Pos2::new(x0, body_rect.top()),
            Pos2::new(x0 + w, body_rect.bottom()),
        );
        painter.rect_filled(
            r,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
        );
    }
}

fn render_sidebar_overlay(
    state: &mut AppState,
    ctx: &egui::Context,
    _ui: &egui::Ui,
    pal: &ThemePalette,
    body_rect: Rect,
) {
    let t_anim = ctx.animate_bool_with_time(Id::unique("sharedxai_sb_anim"), state.sidebar_expanded, 0.16);
    let sb_w = SIDEBAR_COLLAPSED_W + (SIDEBAR_EXPANDED_W - SIDEBAR_COLLAPSED_W) * t_anim;
    let label_alpha = ((t_anim - 0.22) / 0.78).clamp(0.0, 1.0);

    let sb_rect = Rect::from_min_max(
        body_rect.min,
        Pos2::new(
            (body_rect.left() + sb_w).min(body_rect.right()),
            body_rect.bottom(),
        ),
    );

    if state.sidebar_expanded && t_anim > 0.08 {
        let clicked_outside = ctx.input(|i| {
            i.pointer.primary_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| body_rect.contains(p) && !sb_rect.contains(p))
        });
        if clicked_outside {
            state.sidebar_expanded = false;
        }
    }

    let shares_count = state.active_shares_count();
    let sync_count = state.active_sync_count();
    let mcp_count = state.active_mcp_count();

    egui::Area::new(Id::unique("sharedxai_sidebar_overlay"))
        .order(egui::Order::Foreground)
        .fixed_pos(sb_rect.min)
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(body_rect));
            paint_projected_right_shadow(ui.painter(), sb_rect, body_rect, t_anim, pal.is_dark);

            let sb_bg = Color32::from_rgb(
                egui::lerp(
                    f32::from(pal.surface.r())..=f32::from(pal.surface_card.r()),
                    t_anim,
                )
                .round() as u8,
                egui::lerp(
                    f32::from(pal.surface.g())..=f32::from(pal.surface_card.g()),
                    t_anim,
                )
                .round() as u8,
                egui::lerp(
                    f32::from(pal.surface.b())..=f32::from(pal.surface_card.b()),
                    t_anim,
                )
                .round() as u8,
            );
            ui.painter().rect_filled(sb_rect, CornerRadius::ZERO, sb_bg);
            ui.painter().line_segment(
                [
                    Pos2::new(sb_rect.right() - 0.5, sb_rect.top()),
                    Pos2::new(sb_rect.right() - 0.5, sb_rect.bottom()),
                ],
                Stroke::new(1.0, pal.outline),
            );

            ui.scope_builder(
                egui::UiBuilder::new()
                    .max_rect(sb_rect)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(sb_rect));
                    ui.add_space(10.0);

                    let toggle_rect = Rect::from_min_size(
                        Pos2::new(sb_rect.left() + 8.0, ui.cursor().top()),
                        Vec2::new(36.0, 32.0),
                    );
                    let toggle_resp = ui.allocate_rect(toggle_rect, Sense::click());
                    if toggle_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        ui.painter().rect_filled(
                            toggle_rect,
                            CornerRadius::same(8),
                            pal.surface_elevated,
                        );
                    }
                    paint_glyph(
                        ui.painter(),
                        toggle_rect.center(),
                        if state.sidebar_expanded {
                            Icon::ArrowLeft
                        } else {
                            Icon::ChevronRight
                        },
                        16.0,
                        pal.on_surface_muted,
                    );
                    if toggle_resp.clicked() {
                        state.sidebar_expanded = !state.sidebar_expanded;
                    }

                    ui.add_space(8.0);

                    for item in NAV_ITEMS {
                        let selected = state.active_tab == item.tab;
                        let item_w = (sb_rect.width() - 16.0).max(36.0);
                        let item_rect = Rect::from_min_size(
                            Pos2::new(sb_rect.left() + 8.0, ui.cursor().top()),
                            Vec2::new(item_w, 38.0),
                        );
                        let resp = ui.allocate_rect(item_rect, Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }

                        let bg = if selected {
                            pal.accent_soft
                        } else if resp.hovered() {
                            pal.surface_elevated
                        } else {
                            Color32::TRANSPARENT
                        };
                        let stroke = if selected {
                            Stroke::new(1.0, pal.accent_border)
                        } else {
                            Stroke::NONE
                        };
                        if bg != Color32::TRANSPARENT || stroke != Stroke::NONE {
                            ui.painter().rect(
                                item_rect,
                                CornerRadius::same(8),
                                bg,
                                stroke,
                                StrokeKind::Inside,
                            );
                        }

                        let icon_col = if selected {
                            pal.accent_on_soft
                        } else if resp.hovered() {
                            pal.on_surface
                        } else {
                            pal.on_surface_muted
                        };
                        let icon_center = Pos2::new(item_rect.left() + 18.0, item_rect.center().y);
                        match item.icon {
                            NavIcon::Lucide(ic) => {
                                paint_glyph(ui.painter(), icon_center, ic, 18.0, icon_col);
                            }
                            NavIcon::Custom(ic) => {
                                paint_custom_icon(ui, icon_center, 18.0, ic, icon_col);
                            }
                        }

                        if item.tab == AppTab::Tunnel && state.is_tunnel_running() {
                            ui.painter().circle_filled(
                                Pos2::new(icon_center.x + 9.0, icon_center.y - 8.0),
                                3.5,
                                pal.led_green,
                            );
                        }
                        if item.tab == AppTab::Shares && shares_count > 0 {
                            ui.painter().circle_filled(
                                Pos2::new(icon_center.x + 9.0, icon_center.y - 8.0),
                                3.5,
                                pal.accent,
                            );
                        }
                        if item.tab == AppTab::Sync && sync_count > 0 {
                            ui.painter().circle_filled(
                                Pos2::new(icon_center.x + 9.0, icon_center.y - 8.0),
                                3.5,
                                pal.led_green,
                            );
                        }
                        if item.tab == AppTab::McpProfiles && mcp_count > 0 {
                            ui.painter().circle_filled(
                                Pos2::new(icon_center.x + 9.0, icon_center.y - 8.0),
                                3.5,
                                pal.led_green,
                            );
                        }

                        if label_alpha > 0.02 {
                            let font = FontId::proportional(13.0);
                            let dy = cap_center_offset_y(ui.painter(), &font);
                            let txt_col = Color32::from_rgba_unmultiplied(
                                icon_col.r(),
                                icon_col.g(),
                                icon_col.b(),
                                (255.0 * label_alpha).round() as u8,
                            );
                            let gal =
                                ui.painter()
                                    .layout_no_wrap(item.label.to_string(), font, txt_col);
                            ui.painter().galley(
                                Pos2::new(item_rect.left() + 40.0, item_rect.center().y - dy),
                                gal,
                                txt_col,
                            );
                        }

                        if resp.clicked() {
                            state.active_tab = item.tab;
                            state.sidebar_expanded = false;
                            if item.tab == AppTab::Shares {
                                state.refresh_selected_tree();
                            }
                        }
                        if !state.sidebar_expanded {
                            resp.on_hover_text(item.label);
                        }
                        ui.add_space(6.0);
                    }
                },
            );
        });
}
