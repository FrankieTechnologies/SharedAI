use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Pos2};
pub use lucide_icons::Icon;
use std::sync::Arc;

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

pub fn paint_custom_icon(
    ui: &egui::Ui,
    center: Pos2,
    size: f32,
    icon: CustomIcon,
    tint: Color32,
) {
    let (uri, bytes): (&'static str, &'static [u8]) = match icon {
        CustomIcon::BookPlug => ("bytes://custom_book_plug.svg", SVG_BOOK_PLUG),
        CustomIcon::BookBookmark => ("bytes://custom_book_bookmark.svg", SVG_BOOK_BOOKMARK),
        CustomIcon::KeyRoundPlus => ("bytes://custom_key_round_plus.svg", SVG_KEY_ROUND_PLUS),
        CustomIcon::FolderNetwork => ("bytes://custom_folder_network.svg", SVG_FOLDER_NETWORK),
        CustomIcon::FolderNetworkOff => (
            "bytes://custom_folder_network_off.svg",
            SVG_FOLDER_NETWORK_OFF,
        ),
        CustomIcon::PlugOff => ("bytes://custom_plug_off.svg", SVG_PLUG_OFF),
    };
    let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(size));
    egui::Image::from_bytes(uri, bytes)
        .fit_to_exact_size(egui::Vec2::splat(size))
        .tint(tint)
        .paint_at(ui, rect);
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

pub fn icon_family() -> FontFamily {
    FontFamily::Name("icons".into())
}

pub fn semibold_family() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, semibold_family())
}

pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "lucide".to_owned(),
        Arc::new(FontData::from_static(lucide_icons::LUCIDE_FONT_BYTES)),
    );

    if let Some(segoe_bytes) = load_windows_font(&["segoeui.ttf", "SegUIVar.ttf"]) {
        fonts.font_data.insert(
            "segoe_ui".to_owned(),
            Arc::new(FontData::from_owned(segoe_bytes)),
        );
        if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
            list.insert(0, "segoe_ui".to_owned());
        }
    }

    if let Some(sb_bytes) = load_windows_font(&["seguisb.ttf", "segoeuib.ttf", "segoeui.ttf"]) {
        fonts.font_data.insert(
            "segoe_ui_sb".to_owned(),
            Arc::new(FontData::from_owned(sb_bytes)),
        );
        fonts.families.insert(
            semibold_family(),
            vec!["segoe_ui_sb".to_owned(), "lucide".to_owned()],
        );
    } else {
        fonts
            .families
            .insert(semibold_family(), vec!["lucide".to_owned()]);
    }

    if let Some(mono_bytes) = load_windows_font(&["CascadiaMono.ttf", "consola.ttf"]) {
        fonts.font_data.insert(
            "win_mono".to_owned(),
            Arc::new(FontData::from_owned(mono_bytes)),
        );
        if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
            list.insert(0, "win_mono".to_owned());
        }
    }

    fonts
        .families
        .insert(icon_family(), vec!["lucide".to_owned()]);

    if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
        list.push("lucide".to_owned());
    }

    ctx.set_fonts(fonts);
}

fn load_windows_font(candidates: &[&str]) -> Option<Vec<u8>> {
    let win_dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    let fonts_dir = win_dir.join("Fonts");
    for name in candidates {
        let path = fonts_dir.join(name);
        if let Ok(bytes) = std::fs::read(&path) {
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
    }
    None
}

pub fn paint_glyph(painter: &egui::Painter, center: Pos2, icon: Icon, size: f32, color: Color32) {
    let mut s = String::with_capacity(4);
    s.push(icon.unicode());
    let gal = painter.layout_no_wrap(s, FontId::new(size, icon_family()), color);
    let b = gal.mesh_bounds;
    let cx = if b.is_finite() {
        b.center().x
    } else {
        gal.size().x * 0.5
    };
    let cy = if b.is_finite() {
        b.center().y
    } else {
        gal.size().y * 0.5
    };
    painter.galley(Pos2::new(center.x - cx, center.y - cy), gal, color);
}

pub fn font_cap_bounds_y(painter: &egui::Painter, font: &FontId) -> (f32, f32) {
    let h_gal = painter.layout_no_wrap("H".to_string(), font.clone(), Color32::WHITE);
    let b = h_gal.mesh_bounds;
    if b.is_finite() && b.height() > 0.5 {
        (b.min.y, b.max.y)
    } else {
        (0.0, h_gal.size().y)
    }
}

pub fn cap_center_offset_y(painter: &egui::Painter, font: &FontId) -> f32 {
    let (top, bot) = font_cap_bounds_y(painter, font);
    (top + bot) * 0.5
}

#[allow(clippy::too_many_arguments)]
pub fn paint_two_line_centered(
    painter: &egui::Painter,
    x: f32,
    center_y: f32,
    title: &str,
    title_font: FontId,
    title_col: Color32,
    desc: &str,
    desc_font: FontId,
    desc_col: Color32,
    cap_gap: f32,
) {
    let (t_cap_top, t_cap_bot) = font_cap_bounds_y(painter, &title_font);
    let (d_cap_top, d_cap_bot) = font_cap_bounds_y(painter, &desc_font);
    let t_gal = painter.layout_no_wrap(title.to_string(), title_font, title_col);
    let d_gal = painter.layout_no_wrap(desc.to_string(), desc_font, desc_col);

    let title_cap_h = (t_cap_bot - t_cap_top).max(1.0);
    let desc_cap_h = (d_cap_bot - d_cap_top).max(1.0);
    let total_ink_h = title_cap_h + cap_gap + desc_cap_h;
    let ink_top = center_y - total_ink_h * 0.5;
    let title_y = ink_top - t_cap_top;
    let desc_y = ink_top + title_cap_h + cap_gap - d_cap_top;

    painter.galley(Pos2::new(x, title_y), t_gal, title_col);
    painter.galley(Pos2::new(x, desc_y), d_gal, desc_col);
}

/// Icono Lucide según extensión de archivo (compartido entre pestaña Compartidos y Perfiles MCP).
pub fn file_tree_icon(name: &str) -> Icon {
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
