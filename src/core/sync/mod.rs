pub mod client;
pub mod drive;
pub mod server;
pub mod vfs;
#[cfg(windows)]
pub mod winfsp_ffi;

use crate::config::{protect_secret, unprotect_secret, AppConfig};
use chrono::Local;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Instant;

pub use client::SyncClientManager;
pub use server::sync_router;

pub fn generate_sync_token() -> String {
    let mut b = [0u8; 20];
    rand::thread_rng().fill_bytes(&mut b);
    let mut out = String::with_capacity(45);
    out.push_str("sync_");
    for byte in b {
        use std::fmt::Write;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

// ---------------------------------------------------------------------------
// Emitter side: connected devices & revocation state
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct SyncClientInfo {
    pub client_id: String,
    pub share_id: String,
    pub computer_name: String,
    pub ip: String,
    pub location: String,
    pub os: String,
    pub connected_at: String,
    pub last_seen_str: String,
    pub last_seen: Instant,
}

pub struct SyncServerRuntime {
    clients: RwLock<HashMap<String, Vec<SyncClientInfo>>>,
    revoked: RwLock<HashSet<(String, String)>>,
    geo_cache: RwLock<HashMap<String, String>>,
}

impl Default for SyncServerRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl SyncServerRuntime {
    pub fn new() -> Self {
        Self {
            clients: RwLock::new(HashMap::new()),
            revoked: RwLock::new(HashSet::new()),
            geo_cache: RwLock::new(HashMap::new()),
        }
    }

    pub fn is_revoked(&self, share_id: &str, client_id: &str) -> bool {
        self.revoked
            .read()
            .map(|s| s.contains(&(share_id.to_string(), client_id.to_string())))
            .unwrap_or(false)
    }

    pub fn register_or_touch(
        &self,
        share_id: &str,
        client_id: &str,
        computer_name: &str,
        ip: &str,
        os: &str,
    ) -> Option<String> {
        let now_str = Local::now().format("%H:%M:%S").to_string();
        let cached_loc = self
            .geo_cache
            .read()
            .ok()
            .and_then(|g| g.get(ip).cloned());
        let needs_geo = cached_loc.is_none() && !is_private_ip(ip);
        let initial_loc = cached_loc.unwrap_or_else(|| {
            if is_private_ip(ip) {
                "Red local".to_string()
            } else {
                "Resolviendo...".to_string()
            }
        });

        if let Ok(mut map) = self.clients.write() {
            let list = map.entry(share_id.to_string()).or_default();
            if let Some(existing) = list.iter_mut().find(|c| c.client_id == client_id) {
                existing.computer_name = computer_name.to_string();
                existing.ip = ip.to_string();
                existing.os = os.to_string();
                existing.last_seen_str = now_str;
                existing.last_seen = Instant::now();
                if existing.location == "Resolviendo..." && !needs_geo {
                    existing.location = initial_loc;
                }
            } else {
                list.push(SyncClientInfo {
                    client_id: client_id.to_string(),
                    share_id: share_id.to_string(),
                    computer_name: computer_name.to_string(),
                    ip: ip.to_string(),
                    location: initial_loc,
                    os: os.to_string(),
                    connected_at: now_str.clone(),
                    last_seen_str: now_str,
                    last_seen: Instant::now(),
                });
            }
        }

        if needs_geo {
            Some(ip.to_string())
        } else {
            None
        }
    }

    pub fn set_geo_location(&self, ip: &str, location: String) {
        if let Ok(mut g) = self.geo_cache.write() {
            g.insert(ip.to_string(), location.clone());
        }
        if let Ok(mut map) = self.clients.write() {
            for list in map.values_mut() {
                for c in list.iter_mut() {
                    if c.ip == ip {
                        c.location = location.clone();
                    }
                }
            }
        }
    }

    pub fn list_clients(&self, share_id: &str) -> Vec<SyncClientInfo> {
        self.clients
            .read()
            .ok()
            .and_then(|m| m.get(share_id).cloned())
            .unwrap_or_default()
    }

    pub fn client_count(&self, share_id: &str) -> usize {
        self.clients
            .read()
            .ok()
            .and_then(|m| m.get(share_id).map(|v| v.len()))
            .unwrap_or(0)
    }

    pub fn revoke_client(&self, share_id: &str, client_id: &str) {
        if let Ok(mut r) = self.revoked.write() {
            r.insert((share_id.to_string(), client_id.to_string()));
        }
        if let Ok(mut m) = self.clients.write() {
            if let Some(list) = m.get_mut(share_id) {
                list.retain(|c| c.client_id != client_id);
            }
        }
    }

    /// Llamado al regenerar el token de sincronización: desconecta a todos los clientes actuales.
    pub fn clear_clients_for_share(&self, share_id: &str) {
        if let Ok(mut m) = self.clients.write() {
            m.remove(share_id);
        }
        if let Ok(mut r) = self.revoked.write() {
            r.retain(|(sid, _)| sid != share_id);
        }
    }
}

fn is_private_ip(ip: &str) -> bool {
    let s = ip.trim();
    s.is_empty()
        || s == "127.0.0.1"
        || s == "::1"
        || s == "localhost"
        || s.starts_with("10.")
        || s.starts_with("192.168.")
        || s.starts_with("100.") // Tailscale CGNAT
        || s.starts_with("172.16.")
        || s.starts_with("172.17.")
        || s.starts_with("172.18.")
        || s.starts_with("172.19.")
        || s.starts_with("172.2")
        || s.starts_with("172.30.")
        || s.starts_with("172.31.")
        || s.starts_with("fe80:")
        || s.starts_with("fc")
        || s.starts_with("fd")
}

// ---------------------------------------------------------------------------
// Receiver side: Sync mounts & transfer history
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum SyncStatus {
    Idle,
    Connecting,
    Syncing,
    Synced,
    Paused,
    Revoked,
    Error(String),
}

impl SyncStatus {
    pub fn label(&self) -> &str {
        match self {
            Self::Idle => "Detenido",
            Self::Connecting => "Conectando...",
            Self::Syncing => "Sincronizando...",
            Self::Synced => "Sincronizado",
            Self::Paused => "Pausado",
            Self::Revoked => "Acceso revocado",
            Self::Error(_) => "Error",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum TransferDirection {
    Download,
    Upload,
    DeleteLocal,
    DeleteRemote,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum TransferStatus {
    Completed,
    BlockedReadOnly,
    Error(String),
}

#[derive(Clone, Debug)]
pub struct TransferLogEntry {
    pub time: String,
    pub rel_path: String,
    pub direction: TransferDirection,
    pub bytes: u64,
    pub status: TransferStatus,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncMountEntry {
    pub id: String,
    pub client_id: String,
    pub remote_url: String,
    pub sync_token: String,
    #[serde(default)]
    pub sync_password: String,
    pub display_name: String,
    #[serde(default)]
    pub drive_letter: Option<char>,
    pub cache_dir: PathBuf,
    #[serde(default = "default_true")]
    pub active: bool,
    /// Sobrescritura por Sync del límite máximo de caché temporal (MB; `None` = usar global; `Some(0)` = sin límite).
    #[serde(default)]
    pub cache_max_mb: Option<u64>,
    /// Sobrescritura por Sync de la duración del caché temporal (horas; `None` = usar global; `Some(0)` = sin expiración).
    #[serde(default)]
    pub cache_ttl_hours: Option<u64>,
    /// Rutas relativas (archivos o carpetas) fijadas como "Mantener en offline".
    #[serde(default)]
    pub pinned_paths: Vec<String>,
    #[serde(skip)]
    pub remote_read_only: bool,
    #[serde(skip)]
    pub status: Option<SyncStatus>,
    #[serde(skip)]
    pub last_sync: Option<String>,
    /// Cantidad de archivos actualmente descargados en caché local.
    #[serde(skip)]
    pub file_count: usize,
    /// Cantidad total de archivos visibles en la unidad virtual remota.
    #[serde(skip)]
    pub remote_file_count: usize,
    #[serde(skip)]
    pub cache_bytes: u64,
    #[serde(skip)]
    pub transfers: Vec<TransferLogEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SyncCliCommand {
    pub action: String, // "pin" | "unpin"
    pub path: String,
}

/// Encola un comando `--sync-pin` / `--sync-unpin` para que la instancia en ejecución lo procese.
pub fn enqueue_sync_cli_command(action: &str, path: &str) -> anyhow::Result<()> {
    let dir = AppConfig::sync_cmd_dir();
    fs::create_dir_all(&dir)?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let file = dir.join(format!("cmd_{ts}.json"));
    let payload = SyncCliCommand {
        action: action.to_string(),
        path: path.to_string(),
    };
    fs::write(file, serde_json::to_string(&payload)?)?;
    Ok(())
}

fn default_true() -> bool {
    true
}

impl SyncMountEntry {
    pub fn status_ref(&self) -> SyncStatus {
        self.status.clone().unwrap_or(if self.active {
            SyncStatus::Connecting
        } else {
            SyncStatus::Paused
        })
    }
}

pub type SyncMountRegistry = Arc<RwLock<Vec<SyncMountEntry>>>;

pub fn load_sync_mounts() -> Vec<SyncMountEntry> {
    let path = AppConfig::sync_mounts_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut list: Vec<SyncMountEntry> = serde_json::from_str(&raw).unwrap_or_default();
    for m in &mut list {
        m.sync_token = unprotect_secret(&m.sync_token);
        m.sync_password = unprotect_secret(&m.sync_password);
        m.remote_read_only = true;
        m.status = Some(if m.active {
            SyncStatus::Connecting
        } else {
            SyncStatus::Paused
        });
    }
    list
}

pub fn save_sync_mounts(mounts: &[SyncMountEntry]) {
    let path = AppConfig::sync_mounts_path();
    let mut to_save = mounts.to_vec();
    for m in &mut to_save {
        m.sync_token = protect_secret(&m.sync_token);
        m.sync_password = protect_secret(&m.sync_password);
    }
    if let Ok(raw) = serde_json::to_string_pretty(&to_save) {
        let _ = fs::write(path, raw);
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}
