use crate::config::mask_token;
use crate::core::gist::format_bundle_for_ai;
use crate::ui::icons::{paint_glyph, paint_two_line_centered, semibold, Icon};
use crate::ui::state::AppState;
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{
    info_copy_tile_w, paint_divider, paint_status_badge, primary_cta_btn, secondary_btn,
    small_danger_btn, styled_singleline_input, toggle_switch,
};
use egui::{
    Align, CornerRadius, FontId, Layout, Margin, Pos2, RichText, Sense, Stroke, StrokeKind, Vec2,
};

pub fn render_gist_tab(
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
            |ui| render_gist_left(state, ctx, ui, pal),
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
                        render_gist_right(state, ctx, ui, pal);
                    });
            },
        );
    });
}

fn render_gist_left(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Subir a GitHub Gist")
                .font(semibold(15.0))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("Token: {}", mask_token(&state.github_token_buf)))
                    .monospace()
                    .size(10.5)
                    .color(pal.on_surface_muted),
            );
        });
    });
    ui.add_space(8.0);

    egui::Frame::new()
        .fill(pal.surface_card)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            let w = ui.available_width();
            styled_singleline_input(
                ui,
                pal,
                &mut state.gist_subfolder_buf,
                w,
                30.0,
                "Subcarpeta opcional (ej. src)",
            );
            ui.add_space(6.0);
            styled_singleline_input(
                ui,
                pal,
                &mut state.gist_patterns_buf,
                w,
                30.0,
                "Filtros glob (ej. *.rs, Cargo.toml)",
            );
            ui.add_space(6.0);
            styled_singleline_input(
                ui,
                pal,
                &mut state.gist_desc_buf,
                w,
                30.0,
                "Descripción base (opcional)",
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Dividir en partes (KB)")
                        .size(12.0)
                        .color(pal.on_surface_muted),
                );
                if state.gist_split_enabled {
                    ui.add_space(6.0);
                    styled_singleline_input(ui, pal, &mut state.gist_split_kb_buf, 54.0, 26.0, "18");
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, pal, state.gist_split_enabled, "Dividir Gist") {
                        state.gist_split_enabled = !state.gist_split_enabled;
                    }
                });
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if state.gist_public {
                        "Visibilidad: Público"
                    } else {
                        "Visibilidad: Secreto (no listado)"
                    })
                    .size(12.0)
                    .color(pal.on_surface_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, pal, state.gist_public, "Gist público") {
                        state.gist_public = !state.gist_public;
                    }
                });
            });

            ui.add_space(8.0);
            let btn_lbl = if state.gist_busy {
                "Subiendo..."
            } else {
                "Subir carpeta a Gist"
            };
            if primary_cta_btn(ui, pal, Icon::Upload, btn_lbl, !state.gist_busy)
                && !state.gist_busy
            {
                state.trigger_gist_upload(ctx.clone());
            }
        });

    if let Some(ref st) = state.gist_status {
        ui.add_space(6.0);
        ui.label(RichText::new(st).size(11.5).color(pal.on_surface_muted));
    }

    ui.add_space(10.0);
    ui.label(
        RichText::new(format!("Bundles guardados ({})", state.bundles.len()))
            .font(semibold(14.0))
            .color(pal.on_surface),
    );
    ui.add_space(6.0);

    egui::ScrollArea::vertical()
        .id_salt("gist_bundles_list")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let card_w = ui.available_width();
            for (idx, b) in state.bundles.iter().enumerate() {
                let selected = state.selected_bundle_idx == Some(idx);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, 48.0), Sense::click());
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

                let vis = if b.public { "Público" } else { "Secreto" };
                let sub = format!("{} · {} parte(s) · {}", vis, b.parts.len(), b.created_at);
                paint_two_line_centered(
                    ui.painter(),
                    rect.left() + 12.0,
                    rect.center().y,
                    &b.name,
                    semibold(12.5),
                    pal.on_surface,
                    &sub,
                    FontId::proportional(10.5),
                    pal.on_surface_muted,
                    3.0,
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
                    state.selected_bundle_idx = Some(idx);
                }
            }
        });
}

fn render_gist_right(
    state: &mut AppState,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
) {
    let Some(idx) = state.selected_bundle_idx else {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Sube o selecciona un bundle de Gists para copiar los enlaces raw.")
                    .size(12.5)
                    .color(pal.on_surface_muted),
            );
        });
        return;
    };
    let Some(bundle) = state.bundles.get(idx).cloned() else {
        return;
    };

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&bundle.name)
                .font(semibold(15.0))
                .color(pal.on_surface),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            paint_status_badge(
                ui,
                if bundle.public { "Público" } else { "Secreto" },
                bundle.public,
                pal,
            );
        });
    });
    ui.add_space(8.0);

    let ai_block = format_bundle_for_ai(&bundle);
    let copied = state.is_copied("gist_ai_block");
    if primary_cta_btn(
        ui,
        pal,
        if copied {
            Icon::Check
        } else {
            Icon::Copy
        },
        if copied {
            "Bloque copiado para IA"
        } else {
            "Copiar bloque completo para IA"
        },
        true,
    ) {
        state.copy_text(ctx, "gist_ai_block", &ai_block);
    }

    ui.add_space(10.0);
    paint_divider(ui, pal);
    ui.add_space(8.0);

    let mut delete_part_req: Option<usize> = None;
    let avail_h = (ui.available_height() - 48.0).max(100.0);
    egui::ScrollArea::vertical()
        .id_salt("gist_parts_scroll")
        .max_height(avail_h)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let w = ui.available_width();
            for (pidx, part) in bundle.parts.iter().enumerate() {
                let copy_key = format!("gist_part_{idx}_{pidx}");
                if info_copy_tile_w(
                    ui,
                    pal,
                    w,
                    &format!("{} · ID {}", part.label, part.id),
                    &part.raw_url,
                    state.is_copied(&copy_key),
                ) {
                    state.copy_text(ctx, &copy_key, &part.raw_url);
                }
                ui.horizontal(|ui| {
                    if small_danger_btn(ui, pal, "Eliminar parte", 104.0, 26.0) && !state.gist_busy
                    {
                        delete_part_req = Some(pidx);
                    }
                    ui.add_space(6.0);
                    if ui
                        .small_button(RichText::new("Abrir web").size(11.0))
                        .clicked()
                    {
                        let _ = open::that(&part.html_url);
                    }
                });
            }
        });

    if let Some(pidx) = delete_part_req {
        state.trigger_gist_delete(idx, Some(pidx), ctx.clone());
    }

    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if secondary_btn(ui, pal, Icon::Trash2, "Eliminar todo el bundle de GitHub")
            && !state.gist_busy
        {
            state.trigger_gist_delete(idx, None, ctx.clone());
        }
    });
}
