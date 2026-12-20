use super::render_back_header;
use crate::core::shares::{matches_path_or_ancestor, SharedFolder};
use crate::ui::icons::{paint_glyph, Icon};
use crate::ui::state::{AppState, ShareRightView};
use crate::ui::theme::ThemePalette;
use crate::ui::widgets::{
    paint_divider, small_accent_btn, small_secondary_btn, truncate_text_to_width,
};
use egui::{CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

pub(super) fn render_right_tree(
    state: &mut AppState,
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    sel_id: &str,
    share: &SharedFolder,
) {
    let mut do_refresh = false;
    if render_back_header(ui, pal, "Árbol de carpetas y archivos", |ui| {
        let (ref_r, ref_resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
        if ref_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            ui.painter()
                .rect_filled(ref_r, CornerRadius::same(6), pal.surface_elevated);
        }
        paint_glyph(
            ui.painter(),
            ref_r.center(),
            Icon::RotateCw,
            16.0,
            pal.on_surface_muted,
        );
        if ref_resp.on_hover_text("Refrescar árbol ahora").clicked() {
            do_refresh = true;
        }
    }) {
        state.share_right_view = ShareRightView::Overview;
        return;
    }
    if do_refresh {
        state.refresh_selected_tree();
    }

    ui.add_space(8.0);

    // Barra superior de perfiles (SIN botón de agregar)
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
        let global_selected = state.selected_profile_id.is_none();
        let g_clicked = if global_selected {
            small_accent_btn(ui, pal, "Todos (Global)", 98.0, 24.0)
        } else {
            small_secondary_btn(ui, pal, "Todos (Global)", 98.0, 24.0)
        };
        if g_clicked {
            state.selected_profile_id = None;
        }

        if share.multi_user {
            for prof in &share.passwords {
                let is_sel = state.selected_profile_id.as_deref() == Some(prof.id.as_str());
                let w = (prof.label.chars().count() as f32 * 7.2 + 30.0).clamp(72.0, 140.0);
                let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().rect(
                    r,
                    CornerRadius::same(8),
                    if is_sel {
                        pal.accent_soft
                    } else {
                        pal.surface_elevated
                    },
                    Stroke::new(
                        1.0,
                        if is_sel {
                            pal.accent_border
                        } else {
                            pal.outline
                        },
                    ),
                    StrokeKind::Inside,
                );
                let txt = truncate_text_to_width(
                    ui.painter(),
                    &prof.label,
                    FontId::proportional(11.0),
                    (w - 26.0).max(24.0),
                );
                paint_glyph(
                    ui.painter(),
                    Pos2::new(r.left() + 11.0, r.center().y),
                    Icon::KeyRound,
                    12.0,
                    if is_sel {
                        pal.accent_on_soft
                    } else {
                        pal.amber_pause
                    },
                );
                ui.painter().text(
                    Pos2::new(r.left() + 20.0, r.center().y),
                    egui::Align2::LEFT_CENTER,
                    txt,
                    FontId::proportional(11.0),
                    if is_sel {
                        pal.accent_on_soft
                    } else {
                        pal.on_surface
                    },
                );
                if resp.clicked() {
                    state.selected_profile_id = Some(prof.id.clone());
                }
            }
        }
    });

    ui.add_space(6.0);
    let active_prof = if share.multi_user {
        state
            .selected_profile_id
            .as_deref()
            .and_then(|pid| share.passwords.iter().find(|p| p.id == pid))
    } else {
        None
    };
    let scope_hint = match active_prof {
        Some(p) => format!(
            "Editando reglas para '{}' (los archivos nuevos aparecen visibles por defecto)",
            p.label
        ),
        None => {
            if share.multi_user && !share.passwords.is_empty() {
                "Reglas globales (aplican a todos los usuarios)".to_string()
            } else {
                "Reglas globales · Oculta archivos o restringe descargas en el árbol".to_string()
            }
        }
    };
    ui.label(
        RichText::new(scope_hint)
            .size(10.5)
            .color(if active_prof.is_some() {
                pal.amber_pause
            } else {
                pal.on_surface_muted
            }),
    );

    ui.add_space(6.0);
    paint_divider(ui, pal);
    ui.add_space(6.0);

    let mut toggle_expand: Option<String> = None;
    let mut toggle_hide: Option<(String, bool)> = None;
    let mut toggle_nodl: Option<String> = None;

    let selected_prof_id = active_prof.map(|p| p.id.clone());
    // En Global siempre permitimos marcar restricciones de descarga (para que las hereden usuarios con descargas activas);
    // en un usuario individual solo se muestran si ese usuario tiene permiso de descargas.
    let show_dl_col = match active_prof {
        Some(p) => p.allow_downloads,
        None => share.allow_downloads || share.multi_user,
    };

    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            egui::ScrollArea::vertical()
                .id_salt(("share_tree_scroll", sel_id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;

                    let root_name = share
                        .root_dir
                        .file_name()
                        .map(|n| format!("{}/", n.to_string_lossy()))
                        .unwrap_or_else(|| "/".to_string());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 24.0),
                            Sense::hover(),
                        );
                        paint_glyph(
                            ui.painter(),
                            Pos2::new(r.left() + 10.0, r.center().y),
                            Icon::FolderOpen,
                            15.0,
                            pal.accent,
                        );
                        ui.painter().text(
                            Pos2::new(r.left() + 24.0, r.center().y),
                            egui::Align2::LEFT_CENTER,
                            root_name,
                            FontId::monospace(12.0),
                            pal.on_surface,
                        );
                    });

                    let expanded_set = state.expanded_dirs.get(sel_id);
                    let row_w = ui.available_width();
                    let indent_step = 18.0;
                    let line_col = pal.outline_variant;

                    for row in &state.tree_rows_cache {
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::new(row_w, 26.0), Sense::hover());

                        let hidden_global =
                            matches_path_or_ancestor(&share.hidden_paths, &row.rel_posix);
                        let hidden_prof = active_prof.is_some_and(|p| {
                            matches_path_or_ancestor(&p.hidden_paths, &row.rel_posix)
                        });
                        let unhidden_global =
                            matches_path_or_ancestor(&share.unhidden_paths, &row.rel_posix);
                        let unhidden_prof = active_prof.is_some_and(|p| {
                            matches_path_or_ancestor(&p.unhidden_paths, &row.rel_posix)
                        });
                        let hidden_by_exclusion =
                            row.is_excluded_default && !(unhidden_global || unhidden_prof);
                        let is_hidden_effective = share.is_hidden_effective(
                            &row.rel_posix,
                            row.is_excluded_default,
                            active_prof,
                        );

                        let nodl_global =
                            matches_path_or_ancestor(&share.no_download_paths, &row.rel_posix);
                        let nodl_prof = active_prof.is_some_and(|p| {
                            matches_path_or_ancestor(&p.no_download_paths, &row.rel_posix)
                        });

                        if resp.hovered() {
                            ui.painter().rect_filled(
                                r,
                                CornerRadius::same(6),
                                pal.surface_elevated,
                            );
                        }

                        let base_x = r.left() + 10.0;
                        for (lvl, has_next) in row.ancestor_has_next.iter().enumerate() {
                            if *has_next {
                                let lx = base_x + (lvl as f32) * indent_step;
                                ui.painter().line_segment(
                                    [Pos2::new(lx, r.top()), Pos2::new(lx, r.bottom())],
                                    Stroke::new(1.0, line_col),
                                );
                            }
                        }
                        let cur_x = base_x + (row.depth as f32) * indent_step;
                        let cy = r.center().y;
                        let v_bot = if row.is_last { cy } else { r.bottom() };
                        ui.painter().line_segment(
                            [Pos2::new(cur_x, r.top()), Pos2::new(cur_x, v_bot)],
                            Stroke::new(1.0, line_col),
                        );
                        ui.painter().line_segment(
                            [Pos2::new(cur_x, cy), Pos2::new(cur_x + 10.0, cy)],
                            Stroke::new(1.0, line_col),
                        );

                        let mut x = cur_x + 14.0;
                        let is_expanded =
                            expanded_set.is_some_and(|set| set.contains(&row.rel_posix));

                        let actions_w = if show_dl_col { 58.0 } else { 30.0 };
                        let label_rect = Rect::from_min_max(
                            Pos2::new(x, r.top()),
                            Pos2::new((r.right() - actions_w - 4.0).max(x + 20.0), r.bottom()),
                        );
                        if row.is_dir && row.has_children {
                            let dir_resp = ui.interact(
                                label_rect,
                                ui.scope_id().with(("exp", sel_id, &row.rel_posix)),
                                Sense::click(),
                            );
                            if dir_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            paint_glyph(
                                ui.painter(),
                                Pos2::new(x + 5.0, cy),
                                if is_expanded {
                                    Icon::ChevronDown
                                } else {
                                    Icon::ChevronRight
                                },
                                13.0,
                                pal.on_surface_muted,
                            );
                            x += 14.0;
                            if dir_resp.clicked() {
                                toggle_expand = Some(row.rel_posix.clone());
                            }
                        }

                        let icon_col = if is_hidden_effective {
                            pal.outline_variant
                        } else if row.is_dir {
                            pal.accent
                        } else {
                            pal.on_surface_muted
                        };
                        if row.is_dir {
                            paint_glyph(
                                ui.painter(),
                                Pos2::new(x + 7.0, cy),
                                if is_expanded {
                                    Icon::FolderOpen
                                } else {
                                    Icon::Folder
                                },
                                14.0,
                                icon_col,
                            );
                        } else {
                            paint_glyph(
                                ui.painter(),
                                Pos2::new(x + 7.0, cy),
                                file_tree_icon(&row.name),
                                14.0,
                                icon_col,
                            );
                        }
                        x += 18.0;

                        let display_name = if row.is_dir {
                            format!("{}/", row.name)
                        } else {
                            row.name.clone()
                        };
                        let avail_name_w = (label_rect.right() - x).max(24.0);
                        let name_trunc = truncate_text_to_width(
                            ui.painter(),
                            &display_name,
                            FontId::monospace(11.5),
                            avail_name_w,
                        );
                        let name_col = if is_hidden_effective {
                            pal.on_surface_muted.gamma_multiply(0.55)
                        } else {
                            pal.on_surface
                        };
                        let name_gal = ui.painter().layout_no_wrap(
                            name_trunc,
                            FontId::monospace(11.5),
                            name_col,
                        );
                        let name_w = name_gal.size().x;
                        ui.painter().galley(
                            Pos2::new(x, cy - name_gal.size().y * 0.5),
                            name_gal,
                            name_col,
                        );
                        if is_hidden_effective {
                            ui.painter().line_segment(
                                [Pos2::new(x, cy), Pos2::new(x + name_w, cy)],
                                Stroke::new(1.0, pal.on_surface_muted.gamma_multiply(0.6)),
                            );
                        }

                        let hide_rect = Rect::from_center_size(
                            Pos2::new(r.right() - 14.0, cy),
                            Vec2::splat(22.0),
                        );
                        let hide_resp = ui.interact(
                            hide_rect,
                            ui.scope_id().with(("hide", sel_id, &row.rel_posix)),
                            Sense::click(),
                        );
                        if hide_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_filled(
                                hide_rect,
                                CornerRadius::same(5),
                                pal.surface_card,
                            );
                        }
                        let hidden_direct_global = share.hidden_paths.contains(&row.rel_posix);
                        let hidden_direct_prof = active_prof
                            .is_some_and(|p| p.hidden_paths.contains(&row.rel_posix));
                        let hide_locked_by_global = active_prof.is_some() && hidden_global;

                        let (hide_ic, hide_col) = if hidden_global {
                            (Icon::Unlink, pal.red_disconnect)
                        } else if hidden_prof {
                            (Icon::Unlink, pal.amber_pause)
                        } else if hidden_by_exclusion {
                            (Icon::Unlink, pal.on_surface_muted)
                        } else {
                            (Icon::Link, pal.led_green)
                        };
                        paint_glyph(ui.painter(), hide_rect.center(), hide_ic, 14.0, hide_col);
                        let hide_tip = if hide_locked_by_global {
                            "Heredado de Global: oculto para todos (cámbialo en Global)"
                        } else if hidden_global && !hidden_direct_global {
                            "Heredado de carpeta padre (oculta globalmente)"
                        } else if hidden_global {
                            "Oculto globalmente para todos (clic para mostrar)"
                        } else if hidden_prof && !hidden_direct_prof {
                            "Heredado de carpeta padre (oculta para este usuario)"
                        } else if hidden_prof {
                            "Oculto para este usuario (clic para mostrar)"
                        } else if hidden_by_exclusion {
                            if active_prof.is_some() {
                                "Oculto por exclusión por defecto · Clic para mostrar a este usuario"
                            } else {
                                "Oculto por exclusión por defecto · Clic para mostrar globalmente"
                            }
                        } else if row.is_excluded_default {
                            if active_prof.is_some() {
                                "Mostrado manualmente (exclusión) · Clic para volver a ocultar"
                            } else {
                                "Mostrado manualmente en Global (exclusión) · Clic para volver a ocultar"
                            }
                        } else if active_prof.is_some() {
                            "Visible · Clic para ocultar solo a este usuario"
                        } else {
                            "Visible · Clic para ocultar globalmente (lo heredarán todos)"
                        };
                        if hide_resp.on_hover_text(hide_tip).clicked() && !hide_locked_by_global {
                            toggle_hide = Some((row.rel_posix.clone(), row.is_excluded_default));
                        }

                        if show_dl_col {
                            let dl_rect = Rect::from_center_size(
                                Pos2::new(r.right() - 40.0, cy),
                                Vec2::splat(22.0),
                            );
                            let dl_resp = ui.interact(
                                dl_rect,
                                ui.scope_id().with(("nodl", sel_id, &row.rel_posix)),
                                Sense::click(),
                            );
                            if dl_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                ui.painter().rect_filled(
                                    dl_rect,
                                    CornerRadius::same(5),
                                    pal.surface_card,
                                );
                            }
                            let nodl_direct_global =
                                share.no_download_paths.contains(&row.rel_posix);
                            let nodl_direct_prof = active_prof
                                .is_some_and(|p| p.no_download_paths.contains(&row.rel_posix));
                            let nodl_locked_by_global = active_prof.is_some() && nodl_global;

                            let (dl_ic, dl_col) = if nodl_global {
                                (Icon::Lock, pal.red_disconnect)
                            } else if nodl_prof {
                                (Icon::Lock, pal.amber_pause)
                            } else {
                                (Icon::Download, pal.accent_on_soft)
                            };
                            paint_glyph(ui.painter(), dl_rect.center(), dl_ic, 14.0, dl_col);
                            let dl_tip = if nodl_locked_by_global {
                                "Heredado de Global: descarga bloqueada (cámbialo en Global)"
                            } else if nodl_global && !nodl_direct_global {
                                "Heredado de carpeta padre (sin descarga globalmente)"
                            } else if nodl_global {
                                "Descarga bloqueada globalmente para todos (clic para permitir)"
                            } else if nodl_prof && !nodl_direct_prof {
                                "Heredado de carpeta padre (sin descarga para este usuario)"
                            } else if nodl_prof {
                                "Descarga bloqueada para este usuario (clic para permitir)"
                            } else if active_prof.is_some() {
                                "Descargable · Clic para bloquear descarga a este usuario"
                            } else {
                                "Descargable · Clic para bloquear descarga globalmente"
                            };
                            if dl_resp.on_hover_text(dl_tip).clicked() && !nodl_locked_by_global {
                                toggle_nodl = Some(row.rel_posix.clone());
                            }
                        }
                    }

                    if state.tree_rows_cache.is_empty() {
                        ui.label(
                            RichText::new("Carpeta vacía o solo contiene archivos ignorados.")
                                .size(11.5)
                                .color(pal.on_surface_muted),
                        );
                    }
                });
        });

    if let Some(dir_rel) = toggle_expand {
        let set = state.expanded_dirs.entry(sel_id.to_string()).or_default();
        if !set.remove(&dir_rel) {
            set.insert(dir_rel);
        }
        state.refresh_selected_tree();
    }

    if let Some((rel, is_excl)) = toggle_hide {
        if let Ok(mut guard) = state.shares.write() {
            if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                if let Some(ref pid) = selected_prof_id {
                    let unhidden_by_global = matches_path_or_ancestor(&sh.unhidden_paths, &rel);
                    if let Some(prof) = sh.passwords.iter_mut().find(|p| p.id == *pid) {
                        if is_excl {
                            if prof.hidden_paths.remove(&rel) {
                                // Ya vuelve a heredar de global (visible)
                            } else if prof.unhidden_paths.remove(&rel) {
                                // Vuelve a quedar oculto por exclusión por defecto
                            } else if unhidden_by_global {
                                // Global lo desocultó, pero el usuario quiere ocultarlo para sí
                                prof.hidden_paths.insert(rel);
                            } else {
                                // Estaba oculto por exclusión → mostrarlo manualmente para este usuario
                                prof.unhidden_paths.insert(rel);
                            }
                        } else if !prof.hidden_paths.remove(&rel) {
                            prof.hidden_paths.insert(rel);
                        }
                    }
                } else if is_excl {
                    if sh.hidden_paths.remove(&rel) || !sh.unhidden_paths.remove(&rel) {
                        sh.unhidden_paths.insert(rel);
                    }
                } else if !sh.hidden_paths.remove(&rel) {
                    sh.hidden_paths.insert(rel);
                }
            }
        }
        state.save_shares_now();
    }

    if let Some(rel) = toggle_nodl {
        if let Ok(mut guard) = state.shares.write() {
            if let Some(sh) = guard.iter_mut().find(|s| s.id == sel_id) {
                if let Some(ref pid) = selected_prof_id {
                    if let Some(prof) = sh.passwords.iter_mut().find(|p| p.id == *pid) {
                        if !prof.no_download_paths.remove(&rel) {
                            prof.no_download_paths.insert(rel);
                        }
                    }
                } else if !sh.no_download_paths.remove(&rel) {
                    sh.no_download_paths.insert(rel);
                }
            }
        }
        state.save_shares_now();
    }
}

fn file_tree_icon(name: &str) -> Icon {
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" | "bmp" | "svg" | "tif" | "tiff"
        | "avif" | "heic" | "heif" => Icon::FileImage,
        "mp4" | "webm" | "mov" | "m4v" | "ogv" | "avi" | "mkv" | "wmv" | "flv" | "mpg"
        | "mpeg" | "3gp" => Icon::FilePlay,
        "mp3" | "wav" | "ogg" | "m4a" | "flac" | "aac" | "wma" | "opus" | "aiff" | "mid"
        | "midi" => Icon::FileMusic,
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "lz" | "lz4"
        | "cab" | "iso" | "dmg" => Icon::FileArchive,
        "rs" | "py" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "toml" | "json" | "jsonc"
        | "yaml" | "yml" | "html" | "htm" | "css" | "scss" | "sass" | "less" | "c" | "cpp"
        | "cc" | "cxx" | "h" | "hpp" | "cs" | "go" | "java" | "kt" | "kts" | "swift" | "php"
        | "rb" | "lua" | "sh" | "bash" | "zsh" | "ps1" | "bat" | "cmd" | "sql" | "xml" | "vue"
        | "svelte" | "astro" | "dart" | "zig" | "nim" | "md" => Icon::FileCode,
        _ => Icon::FileText,
    }
}
