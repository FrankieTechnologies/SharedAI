use crate::config::{mask_token, AppConfig};
use crate::core::tunnel::TunnelProvider;
use crate::platform::{apply_win32_dwm_to_title, read_windows_accent_hex};
use crate::ui::icons::{
    paint_custom_icon, paint_glyph, paint_provider_logo, paint_two_line_centered, semibold,
    CustomIcon, Icon,
};
use crate::ui::state::{AppState, CredSection, OptionsTab};
use crate::ui::tab_tunnel::{render_cf_worker_copy_js_btn, render_token_instructions_card};
use crate::ui::theme::{parse_hex_rgb, ThemePalette};
use crate::ui::widgets::{
    paint_chrome_btn, paint_color_hex_chip, paint_divider, setting_toggle_row, small_accent_btn,
    small_secondary_btn, styled_password_input, styled_singleline_input, toggle_switch,
    truncate_text_to_width,
};
use color_picker::{
    render_color_palette_strip, render_hsv_color_popover as cp_render_hsv_color_popover,
    ActionButtonsStyle, CloseButtonStyle, ColorGamut, ColorInfoStyle, ColorPickerAction,
    ColorPickerConfig, ColorPickerFonts, ColorPickerIcons, ColorPickerLabels, ColorPickerPalette,
    ContrastPreviewItems, ContrastStatusStyle, CornerRadiiConfig, InfoFieldsConfig,
    PaletteStripAction, PaletteStripConfig, PaletteStripSource, PanelShape, PickerColorModel,
    PickerIcon, PopoverHorizontalAlign, PopoverVerticalPlacement, RecentsCountMode, RecentsStyle,
    ResetButtonStyle, RgbLayout, StripOrientation, SwatchOutlineMode, SwatchShape, TriggerPosition,
};
use egui::{
    text::LayoutJob, Align, Color32, CornerRadius, FontId, Id, Layout, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, TextFormat, Vec2, ViewportBuilder, ViewportCommand,
    ViewportId,
};
use std::sync::{Arc, Mutex};

pub const OPTIONS_WIN_TITLE: &str = concat!("Opciones de ", crate::app_name!());
pub const OPTIONS_WIN_SIZE: [f32; 2] = [680.0, 468.0];

fn section_header(ui: &mut egui::Ui, pal: &ThemePalette, title: &str) {
    let mut job = LayoutJob::default();
    job.append(
        title,
        0.0,
        TextFormat {
            font_id: semibold(11.5),
            color: pal.on_surface_muted,
            extra_letter_spacing: 0.65,
            ..Default::default()
        },
    );
    ui.label(job);
    ui.add_space(8.0);
}

pub const OPTIONS_VIEWPORT_ID: &str = "sharedxai_options_viewport";

/// Ventana independiente de Opciones (patrón sincronizado de `RenderCV Studio`).
pub fn render_options_viewport(
    core: &Arc<Mutex<AppState>>,
    ctx: &egui::Context,
    icon: &Arc<egui::IconData>,
) {
    let (settings_open, start_visible, cached_pos) = {
        let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
        if !g.settings_open {
            g.last_dwm_opts_key = None;
            g.last_opts_visuals_pal = None;
            g.options_reveal_frames = 0;
            g.options_target_pos = None;
            return;
        }
        (true, g.options_reveal_frames == 0, g.options_target_pos)
    };
    if !settings_open {
        return;
    }

    let opt_id = ViewportId::from_hash_of(OPTIONS_VIEWPORT_ID);

    let target_pos = cached_pos.unwrap_or_else(|| {
        let pos = ctx
            .input(|i| i.viewport().outer_rect)
            .filter(|r| r.width() > 200.0 && r.min.x > -10000.0)
            .map(|outer| {
                Pos2::new(
                    (outer.center().x - OPTIONS_WIN_SIZE[0] * 0.5).max(20.0),
                    (outer.center().y - OPTIONS_WIN_SIZE[1] * 0.5).max(20.0),
                )
            })
            .unwrap_or(Pos2::new(240.0, 140.0));
        core.lock()
            .unwrap_or_else(|e| e.into_inner())
            .options_target_pos = Some(pos);
        pos
    });

    // Crear el viewport oculto mientras winit quita la barra nativa y egui pinta los primeros
    // frames offscreen, evitando cualquier destello en blanco.
    let vb = ViewportBuilder::default()
        .with_title(OPTIONS_WIN_TITLE)
        .with_inner_size(OPTIONS_WIN_SIZE)
        .with_position(target_pos)
        .with_decorations(false)
        .with_resizable(false)
        .with_transparent(false)
        .with_visible(start_visible)
        .with_icon(icon.clone());

    ctx.show_viewport_immediate(opt_id, vb, |ui, _class| {
        let opt_ctx = ui.ctx().clone();
        ui.set_style(opt_ctx.global_style());
        if opt_ctx.input(|i| i.viewport().close_requested()) {
            opt_ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
            g.settings_open = false;
            g.color_picker_state.open = false;
            return;
        }

        let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
        if !g.settings_open {
            return;
        }
        let pal = g.palette();
        let opts_pal_just_changed = g.last_opts_visuals_pal != Some(pal);
        if opts_pal_just_changed {
            g.last_opts_visuals_pal = Some(pal);
        }
        let dwm_key = (pal.is_dark, pal.outline);
        if g.last_dwm_opts_key != Some(dwm_key) {
            if opts_pal_just_changed && g.last_dwm_opts_key.is_some() {
                opt_ctx.request_repaint();
            } else {
                g.last_dwm_opts_key = Some(dwm_key);
                apply_win32_dwm_to_title(
                    OPTIONS_WIN_TITLE,
                    (pal.outline.r(), pal.outline.g(), pal.outline.b()),
                    pal.is_dark,
                );
            }
        }

        let close_clicked = render_options_chrome(&mut g, &opt_ctx, ui, &pal, true);
        if close_clicked {
            g.settings_open = false;
            g.color_picker_state.open = false;
            opt_ctx.request_repaint_of(ViewportId::ROOT);
        }
    });

    let mut g = core.lock().unwrap_or_else(|e| e.into_inner());
    let mut reveal_and_focus = false;
    let mut repaint_more = false;
    if g.options_reveal_frames > 0 {
        g.options_reveal_frames -= 1;
        repaint_more = true;
        if g.options_reveal_frames == 0 {
            g.options_want_focus = false;
            reveal_and_focus = true;
        }
    } else if g.options_want_focus {
        g.options_want_focus = false;
        reveal_and_focus = true;
    }
    drop(g);

    if repaint_more {
        ctx.request_repaint_of(opt_id);
        ctx.request_repaint();
    }
    if reveal_and_focus {
        ctx.send_viewport_cmd_to(opt_id, ViewportCommand::Visible(true));
        ctx.send_viewport_cmd_to(opt_id, ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd_to(opt_id, ViewportCommand::Focus);
    }
}

/// Overlay de respaldo usado únicamente por el capturador headless (`--capture-screenshots`).
pub fn render_settings_screenshot_overlay(
    state: &mut AppState,
    ctx: &egui::Context,
    pal: &ThemePalette,
    body_rect: Rect,
) {
    egui::Area::new(Id::unique("sharedxai_settings_ss_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(body_rect.min)
        .show(ctx, |ui| {
            let _ = ui.allocate_rect(body_rect, Sense::hover());
            ui.painter().rect_filled(
                body_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, 155),
            );
        });

    let modal_size = Vec2::new(OPTIONS_WIN_SIZE[0], OPTIONS_WIN_SIZE[1]);
    let modal_pos = body_rect.center() - modal_size * 0.5;
    egui::Area::new(Id::unique("sharedxai_settings_ss_win"))
        .order(egui::Order::Foreground)
        .fixed_pos(modal_pos)
        .show(ctx, |ui| {
            ui.set_min_size(modal_size);
            ui.set_max_size(modal_size);
            render_options_chrome(state, ctx, ui, pal, false);
        });
}

fn render_options_chrome(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    standalone_viewport: bool,
) -> bool {
    let mut close_clicked = false;
    let frame_radius = if standalone_viewport {
        CornerRadius::ZERO
    } else {
        CornerRadius::same(10)
    };

    egui::Frame::new()
        .fill(pal.surface_card)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(frame_radius)
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.spacing_mut().item_spacing = Vec2::ZERO;

            // Barra superior personalizada de 44 px (idéntica a NFC Bridge)
            let (tb_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::hover());
            ui.painter()
                .rect_filled(tb_rect, frame_radius, pal.surface_card);
            ui.painter().line_segment(
                [tb_rect.left_bottom(), tb_rect.right_bottom()],
                Stroke::new(1.0, pal.outline),
            );

            paint_glyph(
                ui.painter(),
                Pos2::new(tb_rect.left() + 22.0, tb_rect.center().y),
                Icon::SlidersHorizontal,
                17.0,
                pal.accent,
            );
            ui.painter().text(
                Pos2::new(tb_rect.left() + 38.0, tb_rect.center().y),
                egui::Align2::LEFT_CENTER,
                OPTIONS_WIN_TITLE,
                semibold(16.0),
                pal.on_surface,
            );

            let right = tb_rect.right() - 12.0;
            let cy = tb_rect.center().y;
            let close_r = Rect::from_center_size(Pos2::new(right - 14.0, cy), Vec2::splat(28.0));
            let min_r =
                Rect::from_center_size(Pos2::new(close_r.left() - 18.0, cy), Vec2::splat(28.0));
            let drag_rect = Rect::from_min_max(
                tb_rect.min,
                Pos2::new(min_r.left() - 6.0, tb_rect.bottom()),
            );
            let tb_resp = ui.interact(drag_rect, Id::unique("opt_tb_drag"), Sense::drag());
            let min_resp = ui.interact(min_r, Id::unique("opt_min"), Sense::click());
            let close_resp = ui.interact(close_r, Id::unique("opt_close"), Sense::click());

            if standalone_viewport && tb_resp.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            paint_chrome_btn(ui.painter(), min_r, &min_resp, Icon::Minus, false, pal);
            paint_chrome_btn(ui.painter(), close_r, &close_resp, Icon::X, true, pal);
            if standalone_viewport && min_resp.clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
            if close_resp.clicked() {
                close_clicked = true;
            }

            let body_h = ui.available_height();
            let compact_now = state.options_sidebar_compact;
            let t_anim =
                ctx.animate_bool_with_time(Id::unique("sharedxai_opts_sb_anim"), compact_now, 0.16);
            let sb_w = egui::lerp(196.0..=52.0, t_anim);

            ui.horizontal_top(|ui| {
                // Sidebar colapsable de opciones (52 px compacta ↔ 196 px expandida)
                ui.allocate_ui_with_layout(
                    Vec2::new(sb_w, body_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        let sb_rect = ui.available_rect_before_wrap();
                        ui.painter()
                            .rect_filled(sb_rect, CornerRadius::ZERO, pal.surface);
                        ui.painter().line_segment(
                            [sb_rect.right_top(), sb_rect.right_bottom()],
                            Stroke::new(1.0, pal.outline),
                        );
                        ui.set_clip_rect(sb_rect);

                        egui::Frame::new().inner_margin(Margin::same(8)).show(ui, |ui| {
                            let tog_rect =
                                Rect::from_min_size(ui.cursor().min, Vec2::new(36.0, 32.0));
                            let tog_resp = ui.allocate_rect(tog_rect, Sense::click());
                            if tog_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                ui.painter().rect_filled(
                                    tog_rect,
                                    CornerRadius::same(8),
                                    pal.surface_elevated,
                                );
                            }
                            paint_glyph(
                                ui.painter(),
                                tog_rect.center(),
                                if compact_now {
                                    Icon::ChevronRight
                                } else {
                                    Icon::PanelLeftClose
                                },
                                18.0,
                                pal.on_surface_muted,
                            );
                            if tog_resp.clicked() {
                                state.options_sidebar_compact = !state.options_sidebar_compact;
                                state.config.options_sidebar_compact =
                                    state.options_sidebar_compact;
                                state.config.save();
                            }

                            ui.add_space(6.0);

                            let nav_items = [
                                (OptionsTab::Appearance, Icon::Palette, "Apariencia"),
                                (OptionsTab::System, Icon::Settings, "Sistema"),
                                (OptionsTab::Exclusions, Icon::Code, "Tokens y Filtros"),
                                (OptionsTab::About, Icon::Info, "Acerca de"),
                            ];

                            for (tab_id, ic, lbl) in nav_items {
                                let selected = state.options_tab == tab_id;
                                let btn_rect = Rect::from_min_size(
                                    ui.cursor().min,
                                    Vec2::new((sb_w - 16.0).max(36.0), 36.0),
                                );
                                let resp = ui.allocate_rect(btn_rect, Sense::click());
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let (bg, border, fg) = if selected {
                                    (pal.accent_soft, pal.accent_border, pal.accent_on_soft)
                                } else if resp.hovered() {
                                    (pal.surface_elevated, Color32::TRANSPARENT, pal.on_surface)
                                } else {
                                    (
                                        Color32::TRANSPARENT,
                                        Color32::TRANSPARENT,
                                        pal.on_surface_muted,
                                    )
                                };
                                ui.painter().rect(
                                    btn_rect,
                                    CornerRadius::same(8),
                                    bg,
                                    Stroke::new(1.0, border),
                                    StrokeKind::Inside,
                                );
                                paint_glyph(
                                    ui.painter(),
                                    Pos2::new(btn_rect.left() + 18.0, btn_rect.center().y),
                                    ic,
                                    18.0,
                                    fg,
                                );

                                let label_alpha = (1.0 - t_anim * 1.4).clamp(0.0, 1.0);
                                if label_alpha > 0.02 {
                                    ui.painter().text(
                                        Pos2::new(btn_rect.left() + 36.0, btn_rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        lbl,
                                        semibold(12.5),
                                        fg.gamma_multiply(label_alpha),
                                    );
                                }
                                if resp.clicked() {
                                    state.options_tab = tab_id;
                                    state.color_picker_state.open = false;
                                }
                                if compact_now {
                                    resp.on_hover_text(lbl);
                                }
                                ui.add_space(4.0);
                            }
                        });
                    },
                );

                // Panel derecho con scroll
                let content_w = ui.available_width().max(200.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(content_w, body_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        egui::Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            egui::ScrollArea::vertical()
                                .id_salt("sharedxai_opts_content_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| match state.options_tab {
                                    OptionsTab::Appearance => {
                                        render_appearance_section(state, ui, pal);
                                    }
                                    OptionsTab::System => {
                                        render_system_section(state, ui, pal);
                                    }
                                    OptionsTab::Exclusions => {
                                        render_exclusions_section(state, ui, pal);
                                    }
                                    OptionsTab::About => {
                                        render_about_section(ui, pal);
                                    }
                                });
                        });
                    },
                );
            });

            render_hsv_color_popover(state, ui, pal);
        });

    close_clicked
}

fn render_appearance_section(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    section_header(ui, pal, "APARIENCIA");

    let win_hex = read_windows_accent_hex();
    let win_acc_on = state.config.use_windows_accent;

    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            // 1. Tema con control segmentado (Claro · Oscuro · Sistema)
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Tema")
                        .font(semibold(14.0))
                        .color(pal.on_surface),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    egui::Frame::new()
                        .fill(pal.surface)
                        .stroke(Stroke::new(1.0, pal.outline))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let choices = [
                                    ("system", Icon::Contrast, "Sistema"),
                                    ("dark", Icon::Moon, "Oscuro"),
                                    ("light", Icon::Sun, "Claro"),
                                ];
                                for (mode_k, ic, lbl) in choices {
                                    let active = state.config.theme_mode == mode_k;
                                    let fg = if active {
                                        pal.on_accent
                                    } else {
                                        pal.on_surface_muted
                                    };
                                    let lbl_gal = ui.painter().layout_no_wrap(
                                        lbl.to_string(),
                                        FontId::proportional(11.0),
                                        fg,
                                    );
                                    let w = (lbl_gal.size().x + 34.0).max(66.0);
                                    let (r, resp) =
                                        ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
                                    if resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if active {
                                        ui.painter().rect_filled(
                                            r,
                                            CornerRadius::same(8),
                                            pal.accent,
                                        );
                                    }
                                    paint_glyph(
                                        ui.painter(),
                                        Pos2::new(r.left() + 14.0, r.center().y),
                                        ic,
                                        14.0,
                                        fg,
                                    );
                                    ui.painter().galley(
                                        Pos2::new(
                                            r.left() + 24.0,
                                            r.center().y - lbl_gal.size().y * 0.5,
                                        ),
                                        lbl_gal,
                                        fg,
                                    );
                                    if resp.clicked() && state.config.theme_mode != mode_k {
                                        // Diferir el cambio al inicio del siguiente frame de ROOT para que
                                        // ambas ventanas y scrollbars cambien al mismo tiempo.
                                        state.pending_theme_mode = Some(mode_k.to_string());
                                        ui.ctx().request_repaint_of(ViewportId::ROOT);
                                        ui.ctx().request_repaint();
                                    }
                                }
                            });
                        });
                });
            });

            ui.add_space(10.0);
            paint_divider(ui, pal);
            ui.add_space(10.0);

            // 2. Color de acento de Windows (chip hex + switch)
            let row_w = ui.available_width();
            let mut toggle_win_acc = false;
            ui.allocate_ui_with_layout(
                Vec2::new(row_w, 36.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new("Color de acento de Windows")
                                .font(semibold(13.5))
                                .color(pal.on_surface),
                        );
                        ui.label(
                            RichText::new("Usa automáticamente el acento del sistema")
                                .size(11.5)
                                .color(pal.on_surface_muted),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, pal, win_acc_on, "Usar color de acento de Windows") {
                            toggle_win_acc = true;
                        }
                        ui.add_space(8.0);
                        let (wr, wg, wb) = parse_hex_rgb(&win_hex);
                        paint_color_hex_chip(ui, pal, Color32::from_rgb(wr, wg, wb), &win_hex);
                    });
                },
            );
            if toggle_win_acc {
                state.config.use_windows_accent = !state.config.use_windows_accent;
                state.config.save();
                ui.ctx().request_repaint_of(ViewportId::ROOT);
                ui.ctx().request_repaint();
            }

            ui.add_space(10.0);
            paint_divider(ui, pal);
            ui.add_space(10.0);

            // 3. Color personalizado (PaletteStripConfig del componente color-picker con ícono Lucide)
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Color personalizado")
                        .size(12.5)
                        .color(pal.on_surface_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.horizontal(|ui| {
                        let strip_config = PaletteStripConfig {
                            source: PaletteStripSource::Presets(vec![
                                "#3B82F6".to_string(),
                                "#EF4444".to_string(),
                                "#10B981".to_string(),
                                "#8B5CF6".to_string(),
                                "#EC4899".to_string(),
                                "#F59E0B".to_string(),
                            ]),
                            max_items: 6,
                            orientation: StripOrientation::Horizontal,
                            trigger_position: TriggerPosition::End,
                            trigger_icon: PickerIcon::font_glyph(Icon::Pipette.unicode(), Some("icons")),
                            item_size: 26.0,
                            spacing: 6.0,
                            item_shape: SwatchShape::Circle,
                            corner_radius: 8,
                            outline: SwatchOutlineMode::OnLowContrast,
                            active_tint: !win_acc_on,
                        };
                        let cp_pal = to_color_picker_palette(pal);
                        let cur_hex = if win_acc_on {
                            ""
                        } else {
                            state.config.custom_accent_hex.as_str()
                        };
                        match render_color_palette_strip(
                            ui,
                            &cp_pal,
                            cur_hex,
                            &strip_config,
                            &mut state.color_picker_state,
                        ) {
                            PaletteStripAction::Selected(hex) => {
                                state.config.use_windows_accent = false;
                                state.config.custom_accent_hex = hex.clone();
                                state.accent_hex_buf = hex;
                                state.color_picker_state.open = false;
                                state.config.save();
                                ui.ctx().request_repaint_of(ViewportId::ROOT);
                                ui.ctx().request_repaint();
                            }
                            PaletteStripAction::TogglePicker(_) => {
                                if state.color_picker_state.open {
                                    state
                                        .color_picker_state
                                        .load_hex(&state.config.custom_accent_hex);
                                }
                            }
                            PaletteStripAction::None => {}
                        }
                    });
                });
            });
        });
}

fn render_system_section(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    section_header(ui, pal, "INICIO Y SEGUNDO PLANO");
    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if setting_toggle_row(
                ui,
                pal,
                "Abrir en segundo plano al iniciar Windows",
                "Inicia minimizado en la bandeja del sistema y activa los shareds con Auto-iniciar.",
                state.autostart_enabled,
            ) {
                let next = !state.autostart_enabled;
                state.set_autostart(next);
            }
            ui.add_space(10.0);
            paint_divider(ui, pal);
            ui.add_space(10.0);
            if setting_toggle_row(
                ui,
                pal,
                "Minimizar a la bandeja al cerrar",
                "Al pulsar × la ventana se oculta y los shareds siguen activos en segundo plano.",
                state.config.minimize_to_tray_on_close,
            ) {
                state.config.minimize_to_tray_on_close = !state.config.minimize_to_tray_on_close;
                state.config.save();
            }
        });

    ui.add_space(16.0);
    section_header(ui, pal, "CACHÉ DE SINCRONIZACIÓN");
    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new("Ruta por defecto del caché de Sync")
                    .font(semibold(12.5))
                    .color(pal.on_surface),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(
                    "Carpeta base donde se guardará el caché local de los nuevos discos sincronizados.",
                )
                .size(11.0)
                .color(pal.on_surface_muted),
            );
            ui.add_space(8.0);

            let has_custom = !state.config.sync_cache_dir.trim().is_empty();
            let default_hint = AppConfig::sync_cache_root().display().to_string();
            let btns_w = if has_custom { 72.0 } else { 36.0 };
            let inp_w = (ui.available_width() - btns_w).max(160.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if styled_singleline_input(
                    ui,
                    pal,
                    &mut state.config.sync_cache_dir,
                    inp_w,
                    26.0,
                    &default_hint,
                )
                .changed()
                {
                    state.config.save();
                }

                if accent_icon_btn(ui, pal, Icon::FolderOpen, "Elegir carpeta", 30.0, 26.0) {
                    let cur = state.config.resolved_sync_cache_root();
                    let mut dlg = rfd::FileDialog::new();
                    if cur.exists() {
                        dlg = dlg.set_directory(&cur);
                    }
                    if let Some(dir) = dlg.pick_folder() {
                        state.config.sync_cache_dir = dir.display().to_string();
                        state.config.save();
                    }
                }

                if has_custom
                    && secondary_icon_box_btn(
                        ui,
                        pal,
                        Icon::RotateCcw,
                        "Restablecer ruta por defecto",
                        false,
                    )
                {
                    state.config.sync_cache_dir.clear();
                    state.config.save();
                }
            });
        });
}

enum TokenRowAction {
    None,
    Save(String),
    Clear,
}

fn accent_icon_btn(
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
    ui.painter().rect_filled(
        r,
        CornerRadius::same(8),
        if resp.hovered() {
            pal.accent.gamma_multiply(0.92)
        } else {
            pal.accent
        },
    );
    paint_glyph(ui.painter(), r.center(), icon, 15.0, pal.on_accent);
    resp.on_hover_text(tip).clicked()
}

fn secondary_icon_box_btn(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    icon: Icon,
    tip: &str,
    danger: bool,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(30.0, 26.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let (bg, border, fg) = if danger {
        (
            pal.red_soft,
            pal.red_border,
            pal.red_disconnect,
        )
    } else if resp.hovered() {
        (pal.surface_elevated, pal.accent_border, pal.accent)
    } else {
        (pal.surface_elevated, pal.outline, pal.on_surface_muted)
    };
    ui.painter().rect(
        r,
        CornerRadius::same(7),
        bg,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    paint_glyph(ui.painter(), r.center(), icon, 14.0, fg);
    resp.on_hover_text(tip).clicked()
}

fn secondary_custom_icon_box_btn(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    icon: CustomIcon,
    tip: &str,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(30.0, 26.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let (border, fg) = if resp.hovered() {
        (pal.accent_border, pal.accent)
    } else {
        (pal.outline, pal.on_surface_muted)
    };
    ui.painter().rect(
        r,
        CornerRadius::same(7),
        pal.surface_elevated,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    paint_custom_icon(ui, r.center(), 14.5, icon, fg);
    resp.on_hover_text(tip).clicked()
}

#[allow(clippy::too_many_arguments)]
fn render_masked_token_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    title: &str,
    hint: &str,
    current_val: &str,
    system_hint: Option<&str>,
    editing: &mut bool,
    new_buf: &mut String,
) -> TokenRowAction {
    let mut action = TokenRowAction::None;
    let has_token = !current_val.trim().is_empty();

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                RichText::new(title)
                    .font(semibold(13.0))
                    .color(pal.on_surface),
            );
            let (status_text, status_color) = if has_token {
                (mask_token(current_val), pal.on_surface_muted)
            } else if let Some(sys) = system_hint {
                (sys.to_string(), pal.on_surface_muted)
            } else {
                (mask_token(current_val), pal.outline_variant)
            };
            ui.label(
                RichText::new(status_text)
                    .monospace()
                    .size(11.5)
                    .color(status_color),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if has_token {
                if secondary_icon_box_btn(ui, pal, Icon::Trash, "Borrar", true) {
                    *editing = false;
                    new_buf.clear();
                    action = TokenRowAction::Clear;
                }
                ui.add_space(6.0);
            }
            let toggle_clicked = if *editing {
                secondary_icon_box_btn(ui, pal, Icon::X, "Cancelar", false)
            } else if has_token {
                secondary_icon_box_btn(ui, pal, Icon::SquarePen, "Cambiar", false)
            } else {
                secondary_custom_icon_box_btn(ui, pal, CustomIcon::KeyRoundPlus, "Agregar")
            };
            if toggle_clicked {
                *editing = !*editing;
                new_buf.clear();
            }
        });
    });

    if *editing {
        ui.add_space(8.0);
        let row_w = ui.available_width();
        let save_w = 34.0;
        let gap = 6.0;
        let input_w = (row_w - save_w - gap).max(120.0);
        ui.horizontal(|ui| {
            styled_password_input(ui, pal, new_buf, input_w, 30.0, hint);
            ui.add_space(gap);
            if accent_icon_btn(ui, pal, Icon::Save, "Guardar", save_w, 30.0) {
                let clean = new_buf.trim().to_string();
                if !clean.is_empty() {
                    *editing = false;
                    new_buf.clear();
                    action = TokenRowAction::Save(clean);
                }
            }
        });
    }

    action
}

#[allow(clippy::too_many_arguments)]
fn render_cred_accordion_header(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    title: &str,
    status: &str,
    configured: bool,
    expanded: bool,
    is_first: bool,
    is_last: bool,
) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 42.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let row_radius = CornerRadius {
        nw: if is_first { 10 } else { 0 },
        ne: if is_first { 10 } else { 0 },
        sw: if is_last && !expanded { 10 } else { 0 },
        se: if is_last && !expanded { 10 } else { 0 },
    };
    if expanded {
        ui.painter()
            .rect_filled(rect, row_radius, pal.accent_card_bg);
        let bar_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 1.0, rect.top() + 8.0),
            Pos2::new(rect.left() + 4.0, rect.bottom() - 8.0),
        );
        ui.painter()
            .rect_filled(bar_rect, CornerRadius::same(2), pal.accent);
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, row_radius, pal.surface_elevated);
    }
    if !is_first {
        ui.painter().line_segment(
            [
                Pos2::new(rect.left() + 1.0, rect.top()),
                Pos2::new(rect.right() - 1.0, rect.top()),
            ],
            Stroke::new(1.0, pal.outline),
        );
    }
    ui.painter().circle_filled(
        Pos2::new(rect.left() + 16.0, rect.center().y),
        3.5,
        if configured {
            pal.led_green
        } else {
            pal.outline_variant
        },
    );
    ui.painter().text(
        Pos2::new(rect.left() + 28.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        semibold(12.5),
        pal.on_surface,
    );
    paint_glyph(
        ui.painter(),
        Pos2::new(rect.right() - 16.0, rect.center().y),
        if expanded {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        },
        14.0,
        if expanded || resp.hovered() {
            pal.accent_on_soft
        } else {
            pal.on_surface_muted
        },
    );
    ui.painter().text(
        Pos2::new(rect.right() - 32.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        status,
        FontId::proportional(11.0),
        if configured {
            pal.led_green
        } else {
            pal.on_surface_muted
        },
    );
    resp.clicked()
}

fn render_cred_accordion_body(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    w: f32,
    is_last: bool,
    add_contents: impl FnOnce(&mut egui::Ui, f32),
) {
    let radius = CornerRadius {
        nw: 0,
        ne: 0,
        sw: if is_last { 10 } else { 0 },
        se: if is_last { 10 } else { 0 },
    };
    let inner_w = (w - 28.0).max(120.0);
    let resp = egui::Frame::new()
        .fill(pal.surface)
        .corner_radius(radius)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(inner_w);
            add_contents(ui, inner_w);
        });
    let r = resp.response.rect;
    ui.painter().line_segment(
        [
            Pos2::new(r.left() + 1.0, r.top()),
            Pos2::new(r.right() - 1.0, r.top()),
        ],
        Stroke::new(1.0, pal.outline),
    );
}

fn render_exposure_options_section(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    let w = ui.available_width();
    ui.horizontal(|ui| {
        ui.set_width(w);
        let mut job = LayoutJob::default();
        job.append(
            "OPCIONES DE EXPOSICIÓN",
            0.0,
            TextFormat {
                font_id: semibold(11.5),
                color: pal.on_surface_muted,
                extra_letter_spacing: 0.65,
                ..Default::default()
            },
        );
        ui.label(job);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let active = state.exposure_reorder_mode;
            let (btn_r, btn_resp) =
                ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
            if btn_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let (bg, border, fg) = if active {
                (pal.accent_soft, pal.accent_border, pal.accent_on_soft)
            } else if btn_resp.hovered() {
                (pal.surface_elevated, pal.outline, pal.on_surface)
            } else {
                (Color32::TRANSPARENT, Color32::TRANSPARENT, pal.on_surface_muted)
            };
            if bg != Color32::TRANSPARENT || border != Color32::TRANSPARENT {
                ui.painter().rect(
                    btn_r,
                    CornerRadius::same(6),
                    bg,
                    Stroke::new(1.0, border),
                    StrokeKind::Inside,
                );
            }
            paint_glyph(ui.painter(), btn_r.center(), Icon::Settings2, 14.0, fg);
            let tip = if active {
                "Terminar reordenamiento"
            } else {
                "Reordenar tipos de conexión"
            };
            if btn_resp.on_hover_text(tip).clicked() {
                state.exposure_reorder_mode = !state.exposure_reorder_mode;
                if !state.exposure_reorder_mode {
                    state.dragging_provider_idx = None;
                }
            }
        });
    });
    ui.add_space(6.0);

    let mut toggle_shared: Option<&'static str> = None;
    let mut toggle_mcp: Option<&'static str> = None;
    let reorder_mode = state.exposure_reorder_mode;
    let ordered = state.config.ordered_providers();
    let mut row_rects: Vec<Rect> = Vec::with_capacity(ordered.len());

    let list_resp = egui::Frame::new()
        .fill(pal.surface_card)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::ZERO)
        .show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing = Vec2::ZERO;

            let total = ordered.len();
            for (idx, provider) in ordered.iter().copied().enumerate() {
                let is_first = idx == 0;
                let is_last = idx + 1 == total;
                let pid = provider.id();
                let shared_on = state.config.is_provider_enabled_for_shared(pid);
                let mcp_on = state.config.is_provider_enabled_for_mcp(pid);
                let any_on = shared_on || mcp_on;
                let is_dragging = reorder_mode && state.dragging_provider_idx == Some(idx);

                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 48.0), Sense::hover());
                row_rects.push(rect);
                let row_radius = CornerRadius {
                    nw: if is_first { 10 } else { 0 },
                    ne: if is_first { 10 } else { 0 },
                    sw: if is_last { 10 } else { 0 },
                    se: if is_last { 10 } else { 0 },
                };
                if is_dragging {
                    ui.painter().rect(
                        rect,
                        row_radius,
                        pal.accent_soft,
                        Stroke::new(1.0, pal.accent_border),
                        StrokeKind::Inside,
                    );
                } else if resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, row_radius, pal.surface_elevated);
                }
                if !is_first && !is_dragging {
                    ui.painter().line_segment(
                        [
                            Pos2::new(rect.left() + 1.0, rect.top()),
                            Pos2::new(rect.right() - 1.0, rect.top()),
                        ],
                        Stroke::new(1.0, pal.outline),
                    );
                }

                let left_shift = if reorder_mode { 18.0 } else { 0.0 };
                if reorder_mode {
                    let drag_zone = Rect::from_min_max(
                        rect.min,
                        Pos2::new((rect.right() - 82.0).max(rect.left() + 40.0), rect.max.y),
                    );
                    let drag_resp = ui.interact(
                        drag_zone,
                        ui.scope_id().with(("exp_drag", pid)),
                        Sense::drag(),
                    );
                    if drag_resp.drag_started() {
                        state.dragging_provider_idx = Some(idx);
                    }
                    if state.dragging_provider_idx == Some(idx) {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    } else if drag_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                    paint_glyph(
                        ui.painter(),
                        Pos2::new(rect.left() + 14.0, rect.center().y),
                        Icon::GripVertical,
                        14.5,
                        if is_dragging || drag_resp.hovered() {
                            pal.accent_on_soft
                        } else {
                            pal.on_surface_muted
                        },
                    );
                }

                paint_provider_logo(
                    ui,
                    Pos2::new(rect.left() + 22.0 + left_shift, rect.center().y),
                    18.0,
                    provider,
                    if any_on {
                        pal.accent
                    } else {
                        pal.outline_variant
                    },
                );

                let max_txt_w = (rect.width() - 126.0 - left_shift).max(60.0);
                let title_trunc = truncate_text_to_width(
                    ui.painter(),
                    provider.label(),
                    semibold(12.5),
                    max_txt_w,
                );
                let sub_trunc = truncate_text_to_width(
                    ui.painter(),
                    provider.subtitle(),
                    FontId::proportional(10.5),
                    max_txt_w,
                );
                paint_two_line_centered(
                    ui.painter(),
                    rect.left() + 42.0 + left_shift,
                    rect.center().y,
                    &title_trunc,
                    semibold(12.5),
                    if any_on {
                        pal.on_surface
                    } else {
                        pal.on_surface_muted
                    },
                    &sub_trunc,
                    FontId::proportional(10.5),
                    pal.on_surface_muted,
                    4.0,
                );

                let mcp_rect = Rect::from_center_size(
                    Pos2::new(rect.right() - 24.0, rect.center().y),
                    Vec2::new(30.0, 26.0),
                );
                let shared_rect = Rect::from_center_size(
                    Pos2::new(rect.right() - 60.0, rect.center().y),
                    Vec2::new(30.0, 26.0),
                );

                // Botón Shared (FolderNetwork / FolderNetworkOff en rojo)
                let shared_resp = ui.interact(
                    shared_rect,
                    ui.scope_id().with(("exp_shared", pid)),
                    Sense::click(),
                );
                if shared_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let (s_bg, s_border, s_fg) = if shared_on {
                    (
                        if shared_resp.hovered() {
                            pal.accent_soft
                        } else {
                            pal.surface_elevated
                        },
                        if shared_resp.hovered() {
                            pal.accent_border
                        } else {
                            pal.outline
                        },
                        pal.accent_on_soft,
                    )
                } else {
                    (pal.red_soft, pal.red_border, pal.red_disconnect)
                };
                ui.painter().rect(
                    shared_rect,
                    CornerRadius::same(7),
                    s_bg,
                    Stroke::new(1.0, s_border),
                    StrokeKind::Inside,
                );
                if shared_on {
                    paint_glyph(
                        ui.painter(),
                        shared_rect.center(),
                        Icon::FolderNetwork,
                        14.5,
                        s_fg,
                    );
                } else {
                    paint_custom_icon(
                        ui,
                        shared_rect.center(),
                        14.5,
                        CustomIcon::FolderNetworkOff,
                        s_fg,
                    );
                }
                let shared_tip = if shared_on {
                    "Visible en Shared (clic para ocultar)"
                } else {
                    "Oculto en Shared (clic para mostrar)"
                };
                if shared_resp.on_hover_text(shared_tip).clicked() {
                    toggle_shared = Some(pid);
                }

                // Botón MCP (Plug / PlugOff en rojo)
                let mcp_resp = ui.interact(
                    mcp_rect,
                    ui.scope_id().with(("exp_mcp", pid)),
                    Sense::click(),
                );
                if mcp_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let (m_bg, m_border, m_fg) = if mcp_on {
                    (
                        if mcp_resp.hovered() {
                            pal.accent_soft
                        } else {
                            pal.surface_elevated
                        },
                        if mcp_resp.hovered() {
                            pal.accent_border
                        } else {
                            pal.outline
                        },
                        pal.accent_on_soft,
                    )
                } else {
                    (pal.red_soft, pal.red_border, pal.red_disconnect)
                };
                ui.painter().rect(
                    mcp_rect,
                    CornerRadius::same(7),
                    m_bg,
                    Stroke::new(1.0, m_border),
                    StrokeKind::Inside,
                );
                if mcp_on {
                    paint_glyph(ui.painter(), mcp_rect.center(), Icon::Plug, 14.5, m_fg);
                } else {
                    paint_custom_icon(ui, mcp_rect.center(), 14.5, CustomIcon::PlugOff, m_fg);
                }
                let mcp_tip = if mcp_on {
                    "Visible en MCP (clic para ocultar)"
                } else {
                    "Oculto en MCP (clic para mostrar)"
                };
                if mcp_resp.on_hover_text(mcp_tip).clicked() {
                    toggle_mcp = Some(pid);
                }
            }
        });

    ui.painter().rect_stroke(
        list_resp.response.rect,
        CornerRadius::same(10),
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );

    if let Some(drag_idx) = state.dragging_provider_idx {
        let still_down = ui.ctx().input(|i| i.pointer.any_down());
        if !still_down || !reorder_mode {
            state.dragging_provider_idx = None;
        } else if let Some(pos) = ui.ctx().input(|i| i.pointer.interact_pos()) {
            if let Some(target_idx) = row_rects
                .iter()
                .position(|r| pos.y >= r.top() && pos.y <= r.bottom())
            {
                if target_idx != drag_idx {
                    state.config.move_provider_order(drag_idx, target_idx);
                    state.dragging_provider_idx = Some(target_idx);
                }
            }
        }
    }

    if let Some(pid) = toggle_shared {
        state.config.toggle_provider_for_shared(pid);
    }
    if let Some(pid) = toggle_mcp {
        state.config.toggle_provider_for_mcp(pid);
    }
}

fn render_instructions_expander(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    expanded_slot: &mut Option<CredSection>,
    section: CredSection,
    title: &str,
    steps: &[&str],
    link: Option<(&str, &str)>,
) {
    ui.add_space(8.0);
    let is_open = *expanded_slot == Some(section);
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let bg = if is_open {
        pal.surface_card
    } else if resp.hovered() {
        pal.surface_elevated
    } else {
        Color32::TRANSPARENT
    };
    let border = if is_open || resp.hovered() {
        pal.outline
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT || border != Color32::TRANSPARENT {
        ui.painter().rect(
            rect,
            CornerRadius::same(7),
            bg,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
    }
    let fg = if is_open || resp.hovered() {
        pal.accent_on_soft
    } else {
        pal.on_surface_muted
    };
    paint_glyph(
        ui.painter(),
        Pos2::new(rect.left() + 12.0, rect.center().y),
        Icon::Info,
        13.5,
        fg,
    );
    ui.painter().text(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        if is_open {
            "Ocultar instrucciones"
        } else {
            "Ver instrucciones de configuración"
        },
        semibold(11.5),
        fg,
    );
    paint_glyph(
        ui.painter(),
        Pos2::new(rect.right() - 12.0, rect.center().y),
        if is_open {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        },
        13.5,
        fg,
    );
    if resp.clicked() {
        *expanded_slot = if is_open { None } else { Some(section) };
    }
    if *expanded_slot == Some(section) {
        ui.add_space(6.0);
        render_token_instructions_card(ui, pal, title, steps, link);
    }
}

fn render_exclusions_section(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    section_header(ui, pal, "TOKENS Y CREDENCIALES");
    let w = ui.available_width();

    let list_resp = egui::Frame::new()
        .fill(pal.surface_card)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::ZERO)
        .show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing = Vec2::ZERO;

            // 1. GitHub Gist
            let gh_cfg = !state.github_token_buf.trim().is_empty();
            let gh_open = state.expanded_cred_section == Some(CredSection::GitHubGist);
            if render_cred_accordion_header(
                ui,
                pal,
                "GitHub Gist",
                if gh_cfg { "Configurado" } else { "Sin configurar" },
                gh_cfg,
                gh_open,
                true,
                false,
            ) {
                state.expanded_cred_section = if gh_open {
                    None
                } else {
                    Some(CredSection::GitHubGist)
                };
            }
            if state.expanded_cred_section == Some(CredSection::GitHubGist) {
                render_cred_accordion_body(ui, pal, w, false, |ui, _bw| {
                    let gh_cur = state.github_token_buf.clone();
                    match render_masked_token_row(
                        ui,
                        pal,
                        "Token de GitHub Gist",
                        "Pega tu nuevo token (permiso 'gist')",
                        &gh_cur,
                        None,
                        &mut state.editing_github_token,
                        &mut state.new_github_token_buf,
                    ) {
                        TokenRowAction::Save(tok) => {
                            let _ = AppConfig::save_github_token(&tok);
                            state.github_token_buf = tok;
                        }
                        TokenRowAction::Clear => {
                            let _ = AppConfig::save_github_token("");
                            state.github_token_buf.clear();
                        }
                        TokenRowAction::None => {}
                    }
                    render_instructions_expander(
                        ui,
                        pal,
                        &mut state.expanded_cred_instructions,
                        CredSection::GitHubGist,
                        "Cómo obtener un Token de GitHub Gist",
                        &[
                            "1. Entra a github.com/settings/tokens y genera un Personal access token (classic).",
                            "2. Marca únicamente el permiso 'gist' y confirma la creación.",
                            "3. Copia el token generado (empieza por ghp_...) y pégalo arriba.",
                        ],
                        Some(("github.com/settings/tokens", "https://github.com/settings/tokens")),
                    );
                });
            }

            // 2. Cloudflare Named Tunnel
            let cf_cfg = !state.config.cf_named_token.trim().is_empty();
            let cf_open = state.expanded_cred_section == Some(CredSection::CloudflareNamed);
            let cf_status = if cf_cfg && !state.config.cf_named_domain.trim().is_empty() {
                "Token + dominio"
            } else if cf_cfg {
                "Falta dominio"
            } else {
                "Sin configurar"
            };
            if render_cred_accordion_header(
                ui,
                pal,
                "Cloudflare Named Tunnel",
                cf_status,
                cf_cfg && !state.config.cf_named_domain.trim().is_empty(),
                cf_open,
                false,
                false,
            ) {
                state.expanded_cred_section = if cf_open {
                    None
                } else {
                    Some(CredSection::CloudflareNamed)
                };
            }
            if state.expanded_cred_section == Some(CredSection::CloudflareNamed) {
                render_cred_accordion_body(ui, pal, w, false, |ui, bw| {
                    let cf_cur = state.config.cf_named_token.clone();
                    match render_masked_token_row(
                        ui,
                        pal,
                        "Token de Cloudflare Named Tunnel",
                        "Token o nombre de túnel de cloudflared",
                        &cf_cur,
                        None,
                        &mut state.editing_cf_token,
                        &mut state.new_cf_token_buf,
                    ) {
                        TokenRowAction::Save(tok) => {
                            state.config.cf_named_token = tok.clone();
                            state.cf_named_buf = tok;
                            state.config.save();
                        }
                        TokenRowAction::Clear => {
                            state.config.cf_named_token.clear();
                            state.cf_named_buf.clear();
                            state.config.save();
                        }
                        TokenRowAction::None => {}
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Dominio público (Public Hostname configurado en Zero Trust)")
                            .size(11.5)
                            .color(pal.on_surface_muted),
                    );
                    ui.add_space(4.0);
                    if styled_singleline_input(
                        ui,
                        pal,
                        &mut state.cf_named_domain_buf,
                        bw,
                        30.0,
                        "Ej: share.tudominio.com",
                    )
                    .changed()
                    {
                        state.config.cf_named_domain = state.cf_named_domain_buf.trim().to_string();
                        state.config.save();
                    }
                    let port = state
                        .running_server
                        .as_ref()
                        .map(|s| s.port)
                        .unwrap_or(state.config.port);
                    let step3 = format!(
                        "3. En Public Hostname vincula tu dominio al servicio HTTP http://127.0.0.1:{port}."
                    );
                    render_instructions_expander(
                        ui,
                        pal,
                        &mut state.expanded_cred_instructions,
                        CredSection::CloudflareNamed,
                        "Cómo obtener el token de Cloudflare Named Tunnel",
                        &[
                            "1. Entra a one.dash.cloudflare.com → Networks → Tunnels → Create a tunnel.",
                            "2. Selecciona Cloudflared, asigna un nombre y copia el token del comando (empieza por eyJ...).",
                            &step3,
                            "4. Pega el token y tu dominio arriba; se guardan cifrados automáticamente.",
                        ],
                        Some(("one.dash.cloudflare.com", "https://one.dash.cloudflare.com")),
                    );
                });
            }

            // 3. Cloudflare Workers
            let cw_count = state.config.cf_workers.len();
            let cw_cfg = cw_count > 0 || !state.config.cf_worker_url.trim().is_empty();
            let cw_open = state.expanded_cred_section == Some(CredSection::CloudflareWorkers);
            let cw_status = if cw_count > 1 {
                format!("{cw_count} guardados")
            } else if cw_count == 1 || !state.config.cf_worker_url.trim().is_empty() {
                "1 guardado".to_string()
            } else {
                "Sin configurar".to_string()
            };
            if render_cred_accordion_header(
                ui,
                pal,
                "Cloudflare Workers",
                &cw_status,
                cw_cfg,
                cw_open,
                false,
                false,
            ) {
                state.expanded_cred_section = if cw_open {
                    None
                } else {
                    Some(CredSection::CloudflareWorkers)
                };
                if cw_open {
                    state.editing_cf_worker_idx = None;
                }
            }
            if state.expanded_cred_section == Some(CredSection::CloudflareWorkers) {
                render_cred_accordion_body(ui, pal, w, false, |ui, bw| {
                    ui.label(
                        RichText::new("Guarda tus URLs estáticas (*.workers.dev). Haz clic en una tarjeta para activarla.")
                            .size(11.0)
                            .color(pal.on_surface_muted),
                    );
                    ui.add_space(8.0);

                    let active_url = state.config.cf_worker_url.trim().to_string();
                    let workers_snapshot = state.config.cf_workers.clone();
                    let mut select_url: Option<String> = None;
                    let mut start_edit: Option<(usize, String, String)> = None;
                    let mut commit_edit: Option<usize> = None;
                    let mut cancel_edit = false;
                    let mut remove_idx: Option<usize> = None;

                    if workers_snapshot.is_empty() {
                        ui.label(
                            RichText::new("Aún no tienes Workers guardados.")
                                .size(11.0)
                                .color(pal.on_surface_muted),
                        );
                    } else {
                        for (idx, entry) in workers_snapshot.iter().enumerate() {
                            let is_active = entry.url.trim().eq_ignore_ascii_case(&active_url);
                            let is_editing = state.editing_cf_worker_idx == Some(idx);

                            if is_editing {
                                egui::Frame::new()
                                    .fill(pal.surface_card)
                                    .stroke(Stroke::new(1.0, pal.accent_border))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(8, 8))
                                    .show(ui, |ui| {
                                        let ew = (bw - 16.0).max(120.0);
                                        ui.set_width(ew);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 0.0;
                                            let name_w = 112.0;
                                            let gap = 4.0;
                                            let btn_w = 28.0;
                                            let url_w =
                                                (ew - name_w - btn_w * 2.0 - gap * 3.0).max(100.0);
                                            styled_singleline_input(
                                                ui,
                                                pal,
                                                &mut state.edit_cf_worker_name_buf,
                                                name_w,
                                                28.0,
                                                "Nombre",
                                            );
                                            ui.add_space(gap);
                                            styled_singleline_input(
                                                ui,
                                                pal,
                                                &mut state.edit_cf_worker_url_buf,
                                                url_w,
                                                28.0,
                                                "https://mi-worker.subdominio.workers.dev",
                                            );
                                            ui.add_space(gap);
                                            if accent_icon_btn(
                                                ui,
                                                pal,
                                                Icon::Check,
                                                "Guardar cambios",
                                                btn_w,
                                                28.0,
                                            ) {
                                                commit_edit = Some(idx);
                                            }
                                            ui.add_space(gap);
                                            let (cx_r, cx_resp) = ui.allocate_exact_size(
                                                Vec2::splat(btn_w),
                                                Sense::click(),
                                            );
                                            if cx_resp.hovered() {
                                                ui.ctx().set_cursor_icon(
                                                    egui::CursorIcon::PointingHand,
                                                );
                                                ui.painter().rect_filled(
                                                    cx_r,
                                                    CornerRadius::same(6),
                                                    pal.surface_elevated,
                                                );
                                            }
                                            paint_glyph(
                                                ui.painter(),
                                                cx_r.center(),
                                                Icon::X,
                                                14.0,
                                                if cx_resp.hovered() {
                                                    pal.accent
                                                } else {
                                                    pal.on_surface_muted
                                                },
                                            );
                                            if cx_resp.on_hover_text("Cancelar").clicked() {
                                                cancel_edit = true;
                                            }
                                        });
                                    });
                            } else {
                                let (rect, resp) = ui.allocate_exact_size(
                                    Vec2::new(bw, 48.0),
                                    Sense::click(),
                                );
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let bg = if is_active {
                                    pal.accent_card_bg
                                } else if resp.hovered() {
                                    pal.surface_elevated
                                } else {
                                    pal.surface_card
                                };
                                let border = if is_active {
                                    pal.accent_border
                                } else {
                                    pal.outline
                                };
                                ui.painter().rect(
                                    rect,
                                    CornerRadius::same(8),
                                    bg,
                                    Stroke::new(1.0, border),
                                    StrokeKind::Inside,
                                );
                                if is_active {
                                    let bar = Rect::from_min_max(
                                        Pos2::new(rect.left() + 1.0, rect.top() + 8.0),
                                        Pos2::new(rect.left() + 4.0, rect.bottom() - 8.0),
                                    );
                                    ui.painter().rect_filled(
                                        bar,
                                        CornerRadius::same(2),
                                        pal.accent,
                                    );
                                }
                                ui.painter().circle_filled(
                                    Pos2::new(rect.left() + 16.0, rect.center().y),
                                    3.5,
                                    if is_active {
                                        pal.led_green
                                    } else {
                                        pal.outline_variant
                                    },
                                );
                                ui.painter().text(
                                    Pos2::new(rect.left() + 28.0, rect.top() + 15.0),
                                    egui::Align2::LEFT_CENTER,
                                    &entry.name,
                                    semibold(12.0),
                                    pal.on_surface,
                                );
                                ui.painter().text(
                                    Pos2::new(rect.left() + 28.0, rect.top() + 33.0),
                                    egui::Align2::LEFT_CENTER,
                                    &entry.url,
                                    FontId::monospace(10.5),
                                    pal.on_surface_muted,
                                );

                                let del_rect = Rect::from_center_size(
                                    Pos2::new(rect.right() - 18.0, rect.center().y),
                                    Vec2::splat(26.0),
                                );
                                let edit_rect = Rect::from_center_size(
                                    Pos2::new(rect.right() - 48.0, rect.center().y),
                                    Vec2::splat(26.0),
                                );
                                let edit_resp = ui.interact(
                                    edit_rect,
                                    ui.scope_id().with(("cw_edit", idx)),
                                    Sense::click(),
                                );
                                let del_resp = ui.interact(
                                    del_rect,
                                    ui.scope_id().with(("cw_del", idx)),
                                    Sense::click(),
                                );
                                if edit_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    ui.painter().rect_filled(
                                        edit_rect,
                                        CornerRadius::same(6),
                                        pal.surface,
                                    );
                                }
                                paint_glyph(
                                    ui.painter(),
                                    edit_rect.center(),
                                    Icon::Pencil,
                                    14.0,
                                    if edit_resp.hovered() {
                                        pal.accent
                                    } else {
                                        pal.on_surface_muted
                                    },
                                );
                                if del_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    ui.painter().rect_filled(
                                        del_rect,
                                        CornerRadius::same(6),
                                        pal.red_soft,
                                    );
                                }
                                paint_glyph(
                                    ui.painter(),
                                    del_rect.center(),
                                    Icon::Trash,
                                    14.0,
                                    if del_resp.hovered() {
                                        pal.red_disconnect
                                    } else {
                                        pal.on_surface_muted
                                    },
                                );

                                if del_resp.on_hover_text("Eliminar worker").clicked() {
                                    remove_idx = Some(idx);
                                } else if edit_resp.on_hover_text("Editar worker").clicked() {
                                    start_edit =
                                        Some((idx, entry.name.clone(), entry.url.clone()));
                                } else if resp.clicked() && !is_active {
                                    select_url = Some(entry.url.clone());
                                }
                            }
                            ui.add_space(6.0);
                        }
                    }

                    if let Some((idx, name, url)) = start_edit {
                        state.editing_cf_worker_idx = Some(idx);
                        state.edit_cf_worker_name_buf = name;
                        state.edit_cf_worker_url_buf = url;
                    }
                    if cancel_edit {
                        state.editing_cf_worker_idx = None;
                    }
                    if let Some(idx) = commit_edit {
                        let raw_url = state.edit_cf_worker_url_buf.trim().to_string();
                        if !raw_url.is_empty() && idx < state.config.cf_workers.len() {
                            let norm_url = if raw_url.starts_with("http://")
                                || raw_url.starts_with("https://")
                            {
                                raw_url.trim_end_matches('/').to_string()
                            } else {
                                format!("https://{}", raw_url.trim_end_matches('/'))
                            };
                            let raw_name = state.edit_cf_worker_name_buf.trim().to_string();
                            let norm_name = if raw_name.is_empty() {
                                norm_url
                                    .trim_start_matches("https://")
                                    .trim_start_matches("http://")
                                    .split('.')
                                    .next()
                                    .unwrap_or("Worker")
                                    .to_string()
                            } else {
                                raw_name
                            };
                            let old_url = state.config.cf_workers[idx].url.clone();
                            state.config.cf_workers[idx].name = norm_name;
                            state.config.cf_workers[idx].url = norm_url.clone();
                            if state
                                .config
                                .cf_worker_url
                                .trim()
                                .eq_ignore_ascii_case(old_url.trim())
                            {
                                state.config.cf_worker_url = norm_url.clone();
                                if state
                                    .running_tunnel
                                    .as_ref()
                                    .is_some_and(|t| t.provider == TunnelProvider::CloudflareWorker)
                                {
                                    state.public_url = Some(norm_url.clone());
                                    state.mcp_runtime.set_public_url(Some(norm_url));
                                }
                            }
                            state.config.save();
                        }
                        state.editing_cf_worker_idx = None;
                    }
                    if let Some(url) = select_url {
                        state.config.cf_worker_url = url.clone();
                        state.config.save();
                        if state
                            .running_tunnel
                            .as_ref()
                            .is_some_and(|t| t.provider == TunnelProvider::CloudflareWorker)
                        {
                            state.public_url = Some(url.clone());
                            state.mcp_runtime.set_public_url(Some(url));
                        }
                    }
                    if let Some(idx) = remove_idx {
                        if idx < state.config.cf_workers.len() {
                            let removed = state.config.cf_workers.remove(idx);
                            if state
                                .config
                                .cf_worker_url
                                .trim()
                                .eq_ignore_ascii_case(removed.url.trim())
                            {
                                state.config.cf_worker_url = state
                                    .config
                                    .cf_workers
                                    .first()
                                    .map(|w| w.url.clone())
                                    .unwrap_or_default();
                            }
                            state.config.save();
                        }
                        if state.editing_cf_worker_idx == Some(idx) {
                            state.editing_cf_worker_idx = None;
                        }
                    }

                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let name_w = 124.0;
                        let btn_w = 34.0;
                        let url_w = (bw - name_w - btn_w - 8.0).max(120.0);
                        styled_singleline_input(
                            ui,
                            pal,
                            &mut state.new_cf_worker_name_buf,
                            name_w,
                            30.0,
                            "Nombre (Ej: Equipo A)",
                        );
                        ui.add_space(4.0);
                        styled_singleline_input(
                            ui,
                            pal,
                            &mut state.new_cf_worker_url_buf,
                            url_w,
                            30.0,
                            "https://mi-worker.subdominio.workers.dev",
                        );
                        ui.add_space(4.0);
                        if accent_icon_btn(ui, pal, Icon::GlobePlus, "Agregar Worker", btn_w, 30.0) {
                            let name = state.new_cf_worker_name_buf.clone();
                            let url = state.new_cf_worker_url_buf.clone();
                            if state.config.add_or_update_cf_worker(&name, &url).is_some() {
                                state.new_cf_worker_name_buf.clear();
                                state.new_cf_worker_url_buf.clear();
                            }
                        }
                    });
                    ui.add_space(8.0);
                    render_cf_worker_copy_js_btn(state, ui, pal);
                    render_instructions_expander(
                        ui,
                        pal,
                        &mut state.expanded_cred_instructions,
                        CredSection::CloudflareWorkers,
                        "Cómo exponer con Cloudflare Worker + Tailscale Funnel",
                        &[
                            "1. Entra a dash.cloudflare.com → Build → Compute → Workers & Pages.",
                            "2. Pulsa '+ Create application' → 'Start with Hello World!', ponle un nombre y pulsa Deploy.",
                            "3. Pulsa 'Edit code', reemplaza el código por el script copiado arriba (revisa :8443 o :443) y pulsa Deploy.",
                            "4. Copia tu URL *.workers.dev y pégala arriba.",
                        ],
                        Some(("dash.cloudflare.com", "https://dash.cloudflare.com")),
                    );
                });
            }

            // 4. Tailscale Multi-Nodo (Docker)
            let ts_cfg = !state.config.ts_docker_authkey.trim().is_empty();
            let ts_open = state.expanded_cred_section == Some(CredSection::TailscaleMultiNode);
            if render_cred_accordion_header(
                ui,
                pal,
                "Tailscale Multi-Nodo (Docker)",
                if ts_cfg { "Configurado" } else { "Sin configurar" },
                ts_cfg,
                ts_open,
                false,
                false,
            ) {
                state.expanded_cred_section = if ts_open {
                    None
                } else {
                    Some(CredSection::TailscaleMultiNode)
                };
            }
            if state.expanded_cred_section == Some(CredSection::TailscaleMultiNode) {
                render_cred_accordion_body(ui, pal, w, false, |ui, bw| {
                    let ts_cur = state.config.ts_docker_authkey.clone();
                    match render_masked_token_row(
                        ui,
                        pal,
                        "Auth Key de Tailscale",
                        "tskey-auth-... (reusable/ephemeral)",
                        &ts_cur,
                        None,
                        &mut state.editing_ts_docker_key,
                        &mut state.new_ts_docker_key_buf,
                    ) {
                        TokenRowAction::Save(tok) => {
                            state.config.ts_docker_authkey = tok;
                            state.config.save();
                        }
                        TokenRowAction::Clear => {
                            state.config.ts_docker_authkey.clear();
                            state.config.save();
                        }
                        TokenRowAction::None => {}
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Hostname del nodo Docker (<hostname>.<tailnet>.ts.net)")
                            .size(11.5)
                            .color(pal.on_surface_muted),
                    );
                    ui.add_space(4.0);
                    if styled_singleline_input(
                        ui,
                        pal,
                        &mut state.config.ts_docker_hostname,
                        bw,
                        30.0,
                        "Ej: mcp-equipo-a",
                    )
                    .changed()
                    {
                        state.config.save();
                    }
                    render_instructions_expander(
                        ui,
                        pal,
                        &mut state.expanded_cred_instructions,
                        CredSection::TailscaleMultiNode,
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
                });
            }

            // 5. ngrok Authtoken
            let ng_cfg = !state.config.ngrok_authtoken.trim().is_empty();
            let ng_open = state.expanded_cred_section == Some(CredSection::Ngrok);
            if render_cred_accordion_header(
                ui,
                pal,
                "ngrok Authtoken",
                if ng_cfg { "Configurado" } else { "Sin configurar" },
                ng_cfg,
                ng_open,
                false,
                false,
            ) {
                state.expanded_cred_section = if ng_open {
                    None
                } else {
                    Some(CredSection::Ngrok)
                };
            }
            if state.expanded_cred_section == Some(CredSection::Ngrok) {
                render_cred_accordion_body(ui, pal, w, false, |ui, _bw| {
                    let ngrok_cur = state.config.ngrok_authtoken.clone();
                    match render_masked_token_row(
                        ui,
                        pal,
                        "Authtoken de ngrok",
                        "Authtoken de tu cuenta ngrok",
                        &ngrok_cur,
                        None,
                        &mut state.editing_ngrok_token,
                        &mut state.new_ngrok_token_buf,
                    ) {
                        TokenRowAction::Save(tok) => {
                            state.config.ngrok_authtoken = tok;
                            state.config.save();
                        }
                        TokenRowAction::Clear => {
                            state.config.ngrok_authtoken.clear();
                            state.config.save();
                        }
                        TokenRowAction::None => {}
                    }
                    render_instructions_expander(
                        ui,
                        pal,
                        &mut state.expanded_cred_instructions,
                        CredSection::Ngrok,
                        "Cómo obtener tu Authtoken de ngrok",
                        &[
                            "1. Inicia sesión o crea una cuenta gratuita en dashboard.ngrok.com.",
                            "2. Abre la sección 'Your Authtoken' en el menú lateral y copia el token.",
                            "3. Pégalo arriba (se guarda cifrado automáticamente).",
                            "4. Con el token configurado ya podrás iniciar y exponer el túnel con ngrok.",
                        ],
                        Some(("dashboard.ngrok.com", "https://dashboard.ngrok.com")),
                    );
                });
            }

            // 6. Pinggy Token
            let pg_cfg = !state.config.pinggy_token.trim().is_empty();
            let pg_open = state.expanded_cred_section == Some(CredSection::Pinggy);
            if render_cred_accordion_header(
                ui,
                pal,
                "Pinggy Token (opcional)",
                if pg_cfg { "Configurado" } else { "Sin configurar" },
                pg_cfg,
                pg_open,
                false,
                true,
            ) {
                state.expanded_cred_section = if pg_open {
                    None
                } else {
                    Some(CredSection::Pinggy)
                };
            }
            if state.expanded_cred_section == Some(CredSection::Pinggy) {
                render_cred_accordion_body(ui, pal, w, true, |ui, _bw| {
                    let pinggy_cur = state.config.pinggy_token.clone();
                    match render_masked_token_row(
                        ui,
                        pal,
                        "Token de Pinggy",
                        "Token de acceso para subdominio fijo",
                        &pinggy_cur,
                        None,
                        &mut state.editing_pinggy_token,
                        &mut state.new_pinggy_token_buf,
                    ) {
                        TokenRowAction::Save(tok) => {
                            state.config.pinggy_token = tok;
                            state.config.save();
                        }
                        TokenRowAction::Clear => {
                            state.config.pinggy_token.clear();
                            state.config.save();
                        }
                        TokenRowAction::None => {}
                    }
                    render_instructions_expander(
                        ui,
                        pal,
                        &mut state.expanded_cred_instructions,
                        CredSection::Pinggy,
                        "Cómo obtener un Token de Pinggy (opcional)",
                        &[
                            "1. Entra a dashboard.pinggy.io e inicia sesión en tu cuenta.",
                            "2. Copia tu Access Token si tienes un subdominio fijo configurado.",
                            "3. Pégalo arriba; si lo dejas vacío, Pinggy funcionará igualmente con una URL temporal.",
                        ],
                        Some(("dashboard.pinggy.io", "https://dashboard.pinggy.io")),
                    );
                });
            }
        });

    ui.painter().rect_stroke(
        list_resp.response.rect,
        CornerRadius::same(10),
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );

    ui.add_space(14.0);
    render_exposure_options_section(state, ui, pal);

    ui.add_space(14.0);
    section_header(ui, pal, "EXCLUSIONES Y LÍMITE DE TEXTO");
    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            let iw = (w - 26.0).max(160.0);
            ui.set_width(iw);
            ui.label(
                RichText::new("Carpetas y archivos excluidos por defecto (separados por coma o salto de línea):")
                    .size(11.5)
                    .color(pal.on_surface_muted),
            );
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.outline))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width((iw - 22.0).max(120.0));
                    ui.add(
                        egui::TextEdit::multiline(&mut state.exclusions_buf)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY)
                            .font(egui::FontId::monospace(12.0))
                            .text_color(pal.on_surface)
                            .hint_text(".git, node_modules, .env, ...")
                            .frame(egui::Frame::NONE),
                    );
                });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Tamaño máximo por archivo de texto (KB):")
                        .size(12.0)
                        .color(pal.on_surface_muted),
                );
                ui.add_space(6.0);
                styled_singleline_input(ui, pal, &mut state.max_kb_buf, 76.0, 28.0, "500");
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if small_secondary_btn(ui, pal, "Restaurar", 92.0, 30.0) {
                    state.config.reset_exclusions();
                    state.exclusions_buf = AppState::format_exclusions_buf(
                        &state.config.ignored_dirs,
                        &state.config.ignored_files,
                    );
                    state.max_kb_buf = (state.config.max_file_bytes / 1024).to_string();
                    state.config.save();
                    state.sync_shared_rules();
                    state.refresh_selected_tree();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if small_accent_btn(ui, pal, "Guardar cambios", 124.0, 30.0) {
                        let mut seen = std::collections::HashSet::new();
                        let mut unified = Vec::new();
                        for part in state.exclusions_buf.split([',', '\n', '\r']) {
                            let trimmed = part.trim();
                            if !trimmed.is_empty() && seen.insert(trimmed.to_lowercase()) {
                                unified.push(trimmed.to_string());
                            }
                        }
                        state.config.ignored_dirs = unified;
                        state.config.ignored_files.clear();
                        state.exclusions_buf = AppState::format_exclusions_buf(
                            &state.config.ignored_dirs,
                            &state.config.ignored_files,
                        );
                        if let Ok(kb) = state.max_kb_buf.trim().parse::<u64>() {
                            if kb > 0 {
                                state.config.max_file_bytes = kb * 1024;
                            }
                        }
                        let pending_tok = state.new_github_token_buf.trim().to_string();
                        if !pending_tok.is_empty() {
                            let _ = AppConfig::save_github_token(&pending_tok);
                            state.github_token_buf = pending_tok;
                            state.new_github_token_buf.clear();
                            state.editing_github_token = false;
                        }
                        state.config.save();
                        state.sync_shared_rules();
                        state.refresh_selected_tree();
                    }
                });
            });
        });
}

fn render_about_section(ui: &mut egui::Ui, pal: &ThemePalette) {
    section_header(ui, pal, "ACERCA DE");
    egui::Frame::new()
        .fill(pal.surface_elevated)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(crate::config::APP_NAME)
                    .font(semibold(16.0))
                    .color(pal.on_surface),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "Versión {} · Rust + egui 0.37 + axum",
                    env!("CARGO_PKG_VERSION")
                ))
                .monospace()
                .size(11.5)
                .color(pal.on_surface_muted),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(
                    "Servidor HTTP local embebido, gestor de túneles, GitHub Gist y compartidos multi-carpeta con control de acceso y árbol interactivo.",
                )
                .size(12.0)
                .color(pal.on_surface_muted),
            );
        });
}

fn to_color_picker_palette(pal: &ThemePalette) -> ColorPickerPalette {
    ColorPickerPalette {
        is_dark: pal.is_dark,
        surface: pal.surface,
        surface_card: pal.surface_card,
        surface_elevated: pal.surface_elevated,
        on_surface: pal.on_surface,
        on_surface_muted: pal.on_surface_muted,
        outline: pal.outline,
        outline_variant: pal.outline_variant,
        accent: pal.accent,
        on_accent: pal.on_accent,
        accent_soft: pal.accent_soft,
        accent_on_soft: pal.accent_on_soft,
        accent_border: pal.accent_border,
        has_low_surface_contrast: color_picker::is_low_surface_contrast(
            pal.accent,
            pal.surface_card,
        ),
    }
}

fn render_hsv_color_popover(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    let config = ColorPickerConfig {
        show_title: true,
        show_reset: true,
        show_close: false,
        close_style: CloseButtonStyle::Neutral,
        reset_style: ResetButtonStyle::IconAndText,
        icons: ColorPickerIcons {
            reset: PickerIcon::font_glyph(Icon::RotateCw.unicode(), Some("icons")),
            close: PickerIcon::font_glyph(Icon::X.unicode(), Some("icons")),
        },
        panel_shape: PanelShape::Panel2D,
        color_model: PickerColorModel::Hsv,
        gamut: ColorGamut::Rgb,
        panel_2d_height: 108.0,
        min_height: None,
        info_fields: InfoFieldsConfig {
            hex: true,
            rgb: true,
            cmyk: false,
            lab: false,
        },
        info_style: ColorInfoStyle::Detailed,
        rgb_layout: RgbLayout::Single,
        surface_contrast_protection: true,
        adaptive_contrast: false,
        show_contrast_preview: true,
        contrast_preview_items: ContrastPreviewItems {
            button: true,
            switch: true,
            pill: true,
        },
        contrast_preview_pill_icon: PickerIcon::font_glyph(Icon::Palette.unicode(), Some("icons")),
        contrast_status_style: ContrastStatusStyle::Badge,
        fonts: ColorPickerFonts::default(),
        multicolor: false,
        max_gradient_colors: 5,
        show_gradient_accent: true,
        show_recents: true,
        hide_recents_when_empty: false,
        recents_count: RecentsCountMode::AutoFit { rows: 1 },
        recents_style: RecentsStyle::Stacked,
        recents_shape: SwatchShape::Circle,
        swatch_shape: SwatchShape::RoundedRect,
        swatch_outline: SwatchOutlineMode::OnLowContrast,
        swatch_size: None,
        buttons_style: ActionButtonsStyle::EqualFullWidth,
        buttons_gap: 6.0,
        buttons_height: None,
        buttons_width: None,
        buttons_split_edges: false,
        select_all_on_input_click: true,
        close_on_click_outside: true,
        popover_align: PopoverHorizontalAlign::Left,
        popover_placement: PopoverVerticalPlacement::Auto,
        corners: CornerRadiiConfig {
            card: 10,
            sv_panel: 8,
            hue_bar: 7,
            swatch: 8,
            recents: 6,
            inputs: 8,
            buttons: 8,
        },
    };

    let cp_pal = to_color_picker_palette(pal);
    let labels = ColorPickerLabels::es();

    if let ColorPickerAction::Applied(final_hex) = cp_render_hsv_color_popover(
        ui,
        &mut state.color_picker_state,
        &cp_pal,
        &labels,
        &config,
    ) {
        state.config.use_windows_accent = false;
        state.config.custom_accent_hex = final_hex.clone();
        state.accent_hex_buf = final_hex;
        state.config.save();
    }
}
