use crate::ui::icons::{paint_glyph, semibold, Icon};
use crate::ui::state::{AppState, LogCategory, LogEntry, LogSource};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{small_accent_btn, small_secondary_btn, truncate_text_to_width};
use egui::{
    Align, CornerRadius, FontId, Id, Layout, Margin, Order, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

fn is_mcp_log(entry: &LogEntry) -> bool {
    let m = entry.message.as_str();
    m.contains("[MCP")
        || m.contains("Perfil MCP")
        || m.contains("perfiles MCP")
        || m.contains("MCP ")
        || m.contains("/mcp/")
        || m.contains("/mcp-panel/")
}

fn matches_entity(entry: &LogEntry, cat: LogCategory, name: &str) -> bool {
    let m = entry.message.as_str();
    match cat {
        LogCategory::Mcp => {
            m.contains(&format!("[MCP:{name}]"))
                || m.contains(&format!("'{name}'"))
                || m.contains(name)
        }
        LogCategory::Shared => {
            m.contains(&format!("[{name}]"))
                || m.contains(&format!("'{name}'"))
                || m.contains(&format!("/{name}"))
        }
    }
}

pub fn render_logs_tab(state: &mut AppState, ui: &mut egui::Ui, pal: &ThemePalette) {
    // Lista de entidades activas según la categoría seleccionada
    let active_entities: Vec<(String, String)> = match state.log_category {
        LogCategory::Shared => state
            .shares
            .read()
            .map(|g| {
                g.iter()
                    .filter(|s| s.active)
                    .map(|s| (s.session_name.clone(), format!("{} req", s.req_count)))
                    .collect()
            })
            .unwrap_or_default(),
        LogCategory::Mcp => state
            .mcp_profiles
            .read()
            .map(|g| {
                g.iter()
                    .filter(|p| p.active)
                    .map(|p| (p.name.clone(), format!("{} req", p.req_count)))
                    .collect()
            })
            .unwrap_or_default(),
    };

    // Si el filtro activo ya no está en la lista de activos, limpiar filtro
    if let Some(ref current) = state.log_entity_filter {
        if !active_entities.iter().any(|(n, _)| n == current) {
            state.log_entity_filter = None;
        }
    }

    let mut dropdown_rect = Rect::NOTHING;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Actividad y consola")
                .font(semibold(16.0))
                .color(pal.on_surface),
        );
        ui.add_space(10.0);
        let filtered_count = state
            .logs
            .iter()
            .filter(|e| {
                let cat_ok = match state.log_category {
                    LogCategory::Mcp => is_mcp_log(e),
                    LogCategory::Shared => !is_mcp_log(e),
                };
                if !cat_ok {
                    return false;
                }
                match state.log_entity_filter.as_deref() {
                    Some(name) => matches_entity(e, state.log_category, name),
                    None => true,
                }
            })
            .count();
        let reqs: u64 = match state.log_category {
            LogCategory::Shared => state.total_requests(),
            LogCategory::Mcp => state
                .mcp_profiles
                .read()
                .map(|g| g.iter().map(|p| p.req_count).sum())
                .unwrap_or(0),
        };
        ui.label(
            RichText::new(format!("{reqs} req · {filtered_count} eventos"))
                .monospace()
                .size(11.5)
                .color(pal.on_surface_muted),
        );

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if small_secondary_btn(ui, pal, "Limpiar", 72.0, 28.0) {
                state.logs.clear();
            }
            ui.add_space(6.0);

            // Desplegable de activos (Shared activos o MCP activos)
            let drop_w = 178.0;
            let drop_h = 28.0;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(drop_w, drop_h), Sense::click());
            dropdown_rect = rect;
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let bg = if state.log_picker_open || resp.hovered() {
                pal.surface_elevated
            } else {
                pal.surface_card
            };
            let border = if state.log_picker_open || state.log_entity_filter.is_some() {
                pal.accent_border
            } else {
                pal.outline
            };
            ui.painter().rect(
                rect,
                CornerRadius::same(7),
                bg,
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
            let label_text = match state.log_entity_filter.as_deref() {
                Some(name) => name.to_string(),
                None => match state.log_category {
                    LogCategory::Shared => format!("Activos ({})", active_entities.len()),
                    LogCategory::Mcp => format!("MCP activos ({})", active_entities.len()),
                },
            };
            let label_trunc = truncate_text_to_width(
                ui.painter(),
                &label_text,
                FontId::proportional(11.5),
                drop_w - 34.0,
            );
            ui.painter().text(
                Pos2::new(rect.left() + 10.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label_trunc,
                FontId::proportional(11.5),
                if state.log_entity_filter.is_some() {
                    pal.on_surface
                } else {
                    pal.on_surface_muted
                },
            );
            paint_glyph(
                ui.painter(),
                Pos2::new(rect.right() - 13.0, rect.center().y),
                Icon::ChevronDown,
                13.0,
                pal.on_surface_muted,
            );
            if resp.clicked() {
                state.log_picker_open = !state.log_picker_open;
            }

            ui.add_space(6.0);

            // Selector de categoría: MCP / Shared
            for (cat, lbl) in [(LogCategory::Mcp, "MCP"), (LogCategory::Shared, "Shared")] {
                let active = state.log_category == cat;
                let clicked = if active {
                    small_accent_btn(ui, pal, lbl, 68.0, 28.0)
                } else {
                    small_secondary_btn(ui, pal, lbl, 68.0, 28.0)
                };
                if clicked && !active {
                    state.log_category = cat;
                    state.log_entity_filter = None;
                    state.log_picker_open = false;
                }
                ui.add_space(4.0);
            }
        });
    });

    // Popover del desplegable de elementos activos
    if state.log_picker_open {
        let menu_w = 220.0_f32;
        let menu_pos = Pos2::new(
            (dropdown_rect.right() - menu_w).max(8.0),
            dropdown_rect.bottom() + 4.0,
        );
        let mut pick_action: Option<Option<String>> = None;
        let area_resp = egui::Area::new(Id::unique("logs_active_entity_popover"))
            .order(Order::Foreground)
            .fixed_pos(menu_pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(pal.surface_elevated)
                    .stroke(Stroke::new(1.0, pal.outline_variant))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(menu_w);
                        let header = match state.log_category {
                            LogCategory::Shared => "Filtrar por Shared activo",
                            LogCategory::Mcp => "Filtrar por MCP activo",
                        };
                        ui.label(
                            RichText::new(header)
                                .font(semibold(11.0))
                                .color(pal.on_surface_muted),
                        );
                        ui.add_space(4.0);

                        // Opción "Todos los activos"
                        let all_selected = state.log_entity_filter.is_none();
                        let (r_all, resp_all) =
                            ui.allocate_exact_size(Vec2::new(menu_w, 28.0), Sense::click());
                        if resp_all.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if all_selected || resp_all.hovered() {
                            ui.painter().rect_filled(
                                r_all,
                                CornerRadius::same(6),
                                if all_selected {
                                    pal.accent_card_bg
                                } else {
                                    pal.surface_card
                                },
                            );
                        }
                        ui.painter().text(
                            Pos2::new(r_all.left() + 10.0, r_all.center().y),
                            egui::Align2::LEFT_CENTER,
                            "Todos los activos",
                            FontId::proportional(12.0),
                            pal.on_surface,
                        );
                        if all_selected {
                            paint_glyph(
                                ui.painter(),
                                Pos2::new(r_all.right() - 14.0, r_all.center().y),
                                Icon::Check,
                                13.0,
                                pal.accent,
                            );
                        }
                        if resp_all.clicked() {
                            pick_action = Some(None);
                        }

                        if active_entities.is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(match state.log_category {
                                    LogCategory::Shared => "No hay compartidos activos.",
                                    LogCategory::Mcp => "No hay perfiles MCP activos.",
                                })
                                .size(11.0)
                                .color(pal.on_surface_muted),
                            );
                        } else {
                            ui.add_space(2.0);
                            egui::ScrollArea::vertical()
                                .id_salt("logs_entity_picker_scroll")
                                .max_height(200.0)
                                .show(ui, |ui| {
                                    for (idx, (name, sub)) in active_entities.iter().enumerate() {
                                        let is_sel =
                                            state.log_entity_filter.as_deref() == Some(name.as_str());
                                        let (r, resp) = ui.allocate_exact_size(
                                            Vec2::new(menu_w, 30.0),
                                            Sense::click(),
                                        );
                                        if resp.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if is_sel || resp.hovered() {
                                            ui.painter().rect_filled(
                                                r,
                                                CornerRadius::same(6),
                                                if is_sel {
                                                    pal.accent_card_bg
                                                } else {
                                                    pal.surface_card
                                                },
                                            );
                                        }
                                        let _ = idx;
                                        let name_trunc = truncate_text_to_width(
                                            ui.painter(),
                                            name,
                                            semibold(11.5),
                                            menu_w - 72.0,
                                        );
                                        ui.painter().text(
                                            Pos2::new(r.left() + 10.0, r.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            name_trunc,
                                            semibold(11.5),
                                            pal.on_surface,
                                        );
                                        ui.painter().text(
                                            Pos2::new(
                                                r.right() - if is_sel { 26.0 } else { 10.0 },
                                                r.center().y,
                                            ),
                                            egui::Align2::RIGHT_CENTER,
                                            sub,
                                            FontId::monospace(10.0),
                                            pal.on_surface_muted,
                                        );
                                        if is_sel {
                                            paint_glyph(
                                                ui.painter(),
                                                Pos2::new(r.right() - 12.0, r.center().y),
                                                Icon::Check,
                                                12.0,
                                                pal.accent,
                                            );
                                        }
                                        if resp.clicked() {
                                            pick_action = Some(Some(name.clone()));
                                        }
                                    }
                                });
                        }
                    });
            });

        if let Some(sel) = pick_action {
            state.log_entity_filter = sel;
            state.log_picker_open = false;
        } else if ui.input(|i| i.pointer.any_pressed()) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                if !area_resp.response.rect.contains(pos) && !dropdown_rect.contains(pos) {
                    state.log_picker_open = false;
                }
            }
        }
    }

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
                    let mut shown = 0usize;
                    for entry in &state.logs {
                        let mcp_entry = is_mcp_log(entry);
                        let cat_ok = match state.log_category {
                            LogCategory::Mcp => mcp_entry,
                            LogCategory::Shared => !mcp_entry,
                        };
                        if !cat_ok {
                            continue;
                        }
                        if let Some(ref name) = state.log_entity_filter {
                            if !matches_entity(entry, state.log_category, name) {
                                continue;
                            }
                        }
                        shown += 1;
                        let (tag, col) = if mcp_entry {
                            ("[MCP]   ", pal.accent_on_soft)
                        } else {
                            match entry.source {
                                LogSource::Server => ("[SHARED]", pal.accent_on_soft),
                                LogSource::Tunnel => ("[TUNNEL]", pal.led_green),
                                LogSource::Gist => ("[GIST]  ", pal.amber_pause),
                            }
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
                    if shown == 0 {
                        let empty_msg = match (state.log_category, state.log_entity_filter.as_deref()) {
                            (LogCategory::Mcp, Some(name)) => {
                                format!("Sin actividad registrada para el perfil MCP '{name}'.")
                            }
                            (LogCategory::Mcp, None) => {
                                "Sin actividad MCP todavía. Activa un perfil MCP y conecta tu IA."
                                    .to_string()
                            }
                            (LogCategory::Shared, Some(name)) => {
                                format!("Sin actividad registrada para el compartido '{name}'.")
                            }
                            (LogCategory::Shared, None) => {
                                "Sin actividad Shared todavía. Inicia un servidor o túnel."
                                    .to_string()
                            }
                        };
                        ui.label(
                            RichText::new(empty_msg)
                                .size(12.0)
                                .color(pal.on_surface_muted),
                        );
                    }
                });
        });
}
