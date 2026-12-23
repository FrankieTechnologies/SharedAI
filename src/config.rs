use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use studio_ui::{ThemeMode, ThemeSettings, WindowPlacement};

fn default_true() -> bool {
    true
}

/// Nombre único de la aplicación. Cambiarlo aquí actualiza títulos de ventana,
/// bandeja del sistema, panel web y el nombre por defecto al conectar el MCP.
#[macro_export]
macro_rules! app_name {
    () => {
        "SharedxAI"
    };
}

pub const APP_NAME: &str = app_name!();

pub const DEFAULT_IGNORED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "__pycache__",
    ".venv",
    "venv",
    "dist",
    "build",
    ".idea",
    ".vscode",
    "target",
    "bin",
    "obj",
];

pub const DEFAULT_IGNORED_FILES: &[&str] = &[
    ".env",
    ".env.local",
    ".env.production",
    "id_rsa",
    "id_ed25519",
    "credentials.json",
    "secrets.json",
    "package-lock.json",
    "yarn.lock",
    "Cargo.lock",
    "poetry.lock",
    "composer.lock",
    "Gemfile.lock",
    ".github_gist_token",
    "gists_bundles.json",
    "shares.json",
    "mcp_profiles.json",
    "sync_mounts.json",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CloudflareWorkerEntry {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub theme_mode: String,
    pub use_windows_accent: bool,
    pub custom_accent_hex: String,
    #[serde(default = "default_true")]
    pub adaptive_contrast: bool,
    pub options_sidebar_compact: bool,
    pub autostart_with_windows: bool,
    pub minimize_to_tray_on_close: bool,
    pub last_folder: String,
    pub port: u16,
    pub allow_downloads: bool,
    pub session_name: String,
    pub custom_token: String,
    pub max_file_bytes: u64,
    pub ignored_dirs: Vec<String>,
    pub ignored_files: Vec<String>,
    pub cf_named_token: String,
    pub cf_named_domain: String,
    pub cf_worker_url: String,
    pub cf_workers: Vec<CloudflareWorkerEntry>,
    pub ts_docker_authkey: String,
    pub ts_docker_hostname: String,
    pub ngrok_authtoken: String,
    pub pinggy_token: String,
    pub last_stable_tunnel_provider: Option<String>,
    pub hidden_tunnel_providers_shared: Vec<String>,
    pub hidden_tunnel_providers_mcp: Vec<String>,
    pub tunnel_provider_order: Vec<String>,
    pub sync_cache_dir: String,
    /// Límite máximo global del caché temporal por unidad Sync (en MB; 0 = sin límite).
    pub sync_cache_max_mb: u64,
    /// Duración máxima global de archivos en caché temporal (en horas; 0 = sin expiración).
    pub sync_cache_ttl_hours: u64,
    pub window: WindowPlacement,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme_mode: "dark".to_string(),
            use_windows_accent: false,
            custom_accent_hex: "#3B82F6".to_string(),
            adaptive_contrast: true,
            options_sidebar_compact: true,
            autostart_with_windows: false,
            minimize_to_tray_on_close: true,
            last_folder: String::new(),
            port: 8000,
            allow_downloads: false,
            session_name: String::new(),
            custom_token: String::new(),
            max_file_bytes: 500_000,
            ignored_dirs: DEFAULT_IGNORED_DIRS.iter().map(|s| (*s).to_string()).collect(),
            ignored_files: DEFAULT_IGNORED_FILES.iter().map(|s| (*s).to_string()).collect(),
            cf_named_token: String::new(),
            cf_named_domain: String::new(),
            cf_worker_url: String::new(),
            cf_workers: Vec::new(),
            ts_docker_authkey: String::new(),
            ts_docker_hostname: "sharedxai".to_string(),
            ngrok_authtoken: String::new(),
            pinggy_token: String::new(),
            last_stable_tunnel_provider: None,
            hidden_tunnel_providers_shared: Vec::new(),
            hidden_tunnel_providers_mcp: Vec::new(),
            tunnel_provider_order: Vec::new(),
            sync_cache_dir: String::new(),
            sync_cache_max_mb: 2048,
            sync_cache_ttl_hours: 168,
            window: WindowPlacement::default(),
        }
    }
}

impl AppConfig {
    pub fn theme_settings(&self) -> ThemeSettings {
        let mode = match self.theme_mode.as_str() {
            "light" => ThemeMode::Light,
            "system" => ThemeMode::System,
            _ => ThemeMode::Dark,
        };
        ThemeSettings {
            mode,
            use_windows_accent: self.use_windows_accent,
            custom_accent_hex: self.custom_accent_hex.clone(),
            adaptive_contrast: self.adaptive_contrast,
        }
    }

    pub fn apply_theme_settings(&mut self, ts: &ThemeSettings) {
        self.theme_mode = match ts.mode {
            ThemeMode::Light => "light".to_string(),
            ThemeMode::System => "system".to_string(),
            ThemeMode::Dark => "dark".to_string(),
        };
        self.use_windows_accent = ts.use_windows_accent;
        self.custom_accent_hex = ts.custom_accent_hex.clone();
        self.adaptive_contrast = ts.adaptive_contrast;
    }

    pub fn ordered_providers(&self) -> Vec<crate::core::tunnel::TunnelProvider> {
        use crate::core::tunnel::TunnelProvider;
        let mut out = Vec::with_capacity(TunnelProvider::ALL.len());
        for id in &self.tunnel_provider_order {
            if let Some(p) = TunnelProvider::from_id(id)
                && !out.contains(&p) {
                    out.push(p);
                }
        }
        for p in TunnelProvider::ALL {
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }

    pub fn move_provider_order(&mut self, from_idx: usize, to_idx: usize) {
        let mut list: Vec<String> = self
            .ordered_providers()
            .into_iter()
            .map(|p| p.id().to_string())
            .collect();
        if from_idx < list.len() && to_idx < list.len() && from_idx != to_idx {
            let item = list.remove(from_idx);
            list.insert(to_idx, item);
            self.tunnel_provider_order = list;
            self.save();
        }
    }
    pub fn base_dir() -> PathBuf {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }

    pub fn config_path() -> PathBuf {
        Self::base_dir().join("config.json")
    }

    pub fn updater_state_path() -> PathBuf {
        Self::base_dir().join("updater_snooze.json")
    }

    pub fn shares_path() -> PathBuf {
        Self::base_dir().join("shares.json")
    }

    pub fn mcp_profiles_path() -> PathBuf {
        Self::base_dir().join("mcp_profiles.json")
    }

    pub fn sync_mounts_path() -> PathBuf {
        Self::base_dir().join("sync_mounts.json")
    }

    pub fn sync_cmd_dir() -> PathBuf {
        Self::base_dir().join("sync_cmd")
    }

    pub fn sync_meta_dir() -> PathBuf {
        Self::base_dir().join("sync_meta")
    }

    pub fn sync_cache_root() -> PathBuf {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            PathBuf::from(local_app_data)
                .join("SharedxAI")
                .join("sync_cache")
        } else {
            Self::base_dir().join("sync_cache")
        }
    }

    pub fn resolved_sync_cache_root(&self) -> PathBuf {
        let custom = self.sync_cache_dir.trim();
        if custom.is_empty() {
            Self::sync_cache_root()
        } else {
            PathBuf::from(custom)
        }
    }

    pub fn token_path() -> PathBuf {
        Self::base_dir().join(".github_gist_token")
    }

    pub fn bundles_path() -> PathBuf {
        Self::base_dir().join("gists_bundles.json")
    }

    pub fn is_provider_enabled_for_shared(&self, id: &str) -> bool {
        !self.hidden_tunnel_providers_shared.iter().any(|x| x == id)
    }

    pub fn is_provider_enabled_for_mcp(&self, id: &str) -> bool {
        !self.hidden_tunnel_providers_mcp.iter().any(|x| x == id)
    }

    pub fn toggle_provider_for_shared(&mut self, id: &str) {
        if let Some(pos) = self
            .hidden_tunnel_providers_shared
            .iter()
            .position(|x| x == id)
        {
            self.hidden_tunnel_providers_shared.remove(pos);
        } else {
            self.hidden_tunnel_providers_shared.push(id.to_string());
        }
        self.save();
    }

    pub fn toggle_provider_for_mcp(&mut self, id: &str) {
        if let Some(pos) = self.hidden_tunnel_providers_mcp.iter().position(|x| x == id) {
            self.hidden_tunnel_providers_mcp.remove(pos);
        } else {
            self.hidden_tunnel_providers_mcp.push(id.to_string());
        }
        self.save();
    }

    pub fn add_or_update_cf_worker(&mut self, raw_name: &str, raw_url: &str) -> Option<String> {
        let raw_url = raw_url.trim();
        if raw_url.is_empty() {
            return None;
        }
        let norm_url = if raw_url.starts_with("http://") || raw_url.starts_with("https://") {
            raw_url.trim_end_matches('/').to_string()
        } else {
            format!("https://{}", raw_url.trim_end_matches('/'))
        };
        let raw_name = raw_name.trim();
        let name = if raw_name.is_empty() {
            norm_url
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .split('.')
                .next()
                .unwrap_or("Worker")
                .to_string()
        } else {
            raw_name.to_string()
        };
        if let Some(existing) = self
            .cf_workers
            .iter_mut()
            .find(|w| w.url.eq_ignore_ascii_case(&norm_url))
        {
            existing.name = name;
        } else {
            self.cf_workers.push(CloudflareWorkerEntry {
                name,
                url: norm_url.clone(),
            });
        }
        if self.cf_worker_url.trim().is_empty() {
            self.cf_worker_url = norm_url.clone();
        }
        self.save();
        Some(norm_url)
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(mut cfg) = serde_json::from_str::<Self>(&raw) {
                let mut needs_migrate = false;
                for tok in [
                    &mut cfg.cf_named_token,
                    &mut cfg.cf_named_domain,
                    &mut cfg.cf_worker_url,
                    &mut cfg.ts_docker_authkey,
                    &mut cfg.ts_docker_hostname,
                    &mut cfg.ngrok_authtoken,
                    &mut cfg.pinggy_token,
                ] {
                    if !tok.trim().is_empty() && !tok.starts_with(DPAPI_PREFIX) {
                        needs_migrate = true;
                    }
                    *tok = unprotect_secret(tok);
                }
                for w in &mut cfg.cf_workers {
                    if !w.url.trim().is_empty() && !w.url.starts_with(DPAPI_PREFIX) {
                        needs_migrate = true;
                    }
                    w.url = unprotect_secret(&w.url);
                }
                // Migrar cf_worker_url previo a cf_workers (o limpiar si quedó texto incompleto)
                if !cfg.cf_worker_url.trim().is_empty() && cfg.cf_workers.is_empty() {
                    let cur = cfg.cf_worker_url.trim().to_string();
                    if cur.contains('.') {
                        let _ = cfg.add_or_update_cf_worker("", &cur);
                    } else {
                        cfg.cf_worker_url.clear();
                        needs_migrate = true;
                    }
                }
                if needs_migrate {
                    cfg.save();
                }
                return cfg;
            }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        let mut to_save = self.clone();
        to_save.cf_named_token = protect_secret(&to_save.cf_named_token);
        to_save.cf_named_domain = protect_secret(&to_save.cf_named_domain);
        to_save.cf_worker_url = protect_secret(&to_save.cf_worker_url);
        for w in &mut to_save.cf_workers {
            w.url = protect_secret(&w.url);
        }
        to_save.ts_docker_authkey = protect_secret(&to_save.ts_docker_authkey);
        to_save.ts_docker_hostname = protect_secret(&to_save.ts_docker_hostname);
        to_save.ngrok_authtoken = protect_secret(&to_save.ngrok_authtoken);
        to_save.pinggy_token = protect_secret(&to_save.pinggy_token);
        if let Ok(raw) = serde_json::to_string_pretty(&to_save) {
            let _ = std::fs::write(path, raw);
        }
    }

    pub fn load_github_token() -> String {
        if let Ok(env_tok) = std::env::var("GITHUB_TOKEN") {
            let trimmed = env_tok.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Ok(saved) = std::fs::read_to_string(Self::token_path()) {
            let trimmed = saved.trim();
            let plain = unprotect_secret(trimmed);
            if !plain.is_empty() && !trimmed.starts_with(DPAPI_PREFIX) {
                let _ = Self::save_github_token(&plain);
            }
            return plain;
        }
        String::new()
    }

    pub fn save_github_token(token: &str) -> std::io::Result<()> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            let p = Self::token_path();
            if p.exists() {
                let _ = std::fs::remove_file(p);
            }
            return Ok(());
        }
        std::fs::write(Self::token_path(), protect_secret(trimmed))
    }

    pub fn reset_exclusions(&mut self) {
        self.max_file_bytes = 500_000;
        self.ignored_dirs = DEFAULT_IGNORED_DIRS.iter().map(|s| (*s).to_string()).collect();
        self.ignored_files = DEFAULT_IGNORED_FILES.iter().map(|s| (*s).to_string()).collect();
    }
}

pub fn sanitize_session_name(raw: &str, folder: &Path) -> String {
    let base = if raw.trim().is_empty() {
        folder
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("sesion")
    } else {
        raw.trim()
    };
    let mut out = String::with_capacity(base.len());
    let mut last_dash = false;
    for ch in base.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "sesion".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn mask_token(token: &str) -> String {
    let t = token.trim();
    if t.is_empty() {
        return "Sin configurar".to_string();
    }
    let chars: Vec<char> = t.chars().collect();
    if chars.len() <= 7 {
        return ".......".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 3..].iter().collect();
    format!("{head}.......{tail}")
}

const DPAPI_PREFIX: &str = "dpapi:";

#[cfg(windows)]
pub fn protect_secret(plain: &str) -> String {
    let trimmed = plain.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.starts_with(DPAPI_PREFIX) {
        return trimmed.to_string();
    }
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    let mut input = trimmed.as_bytes().to_vec();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        return trimmed.to_string();
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let mut hex = String::with_capacity(DPAPI_PREFIX.len() + slice.len() * 2);
    hex.push_str(DPAPI_PREFIX);
    for b in slice {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    unsafe {
        LocalFree(out_blob.pbData as _);
    }
    hex
}

#[cfg(windows)]
pub fn unprotect_secret(stored: &str) -> String {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Some(hex) = trimmed.strip_prefix(DPAPI_PREFIX) else {
        return trimmed.to_string();
    };
    if hex.len() % 2 != 0 {
        return String::new();
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for i in (0..hex.len()).step_by(2) {
        match u8::from_str_radix(&hex[i..i + 2], 16) {
            Ok(b) => bytes.push(b),
            Err(_) => return String::new(),
        }
    }
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        return String::new();
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let plain = String::from_utf8_lossy(slice).trim().to_string();
    unsafe {
        LocalFree(out_blob.pbData as _);
    }
    plain
}

#[cfg(not(windows))]
pub fn protect_secret(plain: &str) -> String {
    plain.trim().to_string()
}

#[cfg(not(windows))]
pub fn unprotect_secret(stored: &str) -> String {
    stored.trim().to_string()
}
