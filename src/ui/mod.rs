pub mod icons;
pub mod options;
pub mod screenshots;
pub mod shell;
pub mod state;
pub mod tabs;
pub mod theme;
pub mod tray;
pub mod widgets;

use crate::ui::icons::setup_fonts;
use crate::ui::options::{render_options_viewport, OPTIONS_VIEWPORT_ID, OPTIONS_WIN_TITLE};
use crate::ui::screenshots::ScreenshotRunner;
use crate::ui::shell::render_main_viewport;
use crate::ui::state::{AppState, AppTab};
use crate::ui::theme::{apply_egui_visuals, sync_ui_visuals};
use crate::ui::tray::{
    estimate_tray_height, render_tray_viewport, TRAY_POPUP_WIDTH, TRAY_VIEWPORT_ID,
};
use eframe::egui;
use egui::{Pos2, ViewportBuilder, ViewportCommand, ViewportId};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use studio_ui::platform::{
    configure_tray_popup_win32, current_tray_input_mask_win32, hide_tray_popup_win32,
    restore_main_window_win32, show_tray_popup_at_win32,
};
use studio_ui::{
    apply_win32_dwm_to_title, studio_viewport_builder_with_placement, StudioLang, ToastKind,
    UpdatePollNotice,
};

include!(concat!(env!("OUT_DIR"), "/studio_icons.rs"));

const APP_TITLE: &str = crate::config::APP_NAME;
const TRAY_WIN_TITLE: &str = concat!(crate::app_name!(), " - Tray");

fn build_placeholder_icon_rgba() -> Vec<u8> {
    let w = 32usize;
    let h = 32usize;
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = (fx - 16.0).abs() - 10.0;
            let dy = (fy - 16.0).abs() - 10.0;
            let dist = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - 5.0;
            if dist <= 0.0 {
                let idx = (y * w + x) * 4;
                rgba[idx] = 59;
                rgba[idx + 1] = 130;
                rgba[idx + 2] = 246;
                rgba[idx + 3] = 255;

                let d1 = (fx - 11.0).hypot(fy - 16.0);
                let d2 = (fx - 21.0).hypot(fy - 10.5);
                let d3 = (fx - 21.0).hypot(fy - 21.5);
                if d1 <= 2.6 || d2 <= 2.6 || d3 <= 2.6 {
                    rgba[idx] = 255;
                    rgba[idx + 1] = 255;
                    rgba[idx + 2] = 255;
                }
            }
        }
    }
    rgba
}

#[cfg(windows)]
fn setup_windows_tray(
    ctx: egui::Context,
    core: Arc<Mutex<AppState>>,
    icon_rgba: Vec<u8>,
    icon_w: u32,
    icon_h: u32,
) -> Option<tray_icon::TrayIcon> {
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let icon = Icon::from_rgba(icon_rgba, icon_w, icon_h).ok()?;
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
    let window_icon = APP_ICONS
        .and_then(|set| set.window_icon_data())
        .unwrap_or_else(|| {
            Arc::new(egui::IconData {
                rgba: build_placeholder_icon_rgba(),
                width: 32,
                height: 32,
            })
        });

    #[cfg(windows)]
    let (tray_rgba, tray_w, tray_h) = APP_ICONS
        .and_then(|set| set.tray_icon_rgba())
        .unwrap_or_else(|| (build_placeholder_icon_rgba(), 32, 32));

    let cfg = crate::config::AppConfig::load();
    let viewport = studio_viewport_builder_with_placement(
        APP_TITLE,
        [920.0, 620.0],
        [920.0, 620.0],
        &cfg.window,
    )
    .with_resizable(false)
    .with_visible(initial_visible)
    .with_icon(window_icon);

    let mut native_options = eframe::NativeOptions {
        viewport,
        centered: !cfg.window.has_position(),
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
            if screenshot_dir.is_none() {
                state.updater.start_background_check(&cc.egui_ctx, false);
            }
            let pal = state.palette();
            apply_egui_visuals(&cc.egui_ctx, &pal);
            state.last_visuals_pal = Some(pal);

            let core = Arc::new(Mutex::new(state));

            #[cfg(windows)]
            let tray = if screenshot_dir.is_none() {
                setup_windows_tray(cc.egui_ctx.clone(), core.clone(), tray_rgba, tray_w, tray_h)
            } else {
                None
            };
            let screenshot_runner = screenshot_dir.map(ScreenshotRunner::new);

            Ok(Box::new(SharedxAiApp {
                core,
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
        let g = self.core.lock().unwrap_or_else(|e| e.into_inner());
        g.last_visuals_pal
            .unwrap_or_else(|| g.palette())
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

        let (tray_open, tray_pos, tray_h, need_repaint_250) = {
            let mut g = self.core.lock().unwrap_or_else(|e| e.into_inner());

            if g.main_want_focus {
                g.main_want_focus = false;
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }

            if ctx.input(|i| i.viewport().close_requested()) {
                if !g.should_quit && g.config.minimize_to_tray_on_close {
                    ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                    g.main_visible = false;
                    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                } else {
                    g.options_win.close();
                    g.tray_open = false;
                    g.tray_paint_stage = 0;
                    g.stop_all();
                    hide_tray_popup_win32(TRAY_WIN_TITLE);
                    hide_tray_popup_win32(OPTIONS_WIN_TITLE);
                }
            }

            if g.poll_events() {
                ctx.request_repaint();
            }

            if let Some(notice) = g.updater.poll() {
                match notice {
                    UpdatePollNotice::UpToDate => {
                        g.toast.show(
                            format!("{APP_TITLE} está actualizado"),
                            ToastKind::Success,
                        );
                    }
                    UpdatePollNotice::UpdateFound(ver) => {
                        g.toast.show(
                            format!("Nueva versión disponible: v{ver}"),
                            ToastKind::Info,
                        );
                    }
                    UpdatePollNotice::Error(err) => {
                        g.toast.show(err, ToastKind::Error);
                    }
                }
            }

            let need_250 = g.is_server_running()
                || g.is_tunnel_running()
                || g.active_sync_count() > 0
                || g.active_tab == AppTab::Sync
                || g.gist_busy
                || g.installing_provider.is_some()
                || (g.active_tab == AppTab::Shares && g.selected_share_id.is_some())
                || !g.main_visible;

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

            if let Some(new_mode) = g.pending_theme_mode.take() {
                g.config.theme_mode = new_mode;
                g.config.save();
            }

            let pal = g.palette();
            let visuals_just_changed = g.last_visuals_pal != Some(pal);
            if visuals_just_changed {
                apply_egui_visuals(ctx, &pal);
                g.last_visuals_pal = Some(pal);
                ctx.request_repaint_of(ViewportId::ROOT);
                if g.options_win.open {
                    ctx.request_repaint_of(ViewportId::from_hash_of(OPTIONS_VIEWPORT_ID));
                }
                if g.tray_open {
                    ctx.request_repaint_of(ViewportId::from_hash_of(TRAY_VIEWPORT_ID));
                }
            }

            let dwm_key = (pal.is_dark, pal.surface, pal.outline);
            if g.last_dwm_key != Some(dwm_key) {
                if visuals_just_changed && g.last_dwm_key.is_some() {
                    ctx.request_repaint_of(ViewportId::ROOT);
                } else {
                    apply_win32_dwm_to_title(APP_TITLE, &pal);
                    g.last_dwm_key = Some(dwm_key);
                }
            }

            if !g.tray_open {
                g.last_dwm_tray_key = None;
                g.tray_paint_stage = 0;
            }

            let th = estimate_tray_height(&g);
            (g.tray_open, g.tray_pos, th, need_250)
        };

        if need_repaint_250 {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        if !is_screenshot_mode {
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

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        let g = self.core.lock().unwrap_or_else(|e| e.into_inner());
        g.config.save();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ui.set_style(ctx.global_style());
        let is_screenshot_mode = self.screenshot_runner.is_some();
        {
            let mut g = self.core.lock().unwrap_or_else(|e| e.into_inner());
            if g.main_visible {
                g.config.window.capture_from_ctx(&ctx);
            }
            let pal = g.palette();
            sync_ui_visuals(ui, &pal);
            render_main_viewport(&mut g, &ctx, ui, is_screenshot_mode);
            if !is_screenshot_mode {
                g.updater.render_modal(&ctx, &pal, APP_TITLE, StudioLang::Es);
            }
        }
        if !is_screenshot_mode {
            render_options_viewport(&self.core, &ctx);
        }
    }
}
