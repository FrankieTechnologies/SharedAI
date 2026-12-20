use crate::ui::icons::semibold;
use crate::ui::state::{AppState, LogFilter, LogSource};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{small_accent_btn, small_secondary_btn};
use egui::{Align, CornerRadius, Layout, Margin, RichText, Stroke};

pub fn render_logs_tab(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Actividad y consola")
                .font(semibold(16.0))
                .color(pal.on_surface),
        );
        ui.add_space(12.0);
        let reqs = state.total_requests();
        ui.label(
            RichText::new(format!("{reqs} peticiones · {} líneas", state.logs.len()))
                .monospace()
                .size(11.5)
                .color(pal.on_surface_muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if small_secondary_btn(ui, pal, "Limpiar", 76.0, 28.0) {
                state.logs.clear();
            }
            ui.add_space(6.0);
            for (flt, lbl) in [
                (LogFilter::Tunnel, "Túnel"),
                (LogFilter::Server, "Servidor"),
                (LogFilter::All, "Todo"),
            ] {
                let active = state.log_filter == flt;
                let clicked = if active {
                    small_accent_btn(ui, pal, lbl, 68.0, 28.0)
                } else {
                    small_secondary_btn(ui, pal, lbl, 68.0, 28.0)
                };
                if clicked {
                    state.log_filter = flt;
                }
                ui.add_space(4.0);
            }
        });
    });

    ui.add_space(10.0);

    egui::Frame::new()
        .fill(pal.surface_card)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            egui::ScrollArea::vertical()
                .id_salt("activity_logs_scroll")
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for entry in &state.logs {
                        let show = match state.log_filter {
                            LogFilter::All => true,
                            LogFilter::Server => entry.source == LogSource::Server,
                            LogFilter::Tunnel => entry.source == LogSource::Tunnel,
                        };
                        if !show {
                            continue;
                        }
                        let (tag, col) = match entry.source {
                            LogSource::Server => ("[SERVER]", pal.accent_on_soft),
                            LogSource::Tunnel => ("[TUNNEL]", pal.led_green),
                            LogSource::Gist => ("[GIST]  ", pal.amber_pause),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(&entry.time)
                                    .monospace()
                                    .size(11.0)
                                    .color(pal.on_surface_muted),
                            );
                            ui.label(RichText::new(tag).monospace().size(11.0).color(col));
                            ui.label(
                                RichText::new(&entry.message)
                                    .monospace()
                                    .size(11.5)
                                    .color(pal.on_surface),
                            );
                        });
                    }
                    if state.logs.is_empty() {
                        ui.label(
                            RichText::new("Sin actividad todavía. Inicia un servidor o túnel.")
                                .size(12.0)
                                .color(pal.on_surface_muted),
                        );
                    }
                });
        });
}
