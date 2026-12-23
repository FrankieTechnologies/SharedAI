use crate::core::shares::{AccessProfile, SharedFolder};
use crate::ui::state::{AppState, AppTab, LogEntry, LogSource, OptionsTab, ShareRightView};
use eframe::egui;
use egui::ViewportCommand;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct ScreenshotRunner {
    out_dir: PathBuf,
    step: usize,
    wait_frames: u8,
    pending_done: Option<Arc<AtomicBool>>,
    initialized: bool,
}

struct ShotSpec {
    filename: &'static str,
    configure: fn(&mut AppState),
}

const SHOTS: &[ShotSpec] = &[
    ShotSpec {
        filename: "01_tuneles.png",
        configure: |s| {
            s.options_win.open = false;
            s.sidebar.expanded = false;
            s.active_tab = AppTab::Tunnel;
        },
    },
    ShotSpec {
        filename: "02_sidebar_expandida.png",
        configure: |s| {
            s.options_win.open = false;
            s.active_tab = AppTab::Tunnel;
            s.sidebar.expanded = true;
        },
    },
    ShotSpec {
        filename: "03_compartidos_principal.png",
        configure: |s| {
            s.options_win.open = false;
            s.sidebar.expanded = false;
            s.active_tab = AppTab::Shares;
            s.share_right_view = ShareRightView::Overview;
            s.selected_profile_id = None;
        },
    },
    ShotSpec {
        filename: "04_compartidos_usuarios.png",
        configure: |s| {
            s.options_win.open = false;
            s.sidebar.expanded = false;
            s.active_tab = AppTab::Shares;
            s.share_right_view = ShareRightView::Users;
        },
    },
    ShotSpec {
        filename: "04b_compartidos_editar_global.png",
        configure: |s| {
            s.options_win.open = false;
            s.sidebar.expanded = false;
            s.active_tab = AppTab::Shares;
            s.global_req_password = true;
            s.global_pw_buf = "global-pass".to_string();
            s.share_right_view = ShareRightView::EditGlobal;
        },
    },
    ShotSpec {
        filename: "04c_compartidos_crear_usuario.png",
        configure: |s| {
            s.options_win.open = false;
            s.sidebar.expanded = false;
            s.active_tab = AppTab::Shares;
            s.editing_user_id = None;
            s.user_label_buf = "Carlos (Diseño)".to_string();
            s.user_username_buf = "carlos_ext".to_string();
            s.user_password_buf = "clave-2026".to_string();
            s.user_req_username = true;
            s.user_req_password = true;
            s.user_allow_downloads = true;
            s.share_right_view = ShareRightView::EditUser;
        },
    },
    ShotSpec {
        filename: "04d_compartidos_editar_usuario.png",
        configure: |s| {
            s.options_win.open = false;
            s.sidebar.expanded = false;
            s.active_tab = AppTab::Shares;
            s.editing_user_id = Some("pw_dev".to_string());
            s.user_label_buf = "Equipo Dev".to_string();
            s.user_username_buf = "dev_team".to_string();
            s.user_password_buf = "dev-access".to_string();
            s.user_req_username = true;
            s.user_req_password = true;
            s.user_allow_downloads = true;
            s.share_right_view = ShareRightView::EditUser;
        },
    },
    ShotSpec {
        filename: "05_compartidos_arbol.png",
        configure: |s| {
            s.options_win.open = false;
            s.sidebar.expanded = false;
            s.active_tab = AppTab::Shares;
            s.share_right_view = ShareRightView::Tree;
            s.selected_profile_id = Some("pw_guest".to_string());
            s.refresh_selected_tree();
        },
    },
    ShotSpec {
        filename: "06_github_gist.png",
        configure: |s| {
            s.options_win.open = false;
            s.sidebar.expanded = false;
            s.active_tab = AppTab::Gist;
        },
    },
    ShotSpec {
        filename: "07_actividad_logs.png",
        configure: |s| {
            s.options_win.open = false;
            s.sidebar.expanded = false;
            s.active_tab = AppTab::Logs;
        },
    },
    ShotSpec {
        filename: "08_config_apariencia.png",
        configure: |s| {
            s.sidebar.expanded = false;
            s.active_tab = AppTab::Shares;
            s.options_win.open = true;
            s.options_tab = OptionsTab::Appearance;
        },
    },
    ShotSpec {
        filename: "09_config_sistema.png",
        configure: |s| {
            s.sidebar.expanded = false;
            s.options_win.open = true;
            s.options_tab = OptionsTab::System;
        },
    },
    ShotSpec {
        filename: "10_config_filtros.png",
        configure: |s| {
            s.sidebar.expanded = false;
            s.options_win.open = true;
            s.options_tab = OptionsTab::Exclusions;
            s.editing_github_token = false;
        },
    },
];

impl ScreenshotRunner {
    pub fn new(out_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&out_dir);
        Self {
            out_dir,
            step: 0,
            wait_frames: 6,
            pending_done: None,
            initialized: false,
        }
    }

    pub fn tick(&mut self, state: &mut AppState, ctx: &egui::Context) {
        if !self.initialized {
            seed_demo_state(state);
            if let Some(spec) = SHOTS.first() {
                (spec.configure)(state);
            }
            self.initialized = true;
            self.wait_frames = 8;
            ctx.request_repaint();
            return;
        }

        if let Some(flag) = &self.pending_done {
            if flag.load(Ordering::Acquire) {
                self.pending_done = None;
                self.step += 1;
                if let Some(next_spec) = SHOTS.get(self.step) {
                    (next_spec.configure)(state);
                    self.wait_frames = if next_spec.filename.contains("sidebar") {
                        20
                    } else {
                        6
                    };
                } else {
                    state.should_quit = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            ctx.request_repaint();
            return;
        }

        if self.step >= SHOTS.len() {
            state.should_quit = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }

        if self.wait_frames > 0 {
            self.wait_frames -= 1;
            ctx.request_repaint();
        } else if let Some(spec) = SHOTS.get(self.step) {
            let path = self.out_dir.join(spec.filename);
            let done = Arc::new(AtomicBool::new(false));
            let done_cb = Arc::clone(&done);
            let ctx_cb = ctx.clone();
            self.pending_done = Some(done);
            ctx.request_screenshot(move |img| {
                let _ = save_color_image_png(&path, &img);
                done_cb.store(true, Ordering::Release);
                ctx_cb.request_repaint();
            });
            ctx.request_repaint();
        }
    }
}

fn seed_demo_state(state: &mut AppState) {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    state.config.last_folder = cwd.display().to_string();
    state.public_url = Some("https://demo-sharedxai.trycloudflare.com".to_string());
    state.gist_desc_buf = "Snapshot arquitectura SharedxAI (Rust/egui)".to_string();
    state.gist_subfolder_buf = "src".to_string();
    if state.github_token_buf.trim().is_empty() {
        state.github_token_buf = "ghp_demo00000000000000000000000009x2".to_string();
    }

    let mut hidden_global = HashSet::new();
    hidden_global.insert("legacy-python".to_string());

    let mut no_dl_global = HashSet::new();
    no_dl_global.insert("Cargo.lock".to_string());

    let mut guest_hidden = HashSet::new();
    guest_hidden.insert("src/platform.rs".to_string());
    guest_hidden.insert("src/config.rs".to_string());

    let mut guest_no_dl = HashSet::new();
    guest_no_dl.insert("Cargo.toml".to_string());

    let share1 = SharedFolder {
        id: "demo_share_1".to_string(),
        root_dir: cwd.clone(),
        extra_dirs: Vec::new(),
        session_name: "sharedxai".to_string(),
        secret_token: "a9f3c21b8e4d".to_string(),
        active: true,
        auto_start: true,
        allow_downloads: true,
        multi_user: true,
        show_user_list: true,
        global_access_enabled: true,
        global_require_password: true,
        global_password: "global-pass".to_string(),
        hidden_paths: hidden_global,
        unhidden_paths: HashSet::new(),
        no_download_paths: no_dl_global,
        passwords: vec![
            AccessProfile {
                id: "pw_dev".to_string(),
                label: "Equipo Dev".to_string(),
                username: "dev_team".to_string(),
                password: "dev-access".to_string(),
                icon: "code".to_string(),
                icon_color: "#3B82F6".to_string(),
                require_username: true,
                require_password: true,
                allow_downloads: true,
                hidden_paths: HashSet::new(),
                unhidden_paths: HashSet::new(),
                no_download_paths: HashSet::new(),
                allow_download_paths: HashSet::new(),
            },
            AccessProfile {
                id: "pw_guest".to_string(),
                label: "Invitado IA".to_string(),
                username: "ia_guest".to_string(),
                password: "ia-readonly".to_string(),
                icon: "bot".to_string(),
                icon_color: "#10B981".to_string(),
                require_username: false,
                require_password: true,
                allow_downloads: false,
                hidden_paths: guest_hidden,
                unhidden_paths: HashSet::new(),
                no_download_paths: guest_no_dl,
                allow_download_paths: HashSet::new(),
            },
        ],
        sync_enabled: false,
        sync_token: String::new(),
        sync_read_only: true,
        sync_require_password: false,
        sync_password: String::new(),
        sync_hidden_paths: HashSet::new(),
        sync_unhidden_paths: HashSet::new(),
        req_count: 14,
    };

    let share2 = SharedFolder {
        id: "demo_share_2".to_string(),
        root_dir: cwd.join("src"),
        extra_dirs: Vec::new(),
        session_name: "solo-codigo".to_string(),
        secret_token: "7b2e19fa04c1".to_string(),
        active: true,
        auto_start: false,
        allow_downloads: false,
        multi_user: false,
        show_user_list: true,
        global_access_enabled: true,
        global_require_password: false,
        global_password: String::new(),
        hidden_paths: HashSet::new(),
        unhidden_paths: HashSet::new(),
        no_download_paths: HashSet::new(),
        passwords: Vec::new(),
        sync_enabled: false,
        sync_token: String::new(),
        sync_read_only: true,
        sync_require_password: false,
        sync_password: String::new(),
        sync_hidden_paths: HashSet::new(),
        sync_unhidden_paths: HashSet::new(),
        req_count: 3,
    };

    let share3 = SharedFolder {
        id: "demo_share_3".to_string(),
        root_dir: cwd.join("legacy-python"),
        extra_dirs: Vec::new(),
        session_name: "legacy-scripts".to_string(),
        secret_token: "5d88e1092a3f".to_string(),
        active: false,
        auto_start: false,
        allow_downloads: false,
        multi_user: false,
        show_user_list: true,
        global_access_enabled: true,
        global_require_password: false,
        global_password: String::new(),
        hidden_paths: HashSet::new(),
        unhidden_paths: HashSet::new(),
        no_download_paths: HashSet::new(),
        passwords: Vec::new(),
        sync_enabled: false,
        sync_token: String::new(),
        sync_read_only: true,
        sync_require_password: false,
        sync_password: String::new(),
        sync_hidden_paths: HashSet::new(),
        sync_unhidden_paths: HashSet::new(),
        req_count: 0,
    };

    if let Ok(mut guard) = state.shares.write() {
        *guard = vec![share1, share2, share3];
    }
    state.selected_share_id = Some("demo_share_1".to_string());
    let mut expanded = HashSet::new();
    expanded.insert("src".to_string());
    expanded.insert("src/ui".to_string());
    state
        .expanded_dirs
        .insert("demo_share_1".to_string(), expanded);
    state.refresh_selected_tree();

    state.logs = vec![
        LogEntry {
            time: "17:40:12".to_string(),
            source: LogSource::Server,
            message: "Servidor HTTP iniciado en http://127.0.0.1:8787 (2 compartidos activos)"
                .to_string(),
        },
        LogEntry {
            time: "17:40:15".to_string(),
            source: LogSource::Tunnel,
            message: "Cloudflare Quick Tunnel activo: https://demo-sharedxai.trycloudflare.com"
                .to_string(),
        },
        LogEntry {
            time: "17:41:02".to_string(),
            source: LogSource::Server,
            message: "GET /sharedxai/a9f3c21b8e4d/ -> 200 OK (perfil: Invitado IA)".to_string(),
        },
        LogEntry {
            time: "17:41:19".to_string(),
            source: LogSource::Server,
            message: "GET /sharedxai/a9f3c21b8e4d/raw/src/main.rs -> 200 OK".to_string(),
        },
        LogEntry {
            time: "17:42:05".to_string(),
            source: LogSource::Gist,
            message: "Listo para publicar snapshots en GitHub Gist.".to_string(),
        },
    ];
}

/// Codifica un `egui::ColorImage` como PNG RGBA estándar (bloques deflate sin compresión).
fn save_color_image_png(path: &PathBuf, image: &egui::ColorImage) -> std::io::Result<()> {
    let width = image.resolution()[0] as u32;
    let height = image.resolution()[1] as u32;

    let mut raw = Vec::with_capacity((height as usize) * (1 + (width as usize) * 4));
    for y in 0..height as usize {
        raw.push(0u8); // Filter type: None
        let row_start = y * width as usize;
        for x in 0..width as usize {
            let c = image.pixels()[row_start + x];
            raw.push(c.r());
            raw.push(c.g());
            raw.push(c.b());
            raw.push(c.a());
        }
    }

    let zlib = zlib_store(&raw);

    let mut out = Vec::with_capacity(zlib.len() + 128);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_png_chunk(&mut out, b"IHDR", &ihdr);
    write_png_chunk(&mut out, b"IDAT", &zlib);
    write_png_chunk(&mut out, b"IEND", &[]);

    fs::write(path, out)
}

fn zlib_store(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + (data.len() / 65535 + 1) * 5 + 6);
    out.push(0x78);
    out.push(0x01);

    let mut offset = 0usize;
    while offset < data.len() || (data.is_empty() && offset == 0) {
        let end = (offset + 65535).min(data.len());
        let is_last = end == data.len();
        let block = &data[offset..end];
        let len = block.len() as u16;
        out.push(if is_last { 1 } else { 0 });
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(block);
        offset = end;
        if data.is_empty() {
            break;
        }
    }

    let adler = adler32(data);
    out.extend_from_slice(&adler.to_be_bytes());
    out
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn write_png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    let mut crc_input = Vec::with_capacity(4 + payload.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(payload);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}
