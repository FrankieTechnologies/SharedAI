pub mod icons;
pub mod screenshots;
pub mod settings_modal;
pub mod shell;
pub mod state;
pub mod tab_gist;
pub mod tab_logs;
pub mod tab_mcp_create;
pub mod tab_mcp_profiles;
pub mod tab_shares;
pub mod tab_tunnel;
pub mod theme;
pub mod tray;
pub mod widgets;

use crate::platform::{
    apply_win32_dwm_to_title, build_placeholder_icon_rgba, configure_tray_popup_win32,
    current_tray_input_mask_win32, hide_tray_popup_win32, hide_window_win32,
    restore_main_window_win32, show_tray_popup_at_win32,
};
use crate::ui::icons::setup_fonts;
use crate::ui::screenshots::ScreenshotRunner;
use crate::ui::settings_modal::{render_options_viewport, OPTIONS_WIN_SIZE, OPTIONS_WIN_TITLE};
use crate::ui::shell::render_main_viewport;
use crate::ui::state::{AppState, AppTab};
use crate::ui::theme::apply_egui_visuals;
use crate::ui::tray::{
    estimate_tray_height, render_tray_viewport, TRAY_POPUP_WIDTH, TRAY_VIEWPORT_ID,
};
use eframe::egui;
use egui::{Pos2, ViewportBuilder, ViewportCommand, ViewportId};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const APP_TITLE: &str = crate::config::APP_NAME;
const TRAY_WIN_TITLE: &str = concat!(crate::app_name!(), " - Tray");

#[cfg(windows)]
fn setup_windows_tray(
    ctx: egui::Context,
    core: Arc<Mutex<AppState>>,
    icon_rgba: Vec<u8>,
) -> Option<tray_icon::TrayIcon> {
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let icon = Icon::from_rgba(icon_rgba, 32, 32).ok()?;
    let tray = TrayIconBuilder::new()
        .with_tooltip(APP_TITLE)
        .with_icon(icon)
        .build()
        .ok()?;

    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| match event {
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        }
        | TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        } => {
            {
                let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
                g.tray_open = false;
                g.tray_paint_stage = 0;
                g.tray_closed_at = Some(Instant::now());
                g.main_visible = true;
                g.main_want_focus = true;
            }
            hide_tray_popup_win32(TRAY_WIN_TITLE);
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Visible(true));
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Minimized(false));
            restore_main_window_win32(APP_TITLE);
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        TrayIconEvent::Click {
            button: MouseButton::Right,
            button_state: MouseButtonState::Up,
            position,
            ..
        } => {
            let ppp = ctx.pixels_per_point().max(1.0);
            let mut opened = false;
            let mut closed = false;
            {
                let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
                if g.tray_open {
                    g.tray_open = false;
                    g.tray_paint_stage = 0;
                    g.tray_closed_at = Some(Instant::now());
                    closed = true;
                } else if g
                    .tray_closed_at
                    .is_none_or(|t| t.elapsed() > Duration::from_millis(160))
                {
                    let est_h = estimate_tray_height(&g);
                    let ax = position.x.round() as i32;
                    let ay = position.y.round() as i32;
                    let clamped = show_tray_popup_at_win32(
                        TRAY_WIN_TITLE,
                        ax,
                        ay,
                        TRAY_POPUP_WIDTH,
                        est_h,
                        ppp,
                        true,
                    );
                    g.tray_anchor_px = Some((ax, ay));
                    g.tray_pos = Some(match clamped {
                        Some((lx, ly)) => Pos2::new(lx, ly),
                        None => Pos2::new(
                            (position.x as f32 / ppp - (TRAY_POPUP_WIDTH - 18.0)).max(12.0),
                            (position.y as f32 / ppp - est_h - 14.0).max(12.0),
                        ),
                    });
                    g.tray_open = true;
                    g.tray_paint_stage = 1;
                    g.tray_input_mask = current_tray_input_mask_win32();
                    g.tray_opened_at = Some(Instant::now());
                    opened = true;
                }
            }
            if closed {
                hide_tray_popup_win32(TRAY_WIN_TITLE);
                ctx.request_repaint_of(ViewportId::ROOT);
            } else if opened {
                ctx.request_repaint_of(ViewportId::from_hash_of(TRAY_VIEWPORT_ID));
                ctx.request_repaint_of(ViewportId::ROOT);
            }
        }
        _ => {}
    }));

    Some(tray)
}

pub fn run_app(
    rt: tokio::runtime::Handle,
    initial_visible: bool,
    screenshot_dir: Option<std::path::PathBuf>,
) -> anyhow::Result<()> {
    let icon_rgba = build_placeholder_icon_rgba();
    let window_icon = Arc::new(egui::IconData {
        rgba: icon_rgba.clone(),
        width: 32,
        height: 32,
    });
    let options_icon = window_icon.clone();

    let mut native_options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(APP_TITLE)
            .with_inner_size([920.0, 620.0])
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(false)
            .with_visible(initial_visible)
            .with_icon(window_icon),
        ..Default::default()
    };
    native_options.glow_options.vsync = false;

    eframe::run_native(
        APP_TITLE,
        native_options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            setup_fonts(&cc.egui_ctx);
            let mut state = AppState::new(rt, initial_visible);
            let pal = state.palette();
            apply_egui_visuals(&cc.egui_ctx, &pal);
            state.last_visuals_pal = Some(pal);

            let core = Arc::new(Mutex::new(state));

            #[cfg(windows)]
            let tray = if screenshot_dir.is_none() {
                setup_windows_tray(cc.egui_ctx.clone(), core.clone(), icon_rgba)
            } else {
                None
            };
            let screenshot_runner = screenshot_dir.map(ScreenshotRunner::new);

            Ok(Box::new(SharedxAiApp {
                core,
                options_icon,
                #[cfg(windows)]
                tray,
                #[cfg(windows)]
                last_tray_tooltip: String::new(),
                screenshot_runner,
            }))
        }),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))
}

struct SharedxAiApp {
    core: Arc<Mutex<AppState>>,
    options_icon: Arc<egui::IconData>,
    #[cfg(windows)]
    tray: Option<tray_icon::TrayIcon>,
    #[cfg(windows)]
    last_tray_tooltip: String,
    screenshot_runner: Option<ScreenshotRunner>,
}

impl SharedxAiApp {
    #[cfg(windows)]
    fn sync_tray_tooltip(&mut self) {
        let Some(ref tray) = self.tray else {
            return;
        };
        let next_tip = {
            let g = self.core.lock().unwrap_or_else(|e| e.into_inner());
            let port = g
                .running_server
                .as_ref()
                .map(|s| s.port)
                .unwrap_or(g.config.port);
            if let Some(ref pub_u) = g.public_url {
                format!("{APP_TITLE} — Público ({pub_u})")
            } else if g.is_tunnel_running() {
                format!("{APP_TITLE} — Conectando túnel...")
            } else if g.is_server_running() {
                format!("{APP_TITLE} — Local :{port}")
            } else {
                format!("{APP_TITLE} — Detenido")
            }
        };
        if self.last_tray_tooltip != next_tip {
            self.last_tray_tooltip = next_tip.clone();
            let _ = tray.set_tooltip(Some(&next_tip));
        }
    }
}

impl Drop for SharedxAiApp {
    fn drop(&mut self) {
        if let Ok(mut g) = self.core.lock() {
            g.stop_all();
        }
    }
}

impl eframe::App for SharedxAiApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.core
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .palette()
            .surface
            .to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let is_screenshot_mode = self.screenshot_runner.is_some();

        if let Some(runner) = &mut self.screenshot_runner {
            let mut g = self.core.lock().unwrap_or_else(|e| e.into_inner());
            runner.tick(&mut g, ctx);
        }

        #[cfg(windows)]
        self.sync_tray_tooltip();

        let (
            options_open,
            options_want_focus,
            mut options_target_pos,
            tray_open,
            tray_pos,
            tray_h,
            need_repaint_250,
            root_pal_changed,
        ) = {
            let mut g = self.core.lock().unwrap_or_else(|e| e.into_inner());

            if g.main_want_focus {
                g.main_want_focus = false;
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }

            // Interceptar cierre de ventana del SO para ocultar a la bandeja si está habilitado
            if ctx.input(|i| i.viewport().close_requested()) {
                if !g.should_quit && g.config.minimize_to_tray_on_close {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    g.main_visible = false;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                } else {
                    g.settings_open = false;
                    g.tray_open = false;
                    g.tray_paint_stage = 0;
                    g.stop_all();
                    hide_tray_popup_win32(TRAY_WIN_TITLE);
                    hide_window_win32(OPTIONS_WIN_TITLE);
                }
            }

            if g.poll_events() {
                ctx.request_repaint();
            }

            let need_250 = g.is_server_running()
                || g.is_tunnel_running()
                || g.gist_busy
                || g.installing_provider.is_some()
                || (g.active_tab == AppTab::Shares && g.selected_share_id.is_some())
                || !g.main_visible;

            // Drag & drop: en Compartidos agrega cada carpeta arrastrada como un nuevo shared activo
            let dropped = ctx.input(|i| i.raw.dropped_files.clone());
            for file in dropped {
                let path = file.path();
                let target = if path.is_dir() {
                    path.to_path_buf()
                } else if let Some(parent) = path.parent() {
                    parent.to_path_buf()
                } else {
                    continue;
                };
                if g.active_tab == AppTab::Shares {
                    let allow_dl = g.config.allow_downloads;
                    let _ = g.add_share(target, "", "", allow_dl);
                } else {
                    g.config.last_folder = target.display().to_string();
                    g.config.save();
                    break;
                }
            }

            let pal = g.palette();
            let root_pal_changed = g.last_visuals_pal != Some(pal);
            if root_pal_changed {
                apply_egui_visuals(ctx, &pal);
                g.last_visuals_pal = Some(pal);
            }

            let dwm_key = (pal.is_dark, pal.outline);
            if g.last_dwm_key != Some(dwm_key) {
                apply_win32_dwm_to_title(
                    APP_TITLE,
                    (pal.outline.r(), pal.outline.g(), pal.outline.b()),
                    pal.is_dark,
                );
                g.last_dwm_key = Some(dwm_key);
            }

            if !g.tray_open {
                g.last_dwm_tray_key = None;
                g.tray_paint_stage = 0;
            }

            let want_focus = g.options_want_focus;
            g.options_want_focus = false;
            let th = estimate_tray_height(&g);
            (
                g.settings_open,
                want_focus,
                g.options_target_pos,
                g.tray_open,
                g.tray_pos,
                th,
                need_250,
                root_pal_changed,
            )
        };

        if need_repaint_250 {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        // Ventana independiente de Opciones (modo immediate para sincronizar tema al instante con ROOT)
        if !is_screenshot_mode {
            let opt_id = ViewportId::from_hash_of("sharedxai_options_viewport");
            if options_open && options_target_pos.is_none() {
                let tp = if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
                    Pos2::new(
                        (outer.center().x - OPTIONS_WIN_SIZE[0] * 0.5).max(32.0),
                        (outer.center().y - OPTIONS_WIN_SIZE[1] * 0.5).max(32.0),
                    )
                } else {
                    Pos2::new(240.0, 140.0)
                };
                self.core
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .options_target_pos = Some(tp);
                options_target_pos = Some(tp);
            }

            if options_open {
                let reveal_frames = self
                    .core
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .options_reveal_frames;
                let opt_pos = options_target_pos.unwrap_or(Pos2::new(240.0, 140.0));
                let opt_vb = ViewportBuilder::default()
                    .with_title(OPTIONS_WIN_TITLE)
                    .with_inner_size(OPTIONS_WIN_SIZE)
                    .with_position(opt_pos)
                    .with_visible(reveal_frames == 0)
                    .with_decorations(false)
                    .with_resizable(false)
                    .with_transparent(false)
                    .with_icon(self.options_icon.clone());

                let core_opt = self.core.clone();
                ctx.show_viewport_immediate(opt_id, opt_vb, |ui, _class| {
                    render_options_viewport(&core_opt, ui);
                });

                let mut g = self.core.lock().unwrap_or_else(|e| e.into_inner());
                let pal_now = g.palette();
                if g.last_visuals_pal != Some(pal_now) {
                    apply_egui_visuals(ctx, &pal_now);
                    g.last_visuals_pal = Some(pal_now);
                    let dwm_key = (pal_now.is_dark, pal_now.outline);
                    if g.last_dwm_key != Some(dwm_key) {
                        apply_win32_dwm_to_title(
                            APP_TITLE,
                            (pal_now.outline.r(), pal_now.outline.g(), pal_now.outline.b()),
                            pal_now.is_dark,
                        );
                        g.last_dwm_key = Some(dwm_key);
                    }
                    ctx.request_repaint();
                    if g.tray_open {
                        ctx.request_repaint_of(ViewportId::from_hash_of(TRAY_VIEWPORT_ID));
                    }
                } else if root_pal_changed {
                    ctx.request_repaint_of(opt_id);
                }

                let should_reveal_now = if g.options_reveal_frames > 0 {
                    g.options_reveal_frames -= 1;
                    g.options_want_focus = true;
                    ctx.request_repaint();
                    ctx.request_repaint_of(opt_id);
                    false
                } else {
                    options_want_focus
                };
                drop(g);

                if should_reveal_now {
                    restore_main_window_win32(OPTIONS_WIN_TITLE);
                    ctx.send_viewport_cmd_to(opt_id, ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd_to(opt_id, ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd_to(opt_id, ViewportCommand::Focus);
                }
            } else {
                let mut g = self.core.lock().unwrap_or_else(|e| e.into_inner());
                g.last_dwm_opts_key = None;
                g.last_opts_visuals_pal = None;
                g.options_reveal_frames = 2;
            }

            // Mantener el viewport del menú contextual del tray pre-creado en memoria (sin destello al abrir).
            let tray_id = ViewportId::from_hash_of(TRAY_VIEWPORT_ID);
            let pos = if tray_open {
                tray_pos.unwrap_or(Pos2::new(900.0, 420.0))
            } else {
                Pos2::new(-32000.0, -32000.0)
            };
            let tray_vb = ViewportBuilder::default()
                .with_title(TRAY_WIN_TITLE)
                .with_inner_size([TRAY_POPUP_WIDTH, tray_h])
                .with_position(pos)
                .with_visible(tray_open)
                .with_active(false)
                .with_decorations(false)
                .with_resizable(false)
                .with_transparent(false)
                .with_always_on_top()
                .with_taskbar(false);
            let core_tray = self.core.clone();
            ctx.show_viewport_deferred(tray_id, tray_vb, move |ui, _class| {
                render_tray_viewport(&core_tray, APP_TITLE, TRAY_WIN_TITLE, ui);
            });
            configure_tray_popup_win32(TRAY_WIN_TITLE);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let is_screenshot_mode = self.screenshot_runner.is_some();
        let mut g = self.core.lock().unwrap_or_else(|e| e.into_inner());
        render_main_viewport(&mut g, &ctx, ui, is_screenshot_mode);
    }
}
