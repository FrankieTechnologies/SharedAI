pub mod rows;

pub use rows::{info_link_panel_tile_w, McpLinkTileAction};
pub use studio_ui::widgets::{
    action_nav_card, info_copy_tile_w, info_link_tile_w, paint_divider, paint_status_badge,
    primary_cta_btn, small_accent_btn, small_accent_icon_btn, small_danger_btn,
    small_secondary_btn, small_secondary_icon_btn, toggle_switch, token_copy_tile_w,
    truncate_text_to_width, LinkTileAction, TokenTileAction,
};

use studio_ui::{Icon, ThemePalette};

pub fn secondary_btn(ui: &mut egui::Ui, pal: &ThemePalette, ic: Icon, label: &str) -> bool {
    studio_ui::widgets::secondary_btn(ui, pal, ic, label, true)
}

pub fn setting_toggle_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    title: &str,
    desc: &str,
    on: bool,
) -> bool {
    studio_ui::widgets::setting_toggle_row(ui, pal, title, desc, on, 0.0, |_| {})
}

pub fn styled_singleline_input(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    buf: &mut String,
    w: f32,
    h: f32,
    hint: &str,
) -> egui::Response {
    studio_ui::widgets::styled_singleline_input(ui, pal, buf, w, h, hint, true)
}

pub fn styled_password_input(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    buf: &mut String,
    w: f32,
    h: f32,
    hint: &str,
) -> egui::Response {
    studio_ui::widgets::styled_password_input(ui, pal, hint, buf, w, h, hint)
}
