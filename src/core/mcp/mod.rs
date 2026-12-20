mod oauth;
mod panel;
mod rpc;

use oauth::{
    oauth_authorize_get, oauth_authorize_post, oauth_register, oauth_token,
    well_known_auth_server, well_known_auth_server_path, well_known_protected_path,
    well_known_protected_root,
};
use panel::{
    mcp_panel_approve, mcp_panel_deny, mcp_panel_folder, mcp_panel_get, mcp_panel_preset,
    mcp_panel_state_sig, mcp_panel_toggle, mcp_panel_toggle_hidden,
};
use rpc::{
    mcp_delete_extra, mcp_delete_simple, mcp_get_extra, mcp_get_simple, mcp_post_extra,
    mcp_post_simple,
};

use crate::config::{protect_secret, unprotect_secret, AppConfig};
use crate::core::server::ServerLogEvent;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Local;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct McpProfile {
    pub id: String,
    pub name: String,
    pub extra_slug: String,
    pub token: String,
    pub project_dir: Option<PathBuf>,
    pub active: bool,
    pub auto_start: bool,
    pub read_only: bool,
    pub enable_shell: bool,
    pub skip_jail: bool,
    pub auto_approve: bool,
    pub hidden_paths: HashSet<String>,
    #[serde(skip)]
    pub req_count: u64,
}

impl Default for McpProfile {
    fn default() -> Self {
        Self {
            id: generate_uuid_v4(),
            name: "Perfil MCP".to_string(),
            extra_slug: String::new(),
            token: generate_mcp_token(),
            project_dir: None,
            active: true,
            auto_start: false,
            read_only: false,
            enable_shell: false,
            skip_jail: false,
            auto_approve: false,
            hidden_paths: HashSet::new(),
            req_count: 0,
        }
    }
}

impl McpProfile {
    pub fn endpoint_path(&self) -> String {
        let extra = sanitize_extra_slug(&self.extra_slug);
        if extra.is_empty() {
            format!("/mcp/{}", self.id)
        } else {
            format!("/mcp/{extra}/{}", self.id)
        }
    }

    pub fn panel_path(&self) -> String {
        format!("/mcp-panel/{}", self.id)
    }

    pub fn security_preset_label(&self) -> &'static str {
        if self.read_only && !self.enable_shell && !self.skip_jail {
            "Safe Read-Only"
        } else if !self.read_only && self.enable_shell && self.skip_jail {
            "Full PC Mode"
        } else if !self.read_only && self.enable_shell && !self.skip_jail {
            "Jailed + Shell"
        } else if !self.read_only && !self.enable_shell && !self.skip_jail {
            "Jailed Coding"
        } else {
            "Personalizado"
        }
    }

    pub fn apply_preset_safe_readonly(&mut self) {
        self.read_only = true;
        self.enable_shell = false;
        self.skip_jail = false;
    }

    pub fn apply_preset_jailed_coding(&mut self) {
        self.read_only = false;
        self.enable_shell = true;
        self.skip_jail = false;
    }

    pub fn apply_preset_full_pc(&mut self) {
        self.read_only = false;
        self.enable_shell = true;
        self.skip_jail = true;
    }

    pub fn is_path_hidden(&self, rel_posix: &str) -> bool {
        let norm = rel_posix.trim().trim_matches('/').replace('\\', "/");
        if norm.is_empty() {
            return false;
        }
        if self.hidden_paths.contains(&norm) {
            return true;
        }
        let mut cur = norm.as_str();
        while let Some((parent, _)) = cur.rsplit_once('/') {
            if self.hidden_paths.contains(parent) {
                return true;
            }
            cur = parent;
        }
        false
    }
}

pub type McpRegistry = Arc<RwLock<Vec<McpProfile>>>;

pub fn generate_uuid_v4() -> String {
    let mut b = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

pub fn generate_mcp_token() -> String {
    let mut b = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut b);
    let mut s = String::with_capacity(48);
    for byte in b {
        use std::fmt::Write;
        let _ = write!(&mut s, "{byte:02x}");
    }
    s
}

pub fn sanitize_extra_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

pub fn load_mcp_profiles_on_startup() -> Vec<McpProfile> {
    let path = AppConfig::mcp_profiles_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut list: Vec<McpProfile> = serde_json::from_str(&raw).unwrap_or_default();
    for p in &mut list {
        p.token = unprotect_secret(&p.token);
        if p.token.is_empty() {
            p.token = generate_mcp_token();
        }
        p.active = p.auto_start;
        p.req_count = 0;
    }
    list
}

pub fn save_mcp_profiles(profiles: &[McpProfile]) {
    let path = AppConfig::mcp_profiles_path();
    let mut to_save: Vec<McpProfile> = profiles.to_vec();
    for p in &mut to_save {
        p.token = protect_secret(&p.token);
    }
    if let Ok(raw) = serde_json::to_string_pretty(&to_save) {
        let _ = fs::write(path, raw);
    }
}

// ---------------------------------------------------------------------------
// Runtime state: OAuth 2.1 + PKCE, Command Approvals, Recent Tool History
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub(super) struct OAuthClient {
    redirect_uris: Vec<String>,
}

#[derive(Clone, Debug)]
pub(super) struct OAuthAuthCode {
    profile_id: String,
    client_id: String,
    redirect_uri: String,
    code_challenge: String,
    expires_at: Instant,
}

#[derive(Clone, Debug)]
pub(super) struct OAuthAccessToken {
    profile_id: String,
    expires_at: Instant,
}

#[derive(Clone, Debug)]
pub struct PendingApproval {
    pub id: String,
    pub profile_id: String,
    pub command: String,
    pub command_hash: String,
    pub reason: String,
    pub created_at: String,
    pub expires_at: Instant,
    pub approved_token: Option<String>,
}

#[derive(Clone, Debug)]
pub(super) struct ApprovedTokenRecord {
    profile_id: String,
    command_hash: String,
    approval_id: String,
    expires_at: Instant,
}

#[derive(Clone, Debug)]
pub struct ToolCallLog {
    pub time: String,
    pub profile_id: String,
    pub tool: String,
    pub ok: bool,
    pub ms: u128,
}

pub struct McpRuntimeState {
    started_at: Instant,
    public_url: RwLock<Option<String>>,
    clients: RwLock<HashMap<String, OAuthClient>>,
    codes: RwLock<HashMap<String, OAuthAuthCode>>,
    tokens: RwLock<HashMap<String, OAuthAccessToken>>,
    approvals: RwLock<HashMap<String, PendingApproval>>,
    approval_tokens: RwLock<HashMap<String, ApprovedTokenRecord>>,
    history: RwLock<Vec<ToolCallLog>>,
}

impl Default for McpRuntimeState {
    fn default() -> Self {
        Self::new()
    }
}

impl McpRuntimeState {
    pub fn new() -> Self {
        Self {
            started_at: Instant::now(),
            public_url: RwLock::new(None),
            clients: RwLock::new(HashMap::new()),
            codes: RwLock::new(HashMap::new()),
            tokens: RwLock::new(HashMap::new()),
            approvals: RwLock::new(HashMap::new()),
            approval_tokens: RwLock::new(HashMap::new()),
            history: RwLock::new(Vec::new()),
        }
    }

    pub fn set_public_url(&self, url: Option<String>) {
        if let Ok(mut g) = self.public_url.write() {
            *g = url;
        }
    }

    pub fn public_url(&self) -> Option<String> {
        self.public_url.read().ok().and_then(|g| g.clone())
    }

    pub fn uptime_label(&self) -> String {
        let secs = self.started_at.elapsed().as_secs();
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        if h > 0 {
            format!("{h}h {m}m")
        } else if m > 0 {
            format!("{m}m {s}s")
        } else {
            format!("{s}s")
        }
    }

    pub fn record_call(&self, profile_id: &str, tool: &str, ok: bool, ms: u128) {
        if let Ok(mut h) = self.history.write() {
            h.push(ToolCallLog {
                time: Local::now().format("%H:%M:%S").to_string(),
                profile_id: profile_id.to_string(),
                tool: tool.to_string(),
                ok,
                ms,
            });
            if h.len() > 200 {
                let excess = h.len() - 200;
                h.drain(0..excess);
            }
        }
    }

    pub fn recent_calls_for(&self, profile_id: &str) -> Vec<ToolCallLog> {
        self.history
            .read()
            .map(|h| {
                h.iter()
                    .rev()
                    .filter(|c| c.profile_id == profile_id)
                    .take(25)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn request_approval(&self, profile_id: &str, command: &str, reason: &str) -> PendingApproval {
        self.prune_approvals();
        let id = format!("apr_{}", &generate_mcp_token()[..12]);
        let rec = PendingApproval {
            id: id.clone(),
            profile_id: profile_id.to_string(),
            command: command.to_string(),
            command_hash: sha256_hex(command),
            reason: reason.to_string(),
            created_at: Local::now().format("%H:%M:%S").to_string(),
            expires_at: Instant::now() + Duration::from_secs(300),
            approved_token: None,
        };
        if let Ok(mut map) = self.approvals.write() {
            map.insert(id, rec.clone());
        }
        rec
    }

    pub fn approve_request(&self, profile_id: &str, id: &str) -> Option<String> {
        self.prune_approvals();
        let mut map = self.approvals.write().ok()?;
        let rec = map.get_mut(id)?;
        if rec.profile_id != profile_id {
            return None;
        }
        let tok = format!("fxapr_{}", &generate_mcp_token()[..24]);
        rec.approved_token = Some(tok.clone());
        let tok_hash = sha256_hex(&tok);
        if let Ok(mut tmap) = self.approval_tokens.write() {
            tmap.insert(
                tok_hash,
                ApprovedTokenRecord {
                    profile_id: profile_id.to_string(),
                    command_hash: rec.command_hash.clone(),
                    approval_id: id.to_string(),
                    expires_at: Instant::now() + Duration::from_secs(300),
                },
            );
        }
        Some(tok)
    }

    pub fn deny_request(&self, profile_id: &str, id: &str) {
        if let Ok(mut map) = self.approvals.write() {
            if map.get(id).is_some_and(|r| r.profile_id == profile_id) {
                map.remove(id);
            }
        }
    }

    pub fn consume_approval(&self, profile_id: &str, command: &str, token: Option<&str>) -> bool {
        self.prune_approvals();
        let Some(tok) = token.filter(|s| !s.is_empty()) else {
            return false;
        };
        let tok_hash = sha256_hex(tok);
        let cmd_hash = sha256_hex(command);
        let mut tmap = match self.approval_tokens.write() {
            Ok(g) => g,
            Err(_) => return false,
        };
        let valid = tmap
            .get(&tok_hash)
            .is_some_and(|r| r.profile_id == profile_id && r.command_hash == cmd_hash);
        if !valid {
            return false;
        }
        if let Some(rec) = tmap.remove(&tok_hash) {
            if let Ok(mut amap) = self.approvals.write() {
                amap.remove(&rec.approval_id);
            }
        }
        true
    }

    pub fn list_pending_for(&self, profile_id: &str) -> Vec<PendingApproval> {
        self.prune_approvals();
        self.approvals
            .read()
            .map(|m| {
                m.values()
                    .filter(|r| r.profile_id == profile_id)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    fn prune_approvals(&self) {
        let now = Instant::now();
        if let Ok(mut m) = self.approvals.write() {
            m.retain(|_, v| v.expires_at > now);
        }
        if let Ok(mut t) = self.approval_tokens.write() {
            t.retain(|_, v| v.expires_at > now);
        }
    }

    fn verify_oauth_token(&self, profile_id: &str, bearer: &str) -> bool {
        let now = Instant::now();
        let hash = sha256_hex(bearer);
        if let Ok(mut map) = self.tokens.write() {
            map.retain(|_, v| v.expires_at > now);
            return map.get(&hash).is_some_and(|t| t.profile_id == profile_id);
        }
        false
    }
}

pub(super) fn sha256_hex(s: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(s.as_bytes());
    let out = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in out {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub(super) fn pkce_s256(verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(hasher.finalize())
}

pub(super) fn ct_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.is_empty() || ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub(super) fn html_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

pub(super) fn request_origin(headers: &HeaderMap) -> String {
    let host = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("127.0.0.1:8000")
        .split(',')
        .next()
        .unwrap_or("127.0.0.1:8000")
        .trim();
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').next().unwrap_or("http").trim().to_string())
        .unwrap_or_else(|| {
            if host.starts_with("127.0.0.1") || host.starts_with("localhost") {
                "http".to_string()
            } else {
                "https".to_string()
            }
        });
    format!("{proto}://{host}")
}

/// Devuelve el origen público exacto (incluyendo puertos no estándar como `:8443` en Tailscale Funnel
/// o el dominio `*.workers.dev` enviado vía `X-Public-Origin` por un Cloudflare Worker).
pub(super) fn effective_origin(st: &McpAppState, headers: &HeaderMap) -> String {
    if let Some(explicit) = headers
        .get("x-public-origin")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
    {
        return explicit.to_string();
    }
    if !is_loopback_request(headers) {
        if let Some(pub_u) = st.runtime.public_url() {
            let trimmed = pub_u.trim().trim_end_matches('/');
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    request_origin(headers)
}

pub(super) fn is_loopback_request(headers: &HeaderMap) -> bool {
    if headers.contains_key("x-forwarded-for")
        || headers.contains_key("cf-connecting-ip")
        || headers.contains_key("x-real-ip")
    {
        return false;
    }
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    host.starts_with("127.0.0.1") || host.starts_with("localhost") || host.starts_with("[::1]")
}

// ---------------------------------------------------------------------------
// Axum Router
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub(super) struct McpAppState {
    pub(super) registry: McpRegistry,
    pub(super) runtime: Arc<McpRuntimeState>,
    pub(super) log_tx: mpsc::UnboundedSender<ServerLogEvent>,
}

pub fn mcp_router(
    registry: McpRegistry,
    runtime: Arc<McpRuntimeState>,
    log_tx: mpsc::UnboundedSender<ServerLogEvent>,
) -> Router {
    let st = McpAppState {
        registry,
        runtime,
        log_tx,
    };
    Router::new()
        // OAuth 2.1 + PKCE discovery & endpoints
        .route(
            "/.well-known/oauth-protected-resource",
            get(well_known_protected_root).options(cors_preflight),
        )
        .route(
            "/.well-known/oauth-protected-resource/{*rest}",
            get(well_known_protected_path).options(cors_preflight),
        )
        .route(
            "/.well-known/oauth-authorization-server",
            get(well_known_auth_server).options(cors_preflight),
        )
        .route(
            "/.well-known/oauth-authorization-server/{*rest}",
            get(well_known_auth_server_path).options(cors_preflight),
        )
        .route(
            "/.well-known/openid-configuration",
            get(well_known_auth_server).options(cors_preflight),
        )
        .route(
            "/.well-known/openid-configuration/{*rest}",
            get(well_known_auth_server_path).options(cors_preflight),
        )
        .route("/oauth/register", post(oauth_register).options(cors_preflight))
        .route("/oauth/authorize", get(oauth_authorize_get).post(oauth_authorize_post))
        .route("/oauth/token", post(oauth_token).options(cors_preflight))
        // MCP Streamable HTTP endpoints (clean URL without token)
        .route(
            "/mcp/{uuid}",
            get(mcp_get_simple)
                .post(mcp_post_simple)
                .delete(mcp_delete_simple)
                .options(cors_preflight),
        )
        .route(
            "/mcp/{extra}/{uuid}",
            get(mcp_get_extra)
                .post(mcp_post_extra)
                .delete(mcp_delete_extra)
                .options(cors_preflight),
        )
        // Loopback-only web panel per profile
        .route("/mcp-panel/{uuid}", get(mcp_panel_get))
        .route("/mcp-panel/{uuid}/state-sig", get(mcp_panel_state_sig))
        .route("/mcp-panel/{uuid}/approve", post(mcp_panel_approve))
        .route("/mcp-panel/{uuid}/deny", post(mcp_panel_deny))
        .route("/mcp-panel/{uuid}/preset", post(mcp_panel_preset))
        .route("/mcp-panel/{uuid}/toggle", post(mcp_panel_toggle))
        .route("/mcp-panel/{uuid}/folder", post(mcp_panel_folder))
        .route("/mcp-panel/{uuid}/toggle-hidden", post(mcp_panel_toggle_hidden))
        .with_state(st)
}

pub(super) fn with_cors(mut resp: Response) -> Response {
    let h = resp.headers_mut();
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    h.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, DELETE, OPTIONS"),
    );
    h.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Authorization, Content-Type, Accept, Mcp-Session-Id, x-mcp-token"),
    );
    h.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("WWW-Authenticate, Mcp-Session-Id"),
    );
    resp
}

async fn cors_preflight() -> Response {
    with_cors(StatusCode::NO_CONTENT.into_response())
}

