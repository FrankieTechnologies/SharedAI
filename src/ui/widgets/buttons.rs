use crate::ui::icons::{cap_center_offset_y, paint_glyph, Icon};
use crate::ui::theme::ThemePalette;
use egui::{Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

pub fn paint_chrome_btn(
    painter: &egui::Painter,
    rect: Rect,
    resp: &egui::Response,
    ic: Icon,
    danger: bool,
    pal: &ThemePalette,
) {
    if resp.hovered() {
        let bg = if danger {
            pal.red_soft
        } else {
            pal.surface_elevated
        };
        painter.rect_filled(rect, CornerRadius::same(8), bg);
    }
    let fg = if resp.hovered() && danger {
        pal.red_disconnect
    } else if resp.hovered() {
        pal.on_surface
    } else {
        pal.on_surface_muted
    };
    paint_glyph(painter, rect.center(), ic, 18.0, fg);
}

pub fn primary_cta_btn(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    ic: Icon,
    label: &str,
    enabled: bool,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), sense);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(if enabled {
            egui::CursorIcon::PointingHand
        } else {
            egui::CursorIcon::NotAllowed
        });
    }
    let bg = if enabled {
        if resp.hovered() {
            pal.accent.gamma_multiply(0.92)
        } else {
            pal.accent
        }
    } else {
        pal.surface_elevated
    };
    let fg = if enabled {
        pal.on_accent
    } else {
        pal.on_surface_muted.gamma_multiply(0.55)
    };
    ui.painter().rect(
        r,
        CornerRadius::same(8),
        bg,
        if enabled {
            Stroke::NONE
        } else {
            Stroke::new(1.0, pal.outline)
        },
        StrokeKind::Inside,
    );

    let font = FontId::proportional(14.0);
    let dy = cap_center_offset_y(ui.painter(), &font);
    let gal = ui.painter().layout_no_wrap(label.to_string(), font, fg);
    let total_w = 22.0 + gal.size().x;
    let x0 = r.center().x - total_w * 0.5;
    paint_glyph(ui.painter(), Pos2::new(x0 + 8.0, r.center().y), ic, 16.0, fg);
    ui.painter()
        .galley(Pos2::new(x0 + 22.0, r.center().y - dy), gal, fg);
    enabled && resp.clicked()
}

pub fn secondary_btn(ui: &mut egui::Ui, pal: &ThemePalette, ic: Icon, label: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hovered = resp.hovered();
    ui.painter().rect(
        r,
        CornerRadius::same(8),
        if hovered {
            pal.outline
        } else {
            pal.surface_elevated
        },
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );
    let font = FontId::proportional(12.0);
    let dy = cap_center_offset_y(ui.painter(), &font);
    let gal = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, pal.on_surface);
    let total_w = 22.0 + gal.size().x;
    let x0 = r.center().x - total_w * 0.5;
    paint_glyph(
        ui.painter(),
        Pos2::new(x0 + 8.0, r.center().y),
        ic,
        16.0,
        pal.on_surface_muted,
    );
    ui.painter()
        .galley(Pos2::new(x0 + 22.0, r.center().y - dy), gal, pal.on_surface);
    resp.clicked()
}

pub fn small_accent_btn(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    label: &str,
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
    let font = FontId::proportional(12.0);
    let dy = cap_center_offset_y(ui.painter(), &font);
    let gal = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, pal.on_accent);
    ui.painter().galley(
        Pos2::new(r.center().x - gal.size().x * 0.5, r.center().y - dy),
        gal,
        pal.on_accent,
    );
    resp.clicked()
}

pub fn small_secondary_btn(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    label: &str,
    w: f32,
    h: f32,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect(
        r,
        CornerRadius::same(8),
        if resp.hovered() {
            pal.surface
        } else {
            pal.surface_elevated
        },
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );
    let font = FontId::proportional(12.0);
    let dy = cap_center_offset_y(ui.painter(), &font);
    let gal = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, pal.on_surface);
    ui.painter().galley(
        Pos2::new(r.center().x - gal.size().x * 0.5, r.center().y - dy),
        gal,
        pal.on_surface,
    );
    resp.clicked()
}

pub fn small_secondary_icon_btn(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    icon: Icon,
    label: &str,
    w: f32,
    h: f32,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect(
        r,
        CornerRadius::same(8),
        if resp.hovered() {
            pal.surface
        } else {
            pal.surface_elevated
        },
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );
    let font = FontId::proportional(12.0);
    let dy = cap_center_offset_y(ui.painter(), &font);
    let gal = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, pal.on_surface);
    let icon_sz = 14.5;
    let gap = 6.0;
    let total_w = icon_sz + gap + gal.size().x;
    let start_x = r.center().x - total_w * 0.5;
    paint_glyph(
        ui.painter(),
        Pos2::new(start_x + icon_sz * 0.5, r.center().y),
        icon,
        icon_sz,
        pal.on_surface,
    );
    ui.painter().galley(
        Pos2::new(start_x + icon_sz + gap, r.center().y - dy),
        gal,
        pal.on_surface,
    );
    resp.clicked()
}

pub fn small_danger_btn(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    label: &str,
    w: f32,
    h: f32,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect(
        r,
        CornerRadius::same(8),
        pal.red_soft,
        Stroke::new(1.0, pal.red_border),
        StrokeKind::Inside,
    );
    let font = FontId::proportional(12.0);
    let dy = cap_center_offset_y(ui.painter(), &font);
    let gal = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, pal.red_disconnect);
    ui.painter().galley(
        Pos2::new(r.center().x - gal.size().x * 0.5, r.center().y - dy),
        gal,
        pal.red_disconnect,
    );
    resp.clicked()
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| -> u8 {
        ((x as f32) + ((y as f32) - (x as f32)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

pub fn toggle_switch(ui: &mut egui::Ui, pal: &ThemePalette, on: bool, a11y_label: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), on, a11y_label)
    });
    let t = ui.ctx().animate_bool_with_time(resp.id, on, 0.14);

    let off_bg = if resp.hovered() {
        pal.surface_elevated
    } else {
        pal.surface
    };
    let on_bg = if resp.hovered() {
        pal.accent.gamma_multiply(0.92)
    } else {
        pal.accent
    };
    let track_bg = lerp_color(off_bg, on_bg, t);
    let track_border = lerp_color(pal.outline, pal.accent, t);
    ui.painter().rect(
        r,
        CornerRadius::same(11),
        track_bg,
        Stroke::new(1.0, track_border),
        StrokeKind::Inside,
    );

    let thumb_x = egui::lerp((r.left() + 11.0)..=(r.right() - 11.0), t);
    let thumb_col = lerp_color(pal.on_surface_muted, pal.on_accent, t);
    ui.painter()
        .circle_filled(Pos2::new(thumb_x, r.center().y), 7.5, thumb_col);

    resp.clicked()
}

pub fn setting_toggle_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    title: &str,
    desc: &str,
    on: bool,
) -> bool {
    let row_w = ui.available_width();
    let text_w = (row_w - 54.0).max(140.0);
    let mut clicked = false;

    ui.allocate_ui_with_layout(
        Vec2::new(row_w, 0.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(text_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_max_width(text_w);
                    ui.label(
                        egui::RichText::new(title)
                            .font(crate::ui::icons::semibold(13.0))
                            .color(pal.on_surface),
                    );
                    ui.label(
                        egui::RichText::new(desc)
                            .size(11.0)
                            .color(pal.on_surface_muted),
                    );
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                clicked = toggle_switch(ui, pal, on, title);
            });
        },
    );

    clicked
}
