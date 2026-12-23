use crate::config::{sanitize_session_name, AppConfig};
use crate::core::gist::{
    delete_gist, load_bundles, save_bundles, upload_folder_as_bundle, GistBundle, GistUploadOpts,
};
use crate::core::mcp::{
    generate_mcp_token, generate_uuid_v4, load_mcp_profiles_on_startup, sanitize_extra_slug,
    save_mcp_profiles, McpProfile, McpRegistry, McpRuntimeState,
};
use crate::core::scanner::ScanRules;
use crate::core::server::{generate_random_token, start_server, RunningServer, ServerLogEvent};
use crate::core::shares::{
    build_interactive_tree_for_share, load_shares_on_startup, save_shares, AccessProfile,
    ShareRegistry, SharedFolder, TreeRow,
};
use crate::core::sync::drive::pick_free_drive_letter;
use crate::core::sync::{
    generate_sync_token, load_sync_mounts, save_sync_mounts, SyncClientManager, SyncMountEntry,
    SyncMountRegistry, SyncServerRuntime, SyncStatus,
};
use crate::core::tunnel::{spawn_tunnel, RunningTunnel, TunnelEvent, TunnelProvider};
use crate::ui::theme::ThemePalette;
use chrono::Local;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use studio_ui::platform::{is_windows_autostart_enabled, set_windows_autostart};
use studio_ui::{
    AppUpdater, OptionsWindowState, SidebarState, ToastState, UpdateChannel, UpdaterConfig,
};
use tokio::sync::mpsc;

pub const AUTOSTART_REG_NAME: &str = "SharedxAI";

/// Fila cacheada del árbol de carpetas MCP: (rel_posix, nombre, es_dir, profundidad, expandido).
pub type McpTreeRow = (String, String, bool, usize, bool);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredSection {
    GitHubGist,
    CloudflareNamed,
    CloudflareWorkers,
    TailscaleMultiNode,
    Ngrok,
    Pinggy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppTab {
    Tunnel,
    Shares,
    Sync,
    McpCreate,
    McpProfiles,
    Gist,
    Logs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncRightView {
    Overview,
    Add,
    History,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpRightView {
    Overview,
    ConnectGuide,
    Security,
    FolderTree,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpClientTab {
    ClaudeWeb,
    ChatGpt,
    GeminiCli,
    LocalStdio,
    TailscaleSetup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionsTab {
    Appearance,
    System,
    Exclusions,
    About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareRightView {
    Overview,
    Settings,
    Users,
    EditGlobal,
    EditUser,
    Tree,
    Sync,
    SyncSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogSource {
    Server,
    Tunnel,
    Gist,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogCategory {
    Shared,
    Mcp,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub time: String,
    pub source: LogSource,
    pub message: String,
}

pub enum AsyncUiResult {
    GistUploaded(Result<GistBundle, String>),
    GistDeleted {
        bundle_idx: usize,
        part_idx: Option<usize>,
        result: Result<(), String>,
    },
    InstallFinished {
        provider: TunnelProvider,
        ok: bool,
        msg: String,
    },
    WinFspInstallFinished {
        ok: bool,
        msg: String,
    },
}

pub struct AppState {
    pub rt: tokio::runtime::Handle,
    pub config: AppConfig,
    pub active_tab: AppTab,
    pub sidebar: SidebarState,
    pub options_win: OptionsWindowState,
    pub options_tab: OptionsTab,
    pub autostart_enabled: bool,

    // Ventana y bandeja del sistema
    pub main_visible: bool,
    pub main_want_focus: bool,
    pub should_quit: bool,
    pub tray_open: bool,
    pub tray_paint_stage: u8,
    pub tray_input_mask: u8,
    pub tray_opened_at: Option<Instant>,
    pub tray_closed_at: Option<Instant>,
    pub tray_pos: Option<egui::Pos2>,
    pub tray_anchor_px: Option<(i32, i32)>,
    pub tray_measured_height: Option<(bool, f32)>,
    pub last_dwm_tray_key: Option<(bool, egui::Color32)>,
    pub last_tray_visuals_pal: Option<ThemePalette>,

    // Inputs de servidor / nueva carpeta
    pub port_buf: String,
    pub session_buf: String,
    pub token_buf: String,
    pub draft_share_dirs: Vec<PathBuf>,
    pub tunnel_new_share_mode: bool,
    pub cf_named_buf: String,
    pub cf_named_domain_buf: String,

    // Multi-share registry compartido en tiempo real con axum
    pub shares: ShareRegistry,
    pub shared_rules: Arc<RwLock<ScanRules>>,
    pub selected_share_id: Option<String>,
    pub selected_profile_id: Option<String>,
    pub share_right_view: ShareRightView,
    pub expose_provider_menu_open: bool,
    pub renaming_share_id: Option<String>,
    pub rename_share_buf: String,
    pub expanded_dirs: HashMap<String, HashSet<String>>,
    pub tree_rows_cache: Vec<TreeRow>,
    pub tree_last_refresh: Instant,
    pub editing_user_id: Option<String>,
    pub user_label_buf: String,
    pub user_username_buf: String,
    pub user_password_buf: String,
    pub user_icon_buf: String,
    pub user_color_buf: String,
    pub user_req_username: bool,
    pub user_req_password: bool,
    pub user_allow_downloads: bool,
    pub global_access_enabled: bool,
    pub global_req_password: bool,
    pub global_pw_buf: String,

    // Perfiles MCP nativos (OAuth 2.1 + PKCE)
    pub mcp_profiles: McpRegistry,
    pub mcp_runtime: Arc<McpRuntimeState>,
    pub selected_mcp_id: Option<String>,
    pub mcp_right_view: McpRightView,
    pub mcp_client_tab: McpClientTab,
    pub mcp_show_token: bool,
    pub mcp_expose_menu_open: bool,
    pub mcp_create_picker_open: bool,
    pub tunnel_share_picker_open: bool,
    pub mcp_expanded_dirs: HashMap<String, HashSet<String>>,
    pub mcp_tree_cache: Vec<McpTreeRow>,
    pub mcp_tree_cache_key: Option<(String, PathBuf)>,
    pub mcp_tree_last_refresh: Instant,
    pub renaming_mcp_id: Option<String>,
    pub rename_mcp_buf: String,
    pub mcp_name_buf: String,
    pub mcp_extra_buf: String,
    pub mcp_uuid_buf: String,
    pub mcp_token_buf: String,
    pub mcp_folder_buf: String,
    pub mcp_create_read_only: bool,
    pub mcp_create_enable_shell: bool,
    pub mcp_create_skip_jail: bool,
    pub mcp_create_auto_approve: bool,
    pub mcp_create_status: Option<String>,

    // Proveedores de túnel
    pub selected_provider: TunnelProvider,
    pub installed_cache: HashMap<TunnelProvider, bool>,
    pub installing_provider: Option<TunnelProvider>,

    // Estado vivo del servidor y túnel
    pub running_server: Option<RunningServer>,
    pub running_tunnel: Option<RunningTunnel>,
    pub public_url: Option<String>,
    pub status_error: Option<String>,

    // Canales de eventos
    pub server_log_tx: mpsc::UnboundedSender<ServerLogEvent>,
    pub server_log_rx: mpsc::UnboundedReceiver<ServerLogEvent>,
    pub tunnel_ev_tx: mpsc::UnboundedSender<TunnelEvent>,
    pub tunnel_ev_rx: mpsc::UnboundedReceiver<TunnelEvent>,
    pub async_tx: mpsc::UnboundedSender<AsyncUiResult>,
    pub async_rx: mpsc::UnboundedReceiver<AsyncUiResult>,

    // GitHub Gist y Tokens de túneles
    pub github_token_buf: String,
    pub new_github_token_buf: String,
    pub editing_github_token: bool,
    pub new_cf_token_buf: String,
    pub editing_cf_token: bool,
    pub new_ngrok_token_buf: String,
    pub editing_ngrok_token: bool,
    pub new_pinggy_token_buf: String,
    pub editing_pinggy_token: bool,
    pub new_ts_docker_key_buf: String,
    pub editing_ts_docker_key: bool,
    pub expanded_cred_section: Option<CredSection>,
    pub expanded_cred_instructions: Option<CredSection>,
    pub new_cf_worker_name_buf: String,
    pub new_cf_worker_url_buf: String,
    pub editing_cf_worker_idx: Option<usize>,
    pub edit_cf_worker_name_buf: String,
    pub edit_cf_worker_url_buf: String,
    pub cf_worker_picker_open: bool,
    pub exposure_reorder_mode: bool,
    pub dragging_provider_idx: Option<usize>,
    pub gist_subfolder_buf: String,
    pub gist_patterns_buf: String,
    pub gist_desc_buf: String,
    pub gist_split_enabled: bool,
    pub gist_split_kb_buf: String,
    pub gist_public: bool,
    pub gist_busy: bool,
    pub gist_status: Option<String>,
    pub bundles: Vec<GistBundle>,
    pub selected_bundle_idx: Option<usize>,

    // Ajustes temporales
    pub exclusions_buf: String,
    pub max_kb_buf: String,

    // Consola y feedback de copiado
    pub logs: Vec<LogEntry>,
    pub log_category: LogCategory,
    pub log_entity_filter: Option<String>,
    pub log_picker_open: bool,
    pub copied_key: Option<(String, Instant)>,

    // Sync (Emisor y Receptor)
    pub sync_server_runtime: Arc<SyncServerRuntime>,
    pub sync_mounts: SyncMountRegistry,
    pub sync_client_mgr: SyncClientManager,
    pub winfsp_installed: bool,
    pub winfsp_last_check: Instant,
    pub winfsp_installing: bool,
    pub winfsp_install_msg: Option<String>,
    pub selected_sync_id: Option<String>,
    pub sync_right_view: SyncRightView,
    pub sync_add_url_buf: String,
    pub sync_add_token_buf: String,
    pub sync_add_pass_buf: String,
    pub sync_add_letter: Option<char>,
    pub sync_add_error: Option<String>,
    pub renaming_sync_id: Option<String>,
    pub rename_sync_buf: String,
    pub editing_sync_cache_id: Option<String>,
    pub edit_sync_cache_buf: String,
    pub editing_sync_policy_id: Option<String>,
    pub edit_sync_max_mb_buf: String,
    pub edit_sync_ttl_hours_buf: String,
    pub share_sync_pw_buf: String,

    // Cache visual y ventana de Opciones
    pub pending_theme_mode: Option<String>,
    pub last_visuals_pal: Option<ThemePalette>,
    pub last_dwm_key: Option<(bool, egui::Color32, egui::Color32)>,
    pub updater: AppUpdater,
    pub toast: ToastState,
}

impl AppState {
    pub fn new(rt: tokio::runtime::Handle, initial_visible: bool) -> Self {
        let config = AppConfig::load();
        let (server_log_tx, server_log_rx) = mpsc::unbounded_channel();
        let (tunnel_ev_tx, tunnel_ev_rx) = mpsc::unbounded_channel();
        let (async_tx, async_rx) = mpsc::unbounded_channel();

        let mut installed_cache = HashMap::new();
        for p in TunnelProvider::ALL {
            installed_cache.insert(p, p.is_installed());
        }

        let bundles = load_bundles();
        let selected_bundle_idx = if bundles.is_empty() { None } else { Some(0) };

        let rules = ScanRules::from_lists(
            &config.ignored_dirs,
            &config.ignored_files,
            config.max_file_bytes,
        );
        let shared_rules = Arc::new(RwLock::new(rules));

        // Cargar shareds guardados: solo los que tienen auto_start arrancan activos
        let loaded_shares = load_shares_on_startup();
        let loaded_mcp = load_mcp_profiles_on_startup();
        let any_auto_start =
            loaded_shares.iter().any(|s| s.active) || loaded_mcp.iter().any(|m| m.active);
        let initial_share_id = loaded_shares
            .iter()
            .find(|s| s.active)
            .or_else(|| loaded_shares.first())
            .map(|s| s.id.clone());
        let shares: ShareRegistry = Arc::new(RwLock::new(loaded_shares));
        let initial_mcp_id = loaded_mcp
            .iter()
            .find(|m| m.active)
            .or_else(|| loaded_mcp.first())
            .map(|m| m.id.clone());
        let mcp_profiles: McpRegistry = Arc::new(RwLock::new(loaded_mcp));
        let mcp_runtime = Arc::new(McpRuntimeState::new());

        let sync_server_runtime = Arc::new(SyncServerRuntime::new());
        let loaded_syncs = load_sync_mounts();
        let initial_sync_id = loaded_syncs
            .iter()
            .find(|m| m.active)
            .or_else(|| loaded_syncs.first())
            .map(|m| m.id.clone());
        let sync_mounts: SyncMountRegistry = Arc::new(RwLock::new(loaded_syncs));
        let sync_client_mgr = SyncClientManager::new(rt.clone(), sync_mounts.clone());

        let autostart_enabled =
            is_windows_autostart_enabled(AUTOSTART_REG_NAME) || config.autostart_with_windows;
        let initial_provider = config
            .last_stable_tunnel_provider
            .as_deref()
            .and_then(TunnelProvider::from_id)
            .filter(|p| installed_cache.get(p).copied().unwrap_or(false))
            .unwrap_or(TunnelProvider::CloudflareQuick);

        let port_buf = config.port.to_string();
        let session_buf = config.session_name.clone();
        let token_buf = config.custom_token.clone();
        let cf_named_buf = config.cf_named_token.clone();
        let cf_named_domain_buf = config.cf_named_domain.clone();
        let options_sidebar_compact = config.options_sidebar_compact;
        let exclusions_buf =
            Self::format_exclusions_buf(&config.ignored_dirs, &config.ignored_files);
        let max_kb_buf = (config.max_file_bytes / 1024).to_string();
        let updater = AppUpdater::new(UpdaterConfig {
            owner: "FrankieTechnologies".to_string(),
            repo: "SharedAI".to_string(),
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            channel: UpdateChannel::Stable,
            snooze_hours: 24,
            show_modal_on_startup: true,
            state_file_path: AppConfig::updater_state_path(),
        });

        let mut state = Self {
            rt,
            config,
            active_tab: AppTab::Tunnel,
            sidebar: SidebarState::default(),
            options_win: OptionsWindowState::with_sidebar_compact(options_sidebar_compact),
            options_tab: OptionsTab::Appearance,
            autostart_enabled,
            main_visible: initial_visible,
            main_want_focus: false,
            should_quit: false,
            tray_open: false,
            tray_paint_stage: 0,
            tray_input_mask: 0,
            tray_opened_at: None,
            tray_closed_at: None,
            tray_pos: None,
            tray_anchor_px: None,
            tray_measured_height: None,
            last_dwm_tray_key: None,
            last_tray_visuals_pal: None,
            port_buf,
            session_buf,
            token_buf,
            draft_share_dirs: Vec::new(),
            tunnel_new_share_mode: false,
            cf_named_buf,
            cf_named_domain_buf,
            shares,
            shared_rules,
            selected_share_id: initial_share_id,
            selected_profile_id: None,
            share_right_view: ShareRightView::Overview,
            expose_provider_menu_open: false,
            renaming_share_id: None,
            rename_share_buf: String::new(),
            expanded_dirs: HashMap::new(),
            tree_rows_cache: Vec::new(),
            tree_last_refresh: Instant::now() - Duration::from_secs(10),
            editing_user_id: None,
            user_label_buf: String::new(),
            user_username_buf: String::new(),
            user_password_buf: String::new(),
            user_icon_buf: "user".to_string(),
            user_color_buf: String::new(),
            user_req_username: false,
            user_req_password: true,
            user_allow_downloads: true,
            global_access_enabled: true,
            global_req_password: false,
            global_pw_buf: String::new(),
            mcp_profiles,
            mcp_runtime,
            selected_mcp_id: initial_mcp_id,
            mcp_right_view: McpRightView::Overview,
            mcp_client_tab: McpClientTab::ClaudeWeb,
            mcp_show_token: false,
            mcp_expose_menu_open: false,
            mcp_create_picker_open: false,
            tunnel_share_picker_open: false,
            mcp_expanded_dirs: HashMap::new(),
            mcp_tree_cache: Vec::new(),
            mcp_tree_cache_key: None,
            mcp_tree_last_refresh: Instant::now() - Duration::from_secs(10),
            renaming_mcp_id: None,
            rename_mcp_buf: String::new(),
            mcp_name_buf: String::new(),
            mcp_extra_buf: String::new(),
            mcp_uuid_buf: generate_uuid_v4(),
            mcp_token_buf: generate_mcp_token(),
            mcp_folder_buf: String::new(),
            mcp_create_read_only: false,
            mcp_create_enable_shell: false,
            mcp_create_skip_jail: false,
            mcp_create_auto_approve: false,
            mcp_create_status: None,
            selected_provider: initial_provider,
            installed_cache,
            installing_provider: None,
            running_server: None,
            running_tunnel: None,
            public_url: None,
            status_error: None,
            server_log_tx,
            server_log_rx,
            tunnel_ev_tx,
            tunnel_ev_rx,
            async_tx,
            async_rx,
            github_token_buf: AppConfig::load_github_token(),
            new_github_token_buf: String::new(),
            editing_github_token: false,
            new_cf_token_buf: String::new(),
            editing_cf_token: false,
            new_ngrok_token_buf: String::new(),
            editing_ngrok_token: false,
            new_pinggy_token_buf: String::new(),
            editing_pinggy_token: false,
            new_ts_docker_key_buf: String::new(),
            editing_ts_docker_key: false,
            expanded_cred_section: None,
            expanded_cred_instructions: None,
            new_cf_worker_name_buf: String::new(),
            new_cf_worker_url_buf: String::new(),
            editing_cf_worker_idx: None,
            edit_cf_worker_name_buf: String::new(),
            edit_cf_worker_url_buf: String::new(),
            cf_worker_picker_open: false,
            exposure_reorder_mode: false,
            dragging_provider_idx: None,
            gist_subfolder_buf: String::new(),
            gist_patterns_buf: String::new(),
            gist_desc_buf: String::new(),
            gist_split_enabled: false,
            gist_split_kb_buf: "18".to_string(),
            gist_public: false,
            gist_busy: false,
            gist_status: None,
            bundles,
            selected_bundle_idx,
            exclusions_buf,
            max_kb_buf,
            logs: Vec::new(),
            log_category: LogCategory::Shared,
            log_entity_filter: None,
            log_picker_open: false,
            copied_key: None,
            sync_server_runtime,
            sync_mounts,
            sync_client_mgr,
            winfsp_installed: crate::core::sync::drive::is_winfsp_installed(),
            winfsp_last_check: Instant::now(),
            winfsp_installing: false,
            winfsp_install_msg: None,
            selected_sync_id: initial_sync_id,
            sync_right_view: SyncRightView::Overview,
            sync_add_url_buf: String::new(),
            sync_add_token_buf: String::new(),
            sync_add_pass_buf: String::new(),
            sync_add_letter: pick_free_drive_letter(),
            sync_add_error: None,
            renaming_sync_id: None,
            rename_sync_buf: String::new(),
            editing_sync_cache_id: None,
            edit_sync_cache_buf: String::new(),
            editing_sync_policy_id: None,
            edit_sync_max_mb_buf: String::new(),
            edit_sync_ttl_hours_buf: String::new(),
            share_sync_pw_buf: String::new(),
            pending_theme_mode: None,
            last_visuals_pal: None,
            last_dwm_key: None,
            updater,
            toast: ToastState::default(),
        };

        if state.selected_share_id.is_some() {
            state.refresh_selected_tree();
        }
        state.sync_client_mgr.start_all_active();
        // Si hay carpetas o perfiles MCP con auto_start activado, levantar automáticamente
        // el servidor HTTP y el túnel usando el último proveedor estable que funcionó.
        if any_auto_start {
            let can_tunnel = state
                .installed_cache
                .get(&state.selected_provider)
                .copied()
                .unwrap_or(false);
            state.start_server_and_tunnel(can_tunnel);
        }

        state
    }

    pub fn format_exclusions_buf(dirs: &[String], files: &[String]) -> String {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for item in dirs.iter().chain(files.iter()) {
            let trimmed = item.trim();
            if !trimmed.is_empty() && seen.insert(trimmed.to_lowercase()) {
                out.push(trimmed.to_string());
            }
        }
        out.join(", ")
    }

    pub fn palette(&self) -> ThemePalette {
        ThemePalette::from_theme_settings(&self.config.theme_settings())
    }

    pub fn set_autostart(&mut self, enabled: bool) {
        if set_windows_autostart(AUTOSTART_REG_NAME, enabled, Some("--background")) {
            self.autostart_enabled = enabled;
            self.config.autostart_with_windows = enabled;
            self.config.save();
        }
    }

    pub fn save_shares_now(&self) {
        if let Ok(guard) = self.shares.read() {
            save_shares(&guard);
        }
    }

    pub fn rename_share(&mut self, id: &str, new_name: &str) -> Option<String> {
        let mut final_name = None;
        if let Ok(mut guard) = self.shares.write() {
            let root_dir = guard.iter().find(|s| s.id == id)?.root_dir.clone();
            let base = sanitize_session_name(new_name, &root_dir);
            let mut candidate = base.clone();
            let mut suffix = 2usize;
            while guard
                .iter()
                .any(|s| s.id != id && s.session_name.eq_ignore_ascii_case(&candidate))
            {
                candidate = format!("{base}-{suffix}");
                suffix += 1;
            }
            if let Some(sh) = guard.iter_mut().find(|s| s.id == id) {
                sh.session_name = candidate.clone();
                final_name = Some(candidate);
            }
        }
        if let Some(ref name) = final_name {
            self.save_shares_now();
            self.push_log(
                LogSource::Server,
                format!("Perfil renombrado a '{name}'."),
            );
        }
        final_name
    }

    pub fn sync_shared_rules(&self) {
        let rules = self.scan_rules();
        if let Ok(mut guard) = self.shared_rules.write() {
            *guard = rules;
        }
    }

    pub fn push_log(&mut self, source: LogSource, msg: impl Into<String>) {
        let entry = LogEntry {
            time: Local::now().format("%H:%M:%S").to_string(),
            source,
            message: msg.into(),
        };
        self.logs.push(entry);
        if self.logs.len() > 500 {
            let drain = self.logs.len() - 500;
            self.logs.drain(0..drain);
        }
    }

    pub fn is_copied(&self, key: &str) -> bool {
        self.copied_key
            .as_ref()
            .is_some_and(|(k, t)| k == key && t.elapsed() < Duration::from_secs(2))
    }

    pub fn copy_text(&mut self, ctx: &egui::Context, key: &str, text: &str) {
        ctx.copy_text(text.to_string());
        self.copied_key = Some((key.to_string(), Instant::now()));
    }

    pub fn refresh_installed(&mut self) {
        for p in TunnelProvider::ALL {
            self.installed_cache.insert(p, p.is_installed());
        }
    }

    pub fn scan_rules(&self) -> ScanRules {
        ScanRules::from_lists(
            &self.config.ignored_dirs,
            &self.config.ignored_files,
            self.config.max_file_bytes,
        )
    }

    pub fn is_server_running(&self) -> bool {
        self.running_server.is_some()
    }

    pub fn is_tunnel_running(&self) -> bool {
        self.running_tunnel.is_some()
    }

    pub fn active_shares_count(&self) -> usize {
        self.shares
            .read()
            .map(|g| g.iter().filter(|s| s.active).count())
            .unwrap_or(0)
    }

    pub fn total_shares_count(&self) -> usize {
        self.shares.read().map(|g| g.len()).unwrap_or(0)
    }

    pub fn total_requests(&self) -> u64 {
        self.shares
            .read()
            .map(|g| g.iter().map(|s| s.req_count).sum())
            .unwrap_or(0)
    }

    pub fn add_share(
        &mut self,
        folder: PathBuf,
        custom_session: &str,
        custom_token: &str,
        allow_downloads: bool,
    ) -> Result<String, String> {
        self.add_share_with_extras(
            folder,
            Vec::new(),
            custom_session,
            custom_token,
            allow_downloads,
        )
    }

    pub fn add_share_with_extras(
        &mut self,
        folder: PathBuf,
        extra_dirs: Vec<PathBuf>,
        custom_session: &str,
        custom_token: &str,
        allow_downloads: bool,
    ) -> Result<String, String> {
        if !folder.exists() || !folder.is_dir() {
            return Err("La carpeta seleccionada no existe.".to_string());
        }
        let mut clean_extra: Vec<PathBuf> = Vec::new();
        for dir in extra_dirs {
            if dir.exists() && dir.is_dir() && dir != folder && !clean_extra.contains(&dir) {
                clean_extra.push(dir);
            }
        }
        let base_session = sanitize_session_name(custom_session, &folder);
        let token = if custom_token.trim().is_empty() {
            generate_random_token()
        } else {
            custom_token.trim().to_string()
        };

        let id = generate_random_token();
        let mut final_session = base_session.clone();
        let extra_count = clean_extra.len();
        {
            let mut guard = self.shares.write().unwrap_or_else(|e| e.into_inner());
            let mut suffix = 2usize;
            while guard.iter().any(|s| s.session_name == final_session) {
                final_session = format!("{base_session}-{suffix}");
                suffix += 1;
            }
            guard.push(SharedFolder {
                id: id.clone(),
                root_dir: folder.clone(),
                extra_dirs: clean_extra,
                session_name: final_session.clone(),
                secret_token: token,
                active: true,
                auto_start: false,
                allow_downloads,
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
            });
        }

        self.save_shares_now();
        self.config.last_folder = folder.display().to_string();
        self.config.save();
        self.selected_share_id = Some(id.clone());
        self.selected_profile_id = None;
        self.refresh_selected_tree();
        if extra_count > 0 {
            self.push_log(
                LogSource::Server,
                format!(
                    "Compartido agregado: '{}' ({} + {} carpeta(s))",
                    final_session,
                    folder.display(),
                    extra_count
                ),
            );
        } else {
            self.push_log(
                LogSource::Server,
                format!("Carpeta agregada: '{}' ({})", final_session, folder.display()),
            );
        }
        Ok(id)
    }

    pub fn add_share_from_draft(&mut self) -> Result<String, String> {
        let (folder, extra) = if !self.draft_share_dirs.is_empty() {
            (
                self.draft_share_dirs[0].clone(),
                self.draft_share_dirs[1..].to_vec(),
            )
        } else {
            (PathBuf::from(self.config.last_folder.trim()), Vec::new())
        };
        let session_in = self.session_buf.clone();
        let token_in = self.token_buf.clone();
        let allow_dl = self.config.allow_downloads;
        let res = self.add_share_with_extras(folder, extra, &session_in, &token_in, allow_dl);
        if res.is_ok() {
            self.draft_share_dirs.clear();
            self.session_buf.clear();
            self.token_buf.clear();
            self.tunnel_new_share_mode = false;
        }
        res
    }

    pub fn remove_share(&mut self, share_id: &str) {
        let mut removed_name = None;
        let next_sel = {
            let mut guard = self.shares.write().unwrap_or_else(|e| e.into_inner());
            if let Some(pos) = guard.iter().position(|s| s.id == share_id) {
                removed_name = Some(guard[pos].session_name.clone());
                guard.remove(pos);
            }
            guard
                .iter()
                .find(|s| s.active)
                .or_else(|| guard.first())
                .map(|s| s.id.clone())
        };
        self.save_shares_now();
        self.expanded_dirs.remove(share_id);
        if self.selected_share_id.as_deref() == Some(share_id) {
            self.selected_share_id = next_sel;
            self.selected_profile_id = None;
            self.refresh_selected_tree();
        }
        if let Some(name) = removed_name {
            self.push_log(LogSource::Server, format!("Carpeta eliminada: '{name}'"));
        }
    }

    pub fn set_share_active(&mut self, share_id: &str, active: bool) {
        let mut changed_name = None;
        {
            let mut guard = self.shares.write().unwrap_or_else(|e| e.into_inner());
            if let Some(sh) = guard.iter_mut().find(|s| s.id == share_id) {
                sh.active = active;
                changed_name = Some(sh.session_name.clone());
            }
        }
        self.save_shares_now();
        if let Some(name) = changed_name {
            self.push_log(
                LogSource::Server,
                if active {
                    format!("Shared '{name}' activado.")
                } else {
                    format!("Shared '{name}' desactivado.")
                },
            );
        }
        if active && !self.is_server_running() {
            self.start_server_and_tunnel(false);
        }
    }

    pub fn refresh_selected_tree(&mut self) {
        let Some(ref sid) = self.selected_share_id else {
            self.tree_rows_cache.clear();
            return;
        };
        let share_opt = {
            let guard = self.shares.read().unwrap_or_else(|e| e.into_inner());
            guard.iter().find(|s| s.id == *sid).cloned()
        };
        if let Some(share) = share_opt {
            let rules = self.scan_rules();
            let expanded = self.expanded_dirs.entry(sid.clone()).or_default();
            self.tree_rows_cache = build_interactive_tree_for_share(&share, &rules, expanded);
            self.tree_last_refresh = Instant::now();
        } else {
            self.tree_rows_cache.clear();
        }
    }

    pub fn share_urls(
        &self,
        share: &SharedFolder,
        profile_user: Option<&str>,
        profile_key: Option<&str>,
    ) -> (String, String, bool) {
        let prefix = share.base_prefix();
        let port = self
            .running_server
            .as_ref()
            .map(|s| s.port)
            .unwrap_or(self.config.port);
        let key_q = match (
            profile_user.map(str::trim).filter(|u| !u.is_empty()),
            profile_key.filter(|k| !k.is_empty()),
        ) {
            (Some(u), Some(k)) => format!(
                "?user={}&key={}",
                urlencoding::encode(u),
                urlencoding::encode(k)
            ),
            (None, Some(k)) => format!("?key={}", urlencoding::encode(k)),
            _ => String::new(),
        };

        if let Some(ref pub_u) = self.public_url {
            (
                format!("{pub_u}{prefix}/bundle.txt{key_q}"),
                format!("{pub_u}{prefix}/{key_q}"),
                true,
            )
        } else {
            (
                format!("http://127.0.0.1:{port}{prefix}/bundle.txt{key_q}"),
                format!("http://127.0.0.1:{port}{prefix}/{key_q}"),
                false,
            )
        }
    }

    pub fn save_user_from_editor(&mut self, share_id: &str) {
        let lbl = if self.user_label_buf.trim().is_empty() {
            format!(
                "Usuario {}",
                generate_random_token().chars().take(4).collect::<String>()
            )
        } else {
            self.user_label_buf.trim().to_string()
        };
        let uname = self.user_username_buf.trim().to_string();
        let pw = self.user_password_buf.trim().to_string();
        let icon = if self.user_icon_buf.trim().is_empty() {
            "user".to_string()
        } else {
            self.user_icon_buf.trim().to_string()
        };
        let icon_color = self.user_color_buf.trim().to_string();
        let req_u = self.user_req_username;
        let req_p = self.user_req_password;
        let allow_dl = self.user_allow_downloads;

        let editing_id = self.editing_user_id.clone();
        let mut final_id = None;
        {
            let mut guard = self.shares.write().unwrap_or_else(|e| e.into_inner());
            if let Some(sh) = guard.iter_mut().find(|s| s.id == share_id) {
                if let Some(ref pid) = editing_id {
                    if let Some(prof) = sh.passwords.iter_mut().find(|p| p.id == *pid) {
                        prof.label = lbl;
                        prof.username = uname;
                        prof.password = pw;
                        prof.icon = icon;
                        prof.icon_color = icon_color;
                        prof.require_username = req_u;
                        prof.require_password = req_p;
                        prof.allow_downloads = allow_dl;
                        final_id = Some(prof.id.clone());
                    }
                } else {
                    let pid = generate_random_token();
                    sh.passwords.push(AccessProfile {
                        id: pid.clone(),
                        label: lbl,
                        username: uname,
                        password: pw,
                        icon,
                        icon_color,
                        require_username: req_u,
                        require_password: req_p,
                        allow_downloads: allow_dl,
                        hidden_paths: HashSet::new(),
                        unhidden_paths: HashSet::new(),
                        no_download_paths: HashSet::new(),
                        allow_download_paths: HashSet::new(),
                    });
                    final_id = Some(pid);
                }
            }
        }
        self.save_shares_now();
        if let Some(pid) = final_id {
            self.selected_profile_id = Some(pid);
        }
        self.editing_user_id = None;
        self.share_right_view = ShareRightView::Users;
    }

    pub fn remove_password_profile(&mut self, share_id: &str, profile_id: &str) {
        {
            let mut guard = self.shares.write().unwrap_or_else(|e| e.into_inner());
            if let Some(sh) = guard.iter_mut().find(|s| s.id == share_id) {
                sh.passwords.retain(|p| p.id != profile_id);
            }
        }
        self.save_shares_now();
        if self.selected_profile_id.as_deref() == Some(profile_id) {
            self.selected_profile_id = None;
        }
    }

    pub fn start_server_and_tunnel(&mut self, start_tunnel: bool) {
        self.status_error = None;

        // Desde la pestaña Túneles, siempre asegura que el borrador configurado en el panel izquierdo
        // se cree o active (incluso si ya había otros compartidos activos).
        if self.active_tab == AppTab::Tunnel {
            let (folder, raw_extra) = if !self.draft_share_dirs.is_empty() {
                (
                    self.draft_share_dirs[0].clone(),
                    self.draft_share_dirs[1..].to_vec(),
                )
            } else {
                (PathBuf::from(self.config.last_folder.trim()), Vec::new())
            };
            if folder.exists() && folder.is_dir() {
                let mut clean_extra: Vec<PathBuf> = Vec::new();
                for dir in &raw_extra {
                    if dir.exists() && dir.is_dir() && *dir != folder && !clean_extra.contains(dir)
                    {
                        clean_extra.push(dir.clone());
                    }
                }
                let has_custom_meta =
                    !self.session_buf.trim().is_empty() || !self.token_buf.trim().is_empty();
                let existing_id = if has_custom_meta {
                    None
                } else {
                    self.shares.read().ok().and_then(|g| {
                        g.iter()
                            .find(|s| s.root_dir == folder && s.extra_dirs == clean_extra)
                            .map(|s| s.id.clone())
                    })
                };
                if let Some(sid) = existing_id {
                    if let Ok(mut guard) = self.shares.write()
                        && let Some(sh) = guard.iter_mut().find(|s| s.id == sid) {
                            sh.active = true;
                        }
                    self.selected_share_id = Some(sid);
                    self.draft_share_dirs.clear();
                    self.tunnel_new_share_mode = false;
                    self.save_shares_now();
                    self.refresh_selected_tree();
                } else if let Err(e) = self.add_share_from_draft() {
                    self.status_error = Some(e);
                    return;
                }
            } else if self.active_shares_count() == 0 && self.active_mcp_count() == 0 {
                self.status_error =
                    Some("Selecciona/activa una carpeta o un perfil MCP primero.".to_string());
                return;
            }
        } else if self.active_shares_count() == 0 && self.active_mcp_count() == 0 {
            if self.active_tab == AppTab::McpProfiles || self.active_tab == AppTab::McpCreate {
                if let Some(ref mid) = self.selected_mcp_id.clone() {
                    if let Ok(mut guard) = self.mcp_profiles.write()
                        && let Some(p) = guard.iter_mut().find(|m| m.id == *mid) {
                            p.active = true;
                        }
                    self.save_mcp_now();
                }
            } else {
                let folder = PathBuf::from(self.config.last_folder.trim());
                let prefer_last_folder =
                    self.total_shares_count() == 0 && self.total_mcp_count() == 0;
                if prefer_last_folder && folder.exists() && folder.is_dir() {
                    let existing_id = self.shares.read().ok().and_then(|g| {
                        g.iter()
                            .find(|s| s.root_dir == folder && s.extra_dirs.is_empty())
                            .map(|s| s.id.clone())
                    });
                    if let Some(sid) = existing_id {
                        if let Ok(mut guard) = self.shares.write()
                            && let Some(sh) = guard.iter_mut().find(|s| s.id == sid) {
                                sh.active = true;
                            }
                        self.selected_share_id = Some(sid);
                        self.save_shares_now();
                        self.refresh_selected_tree();
                    } else if let Err(e) = self.add_share_from_draft() {
                        self.status_error = Some(e);
                        return;
                    }
                } else if let Some(ref sid) = self.selected_share_id.clone() {
                    if let Ok(mut guard) = self.shares.write()
                        && let Some(sh) = guard.iter_mut().find(|s| s.id == *sid) {
                            sh.active = true;
                        }
                    self.save_shares_now();
                } else {
                    self.status_error =
                        Some("Selecciona/activa una carpeta o un perfil MCP primero.".to_string());
                    return;
                }
            }
        }

        let port: u16 = match self.port_buf.trim().parse::<u16>() {
            Ok(p) if p > 0 => p,
            _ => {
                self.status_error = Some("Puerto inválido (1–65535).".to_string());
                return;
            }
        };

        self.config.port = port;
        self.config.session_name = self.session_buf.trim().to_string();
        self.config.custom_token = self.token_buf.trim().to_string();
        self.config.cf_named_token = self.cf_named_buf.trim().to_string();
        self.config.cf_named_domain = self.cf_named_domain_buf.trim().to_string();
        self.config.save();
        self.sync_shared_rules();

        if self.running_server.is_none() {
            let tx = self.server_log_tx.clone();
            let shares = self.shares.clone();
            let rules = self.shared_rules.clone();
            let mcp_profiles = self.mcp_profiles.clone();
            let mcp_runtime = self.mcp_runtime.clone();
            let sync_runtime = self.sync_server_runtime.clone();
            match self.rt.block_on(start_server(
                port,
                shares,
                rules,
                mcp_profiles,
                mcp_runtime,
                sync_runtime,
                tx,
            )) {
                Ok(srv) => {
                    self.running_server = Some(srv);
                }
                Err(e) => {
                    self.status_error = Some(format!("{e}"));
                    self.push_log(LogSource::Server, format!("Error: {e}"));
                    return;
                }
            }
        }

        if start_tunnel {
            self.stop_tunnel_only();
            let provider = self.selected_provider;
            if !self
                .installed_cache
                .get(&provider)
                .copied()
                .unwrap_or(false)
            {
                self.status_error = Some(format!(
                    "'{}' no está instalado en PATH.",
                    provider.binary_name()
                ));
                return;
            }
            if provider == TunnelProvider::CloudflareNamed && self.config.cf_named_token.is_empty()
            {
                self.status_error =
                    Some("Ingresa el token o nombre del Cloudflare Named Tunnel.".to_string());
                return;
            }
            if provider == TunnelProvider::CloudflareWorker
                && self.config.cf_worker_url.trim().is_empty()
            {
                self.status_error =
                    Some("Ingresa la URL estática de tu Cloudflare Worker (*.workers.dev).".to_string());
                return;
            }
            if provider == TunnelProvider::TailscaleMultiNode
                && self.config.ts_docker_authkey.trim().is_empty()
            {
                self.status_error =
                    Some("Ingresa una Auth Key de Tailscale (tskey-auth-...) para el nodo Docker.".to_string());
                return;
            }
            let tx = self.tunnel_ev_tx.clone();
            let extra = match provider {
                TunnelProvider::CloudflareNamed => self.config.cf_named_token.clone(),
                TunnelProvider::CloudflareWorker => self.config.cf_worker_url.clone(),
                TunnelProvider::TailscaleMultiNode => format!(
                    "{}\n{}",
                    self.config.ts_docker_authkey.trim(),
                    self.config.ts_docker_hostname.trim()
                ),
                TunnelProvider::Ngrok => self.config.ngrok_authtoken.clone(),
                TunnelProvider::Pinggy => self.config.pinggy_token.clone(),
                _ => String::new(),
            };
            let _guard = self.rt.enter();
            match spawn_tunnel(provider, port, &extra, tx) {
                Ok(t) => {
                    self.running_tunnel = Some(t);
                    if provider == TunnelProvider::CloudflareNamed {
                        let dom = self.config.cf_named_domain.trim();
                        if !dom.is_empty() {
                            let url = if dom.starts_with("http://") || dom.starts_with("https://") {
                                dom.trim_end_matches('/').to_string()
                            } else {
                                format!("https://{}", dom.trim_end_matches('/'))
                            };
                            self.public_url = Some(url.clone());
                            self.mcp_runtime.set_public_url(Some(url.clone()));
                            let stable_id = provider.id().to_string();
                            if self.config.last_stable_tunnel_provider.as_deref()
                                != Some(stable_id.as_str())
                            {
                                self.config.last_stable_tunnel_provider = Some(stable_id);
                                self.config.save();
                            }
                            self.push_log(
                                LogSource::Tunnel,
                                format!("Dominio configurado para Cloudflare Named Tunnel: {url}"),
                            );
                        }
                    }
                    self.push_log(
                        LogSource::Tunnel,
                        format!("Iniciando {} en puerto {port}...", provider.label()),
                    );
                }
                Err(e) => {
                    self.status_error = Some(format!("{e}"));
                    self.push_log(LogSource::Tunnel, format!("Error: {e}"));
                }
            }
        }
    }

    pub fn stop_tunnel_only(&mut self) {
        if let Some(mut t) = self.running_tunnel.take() {
            t.kill();
            self.push_log(
                LogSource::Tunnel,
                format!("Túnel {} detenido.", t.provider.label()),
            );
        }
        self.public_url = None;
        self.mcp_runtime.set_public_url(None);
    }

    pub fn stop_all(&mut self) {
        self.tunnel_new_share_mode = false;
        self.stop_tunnel_only();
        if let Some(mut s) = self.running_server.take() {
            s.stop();
            self.push_log(LogSource::Server, "Servidor HTTP detenido.");
        }
    }

    pub fn trigger_winget_install(&mut self, provider: TunnelProvider, ctx: egui::Context) {
        let Some(winget_id) = provider.winget_id() else {
            return;
        };
        if self.installing_provider.is_some() {
            return;
        }
        self.installing_provider = Some(provider);
        self.push_log(
            LogSource::Tunnel,
            format!("Instalando {} via winget ({winget_id})...", provider.label()),
        );
        let tx = self.async_tx.clone();
        self.rt.spawn(async move {
            let mut cmd = tokio::process::Command::new("winget");
            cmd.args([
                "install",
                "--id",
                winget_id,
                "-e",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ]);
            #[cfg(windows)]
            {
                cmd.creation_flags(0x0800_0000);
            }
            let res = cmd.output().await;
            let (ok, msg) = match res {
                Ok(out) if out.status.success() => (
                    true,
                    format!("{} instalado correctamente.", provider.label()),
                ),
                Ok(out) => (
                    false,
                    format!(
                        "winget terminó con código {:?}: {}",
                        out.status.code(),
                        String::from_utf8_lossy(&out.stderr).trim()
                    ),
                ),
                Err(e) => (false, format!("No se pudo ejecutar winget: {e}")),
            };
            let _ = tx.send(AsyncUiResult::InstallFinished { provider, ok, msg });
            ctx.request_repaint();
        });
    }

    pub fn trigger_gist_upload(&mut self, ctx: egui::Context) {
        if self.gist_busy {
            return;
        }
        let token = self.github_token_buf.trim().to_string();
        if token.is_empty() {
            self.gist_status = Some("Configura tu GitHub Token en Ajustes (⚙).".to_string());
            return;
        }
        let folder = PathBuf::from(self.config.last_folder.trim());
        if !folder.exists() || !folder.is_dir() {
            self.gist_status =
                Some("Selecciona una carpeta válida en Túneles o Compartidos.".to_string());
            return;
        }
        let subfolder = self.gist_subfolder_buf.clone();
        let patterns: Option<Vec<String>> = {
            let v: Vec<String> = self
                .gist_patterns_buf
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if v.is_empty() { None } else { Some(v) }
        };
        let split_kb = if self.gist_split_enabled {
            self.gist_split_kb_buf
                .trim()
                .parse::<usize>()
                .ok()
                .or(Some(18))
        } else {
            None
        };
        let desc = self.gist_desc_buf.clone();
        let is_public = self.gist_public;
        let rules = self.scan_rules();

        self.gist_busy = true;
        self.gist_status = Some("Subiendo Gist(s) a GitHub...".to_string());
        self.push_log(LogSource::Gist, "Iniciando subida a GitHub Gist...");

        let tx = self.async_tx.clone();
        self.rt.spawn(async move {
            let res = upload_folder_as_bundle(GistUploadOpts {
                token: &token,
                root: &folder,
                subfolder: &subfolder,
                patterns: patterns.as_deref(),
                rules: &rules,
                split_kb,
                description_base: &desc,
                is_public,
            })
            .await
            .map_err(|e| e.to_string());
            let _ = tx.send(AsyncUiResult::GistUploaded(res));
            ctx.request_repaint();
        });
    }

    pub fn trigger_gist_delete(
        &mut self,
        bundle_idx: usize,
        part_idx: Option<usize>,
        ctx: egui::Context,
    ) {
        if self.gist_busy {
            return;
        }
        let token = self.github_token_buf.trim().to_string();
        if token.is_empty() {
            self.gist_status = Some("Configura tu GitHub Token en Ajustes (⚙).".to_string());
            return;
        }
        let Some(bundle) = self.bundles.get(bundle_idx).cloned() else {
            return;
        };
        let ids: Vec<String> = match part_idx {
            Some(pi) => bundle
                .parts
                .get(pi)
                .map(|p| vec![p.id.clone()])
                .unwrap_or_default(),
            None => bundle.parts.iter().map(|p| p.id.clone()).collect(),
        };
        if ids.is_empty() {
            return;
        }

        self.gist_busy = true;
        self.gist_status = Some("Eliminando de GitHub...".to_string());
        let tx = self.async_tx.clone();
        self.rt.spawn(async move {
            let mut err_msg = None;
            for id in ids {
                if let Err(e) = delete_gist(&token, &id).await {
                    err_msg = Some(e.to_string());
                    break;
                }
            }
            let result = match err_msg {
                Some(e) => Err(e),
                None => Ok(()),
            };
            let _ = tx.send(AsyncUiResult::GistDeleted {
                bundle_idx,
                part_idx,
                result,
            });
            ctx.request_repaint();
        });
    }

    pub fn poll_events(&mut self) -> bool {
        let mut changed = false;
        while let Ok(ev) = self.server_log_rx.try_recv() {
            changed = true;
            match ev {
                ServerLogEvent::Info(s) | ServerLogEvent::Request(s) => {
                    self.push_log(LogSource::Server, s);
                }
            }
        }
        while let Ok(ev) = self.tunnel_ev_rx.try_recv() {
            changed = true;
            match ev {
                TunnelEvent::Log(line) => self.push_log(LogSource::Tunnel, line),
                TunnelEvent::PublicUrl(url) => {
                    self.push_log(LogSource::Tunnel, format!("URL pública detectada: {url}"));
                    self.public_url = Some(url.clone());
                    self.mcp_runtime.set_public_url(Some(url));
                    let stable_id = self.selected_provider.id().to_string();
                    if self.config.last_stable_tunnel_provider.as_deref()
                        != Some(stable_id.as_str())
                    {
                        self.config.last_stable_tunnel_provider = Some(stable_id);
                        self.config.save();
                    }
                }
                TunnelEvent::Exited(msg) => {
                    self.push_log(LogSource::Tunnel, msg);
                }
            }
        }
        while let Ok(res) = self.async_rx.try_recv() {
            changed = true;
            match res {
                AsyncUiResult::GistUploaded(Ok(bundle)) => {
                    self.gist_busy = false;
                    self.gist_status = Some(format!(
                        "Subido: '{}' ({} parte(s)).",
                        bundle.name,
                        bundle.parts.len()
                    ));
                    self.push_log(LogSource::Gist, format!("Gist creado: {}", bundle.name));
                    self.bundles.insert(0, bundle);
                    let _ = save_bundles(&self.bundles);
                    self.selected_bundle_idx = Some(0);
                }
                AsyncUiResult::GistUploaded(Err(e)) => {
                    self.gist_busy = false;
                    self.gist_status = Some(format!("Error: {e}"));
                    self.push_log(LogSource::Gist, format!("Error Gist: {e}"));
                }
                AsyncUiResult::GistDeleted {
                    bundle_idx,
                    part_idx,
                    result,
                } => {
                    self.gist_busy = false;
                    match result {
                        Ok(()) => {
                            if let Some(pi) = part_idx {
                                if let Some(b) = self.bundles.get_mut(bundle_idx) {
                                    if pi < b.parts.len() {
                                        b.parts.remove(pi);
                                    }
                                    if b.parts.is_empty() {
                                        self.bundles.remove(bundle_idx);
                                    }
                                }
                            } else if bundle_idx < self.bundles.len() {
                                self.bundles.remove(bundle_idx);
                            }
                            let _ = save_bundles(&self.bundles);
                            if self.bundles.is_empty() {
                                self.selected_bundle_idx = None;
                            } else {
                                self.selected_bundle_idx =
                                    Some(bundle_idx.min(self.bundles.len() - 1));
                            }
                            self.gist_status = Some("Eliminado correctamente.".to_string());
                        }
                        Err(e) => {
                            self.gist_status = Some(format!("Error al eliminar: {e}"));
                        }
                    }
                }
                AsyncUiResult::InstallFinished { provider, ok, msg } => {
                    self.installing_provider = None;
                    self.refresh_installed();
                    self.push_log(LogSource::Tunnel, msg.clone());
                    if !ok {
                        self.status_error = Some(msg);
                    } else if self.selected_provider == provider {
                        self.status_error = None;
                    }
                }
                AsyncUiResult::WinFspInstallFinished { ok, msg } => {
                    self.winfsp_installing = false;
                    self.winfsp_installed = crate::core::sync::drive::is_winfsp_installed();
                    self.winfsp_last_check = Instant::now();
                    self.push_log(LogSource::Server, msg.clone());
                    if ok && self.winfsp_installed {
                        self.winfsp_install_msg = None;
                    } else {
                        self.winfsp_install_msg = Some(msg);
                    }
                }
            }
        }

        if self.active_tab == AppTab::Shares
            && self.selected_share_id.is_some()
            && self.tree_last_refresh.elapsed() >= Duration::from_secs(2)
        {
            self.refresh_selected_tree();
            changed = true;
        }

        changed
    }

    pub fn active_mcp_count(&self) -> usize {
        self.mcp_profiles
            .read()
            .map(|g| g.iter().filter(|p| p.active).count())
            .unwrap_or(0)
    }

    pub fn toggle_all_mcp_active(&mut self) {
        let had_active = self.active_mcp_count() > 0;
        let changed = if let Ok(mut g) = self.mcp_profiles.write() {
            if g.is_empty() {
                false
            } else {
                let target = !had_active;
                for p in g.iter_mut() {
                    p.active = target;
                }
                true
            }
        } else {
            false
        };
        if changed {
            self.save_mcp_now();
            if had_active {
                self.push_log(
                    LogSource::Server,
                    "[MCP] Todos los perfiles MCP desactivados.".to_string(),
                );
            } else {
                if !self.is_server_running() {
                    self.start_server_and_tunnel(false);
                }
                self.push_log(
                    LogSource::Server,
                    "[MCP] Perfiles MCP activados.".to_string(),
                );
            }
        }
    }

    pub fn total_mcp_count(&self) -> usize {
        self.mcp_profiles.read().map(|g| g.len()).unwrap_or(0)
    }

    pub fn save_mcp_now(&self) {
        if let Ok(guard) = self.mcp_profiles.read() {
            save_mcp_profiles(&guard);
        }
    }

    pub fn create_mcp_profile_from_form(&mut self) -> Result<String, String> {
        let uuid = {
            let trimmed = self.mcp_uuid_buf.trim();
            if trimmed.is_empty() {
                generate_uuid_v4()
            } else {
                trimmed.to_string()
            }
        };
        let token = {
            let trimmed = self.mcp_token_buf.trim();
            if trimmed.is_empty() {
                generate_mcp_token()
            } else {
                trimmed.to_string()
            }
        };
        let extra = sanitize_extra_slug(&self.mcp_extra_buf);
        let name = {
            let trimmed = self.mcp_name_buf.trim();
            if !trimmed.is_empty() {
                trimmed.to_string()
            } else if !extra.is_empty() {
                extra.clone()
            } else {
                format!("MCP {}", &uuid[..uuid.len().min(8)])
            }
        };
        let project_dir = {
            let f = self.mcp_folder_buf.trim();
            if f.is_empty() {
                None
            } else {
                let p = PathBuf::from(f);
                if !p.exists() || !p.is_dir() {
                    return Err("La carpeta seleccionada no existe o no es un directorio.".to_string());
                }
                Some(p)
            }
        };

        let profile = McpProfile {
            id: uuid.clone(),
            name: name.clone(),
            extra_slug: extra,
            token,
            project_dir,
            active: true,
            auto_start: false,
            read_only: self.mcp_create_read_only,
            enable_shell: self.mcp_create_enable_shell,
            skip_jail: self.mcp_create_skip_jail,
            auto_approve: self.mcp_create_auto_approve,
            hidden_paths: HashSet::new(),
            req_count: 0,
        };

        {
            let mut guard = self.mcp_profiles.write().unwrap_or_else(|e| e.into_inner());
            if guard.iter().any(|p| p.id == uuid) {
                return Err("Ya existe un perfil MCP con ese mismo UUID.".to_string());
            }
            guard.insert(0, profile);
        }
        self.save_mcp_now();
        self.selected_mcp_id = Some(uuid.clone());
        self.mcp_right_view = McpRightView::Overview;
        self.push_log(LogSource::Server, format!("Perfil MCP creado: '{name}'"));

        // Preparar formulario limpio para un siguiente perfil
        self.mcp_name_buf.clear();
        self.mcp_extra_buf.clear();
        self.mcp_uuid_buf = generate_uuid_v4();
        self.mcp_token_buf = generate_mcp_token();
        self.mcp_folder_buf.clear();
        self.mcp_create_status = Some(format!("Perfil '{name}' creado."));

        Ok(uuid)
    }

    pub fn remove_mcp_profile(&mut self, id: &str) {
        {
            let mut guard = self.mcp_profiles.write().unwrap_or_else(|e| e.into_inner());
            guard.retain(|p| p.id != id);
        }
        self.save_mcp_now();
        if self.selected_mcp_id.as_deref() == Some(id) {
            self.selected_mcp_id = self
                .mcp_profiles
                .read()
                .ok()
                .and_then(|g| g.first().map(|p| p.id.clone()));
            self.mcp_right_view = McpRightView::Overview;
        }
    }

    /// Devuelve `(endpoint_url, panel_local_url, is_public)` para un perfil MCP.
    pub fn mcp_urls(&self, profile: &McpProfile) -> (String, String, bool) {
        let port = self
            .running_server
            .as_ref()
            .map(|s| s.port)
            .unwrap_or(self.config.port);
        let local_base = format!("http://127.0.0.1:{port}");
        let (base, is_public) = match self.public_url.as_deref() {
            Some(pub_u) => (pub_u.trim_end_matches('/').to_string(), true),
            None => (local_base.clone(), false),
        };
        let endpoint = format!("{base}{}", profile.endpoint_path());
        let panel_local = format!("{local_base}{}", profile.panel_path());
        (endpoint, panel_local, is_public)
    }

    pub fn active_sync_count(&self) -> usize {
        self.sync_mounts
            .read()
            .map(|g| g.iter().filter(|m| m.active).count())
            .unwrap_or(0)
    }

    pub fn is_winfsp_available(&mut self) -> bool {
        if !self.winfsp_installed && self.winfsp_last_check.elapsed() >= Duration::from_secs(5) {
            self.winfsp_installed = crate::core::sync::drive::is_winfsp_installed();
            self.winfsp_last_check = Instant::now();
        }
        self.winfsp_installed
    }

    pub fn start_install_winfsp(&mut self) {
        if self.winfsp_installing {
            return;
        }
        self.winfsp_installing = true;
        self.winfsp_install_msg =
            Some("Descargando e instalando WinFsp… Acepta el aviso de UAC si aparece.".to_string());
        let tx = self.async_tx.clone();
        self.rt.spawn(async move {
            let res = crate::core::sync::drive::download_and_install_winfsp().await;
            let (ok, msg) = match res {
                Ok(m) => (true, m),
                Err(e) => (false, e),
            };
            let _ = tx.send(AsyncUiResult::WinFspInstallFinished { ok, msg });
        });
    }

    pub fn save_sync_mounts_now(&self) {
        if let Ok(guard) = self.sync_mounts.read() {
            save_sync_mounts(&guard);
        }
    }

    pub fn add_sync_mount_from_form(&mut self) -> Result<String, String> {
        let url = self.sync_add_url_buf.trim().to_string();
        let token = self.sync_add_token_buf.trim().to_string();
        let password = self.sync_add_pass_buf.trim().to_string();
        if url.is_empty() || (!url.starts_with("http://") && !url.starts_with("https://")) {
            return Err("Ingresa un enlace válido (http:// o https://).".to_string());
        }
        if token.is_empty() {
            return Err("Ingresa el Token de sincronización.".to_string());
        }

        let id = generate_uuid_v4();
        let client_id = generate_uuid_v4();
        let cache_dir = self.config.resolved_sync_cache_root().join(&id);
        let letter = self.sync_add_letter.or_else(pick_free_drive_letter);

        let entry = SyncMountEntry {
            id: id.clone(),
            client_id,
            remote_url: url,
            sync_token: token,
            sync_password: password,
            display_name: "Nuevo Sync".to_string(),
            drive_letter: letter,
            cache_dir,
            active: true,
            cache_max_mb: None,
            cache_ttl_hours: None,
            pinned_paths: Vec::new(),
            remote_read_only: true,
            status: Some(SyncStatus::Connecting),
            last_sync: None,
            file_count: 0,
            remote_file_count: 0,
            cache_bytes: 0,
            transfers: Vec::new(),
        };

        {
            let mut guard = self.sync_mounts.write().unwrap_or_else(|e| e.into_inner());
            guard.insert(0, entry);
        }
        self.save_sync_mounts_now();
        self.sync_client_mgr.start_mount(&id);

        self.selected_sync_id = Some(id.clone());
        self.sync_right_view = SyncRightView::Overview;
        self.sync_add_url_buf.clear();
        self.sync_add_token_buf.clear();
        self.sync_add_pass_buf.clear();
        self.sync_add_letter = pick_free_drive_letter();
        self.sync_add_error = None;
        Ok(id)
    }

    pub fn set_sync_mount_active(&mut self, id: &str, active: bool) {
        if let Ok(mut guard) = self.sync_mounts.write()
            && let Some(m) = guard.iter_mut().find(|x| x.id == id) {
                m.active = active;
                if !active {
                    m.status = Some(SyncStatus::Paused);
                } else {
                    m.status = Some(SyncStatus::Connecting);
                }
            }
        self.save_sync_mounts_now();
        if active {
            self.sync_client_mgr.start_mount(id);
        } else {
            self.sync_client_mgr.stop_mount(id);
        }
    }

    pub fn rename_sync_mount(&mut self, id: &str, new_name: &str) {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Ok(mut guard) = self.sync_mounts.write()
            && let Some(m) = guard.iter_mut().find(|x| x.id == id) {
                m.display_name = trimmed.to_string();
            }
        self.save_sync_mounts_now();
        self.sync_client_mgr.update_drive_label(id, trimmed);
    }

    pub fn update_sync_mount_cache_dir(&mut self, id: &str, new_dir: std::path::PathBuf) {
        if new_dir.as_os_str().is_empty() {
            return;
        }
        let info = self.sync_mounts.read().ok().and_then(|g| {
            g.iter()
                .find(|x| x.id == id)
                .map(|m| (m.cache_dir.clone(), m.active))
        });
        let Some((old_dir, was_active)) = info else {
            return;
        };
        if old_dir == new_dir {
            return;
        }

        self.sync_client_mgr.stop_mount(id);
        let _ = std::fs::create_dir_all(&new_dir);

        if let Ok(mut guard) = self.sync_mounts.write()
            && let Some(m) = guard.iter_mut().find(|x| x.id == id) {
                m.cache_dir = new_dir.clone();
                m.file_count = 0;
                m.cache_bytes = 0;
                m.last_sync = None;
                m.status = Some(if was_active {
                    SyncStatus::Connecting
                } else {
                    SyncStatus::Paused
                });
            }
        self.save_sync_mounts_now();
        if was_active {
            self.sync_client_mgr.start_mount(id);
        }
        self.push_log(
            LogSource::Server,
            format!("Ruta de caché de Sync actualizada a {}", new_dir.display()),
        );
    }

    pub fn update_sync_cache_policy(
        &mut self,
        id: &str,
        cache_max_mb: Option<u64>,
        cache_ttl_hours: Option<u64>,
    ) {
        if let Ok(mut guard) = self.sync_mounts.write()
            && let Some(m) = guard.iter_mut().find(|x| x.id == id) {
                m.cache_max_mb = cache_max_mb;
                m.cache_ttl_hours = cache_ttl_hours;
            }
        self.save_sync_mounts_now();
    }

    pub fn clear_sync_temp_cache(&mut self, id: &str) {
        let freed = self.sync_client_mgr.clear_temp_cache(id);
        self.push_log(
            LogSource::Server,
            format!("Caché temporal liberado ({freed} archivo(s) eliminado(s))."),
        );
    }

    pub fn remove_sync_mount(&mut self, id: &str) {
        self.sync_client_mgr.stop_mount(id);
        let cache_to_remove = {
            let mut guard = self.sync_mounts.write().unwrap_or_else(|e| e.into_inner());
            let dir = guard
                .iter()
                .find(|m| m.id == id)
                .map(|m| m.cache_dir.clone());
            guard.retain(|m| m.id != id);
            dir
        };
        self.save_sync_mounts_now();
        if let Some(dir) = cache_to_remove {
            let _ = std::fs::remove_dir_all(dir);
        }
        if self.selected_sync_id.as_deref() == Some(id) {
            self.selected_sync_id = self
                .sync_mounts
                .read()
                .ok()
                .and_then(|g| g.first().map(|m| m.id.clone()));
            self.sync_right_view = SyncRightView::Overview;
        }
    }

    pub fn regenerate_share_sync_token(&mut self, share_id: &str) {
        let new_tok = generate_sync_token();
        if let Ok(mut guard) = self.shares.write()
            && let Some(sh) = guard.iter_mut().find(|s| s.id == share_id) {
                sh.sync_token = new_tok;
            }
        self.sync_server_runtime.clear_clients_for_share(share_id);
        self.save_shares_now();
        self.push_log(
            LogSource::Server,
            "Token de sincronización regenerado; todos los dispositivos previos fueron desconectados.",
        );
    }
}
