use crate::ui::icons::{custom_icon_sidebar_tex, CustomIcon, Icon};
use crate::ui::options::render_settings_screenshot_overlay;
use crate::ui::state::{AppState, AppTab};
use crate::ui::tabs::gist::render_gist_tab;
use crate::ui::tabs::logs::render_logs_tab;
use crate::ui::tabs::mcp_create::render_mcp_create_tab;
use crate::ui::tabs::mcp_profiles::render_mcp_profiles_tab;
use crate::ui::tabs::shares::render_shares_tab;
use crate::ui::tabs::sync::render_sync_tab;
use crate::ui::tabs::tunnel::render_tunnel_tab;
use crate::ui::theme::sync_ui_visuals;
use crate::ui::APP_ICONS;
use egui::{Align, Layout, Margin, Pos2, Rect, Stroke, Vec2};
use studio_ui::{
    render_sidebar_overlay, render_titlebar, render_toast_overlay, SidebarConfig, SidebarItem,
    StudioLang, TitleBarAction, TitleBarConfig, TitleBarExtraBtn, TitleBarLogo, TitleBarPill,
};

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

            let n_shares = state.active_shares_count();
            let shares_pill = if n_shares == 0 {
                "SIN CARPETAS".to_string()
            } else if n_shares == 1 {
                "1 COMPARTIDA".to_string()
            } else {
                format!("{n_shares} COMPARTIDAS")
            };
            let ver_pill = format!("v{} · Rust/egui", env!("CARGO_PKG_VERSION"));
            let logo = APP_ICONS
                .map(|set| set.titlebar_logo(ctx, "sai_app_logo", Icon::Share2))
                .unwrap_or(TitleBarLogo::Lucide(Icon::Share2));

            let mcp_active_count = state.active_mcp_count();
            let mcp_on = mcp_active_count > 0;
            let is_exposed = state.is_tunnel_running() && state.public_url.is_some();
            let zap_col = if mcp_on && is_exposed {
                Some(pal.led_green)
            } else if mcp_on {
                Some(pal.amber_pause)
            } else {
                None
            };
            let zap_tip = if mcp_on {
                format!("Apagar perfiles MCP activos ({mcp_active_count})")
            } else {
                "Activar perfiles MCP".to_string()
            };

            let srv_on = state.is_server_running();
            let power_col = srv_on.then_some(pal.led_green);
            let power_tip = if srv_on {
                "Detener servidor y túnel"
            } else {
                "Iniciar servidor local"
            };

            let extra_btns = [
                TitleBarExtraBtn::new(Icon::Zap, &zap_tip).icon_color(zap_col),
                TitleBarExtraBtn::new(Icon::Power, power_tip).icon_color(power_col),
            ];

            match render_titlebar(
                ui,
                ctx,
                &pal,
                &TitleBarConfig {
                    title: crate::config::APP_NAME,
                    logo,
                    pills: &[
                        TitleBarPill::label(&shares_pill),
                        TitleBarPill::version(&ver_pill),
                    ],
                    extra_buttons: &extra_btns,
                    update_button: state.updater.titlebar_button(StudioLang::Es),
                    show_maximize: false,
                    show_settings_btn: true,
                    lang: StudioLang::Es,
                },
            ) {
                TitleBarAction::Extra(0) => state.toggle_all_mcp_active(),
                TitleBarAction::Extra(1) => {
                    if srv_on {
                        state.stop_all();
                    } else {
                        state.start_server_and_tunnel(false);
                    }
                }
                TitleBarAction::OpenUpdate => state.updater.open_modal(),
                TitleBarAction::OpenSettings => {
                    state.options_win.open();
                }
                _ => {}
            }

            let body_rect = ui.available_rect_before_wrap();
            let sb_cfg = SidebarConfig {
                expanded_width: 188.0,
                ..SidebarConfig::default()
            };
            let content_rect = Rect::from_min_max(
                Pos2::new(
                    (body_rect.left() + sb_cfg.collapsed_width).min(body_rect.right()),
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

            let shares_count = state.active_shares_count();
            let sync_count = state.active_sync_count();
            let mcp_count = state.active_mcp_count();

            let item_tunnel = match custom_icon_sidebar_tex(ctx, CustomIcon::FolderNetwork) {
                Some(tex) => SidebarItem::tinted_texture(
                    AppTab::Tunnel,
                    tex,
                    "Túneles",
                    state.is_tunnel_running().then_some(pal.led_green),
                ),
                None => SidebarItem::lucide(
                    AppTab::Tunnel,
                    Icon::Folder,
                    "Túneles",
                    state.is_tunnel_running().then_some(pal.led_green),
                ),
            };
            let item_shares = match custom_icon_sidebar_tex(ctx, CustomIcon::BookBookmark) {
                Some(tex) => SidebarItem::tinted_texture(
                    AppTab::Shares,
                    tex,
                    "Compartidos",
                    (shares_count > 0).then_some(pal.accent),
                ),
                None => SidebarItem::lucide(
                    AppTab::Shares,
                    Icon::Bookmark,
                    "Compartidos",
                    (shares_count > 0).then_some(pal.accent),
                ),
            };
            let item_mcp_profiles = match custom_icon_sidebar_tex(ctx, CustomIcon::BookPlug) {
                Some(tex) => SidebarItem::tinted_texture(
                    AppTab::McpProfiles,
                    tex,
                    "Perfiles MCP",
                    (mcp_count > 0).then_some(pal.led_green),
                ),
                None => SidebarItem::lucide(
                    AppTab::McpProfiles,
                    Icon::Plug,
                    "Perfiles MCP",
                    (mcp_count > 0).then_some(pal.led_green),
                ),
            };

            let sb_items = [
                item_tunnel,
                item_shares,
                SidebarItem::lucide(
                    AppTab::Sync,
                    Icon::RefreshCw,
                    "Sync",
                    (sync_count > 0).then_some(pal.led_green),
                ),
                SidebarItem::lucide(AppTab::McpCreate, Icon::Plug, "Nuevo MCP", None),
                item_mcp_profiles,
                SidebarItem::lucide(AppTab::Gist, Icon::Code, "GitHub Gist", None),
                SidebarItem::lucide(AppTab::Logs, Icon::Terminal, "Actividad", None),
            ];

            if let Some(new_tab) = render_sidebar_overlay(
                ctx,
                &pal,
                body_rect,
                &mut state.sidebar,
                &sb_cfg,
                &sb_items,
                state.active_tab,
            ) {
                state.active_tab = new_tab;
                if new_tab == AppTab::Shares {
                    state.refresh_selected_tree();
                }
            }

            if screenshot_mode && state.options_win.open {
                render_settings_screenshot_overlay(state, ctx, &pal, body_rect);
            }
            render_toast_overlay(ctx, &pal, &mut state.toast, body_rect);
        });
}
