use super::render_back_header;
use crate::core::mcp::McpProfile;
use crate::ui::icons::{file_tree_icon, paint_glyph, Icon};
use crate::ui::state::{AppState, McpRightView};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{paint_status_badge, truncate_text_to_width};
use egui::{
    Align, CornerRadius, FontId, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

pub(super) fn render_mcp_folder_tree_view(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    profile: &McpProfile,
) {
    let hidden_n = profile.hidden_paths.len();
    let badge_lbl = if hidden_n == 0 {
        "Todo visible".to_string()
    } else {
        format!("{hidden_n} oculto(s)")
    };
    if render_back_header(ui, pal, "Árbol de archivos", |ui| {
        paint_status_badge(ui, &badge_lbl, hidden_n == 0, pal);
    }) {
        state.mcp_right_view = McpRightView::Overview;
        return;
    }

    ui.add_space(6.0);
    ui.label(
        RichText::new(
            "Pulsa el icono de ojo para ocultar o mostrar carpetas y archivos al MCP (sincronizado en tiempo real con el panel web).",
        )
        .size(11.5)
        .color(pal.on_surface_muted),
    );
    ui.add_space(8.0);

    let Some(ref root_dir) = profile.project_dir else {
        ui.label(
            RichText::new("Este perfil no tiene una carpeta asignada.")
                .size(12.0)
                .color(pal.on_surface_muted),
        );
        return;
    };

    render_mcp_folder_tree(state, ui, pal, profile, root_dir);
}

fn render_mcp_folder_tree(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    profile: &McpProfile,
    root_dir: &std::path::Path,
) {
    let mut toggle_expand: Option<String> = None;
    let mut toggle_hidden: Option<String> = None;
    let expanded_set = state
        .mcp_expanded_dirs
        .get(&profile.id)
        .cloned()
        .unwrap_or_default();

    let max_tree_h = (ui.available_height() - 48.0).max(160.0);
    let root_name = root_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root_dir.display().to_string());

    let needs_refresh = state
        .mcp_tree_cache_key
        .as_ref()
        .is_none_or(|(id, p)| id != &profile.id || p.as_path() != root_dir)
        || state.mcp_tree_last_refresh.elapsed() >= std::time::Duration::from_secs(2);
    if needs_refresh {
        state.mcp_tree_cache.clear();
        collect_mcp_tree_rows(root_dir, "", 0, &expanded_set, &mut state.mcp_tree_cache, 300);
        state.mcp_tree_cache_key = Some((profile.id.clone(), root_dir.to_path_buf()));
        state.mcp_tree_last_refresh = std::time::Instant::now();
    }

    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width((ui.available_width()).max(180.0));
            ui.horizontal(|ui| {
                let icon_r = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover()).0;
                paint_glyph(ui.painter(), icon_r.center(), Icon::FolderOpen, 14.0, pal.accent);
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("{root_name}/"))
                        .font(FontId::monospace(11.5))
                        .color(pal.on_surface),
                );
                if !profile.hidden_paths.is_empty() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} oculto(s)", profile.hidden_paths.len()))
                                .size(10.0)
                                .color(pal.on_surface_muted),
                        );
                    });
                }
            });
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .id_salt(("mcp_tree_scroll", &profile.id))
                .max_height(max_tree_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    if state.mcp_tree_cache.is_empty() {
                        ui.label(
                            RichText::new("Carpeta vacía o sin acceso.")
                                .size(11.0)
                                .color(pal.on_surface_muted),
                        );
                    }
                    for (rel_posix, name, is_dir, depth, is_expanded) in &state.mcp_tree_cache {
                        let is_dir = *is_dir;
                        let depth = *depth;
                        let is_expanded = *is_expanded;
                        let is_hidden = profile.is_path_hidden(rel_posix);
                        let row_w = ui.available_width();
                        let row_h = 22.0;
                        let (row_r, _) =
                            ui.allocate_exact_size(Vec2::new(row_w, row_h), Sense::hover());

                        let indent = (depth as f32) * 14.0;
                        let mut x = row_r.left() + 4.0 + indent;

                        // Subtle tree guide line
                        if depth > 0 {
                            let gx = row_r.left() + 4.0 + ((depth - 1) as f32) * 14.0 + 7.0;
                            ui.painter().line_segment(
                                [Pos2::new(gx, row_r.top()), Pos2::new(gx, row_r.bottom())],
                                Stroke::new(1.0, pal.outline),
                            );
                            ui.painter().line_segment(
                                [Pos2::new(gx, row_r.center().y), Pos2::new(x - 2.0, row_r.center().y)],
                                Stroke::new(1.0, pal.outline),
                            );
                        }

                        if is_dir {
                            let chev_r = Rect::from_center_size(
                                Pos2::new(x + 6.0, row_r.center().y),
                                Vec2::splat(16.0),
                            );
                            let chev_resp = ui.interact(
                                chev_r,
                                ui.scope_id().with(("mcp_chev", &profile.id, &rel_posix)),
                                Sense::click(),
                            );
                            if chev_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            paint_glyph(
                                ui.painter(),
                                chev_r.center(),
                                if is_expanded {
                                    Icon::ChevronDown
                                } else {
                                    Icon::ChevronRight
                                },
                                12.0,
                                pal.on_surface_muted,
                            );
                            if chev_resp.clicked() {
                                toggle_expand = Some(rel_posix.clone());
                            }
                        }
                        x += 16.0;

                        let icon_col = if is_hidden {
                            pal.on_surface_muted.gamma_multiply(0.55)
                        } else if is_dir {
                            pal.accent
                        } else {
                            pal.on_surface_muted
                        };
                        let icon_glyph = if is_dir {
                            if is_expanded {
                                Icon::FolderOpen
                            } else {
                                Icon::Folder
                            }
                        } else {
                            file_tree_icon(name)
                        };
                        paint_glyph(
                            ui.painter(),
                            Pos2::new(x + 7.0, row_r.center().y),
                            icon_glyph,
                            13.0,
                            icon_col,
                        );
                        x += 18.0;

                        let eye_r = Rect::from_center_size(
                            Pos2::new(row_r.right() - 12.0, row_r.center().y),
                            Vec2::splat(20.0),
                        );
                        let eye_resp = ui.interact(
                            eye_r,
                            ui.scope_id().with(("mcp_eye", &profile.id, &rel_posix)),
                            Sense::click(),
                        );
                        if eye_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter()
                                .rect_filled(eye_r, CornerRadius::same(4), pal.surface_elevated);
                        }
                        let (eye_icon, eye_col, eye_tip) = if is_hidden {
                            (Icon::EyeOff, pal.red_disconnect, "Oculto para el MCP (clic para mostrar)")
                        } else {
                            (Icon::Eye, pal.led_green, "Visible para el MCP (clic para ocultar)")
                        };
                        paint_glyph(ui.painter(), eye_r.center(), eye_icon, 13.0, eye_col);
                        if eye_resp.on_hover_text(eye_tip).clicked() {
                            toggle_hidden = Some(rel_posix.clone());
                        }

                        let label_max_w = (eye_r.left() - x - 6.0).max(20.0);
                        let display_name: std::borrow::Cow<'_, str> = if is_dir {
                            std::borrow::Cow::Owned(format!("{name}/"))
                        } else {
                            std::borrow::Cow::Borrowed(name.as_str())
                        };
                        let text_col = if is_hidden {
                            pal.on_surface_muted.gamma_multiply(0.55)
                        } else {
                            pal.on_surface
                        };
                        let trunc = truncate_text_to_width(
                            ui.painter(),
                            &display_name,
                            FontId::monospace(11.0),
                            label_max_w,
                        );
                        let galley = ui.painter().layout_no_wrap(
                            trunc,
                            FontId::monospace(11.0),
                            text_col,
                        );
                        let text_pos = Pos2::new(x, row_r.center().y - galley.size().y * 0.5);
                        let text_w = galley.size().x;
                        let text_mid_y = row_r.center().y;
                        ui.painter().galley(text_pos, galley, text_col);
                        if is_hidden {
                            ui.painter().line_segment(
                                [Pos2::new(x, text_mid_y), Pos2::new(x + text_w, text_mid_y)],
                                Stroke::new(1.0, text_col),
                            );
                        }
                    }
                });
        });

    if let Some(rel) = toggle_expand {
        let entry = state.mcp_expanded_dirs.entry(profile.id.clone()).or_default();
        if !entry.remove(&rel) {
            entry.insert(rel);
        }
        state.mcp_tree_cache_key = None;
    }
    if let Some(rel) = toggle_hidden {
        if let Ok(mut guard) = state.mcp_profiles.write() {
            if let Some(p) = guard.iter_mut().find(|x| x.id == profile.id) {
                let norm = rel.trim_matches('/').replace('\\', "/");
                if !p.hidden_paths.remove(&norm) {
                    p.hidden_paths.insert(norm);
                }
            }
        }
        state.save_mcp_now();
    }
}

fn collect_mcp_tree_rows(
    dir: &std::path::Path,
    rel_prefix: &str,
    depth: usize,
    expanded: &std::collections::HashSet<String>,
    out: &mut Vec<(String, String, bool, usize, bool)>,
    limit: usize,
) {
    if out.len() >= limit || depth > 5 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n != ".git" && n != "node_modules" && n != "target"
        })
        .collect();
    entries.sort_by(|a, b| {
        let ad = a.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let bd = b.file_type().map(|t| t.is_dir()).unwrap_or(false);
        bd.cmp(&ad).then_with(|| {
            a.file_name()
                .to_ascii_lowercase()
                .cmp(&b.file_name().to_ascii_lowercase())
        })
    });
    for entry in entries {
        if out.len() >= limit {
            break;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let rel = if rel_prefix.is_empty() {
            name.clone()
        } else {
            format!("{rel_prefix}/{name}")
        };
        let is_exp = is_dir && expanded.contains(&rel);
        out.push((rel.clone(), name, is_dir, depth, is_exp));
        if is_exp {
            collect_mcp_tree_rows(&entry.path(), &rel, depth + 1, expanded, out, limit);
        }
    }
}

