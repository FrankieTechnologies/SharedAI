use egui::{Color32, Pos2};
pub use studio_ui::widgets::file_tree_icon;
pub use studio_ui::{
    cap_center_offset_y, load_cached_svg_mask_texture, paint_custom_svg_icon,
    paint_icon as paint_glyph, paint_two_line_centered, semibold, setup_fonts, Icon,
};

static SVG_CLOUDFLARE: &[u8] = include_bytes!("../../assets/providers/cloudflare.svg");
static SVG_NGROK: &[u8] = include_bytes!("../../assets/providers/ngrok.svg");
static SVG_TAILSCALE: &[u8] = include_bytes!("../../assets/providers/tailscale.svg");
static SVG_PINGGY: &[u8] = include_bytes!("../../assets/providers/pinggy.svg");
static SVG_LOCALHOST_RUN: &[u8] = include_bytes!("../../assets/providers/localhost_run.svg");
static SVG_SERVEO: &[u8] = include_bytes!("../../assets/providers/serveo.svg");
static SVG_LOCALTUNNEL: &[u8] = include_bytes!("../../assets/providers/localtunnel.svg");
static SVG_BOOK_PLUG: &[u8] = include_bytes!("../../assets/icons/book_plug.svg");
static SVG_BOOK_BOOKMARK: &[u8] = include_bytes!("../../assets/icons/book_bookmark.svg");
static SVG_KEY_ROUND_PLUS: &[u8] = include_bytes!("../../assets/icons/key_round_plus.svg");
static SVG_FOLDER_NETWORK: &[u8] = include_bytes!("../../assets/icons/folder_network.svg");
static SVG_FOLDER_NETWORK_OFF: &[u8] = include_bytes!("../../assets/icons/folder_network_off.svg");
static SVG_PLUG_OFF: &[u8] = include_bytes!("../../assets/icons/plug_off.svg");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomIcon {
    BookPlug,
    BookBookmark,
    KeyRoundPlus,
    FolderNetwork,
    FolderNetworkOff,
    PlugOff,
}

impl CustomIcon {
    fn spec(self) -> (&'static str, &'static [u8], Icon) {
        match self {
            CustomIcon::BookPlug => ("sai_book_plug", SVG_BOOK_PLUG, Icon::Plug),
            CustomIcon::BookBookmark => ("sai_book_bookmark", SVG_BOOK_BOOKMARK, Icon::Bookmark),
            CustomIcon::KeyRoundPlus => ("sai_key_round_plus", SVG_KEY_ROUND_PLUS, Icon::KeyRound),
            CustomIcon::FolderNetwork => ("sai_folder_network", SVG_FOLDER_NETWORK, Icon::Folder),
            CustomIcon::FolderNetworkOff => (
                "sai_folder_network_off",
                SVG_FOLDER_NETWORK_OFF,
                Icon::FolderX,
            ),
            CustomIcon::PlugOff => ("sai_plug_off", SVG_PLUG_OFF, Icon::Unplug),
        }
    }
}

pub fn custom_icon_sidebar_tex(
    ctx: &egui::Context,
    icon: CustomIcon,
) -> Option<egui::TextureId> {
    let (key, bytes, _) = icon.spec();
    load_cached_svg_mask_texture(ctx, key, bytes, 18.0).map(|(tex, _)| tex.id())
}

pub fn paint_custom_icon(
    ui: &egui::Ui,
    center: Pos2,
    size: f32,
    icon: CustomIcon,
    tint: Color32,
) {
    let (key, bytes, fallback) = icon.spec();
    paint_custom_svg_icon(ui, key, bytes, fallback, center, size, tint);
}

pub fn paint_provider_logo(
    ui: &egui::Ui,
    center: Pos2,
    size: f32,
    provider: crate::core::tunnel::TunnelProvider,
    tint: Color32,
) {
    use crate::core::tunnel::TunnelProvider;
    let (uri, bytes): (&'static str, &'static [u8]) = match provider {
        TunnelProvider::CloudflareQuick
        | TunnelProvider::CloudflareNamed
        | TunnelProvider::CloudflareWorker => {
            ("bytes://provider_cloudflare.svg", SVG_CLOUDFLARE)
        }
        TunnelProvider::Ngrok => ("bytes://provider_ngrok.svg", SVG_NGROK),
        TunnelProvider::TailscaleFunnel | TunnelProvider::TailscaleMultiNode => {
            ("bytes://provider_tailscale.svg", SVG_TAILSCALE)
        }
        TunnelProvider::Pinggy => ("bytes://provider_pinggy.svg", SVG_PINGGY),
        TunnelProvider::LocalhostRun => ("bytes://provider_localhost_run.svg", SVG_LOCALHOST_RUN),
        TunnelProvider::Serveo => ("bytes://provider_serveo.svg", SVG_SERVEO),
        TunnelProvider::Localtunnel => ("bytes://provider_localtunnel.svg", SVG_LOCALTUNNEL),
    };
    let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(size));
    egui::Image::from_bytes(uri, bytes)
        .fit_to_exact_size(egui::Vec2::splat(size))
        .tint(tint)
        .paint_at(ui, rect);
}

pub fn user_profile_icon(id: &str) -> Icon {
    match id {
        "shield" => Icon::Shield,
        "code" => Icon::Code,
        "terminal" => Icon::Terminal,
        "briefcase" => Icon::Briefcase,
        "crown" => Icon::Crown,
        "star" => Icon::Star,
        "bot" => Icon::Bot,
        "laptop" => Icon::Laptop,
        "key" => Icon::KeyRound,
        "wrench" => Icon::Wrench,
        "heart" => Icon::Heart,
        _ => Icon::User,
    }
}
