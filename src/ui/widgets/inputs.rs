use crate::ui::theme::ThemePalette;
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

pub fn styled_singleline_input(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    buf: &mut String,
    w: f32,
    h: f32,
    hint: &str,
) -> egui::Response {
    styled_singleline_input_inner(ui, pal, buf, w, h, hint, false)
}

pub fn styled_password_input(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    buf: &mut String,
    w: f32,
    h: f32,
    hint: &str,
) -> egui::Response {
    styled_singleline_input_inner(ui, pal, buf, w, h, hint, true)
}

fn styled_singleline_input_inner(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    buf: &mut String,
    w: f32,
    h: f32,
    hint: &str,
    password: bool,
) -> egui::Response {
    let (box_r, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let mono = FontId::monospace(12.0);
    let text_h = ui
        .painter()
        .layout_no_wrap("Xg".to_string(), mono.clone(), pal.on_surface)
        .size()
        .y
        .ceil()
        .clamp(14.0, h - 4.0);
    let text_rect = Rect::from_center_size(
        box_r.center(),
        Vec2::new((box_r.width() - 20.0).max(20.0), text_h),
    );
    ui.painter().rect(
        box_r,
        CornerRadius::same(8),
        pal.surface,
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );
    let hint_col = if pal.is_dark {
        Color32::from_rgb(156, 163, 175)
    } else {
        pal.on_surface_muted
    };
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(text_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.set_clip_rect(box_r.shrink2(Vec2::new(9.0, 2.0)));
    child.spacing_mut().item_spacing = Vec2::ZERO;
    let te = child.add_sized(
        Vec2::new(text_rect.width(), text_h),
        egui::TextEdit::singleline(buf)
            .password(password)
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .font(mono.clone())
            .text_color(pal.on_surface)
            .hint_text(RichText::new(hint).font(mono).color(hint_col))
            .clip_text(true),
    );
    if te.has_focus() {
        ui.painter().rect_stroke(
            box_r,
            CornerRadius::same(8),
            Stroke::new(1.0, pal.accent),
            StrokeKind::Inside,
        );
    }
    te
}

pub fn truncate_text_to_width(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    max_w: f32,
) -> String {
    if painter
        .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x
        <= max_w
    {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cand: String = chars[..mid].iter().collect::<String>() + "...";
        if painter
            .layout_no_wrap(cand, font.clone(), Color32::WHITE)
            .size()
            .x
            <= max_w
        {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    if lo == 0 {
        "...".to_string()
    } else {
        chars[..lo].iter().collect::<String>() + "..."
    }
}
