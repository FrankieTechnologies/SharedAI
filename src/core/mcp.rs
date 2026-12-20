use crate::config::{protect_secret, unprotect_secret, AppConfig, APP_NAME};
use crate::core::mcp_tools::{execute_tool, list_tools_json};
use crate::core::server::ServerLogEvent;
use axum::extract::{Form, Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::Local;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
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
struct OAuthClient {
    redirect_uris: Vec<String>,
}

#[derive(Clone, Debug)]
struct OAuthAuthCode {
    profile_id: String,
    client_id: String,
    redirect_uri: String,
    code_challenge: String,
    expires_at: Instant,
}

#[derive(Clone, Debug)]
struct OAuthAccessToken {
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
struct ApprovedTokenRecord {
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

fn sha256_hex(s: &str) -> String {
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

fn pkce_s256(verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(hasher.finalize())
}

fn ct_eq(a: &str, b: &str) -> bool {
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

fn html_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

fn request_origin(headers: &HeaderMap) -> String {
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

fn is_loopback_request(headers: &HeaderMap) -> bool {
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
struct McpAppState {
    registry: McpRegistry,
    runtime: Arc<McpRuntimeState>,
    log_tx: mpsc::UnboundedSender<ServerLogEvent>,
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

fn with_cors(mut resp: Response) -> Response {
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

// ---------------------------------------------------------------------------
// OAuth 2.1 + PKCE handlers
// ---------------------------------------------------------------------------

async fn well_known_protected_root(headers: HeaderMap) -> Response {
    let origin = request_origin(&headers);
    with_cors(
        Json(json!({
            "resource": origin,
            "authorization_servers": [origin],
            "bearer_methods_supported": ["header"],
            "scopes_supported": ["mcp"]
        }))
        .into_response(),
    )
}

async fn well_known_protected_path(
    AxumPath(rest): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let origin = request_origin(&headers);
    let clean_rest = rest.trim_matches('/');
    let resource_url = if clean_rest.is_empty() {
        origin.clone()
    } else {
        format!("{origin}/{clean_rest}")
    };
    with_cors(
        Json(json!({
            "resource": resource_url,
            "authorization_servers": [resource_url],
            "bearer_methods_supported": ["header"],
            "scopes_supported": ["mcp"]
        }))
        .into_response(),
    )
}

fn build_auth_server_metadata(origin: &str, issuer: &str) -> Response {
    with_cors(
        Json(json!({
            "issuer": issuer,
            "authorization_endpoint": format!("{origin}/oauth/authorize"),
            "token_endpoint": format!("{origin}/oauth/token"),
            "registration_endpoint": format!("{origin}/oauth/register"),
            "response_types_supported": ["code"],
            "grant_types_supported": ["authorization_code"],
            "code_challenge_methods_supported": ["S256"],
            "token_endpoint_auth_methods_supported": ["none", "client_secret_post"]
        }))
        .into_response(),
    )
}

async fn well_known_auth_server(headers: HeaderMap) -> Response {
    let origin = request_origin(&headers);
    build_auth_server_metadata(&origin, &origin)
}

async fn well_known_auth_server_path(
    AxumPath(rest): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let origin = request_origin(&headers);
    let clean_rest = rest.trim_matches('/');
    let issuer = if clean_rest.is_empty() {
        origin.clone()
    } else {
        format!("{origin}/{clean_rest}")
    };
    build_auth_server_metadata(&origin, &issuer)
}

#[derive(Deserialize)]
struct RegisterReq {
    #[serde(default)]
    redirect_uris: Vec<String>,
    #[serde(default)]
    client_name: String,
}

async fn oauth_register(
    State(st): State<McpAppState>,
    Json(body): Json<RegisterReq>,
) -> Response {
    let client_id = format!("mcp_cli_{}", &generate_mcp_token()[..16]);
    if let Ok(mut clients) = st.runtime.clients.write() {
        clients.insert(
            client_id.clone(),
            OAuthClient {
                redirect_uris: body.redirect_uris.clone(),
            },
        );
    }
    (
        StatusCode::CREATED,
        Json(json!({
            "client_id": client_id,
            "client_name": if body.client_name.is_empty() { "MCP Client" } else { &body.client_name },
            "redirect_uris": body.redirect_uris,
            "grant_types": ["authorization_code"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none"
        })),
    )
        .into_response()
}

#[derive(Deserialize, Default)]
struct AuthorizeQuery {
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    redirect_uri: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    code_challenge: String,
    #[serde(default)]
    code_challenge_method: String,
    #[serde(default)]
    resource: String,
}

fn extract_uuid_from_resource(resource: &str) -> Option<String> {
    let idx = resource.find("/mcp/")?;
    let after = resource[idx + 5..].trim_matches('/');
    let segs: Vec<&str> = after.split('/').filter(|s| !s.is_empty()).collect();
    segs.last().map(|s| (*s).to_string())
}

fn render_oauth_authorize_page(q: &AuthorizeQuery, profile_hint: Option<&McpProfile>, error: Option<&str>) -> Html<String> {
    let err_html = error
        .map(|e| format!("<div class='err'>{}</div>", html_esc(e)))
        .unwrap_or_default();
    let title_hint = profile_hint
        .map(|p| format!("Perfil detectado: <strong>{}</strong>", html_esc(&p.name)))
        .unwrap_or_else(|| "Ingresa el <strong>Token MCP</strong> del perfil que deseas autorizar.".to_string());
    let profile_id_val = profile_hint.map(|p| p.id.as_str()).unwrap_or("");
    Html(format!(
        "<!doctype html><html><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'>\
         <title>Autorizar MCP — {APP_NAME}</title>\
         <style>\
         body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#121212;color:#f3f0ef;font-family:system-ui,-apple-system,sans-serif;padding:16px;}}\
         .card{{width:100%;max-width:420px;background:#1e1e1e;border:1px solid #313030;border-radius:12px;padding:24px;}}\
         h2{{margin:0 0 8px 0;font-size:18px;}}\
         .meta{{color:#adabaa;font-size:13px;line-height:1.45;margin-bottom:14px;}}\
         input{{width:100%;box-sizing:border-box;padding:11px 12px;border-radius:8px;border:1px solid #313030;background:#121212;color:#f3f0ef;font-size:14px;margin-bottom:14px;}}\
         .btn{{width:100%;background:#3b82f6;color:#fff;padding:11px 14px;border-radius:8px;border:none;font-weight:600;font-size:14px;cursor:pointer;}}\
         .btn:hover{{background:#2563eb;}}\
         .err{{background:rgba(239,68,68,.15);border:1px solid rgba(239,68,68,.4);color:#fca5a5;padding:10px 12px;border-radius:8px;font-size:13px;margin-bottom:12px;}}\
         </style></head><body>\
         <div class='card'>\
         <h2>Autorizar cliente MCP (OAuth 2.1)</h2>\
         <div class='meta'>{title_hint}<br>El token nunca se incrusta en la URL; se intercambia vía PKCE.</div>\
         {err_html}\
         <form method='POST' action='/oauth/authorize'>\
           <input type='hidden' name='client_id' value='{}'/>\
           <input type='hidden' name='redirect_uri' value='{}'/>\
           <input type='hidden' name='state' value='{}'/>\
           <input type='hidden' name='code_challenge' value='{}'/>\
           <input type='hidden' name='code_challenge_method' value='{}'/>\
           <input type='hidden' name='resource' value='{}'/>\
           <input type='hidden' name='profile_id' value='{}'/>\
           <input type='password' name='mcp_token' placeholder='Pega aquí el Token MCP' autofocus required />\
           <button type='submit' class='btn'>Autorizar conexión</button>\
         </form></div></body></html>",
        html_esc(&q.client_id),
        html_esc(&q.redirect_uri),
        html_esc(&q.state),
        html_esc(&q.code_challenge),
        html_esc(&q.code_challenge_method),
        html_esc(&q.resource),
        html_esc(profile_id_val),
    ))
}

async fn oauth_authorize_get(
    State(st): State<McpAppState>,
    Query(q): Query<AuthorizeQuery>,
) -> Response {
    if q.redirect_uri.is_empty() || q.code_challenge.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            "Faltan parámetros OAuth 2.1 + PKCE requeridos (redirect_uri, code_challenge).",
        )
            .into_response();
    }
    let hint = extract_uuid_from_resource(&q.resource).and_then(|uid| {
        st.registry
            .read()
            .ok()?
            .iter()
            .find(|p| p.active && p.id == uid)
            .cloned()
    });
    render_oauth_authorize_page(&q, hint.as_ref(), None).into_response()
}

#[derive(Deserialize)]
struct AuthorizePostForm {
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    redirect_uri: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    code_challenge: String,
    #[serde(default)]
    code_challenge_method: String,
    #[serde(default)]
    resource: String,
    #[serde(default)]
    profile_id: String,
    #[serde(default)]
    mcp_token: String,
}

async fn oauth_authorize_post(
    State(st): State<McpAppState>,
    Form(form): Form<AuthorizePostForm>,
) -> Response {
    let q = AuthorizeQuery {
        client_id: form.client_id.clone(),
        redirect_uri: form.redirect_uri.clone(),
        state: form.state.clone(),
        code_challenge: form.code_challenge.clone(),
        code_challenge_method: form.code_challenge_method.clone(),
        resource: form.resource.clone(),
    };
    let tok = form.mcp_token.trim();
    let matched = {
        let guard = st.registry.read().unwrap_or_else(|e| e.into_inner());
        if !form.profile_id.is_empty() {
            guard
                .iter()
                .find(|p| p.active && p.id == form.profile_id && ct_eq(&p.token, tok))
                .cloned()
        } else {
            guard
                .iter()
                .find(|p| p.active && ct_eq(&p.token, tok))
                .cloned()
        }
    };

    let Some(profile) = matched else {
        return render_oauth_authorize_page(
            &q,
            None,
            Some("Token MCP inválido o el perfil está inactivo."),
        )
        .into_response();
    };

    if let Ok(clients) = st.runtime.clients.read() {
        if let Some(c) = clients.get(&form.client_id) {
            if !c.redirect_uris.is_empty() && !c.redirect_uris.contains(&form.redirect_uri) {
                return (StatusCode::BAD_REQUEST, "redirect_uri no registrada.").into_response();
            }
        }
    }

    let code = format!("mcpa_{}", generate_mcp_token());
    if let Ok(mut codes) = st.runtime.codes.write() {
        codes.insert(
            code.clone(),
            OAuthAuthCode {
                profile_id: profile.id.clone(),
                client_id: form.client_id.clone(),
                redirect_uri: form.redirect_uri.clone(),
                code_challenge: form.code_challenge.clone(),
                expires_at: Instant::now() + Duration::from_secs(120),
            },
        );
    }

    let _ = st.log_tx.send(ServerLogEvent::Info(format!(
        "[MCP:{}] OAuth 2.1 autorizado (PKCE)",
        profile.name
    )));

    let sep = if form.redirect_uri.contains('?') { '&' } else { '?' };
    let mut redir = format!("{}{sep}code={}", form.redirect_uri, urlencoding::encode(&code));
    if !form.state.is_empty() {
        redir.push_str(&format!("&state={}", urlencoding::encode(&form.state)));
    }
    Redirect::to(&redir).into_response()
}

#[derive(Deserialize)]
struct TokenForm {
    #[serde(default)]
    grant_type: String,
    #[serde(default)]
    code: String,
    #[serde(default)]
    redirect_uri: String,
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    code_verifier: String,
}

async fn oauth_token(
    State(st): State<McpAppState>,
    Form(form): Form<TokenForm>,
) -> Response {
    if form.grant_type != "authorization_code" || form.code.is_empty() || form.code_verifier.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_request" })),
        )
            .into_response();
    }

    let auth_code = {
        let mut codes = st.runtime.codes.write().unwrap_or_else(|e| e.into_inner());
        codes.remove(&form.code)
    };
    let Some(ac) = auth_code else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_grant", "error_description": "Código inválido o expirado" })),
        )
            .into_response();
    };
    if ac.expires_at <= Instant::now()
        || (!ac.redirect_uri.is_empty() && ac.redirect_uri != form.redirect_uri)
        || (!ac.client_id.is_empty() && !form.client_id.is_empty() && ac.client_id != form.client_id)
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_grant" })),
        )
            .into_response();
    }

    let expected_challenge = pkce_s256(&form.code_verifier);
    if !ct_eq(&expected_challenge, &ac.code_challenge) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_grant", "error_description": "PKCE verification failed" })),
        )
            .into_response();
    }

    let access_token = format!("mcpt_{}", generate_mcp_token());
    let token_hash = sha256_hex(&access_token);
    if let Ok(mut tokens) = st.runtime.tokens.write() {
        tokens.insert(
            token_hash,
            OAuthAccessToken {
                profile_id: ac.profile_id,
                expires_at: Instant::now() + Duration::from_secs(86_400),
            },
        );
    }

    Json(json!({
        "access_token": access_token,
        "token_type": "Bearer",
        "expires_in": 86400,
        "scope": "mcp"
    }))
    .into_response()
}

// ---------------------------------------------------------------------------
// MCP Streamable HTTP endpoints
// ---------------------------------------------------------------------------

fn find_active_profile(
    st: &McpAppState,
    extra: Option<&str>,
    uuid: &str,
) -> Option<McpProfile> {
    let guard = st.registry.read().unwrap_or_else(|e| e.into_inner());
    guard
        .iter()
        .find(|p| {
            if !p.active || p.id != uuid {
                return false;
            }
            let slug = sanitize_extra_slug(&p.extra_slug);
            match extra {
                Some(ex) => !slug.is_empty() && slug == ex,
                None => slug.is_empty(),
            }
        })
        .cloned()
}

fn extract_bearer(headers: &HeaderMap) -> Option<String> {
    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(tok) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("bearer ")) {
            let t = tok.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    if let Some(tok) = headers.get("x-mcp-token").and_then(|v| v.to_str().ok()) {
        let t = tok.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    None
}

fn unauthorized_mcp_response(headers: &HeaderMap, endpoint_path: &str) -> Response {
    let origin = request_origin(headers);
    let meta_url = format!("{origin}/.well-known/oauth-protected-resource{endpoint_path}");
    let mut resp = (
        StatusCode::UNAUTHORIZED,
        Json(json!({
            "error": "unauthorized",
            "message": "Token MCP requerido vía Authorization: Bearer <token> u OAuth 2.1 + PKCE."
        })),
    )
        .into_response();
    if let Ok(v) = HeaderValue::from_str(&format!("Bearer resource_metadata=\"{meta_url}\"")) {
        resp.headers_mut().insert(header::WWW_AUTHENTICATE, v);
    }
    with_cors(resp)
}

fn authorize_mcp(
    st: &McpAppState,
    headers: &HeaderMap,
    extra: Option<&str>,
    uuid: &str,
) -> Result<McpProfile, Response> {
    let Some(profile) = find_active_profile(st, extra, uuid) else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Perfil MCP no encontrado o inactivo." })),
        )
            .into_response());
    };
    let Some(bearer) = extract_bearer(headers) else {
        return Err(unauthorized_mcp_response(headers, &profile.endpoint_path()));
    };
    let valid = ct_eq(&bearer, &profile.token) || st.runtime.verify_oauth_token(&profile.id, &bearer);
    if !valid {
        return Err(unauthorized_mcp_response(headers, &profile.endpoint_path()));
    }
    Ok(profile)
}

async fn mcp_get_simple(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    handle_mcp_get(&st, &headers, None, &uuid)
}

async fn mcp_get_extra(
    State(st): State<McpAppState>,
    AxumPath((extra, uuid)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    handle_mcp_get(&st, &headers, Some(&extra), &uuid)
}

fn find_profile_any(
    st: &McpAppState,
    extra: Option<&str>,
    uuid: &str,
) -> Option<McpProfile> {
    let guard = st.registry.read().unwrap_or_else(|e| e.into_inner());
    guard
        .iter()
        .find(|p| {
            if p.id != uuid {
                return false;
            }
            let slug = sanitize_extra_slug(&p.extra_slug);
            match extra {
                Some(ex) => !slug.is_empty() && slug == ex,
                None => slug.is_empty(),
            }
        })
        .cloned()
}

fn is_browser_html_request(headers: &HeaderMap) -> bool {
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    accept.contains("text/html") && extract_bearer(headers).is_none()
}

fn handle_mcp_get(
    st: &McpAppState,
    headers: &HeaderMap,
    extra: Option<&str>,
    uuid: &str,
) -> Response {
    if is_browser_html_request(headers) {
        if let Some(p) = find_profile_any(st, extra, uuid) {
            return render_mcp_dashboard(st, headers, &p, is_loopback_request(headers));
        }
        return (StatusCode::NOT_FOUND, "Perfil MCP no encontrado.").into_response();
    }

    let profile = match authorize_mcp(st, headers, extra, uuid) {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    with_cors(
        Json(json!({
            "ok": true,
            "server": APP_NAME,
            "version": env!("CARGO_PKG_VERSION"),
            "profile": profile.name,
            "security": profile.security_preset_label()
        }))
        .into_response(),
    )
}

async fn mcp_delete_simple(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    match authorize_mcp(&st, &headers, None, &uuid) {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(resp) => resp,
    }
}

async fn mcp_delete_extra(
    State(st): State<McpAppState>,
    AxumPath((extra, uuid)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    match authorize_mcp(&st, &headers, Some(&extra), &uuid) {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(resp) => resp,
    }
}

async fn mcp_post_simple(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
    body: String,
) -> Response {
    handle_mcp_post(&st, &headers, None, &uuid, &body).await
}

async fn mcp_post_extra(
    State(st): State<McpAppState>,
    AxumPath((extra, uuid)): AxumPath<(String, String)>,
    headers: HeaderMap,
    body: String,
) -> Response {
    handle_mcp_post(&st, &headers, Some(&extra), &uuid, &body).await
}

async fn handle_mcp_post(
    st: &McpAppState,
    headers: &HeaderMap,
    extra: Option<&str>,
    uuid: &str,
    body: &str,
) -> Response {
    let profile = match authorize_mcp(st, headers, extra, uuid) {
        Ok(p) => p,
        Err(resp) => return resp,
    };

    if let Ok(mut guard) = st.registry.write() {
        if let Some(p) = guard.iter_mut().find(|x| x.id == profile.id) {
            p.req_count = p.req_count.saturating_add(1);
        }
    }

    let req: Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("JSON inválido: {e}") }
                })),
            )
                .into_response();
        }
    };

    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    if method == "notifications/initialized" || method.starts_with("notifications/") {
        return StatusCode::ACCEPTED.into_response();
    }

    let Some(rpc_id) = id else {
        return StatusCode::ACCEPTED.into_response();
    };

    match method {
        "initialize" => {
            let client_ver = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2025-03-26");
            Json(json!({
                "jsonrpc": "2.0",
                "id": rpc_id,
                "result": {
                    "protocolVersion": client_ver,
                    "capabilities": {
                        "tools": { "listChanged": false }
                    },
                    "serverInfo": {
                        "name": format!("{} - {}", APP_NAME, profile.name),
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }))
            .into_response()
        }
        "ping" => Json(json!({
            "jsonrpc": "2.0",
            "id": rpc_id,
            "result": {}
        }))
        .into_response(),
        "tools/list" => Json(json!({
            "jsonrpc": "2.0",
            "id": rpc_id,
            "result": list_tools_json(profile.auto_approve)
        }))
        .into_response(),
        "tools/call" => {
            let tool_name = params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let tool_args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            let _ = st.log_tx.send(ServerLogEvent::Request(format!(
                "[MCP:{}] tools/call {}",
                profile.name, tool_name
            )));

            let prof_clone = profile.clone();
            let rt_clone = st.runtime.clone();
            let tname_clone = tool_name.clone();
            let started = Instant::now();
            let exec_res = tokio::task::spawn_blocking(move || {
                execute_tool(&prof_clone, &rt_clone, &tname_clone, &tool_args)
            })
            .await;

            let elapsed = started.elapsed().as_millis();
            match exec_res {
                Ok(Ok(text)) => {
                    st.runtime.record_call(&profile.id, &tool_name, true, elapsed);
                    Json(json!({
                        "jsonrpc": "2.0",
                        "id": rpc_id,
                        "result": {
                            "content": [{ "type": "text", "text": text }],
                            "isError": false
                        }
                    }))
                    .into_response()
                }
                Ok(Err(err_msg)) => {
                    st.runtime.record_call(&profile.id, &tool_name, false, elapsed);
                    Json(json!({
                        "jsonrpc": "2.0",
                        "id": rpc_id,
                        "result": {
                            "content": [{ "type": "text", "text": err_msg }],
                            "isError": true
                        }
                    }))
                    .into_response()
                }
                Err(join_err) => {
                    st.runtime.record_call(&profile.id, &tool_name, false, elapsed);
                    Json(json!({
                        "jsonrpc": "2.0",
                        "id": rpc_id,
                        "error": { "code": -32603, "message": format!("Error interno: {join_err}") }
                    }))
                    .into_response()
                }
            }
        }
        other => Json(json!({
            "jsonrpc": "2.0",
            "id": rpc_id,
            "error": { "code": -32601, "message": format!("Método no soportado: {other}") }
        }))
        .into_response(),
    }
}

// ---------------------------------------------------------------------------
// Loopback Web Panel (/mcp-panel/{uuid})
// ---------------------------------------------------------------------------

async fn mcp_panel_get(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    if !is_loopback_request(&headers) {
        return (
            StatusCode::FORBIDDEN,
            "El panel web local MCP solo es accesible desde localhost (127.0.0.1).",
        )
            .into_response();
    }
    let profile = {
        let guard = st.registry.read().unwrap_or_else(|e| e.into_inner());
        guard.iter().find(|p| p.id == uuid).cloned()
    };
    let Some(p) = profile else {
        return (StatusCode::NOT_FOUND, "Perfil MCP no encontrado.").into_response();
    };
    render_mcp_dashboard(&st, &headers, &p, true)
}

fn render_web_tree_preview(p: &McpProfile) -> String {
    let Some(ref root) = p.project_dir else {
        return "<p class='meta'>Asigna una carpeta para previsualizar y ocultar elementos del MCP.</p>".to_string();
    };
    if !root.is_dir() {
        return "<p class='meta'>La carpeta configurada no existe o no es accesible.</p>".to_string();
    }
    let root_name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| root.display().to_string());

    // Iconos exactos de Lucide (idénticos a la app de escritorio)
    const CHEV_SVG: &str = "<svg width='12' height='12' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='m9 18 6-6-6-6'/></svg>";
    const FOLDER_SVG: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z'/></svg>";
    const FOLDER_OPEN_SVG: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2'/></svg>";
    const FILE_SVG: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/></svg>";
    const EYE_SVG: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0'/><circle cx='12' cy='12' r='3'/></svg>";
    const EYE_OFF_SVG: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49'/><path d='M14.084 14.158a3 3 0 0 1-4.242-4.242'/><path d='M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143'/><path d='m2 2 20 20'/></svg>";

    struct TreeWalkCtx<'a> {
        root: &'a Path,
        p: &'a McpProfile,
        count: usize,
        max_rows: usize,
    }

    impl<'a> TreeWalkCtx<'a> {
        fn walk(&mut self, dir: &Path, depth: usize, out: &mut String) {
            if depth > 4 || (depth > 0 && self.count >= self.max_rows) {
                return;
            }
            let Ok(rd) = fs::read_dir(dir) else { return };
            // Mismas exclusiones que la app de escritorio (collect_mcp_tree_rows)
            let mut items: Vec<_> = rd
                .filter_map(|e| e.ok())
                .filter(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    n != ".git" && n != "node_modules" && n != "target"
                })
                .collect();
            items.sort_by(|a, b| {
                let ad = a.file_type().map(|t| t.is_dir()).unwrap_or(false);
                let bd = b.file_type().map(|t| t.is_dir()).unwrap_or(false);
                bd.cmp(&ad).then_with(|| {
                    a.file_name()
                        .to_ascii_lowercase()
                        .cmp(&b.file_name().to_ascii_lowercase())
                })
            });
            let cap = if depth == 0 { items.len() } else { 80 };
            for entry in items.into_iter().take(cap) {
                if depth > 0 && self.count >= self.max_rows {
                    break;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                let path = entry.path();
                let Ok(rel) = path.strip_prefix(self.root) else {
                    continue;
                };
                let rel_posix = rel.to_string_lossy().replace('\\', "/");
                let hidden = self.p.is_path_hidden(&rel_posix);
                self.count += 1;

                let label = if is_dir {
                    format!("{name}/")
                } else {
                    name
                };
                let row_cls = if hidden { "trow hidden" } else { "trow" };
                let btn_cls = if hidden { "eye-btn off" } else { "eye-btn on" };
                let eye = if hidden { EYE_OFF_SVG } else { EYE_SVG };
                let tip = if hidden {
                    "Oculto para el MCP (clic para mostrar)"
                } else {
                    "Visible para el MCP (clic para ocultar)"
                };
                let rel_esc = html_esc(&rel_posix);
                let pid_esc = html_esc(&self.p.id);
                let lbl_esc = html_esc(&label);

                if is_dir {
                    out.push_str(&format!(
                        "<div class='tdir' data-rel='{rel_esc}'>\
                           <div class='{row_cls}'>\
                             <div class='tleft ttoggle' data-rel='{rel_esc}'>\
                               <span class='tchev'>{CHEV_SVG}</span>\
                               <span class='tic dir ic-closed'>{FOLDER_SVG}</span>\
                               <span class='tic dir ic-open'>{FOLDER_OPEN_SVG}</span>\
                               <span class='tname'>{lbl_esc}</span>\
                             </div>\
                             <form method='POST' action='/mcp-panel/{pid_esc}/toggle-hidden' style='margin:0;'>\
                               <input type='hidden' name='path' value='{rel_esc}'/>\
                               <button type='submit' class='{btn_cls}' title='{tip}'>{eye}</button>\
                             </form>\
                           </div>\
                           <div class='tchildren'>"
                    ));
                    self.walk(&path, depth + 1, out);
                    out.push_str("</div></div>");
                } else {
                    out.push_str(&format!(
                        "<div class='{row_cls}'>\
                           <div class='tleft'>\
                             <span class='tchev-sp'></span>\
                             <span class='tic file'>{FILE_SVG}</span>\
                             <span class='tname'>{lbl_esc}</span>\
                           </div>\
                           <form method='POST' action='/mcp-panel/{pid_esc}/toggle-hidden' style='margin:0;'>\
                             <input type='hidden' name='path' value='{rel_esc}'/>\
                             <button type='submit' class='{btn_cls}' title='{tip}'>{eye}</button>\
                           </form>\
                         </div>"
                    ));
                }
            }
        }
    }

    let mut ctx = TreeWalkCtx {
        root,
        p,
        count: 0,
        max_rows: 600,
    };
    let mut rows = String::new();
    ctx.walk(root, 0, &mut rows);
    if rows.is_empty() {
        rows.push_str("<div class='meta' style='padding:8px;'>Carpeta vacía o sin acceso.</div>");
    }
    let hidden_badge = if !p.hidden_paths.is_empty() {
        format!("<span class='tree-hidden-cnt'>{} oculto(s)</span>", p.hidden_paths.len())
    } else {
        String::new()
    };
    format!(
        "<div class='tree-box'>\
           <div class='tree-root'>\
             <span class='tree-root-l'><span class='tic dir'>{FOLDER_OPEN_SVG}</span><strong>{}/</strong></span>\
             {hidden_badge}\
           </div>\
           <div class='tree-list'>{rows}</div>\
         </div>",
        html_esc(&root_name)
    )
}

fn render_mcp_dashboard(
    st: &McpAppState,
    headers: &HeaderMap,
    p: &McpProfile,
    is_local: bool,
) -> Response {
    let origin = request_origin(headers);
    let runtime_pub = st.runtime.public_url();
    let (display_base, is_public_url) = if let Some(ref pub_u) = runtime_pub {
        (pub_u.trim_end_matches('/').to_string(), true)
    } else {
        let is_pub = origin.starts_with("https://");
        (origin, is_pub)
    };
    let full_endpoint = format!("{display_base}{}", p.endpoint_path());
    let uptime_str = st.runtime.uptime_label();
    let tools_val = list_tools_json(p.auto_approve);
    let tools_arr = tools_val
        .get("tools")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let tools_count = tools_arr.len();

    let mut tools_cards = String::new();
    for t in &tools_arr {
        let name = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let desc = t.get("description").and_then(|v| v.as_str()).unwrap_or("");
        let cat = if name == "execute_command" {
            "shell"
        } else if matches!(
            name,
            "write_file" | "edit_file" | "multi_edit_file" | "delete_file" | "move_file"
        ) {
            "write"
        } else {
            "read"
        };
        let blocked = (cat == "write" && p.read_only) || (cat == "shell" && !p.enable_shell);
        let (tag_lbl, tag_cls) = if blocked {
            ("BLOCKED", "b-err")
        } else if cat == "shell" {
            ("SHELL", "b-warn")
        } else if cat == "write" {
            ("WRITE", "b-warn")
        } else {
            ("READ", "b-ok")
        };
        tools_cards.push_str(&format!(
            "<div class='tcard' data-cat='{cat}' data-blocked='{blocked}' data-name='{}'>\
               <div class='thead'><code>{}</code><span class='badge {tag_cls}'>{tag_lbl}</span></div>\
               <div class='tdesc'>{}</div>\
             </div>",
            html_esc(&name.to_ascii_lowercase()),
            html_esc(name),
            html_esc(desc)
        ));
    }

    let is_ro = p.read_only && !p.enable_shell && !p.skip_jail;
    let is_jailed = !p.read_only && p.enable_shell && !p.skip_jail;
    let is_full = !p.read_only && p.enable_shell && p.skip_jail;

    let preset_badge_cls = if is_ro {
        "b-ok"
    } else if is_full {
        "b-err"
    } else if is_jailed {
        "b-warn"
    } else {
        "b-ok"
    };

    let pid_esc = html_esc(&p.id);
    let security_controls_html = if is_local {
        let sw = |field: &str, title: &str, desc: &str, on: bool| -> String {
            let cls = if on { "sw on" } else { "sw" };
            format!(
                "<form method='POST' action='/mcp-panel/{pid_esc}/toggle' class='gitem' style='margin:0;'>\
                   <input type='hidden' name='field' value='{field}'/>\
                   <div><div class='k'>{title}</div><div class='d'>{desc}</div></div>\
                   <button type='submit' class='{cls}' aria-label='{title}'><span class='knob'></span></button>\
                 </form>"
            )
        };
        format!(
            "<div class='presets'>\
               <form method='POST' action='/mcp-panel/{pid_esc}/preset' style='margin:0;'>\
                 <input type='hidden' name='mode' value='safe'/>\
                 <button type='submit' class='pcard{}'><div class='pt'>Safe Read-Only</div><div class='pd'>Solo lectura y búsqueda. Sin escrituras ni shell.</div></button>\
               </form>\
               <form method='POST' action='/mcp-panel/{pid_esc}/preset' style='margin:0;'>\
                 <input type='hidden' name='mode' value='jailed'/>\
                 <button type='submit' class='pcard{}'><div class='pt'>Jailed Coding</div><div class='pd'>Edita y ejecuta comandos solo dentro de la carpeta.</div></button>\
               </form>\
               <form method='POST' action='/mcp-panel/{pid_esc}/preset' style='margin:0;'>\
                 <input type='hidden' name='mode' value='full'/>\
                 <button type='submit' class='pcard{}'><div class='pt'>Full PC Mode</div><div class='pd'>Rutas sin restricción + shell en toda la PC.</div></button>\
               </form>\
             </div>\
             <div class='ggrid'>{}{}{}{}</div>",
            if is_ro { " active-green" } else { "" },
            if is_jailed { " active-amber" } else { "" },
            if is_full { " active-red" } else { "" },
            sw("read_only", "Read-Only Mode", "Bloquea escrituras y borrados", p.read_only),
            sw("enable_shell", "Enable Shell", "Comandos de terminal (máx 55s)", p.enable_shell),
            sw("skip_jail", "Disable Folder Jail", "Acceso fuera de la carpeta", p.skip_jail),
            sw("auto_approve", "Auto-Approve Hints", "Hints de solo lectura", p.auto_approve),
        )
    } else {
        format!(
            "<div class='ggrid'>\
               <div class='gitem'><div><div class='k'>Read-Only</div><div class='d'>Bloquea escrituras</div></div><span class='badge {}'>{}</span></div>\
               <div class='gitem'><div><div class='k'>Shell</div><div class='d'>Comandos (máx 55s)</div></div><span class='badge {}'>{}</span></div>\
               <div class='gitem'><div><div class='k'>Folder Jail</div><div class='d'>Aislado a carpeta</div></div><span class='badge {}'>{}</span></div>\
               <div class='gitem'><div><div class='k'>Auto-Approve</div><div class='d'>Hints solo lectura</div></div><span class='badge {}'>{}</span></div>\
             </div>",
            if p.read_only { "b-ok" } else { "b-warn" },
            if p.read_only { "ON" } else { "OFF" },
            if p.enable_shell { "b-warn" } else { "b-ok" },
            if p.enable_shell { "ON" } else { "OFF" },
            if p.skip_jail { "b-err" } else { "b-ok" },
            if p.skip_jail { "OFF" } else { "ON" },
            if p.auto_approve { "b-warn" } else { "b-ok" },
            if p.auto_approve { "ON" } else { "OFF" },
        )
    };

    let local_section = if is_local {
        let pending = st.runtime.list_pending_for(&p.id);
        let history = st.runtime.recent_calls_for(&p.id);
        let folder_val = p
            .project_dir
            .as_ref()
            .map(|d| d.display().to_string())
            .unwrap_or_default();
        let tree_html = render_web_tree_preview(p);

        let mut pending_html = String::new();
        for ap in &pending {
            let tok_box = match &ap.approved_token {
                Some(tok) => format!(
                    "<div class='tok'>Token de un solo uso: <code>{}</code></div>",
                    html_esc(tok)
                ),
                None => format!(
                    "<div class='acts'>\
                     <form method='POST' action='/mcp-panel/{}/approve' style='display:inline;'><input type='hidden' name='id' value='{}'/><button class='btn ok'>Aprobar (1 uso)</button></form>\
                     <form method='POST' action='/mcp-panel/{}/deny' style='display:inline;'><input type='hidden' name='id' value='{}'/><button class='btn err'>Rechazar</button></form>\
                     </div>",
                    html_esc(&p.id),
                    html_esc(&ap.id),
                    html_esc(&p.id),
                    html_esc(&ap.id),
                ),
            };
            pending_html.push_str(&format!(
                "<div class='apr'><div class='meta'>{} · {}</div><code>{}</code>{tok_box}</div>",
                html_esc(&ap.created_at),
                html_esc(&ap.reason),
                html_esc(&ap.command)
            ));
        }
        if pending_html.is_empty() {
            pending_html.push_str("<p class='meta'>No hay comandos bloqueados esperando aprobación.</p>");
        }

        let mut hist_rows = String::new();
        for h in &history {
            let badge = if h.ok {
                "<span class='badge b-ok'>OK</span>"
            } else {
                "<span class='badge b-err'>ERR</span>"
            };
            hist_rows.push_str(&format!(
                "<tr><td>{}</td><td><code>{}</code></td><td>{badge}</td><td>{} ms</td></tr>",
                html_esc(&h.time),
                html_esc(&h.tool),
                h.ms
            ));
        }
        if hist_rows.is_empty() {
            hist_rows.push_str(
                "<tr><td colspan='4' class='meta'>Aún no se registran llamadas MCP.</td></tr>",
            );
        }

        format!(
            "<div class='card'>\
               <h2>Carpeta activa del proyecto <span class='meta'>Sincronizado en tiempo real</span></h2>\
               <div class='meta'>Ruta en la que trabaja este perfil MCP. También puedes ocultar carpetas o archivos usando el icono de ojo.</div>\
               <form method='POST' action='/mcp-panel/{pid_esc}/folder' class='folder-row'>\
                 <input class='search' name='path' value='{}' placeholder='Ej: F:\\Github\\mi-proyecto'/>\
                 <button type='submit' class='btn'>Cambiar</button>\
               </form>\
               <div id='tree-live'>{tree_html}</div>\
             </div>\
             <div class='grid2'>\
               <div class='card'>\
                 <h2>Actividad reciente</h2>\
                 <div class='tbl-wrap'><table><thead><tr><th>Hora</th><th>Herramienta</th><th>Estado</th><th>Latencia</th></tr></thead><tbody>{hist_rows}</tbody></table></div>\
               </div>\
               <div class='card'>\
                 <h2>Aprobaciones pendientes</h2>\
                 {pending_html}\
               </div>\
             </div>",
            html_esc(&folder_val)
        )
    } else {
        String::new()
    };

    let status_pill = if p.active {
        "<span class='pill p-ok'>● Activo</span>"
    } else {
        "<span class='pill p-err'>● Inactivo</span>"
    };
    let scope_note = if is_local {
        "Panel local (127.0.0.1) · Control y actividad en vivo"
    } else {
        "Vista pública de solo lectura · Autenticación requerida vía OAuth 2.1 + PKCE o Bearer"
    };

    let tunnel_ready = is_public_url || !is_local;
    let ai_connected = p.req_count > 0;
    let check_svg = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2.6' stroke-linecap='round' stroke-linejoin='round'><polyline points='20 6 9 17 4 12'/></svg>";
    let ext_svg = "<svg width='15' height='15' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6'/><polyline points='15 3 21 3 21 9'/><line x1='10' y1='14' x2='21' y2='3'/></svg>";
    let copy_svg = "<svg width='15' height='15' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><rect x='9' y='9' width='13' height='13' rx='2'/><path d='M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1'/></svg>";
    let eye_tile_svg = "<svg width='15' height='15' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2'><path d='M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z'/><circle cx='12' cy='12' r='3'/></svg>";

    let link_tile_lbl = if is_public_url {
        "Link MCP (público · OAuth 2.1 / Bearer)"
    } else {
        "Link MCP (local · OAuth 2.1 / Bearer)"
    };
    let token_tile_html = if is_local {
        format!(
            "<div class='tile-box'>\
               <div class='tile-main'>\
                 <div class='tile-lbl'>Token MCP (separado del link)</div>\
                 <div class='tile-val' id='tok-val' data-token='{}'>••••••••••••••••••••••••••••••••</div>\
               </div>\
               <div class='tile-acts'>\
                 <button type='button' class='ic-btn' id='tok-eye' title='Mostrar u ocultar token'>{eye_tile_svg}</button>\
                 <button type='button' class='ic-btn' id='cp-tok' title='Copiar token'>{copy_svg}</button>\
               </div>\
             </div>",
            html_esc(&p.token)
        )
    } else {
        String::new()
    };
    let online_pill = if p.active {
        "<span class='pill p-online'><span class='dot'></span> Online</span>"
    } else {
        "<span class='pill p-err'>● Offline</span>"
    };
    let s2_cls = if tunnel_ready { "scard ok" } else { "scard" };
    let s2_icon = if tunnel_ready { check_svg } else { "2" };
    let s2_desc = if tunnel_ready {
        "Túnel HTTPS activo — listo para Claude, ChatGPT y Gemini.".to_string()
    } else {
        "Expón el servidor con Tailscale Funnel, Cloudflare o ngrok para conectar IAs web.".to_string()
    };
    let s3_cls = if ai_connected { "scard ok" } else { "scard" };
    let s3_icon = if ai_connected { check_svg } else { "3" };
    let s3_desc = if ai_connected {
        format!("IA conectada. {} llamadas a herramientas procesadas.", p.req_count)
    } else {
        "Pega el Link MCP en tu IA y envía el prompt de prueba.".to_string()
    };
    let status_bar_html = format!(
        "<div class='sbar'>\
           <div class='scard ok'>\
             <div class='sck'>{check_svg}</div>\
             <div><div class='st'>1. Servidor local activo</div><div class='sd'>{APP_NAME} está activo en tu PC (este panel es privado en 127.0.0.1).</div></div>\
           </div>\
           <div class='{s2_cls}'>\
             <div class='sck'>{s2_icon}</div>\
             <div><div class='st'>2. Túnel HTTPS seguro</div><div class='sd'>{s2_desc}</div></div>\
           </div>\
           <div class='{s3_cls}'>\
             <div class='sck'>{s3_icon}</div>\
             <div><div class='st'>3. Conecta tu IA</div><div class='sd'>{s3_desc}</div></div>\
           </div>\
         </div>"
    );

    Html(format!(
        "<!doctype html><html lang='es'><head><meta charset='utf-8'><meta name='viewport' content='width=device-width,initial-scale=1'>\
         <title>{APP_NAME} MCP — {}</title>\
         <style>\
         *,*::before,*::after{{box-sizing:border-box;scrollbar-width:thin;scrollbar-color:#3a3a3a #141414;}}\
         ::-webkit-scrollbar{{width:8px;height:8px;}}\
         ::-webkit-scrollbar-track{{background:#141414;border-radius:8px;}}\
         ::-webkit-scrollbar-thumb{{background:#383838;border-radius:8px;border:2px solid #141414;}}\
         ::-webkit-scrollbar-thumb:hover{{background:#525252;}}\
         body{{margin:0;background:#121212;color:#f3f0ef;font-family:system-ui,-apple-system,sans-serif;padding:24px;max-width:1040px;margin:0 auto;line-height:1.45;}}\
         .top{{display:flex;justify-content:space-between;align-items:flex-start;gap:12px;flex-wrap:wrap;border-bottom:1px solid #313030;padding-bottom:16px;margin-bottom:18px;}}\
         h1{{margin:0;font-size:20px;display:flex;align-items:center;gap:10px;flex-wrap:wrap;}}\
         h2{{margin:0 0 10px 0;font-size:15px;display:flex;align-items:center;justify-content:space-between;gap:8px;}}\
         .meta{{color:#adabaa;font-size:12.5px;}}\
         .pills{{display:flex;gap:8px;flex-wrap:wrap;margin-top:10px;}}\
         .pill{{display:inline-flex;align-items:center;gap:6px;font-size:12px;padding:4px 11px;border-radius:999px;background:#1a1c22;border:1px solid #2e323c;color:#e5e7eb;font-weight:600;}}\
         .p-online{{background:#161b24;border-color:#2e3545;color:#f3f4f6;}}\
         .p-online .dot{{width:8px;height:8px;border-radius:50%;background:#f59e0b;box-shadow:0 0 6px rgba(245,158,11,.7);}}\
         .p-ok{{color:#4ade80;border-color:rgba(74,222,128,.35);background:rgba(22,163,74,.12);}}\
         .p-err{{color:#fca5a5;border-color:rgba(239,68,68,.35);background:rgba(220,38,38,.12);}}\
         .p-acc{{color:#93c5fd;border-color:rgba(59,130,246,.4);background:rgba(59,130,246,.14);}}\
         .grid2{{display:grid;grid-template-columns:repeat(auto-fit,minmax(340px,1fr));gap:14px;margin-bottom:14px;}}\
         .card{{background:#1e1e1e;border:1px solid #313030;border-radius:10px;padding:16px;margin-bottom:14px;}}\
         .grid2 .card{{margin-bottom:0;}}\
         .tile-box{{display:flex;align-items:center;justify-content:space-between;gap:10px;background:#161616;border:1px solid #2e2e2e;border-radius:10px;padding:10px 12px;margin:8px 0;}}\
         .tile-main{{min-width:0;flex:1;}}\
         .tile-lbl{{font-size:11.5px;color:#a8a29e;margin-bottom:3px;}}\
         .tile-val{{font-family:ui-monospace,Consolas,monospace;font-size:12.5px;font-weight:600;color:#f3f0ef;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;}}\
         .tile-acts{{display:flex;align-items:center;gap:4px;flex-shrink:0;}}\
         .ic-btn{{display:inline-flex;align-items:center;justify-content:center;width:28px;height:28px;border-radius:7px;border:none;background:transparent;color:#a8a29e;cursor:pointer;text-decoration:none;padding:0;transition:background .12s,color .12s;}}\
         .ic-btn:hover{{background:#2a2a2a;color:#f3f0ef;}}\
         .ic-btn.copied{{color:#4ade80;}}\
         code{{font-family:ui-monospace,Consolas,monospace;color:#93c5fd;}}\
         .btn{{background:#3b82f6;color:#fff;border:none;border-radius:8px;padding:7px 14px;font-weight:600;font-size:12.5px;cursor:pointer;white-space:nowrap;}}\
         .btn:hover{{background:#2563eb;}} .btn.ok{{background:#16a34a;}} .btn.err{{background:#dc2626;}}\
         .btn-sec{{background:#262626;color:#f3f0ef;border:1px solid #313030;border-radius:8px;padding:6px 11px;font-size:12px;cursor:pointer;font-weight:600;}}\
         .btn-sec.active{{background:rgba(59,130,246,.18);border-color:#3b82f6;color:#93c5fd;}}\
         .steps{{margin:8px 0 0 0;padding-left:18px;font-size:13px;color:#e7e5e4;}} .steps li{{margin-bottom:5px;}}\
         .presets{{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:8px;margin-top:10px;}}\
         .pcard{{width:100%;height:100%;text-align:left;background:#141414;border:1px solid #2e2e2e;border-radius:8px;padding:10px;color:#f3f0ef;cursor:pointer;transition:border-color .15s,background .15s;}}\
         .pcard:hover{{border-color:#525252;}}\
         .pcard.active-green{{border-color:#22c55e;background:rgba(34,197,94,.12);}}\
         .pcard.active-amber{{border-color:#f59e0b;background:rgba(245,158,11,.12);}}\
         .pcard.active-red{{border-color:#ef4444;background:rgba(239,68,68,.12);}}\
         .pt{{font-size:12.5px;font-weight:700;margin-bottom:3px;}} .pd{{font-size:11px;color:#adabaa;line-height:1.35;}}\
         .ggrid{{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:8px;margin-top:10px;}}\
         .gitem{{background:#141414;border:1px solid #2a2a2a;border-radius:8px;padding:10px;display:flex;justify-content:space-between;align-items:center;gap:8px;}}\
         .gitem .k{{font-size:12.5px;font-weight:600;}} .gitem .d{{font-size:11px;color:#adabaa;}}\
         .sw{{position:relative;width:36px;height:20px;border-radius:999px;background:#3a3a3a;border:1px solid #4a4a4a;padding:0;cursor:pointer;flex-shrink:0;transition:background .15s,border-color .15s;}}\
         .sw .knob{{position:absolute;top:2px;left:2px;width:14px;height:14px;border-radius:50%;background:#e5e7eb;transition:transform .15s;}}\
         .sw.on{{background:#3b82f6;border-color:#3b82f6;}} .sw.on .knob{{transform:translateX(16px);background:#fff;}}\
         .folder-row{{display:flex;gap:8px;margin:10px 0 12px 0;}}\
         .tree-box{{background:#121212;border:1px solid #2a2a2a;border-radius:8px;max-height:310px;overflow-y:auto;padding:8px 10px;font-family:ui-monospace,Consolas,monospace;font-size:12px;}}\
         .tree-root{{display:flex;align-items:center;justify-content:space-between;gap:6px;padding:2px 2px 7px 2px;color:#f3f0ef;}}\
         .tree-root-l{{display:flex;align-items:center;gap:6px;min-width:0;}}\
         .tree-hidden-cnt{{font-family:system-ui,sans-serif;font-size:11px;color:#a8a29e;}}\
         .tree-list{{display:flex;flex-direction:column;gap:1px;}}\
         .trow{{display:flex;align-items:center;justify-content:space-between;height:24px;padding:0 4px;border-radius:5px;color:#e7e5e4;}}\
         .trow:hover{{background:#1b1b1b;}}\
         .trow.hidden .tname{{color:#78716c;text-decoration:line-through;}}\
         .trow.hidden .tic{{opacity:.45;}}\
         .tleft{{display:flex;align-items:center;gap:5px;min-width:0;flex:1;overflow:hidden;}}\
         .ttoggle{{cursor:pointer;user-select:none;}}\
         .tname{{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;}}\
         .tchev{{display:inline-flex;align-items:center;justify-content:center;width:14px;height:14px;color:#a1a1aa;flex-shrink:0;transition:transform .12s ease;}}\
         .tchev-sp{{display:inline-block;width:14px;flex-shrink:0;}}\
         .tdir.open>.trow .tchev{{transform:rotate(90deg);}}\
         .tdir .ic-open{{display:none;}}\
         .tdir.open>.trow .ic-closed{{display:none;}}\
         .tdir.open>.trow .ic-open{{display:inline-flex;}}\
         .tchildren{{display:none;margin-left:10px;padding-left:10px;border-left:1px solid #2a2a2a;}}\
         .tdir.open>.tchildren{{display:flex;flex-direction:column;gap:1px;}}\
         .tic{{display:inline-flex;align-items:center;flex-shrink:0;}}\
         .tic.dir{{color:#818cf8;}}\
         .tic.file{{color:#a1a1aa;}}\
         .eye-btn{{display:inline-flex;align-items:center;justify-content:center;width:22px;height:22px;border-radius:5px;border:none;background:transparent;cursor:pointer;padding:0;flex-shrink:0;}}\
         .eye-btn:hover{{background:#262626;}} .eye-btn.on{{color:#22c55e;}} .eye-btn.off{{color:#f87171;}}\
         .badge{{font-size:10.5px;padding:2px 7px;border-radius:999px;font-weight:700;}}\
         .b-ok{{background:#052e16;color:#4ade80;}} .b-warn{{background:#451a03;color:#fbbf24;}} .b-err{{background:#450a0a;color:#fca5a5;}}\
         .toolbar{{display:flex;gap:8px;flex-wrap:wrap;margin-bottom:10px;}}\
         .search{{flex:1;min-width:180px;background:#121212;border:1px solid #313030;border-radius:8px;padding:7px 10px;color:#f3f0ef;font-size:12.5px;}}\
         .tgrid{{display:grid;grid-template-columns:repeat(auto-fill,minmax(220px,1fr));gap:8px;max-height:320px;overflow-y:auto;}}\
         .tcard{{background:#141414;border:1px solid #2a2a2a;border-radius:8px;padding:10px;}}\
         .thead{{display:flex;justify-content:space-between;align-items:center;gap:6px;margin-bottom:5px;}}\
         .tdesc{{font-size:11.5px;color:#adabaa;}}\
         .tbl-wrap{{max-height:240px;overflow-y:auto;}}\
         table{{width:100%;border-collapse:collapse;font-size:12.5px;}} th,td{{text-align:left;padding:7px 8px;border-bottom:1px solid #262626;}}\
         th{{color:#adabaa;font-size:11px;text-transform:uppercase;}}\
         .apr{{background:#141414;border:1px solid #3b3030;border-radius:8px;padding:10px;margin-bottom:8px;}}\
         .acts{{margin-top:8px;display:flex;gap:8px;}} .tok{{margin-top:6px;font-size:12.5px;}}\
         .sbar{{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px;margin-bottom:14px;}}\
         .scard{{display:flex;align-items:flex-start;gap:10px;background:#16191e;border:1px solid #2e3238;border-radius:10px;padding:12px 14px;}}\
         .scard.ok{{background:rgba(16,185,129,.08);border-color:rgba(16,185,129,.45);}}\
         .sck{{width:24px;height:24px;border-radius:50%;border:1.5px solid #4b5563;color:#9ca3af;display:inline-flex;align-items:center;justify-content:center;font-size:12px;font-weight:700;flex-shrink:0;margin-top:1px;}}\
         .scard.ok .sck{{border-color:#10b981;color:#34d399;background:rgba(16,185,129,.12);}}\
         .st{{font-size:13px;font-weight:700;color:#f3f0ef;margin-bottom:2px;}} .sd{{font-size:11.5px;color:#9ca3af;line-height:1.35;}}\
         @media(max-width:720px){{body{{padding:14px;}} .presets,.ggrid,.sbar{{grid-template-columns:1fr;}}}}\
         </style></head><body><div id='panel-root'>\
         <div class='top'>\
           <div>\
             <h1>{APP_NAME} MCP · {} {status_pill}</h1>\
             <div class='meta'>{scope_note}</div>\
             <div class='pills'>\
               {online_pill}\
               <span class='pill'>Engine: Rust (Axum)</span>\
               <span class='pill p-acc'>Mode: {}</span>\
               <span class='pill'>Uptime: {uptime_str}</span>\
               <span class='pill'>{tools_count} Tools</span>\
               <span class='pill'>{} solicitudes</span>\
               <span class='pill'>OAuth 2.1 + PKCE · Bearer</span>\
             </div>\
           </div>\
         </div>\
         {status_bar_html}\
         <div class='grid2'>\
           <div class='card'>\
             <h2>1. Conectar tu IA</h2>\
             <div class='meta'>Copia tu Link MCP y Token para conectar tu cliente IA:</div>\
             <div class='tile-box'>\
               <div class='tile-main'>\
                 <div class='tile-lbl'>{link_tile_lbl}</div>\
                 <div class='tile-val' id='ep' title='{}'>{}</div>\
               </div>\
               <div class='tile-acts'>\
                 <a class='ic-btn' href='{}' target='_blank' rel='noopener' title='Abrir enlace'>{ext_svg}</a>\
                 <button type='button' class='ic-btn' id='cp-ep' title='Copiar link'>{copy_svg}</button>\
               </div>\
             </div>\
             {token_tile_html}\
             <ol class='steps'>\
               <li><strong>Claude Web / ChatGPT:</strong> pega el Link MCP en Connectors y autoriza con tu Token MCP en la ventana OAuth 2.1.</li>\
               <li><strong>Gemini / Cursor / CLI:</strong> usa este mismo Link MCP y envía <code>Authorization: Bearer &lt;Token MCP&gt;</code>.</li>\
             </ol>\
           </div>\
           <div class='card'>\
             <h2>2. Seguridad y permisos <span class='badge {preset_badge_cls}'>{}</span></h2>\
             <div class='meta'>Controla qué puede leer, editar o ejecutar tu IA.</div>\
             {security_controls_html}\
           </div>\
         </div>\
         {local_section}\
         <div class='card'>\
           <h2>Herramientas MCP disponibles <span class='meta'>{tools_count} registradas</span></h2>\
           <div class='toolbar'>\
             <input class='search' id='tsearch' placeholder='Filtrar herramientas por nombre o descripción...'/>\
             <button class='btn-sec active' data-f='all'>Todas</button>\
             <button class='btn-sec' data-f='read'>Read</button>\
             <button class='btn-sec' data-f='write'>Write</button>\
             <button class='btn-sec' data-f='shell'>Shell</button>\
           </div>\
           <div class='tgrid' id='tgrid'>{tools_cards}</div>\
         </div></div>\
         <script>\
         (function(){{\
           let tokShown=false, filt='all', searchVal='', lastSig=null, syncing=false;\
           const expandedDirs=new Set();\
           function bindAll(){{\
             document.querySelectorAll('.tdir').forEach(d=>{{ if(expandedDirs.has(d.dataset.rel))d.classList.add('open'); }});\
             document.querySelectorAll('.ttoggle').forEach(t=>t.addEventListener('click',()=>{{ const d=t.closest('.tdir'); if(!d)return; const rel=d.dataset.rel||''; if(d.classList.toggle('open'))expandedDirs.add(rel); else expandedDirs.delete(rel); }}));\
             const cp=document.getElementById('cp-ep'), ep=document.getElementById('ep');\
             if(cp&&ep){{ cp.addEventListener('click',()=>{{ navigator.clipboard.writeText(ep.textContent); cp.classList.add('copied'); setTimeout(()=>cp.classList.remove('copied'),1200); }}); }}\
             const tokEl=document.getElementById('tok-val'), tokEye=document.getElementById('tok-eye'), cpTok=document.getElementById('cp-tok');\
             if(tokEl){{ tokEl.textContent=tokShown?(tokEl.dataset.token||''):'••••••••••••••••••••••••••••••••'; }}\
             if(tokEye&&tokEl){{ tokEye.addEventListener('click',()=>{{ tokShown=!tokShown; tokEl.textContent=tokShown?(tokEl.dataset.token||''):'••••••••••••••••••••••••••••••••'; }}); }}\
             if(cpTok&&tokEl){{ cpTok.addEventListener('click',()=>{{ navigator.clipboard.writeText(tokEl.dataset.token||''); cpTok.classList.add('copied'); setTimeout(()=>cpTok.classList.remove('copied'),1200); }}); }}\
             const root=document.getElementById('panel-root');\
             if(root){{\
               root.addEventListener('submit',async(ev)=>{{\
                 const f=ev.target;\
                 if(!f||!f.action)return;\
                 if(f.action.includes('/toggle-hidden')||f.action.includes('/preset')||f.action.includes('/toggle')||f.action.includes('/approve')||f.action.includes('/deny')){{\
                   ev.preventDefault();\
                   const fd=new FormData(f);\
                   const body=new URLSearchParams(fd);\
                   await fetch(f.action,{{method:'POST',body,headers:{{'Content-Type':'application/x-www-form-urlencoded'}}}});\
                   await syncPanel(true);\
                 }}\
               }});\
             }}\
             const q=document.getElementById('tsearch'), cards=Array.from(document.querySelectorAll('.tcard')), btns=Array.from(document.querySelectorAll('[data-f]'));\
             if(q){{ q.value=searchVal; }}\
             btns.forEach(x=>x.classList.toggle('active',x.dataset.f===filt));\
             function apply(){{\
               searchVal=q?(q.value||''):'';\
               const s=searchVal.toLowerCase();\
               cards.forEach(c=>{{\
                 const okCat=(filt==='all'||c.dataset.cat===filt);\
                 const okTxt=!s||c.textContent.toLowerCase().includes(s);\
                 c.style.display=(okCat&&okTxt)?'':'none';\
               }});\
             }}\
             if(q){{ q.addEventListener('input',apply); }}\
             btns.forEach(b=>b.addEventListener('click',()=>{{ btns.forEach(x=>x.classList.remove('active')); b.classList.add('active'); filt=b.dataset.f; apply(); }}));\
             apply();\
           }}\
           async function syncPanel(force){{\
             if(syncing||document.visibilityState!=='visible')return;\
             const ae=document.activeElement;\
             if(!force&&ae&&ae.tagName==='INPUT')return;\
             syncing=true;\
             try{{\
               const r=await fetch('/mcp-panel/{pid_esc}/state-sig',{{cache:'no-store'}});\
               if(!r.ok)return;\
               const data=await r.json();\
               if(lastSig===null&&!force){{ lastSig=data.sig; return; }}\
               if(force||data.sig!==lastSig){{\
                 const htmlRes=await fetch('/mcp-panel/{pid_esc}',{{cache:'no-store'}});\
                 if(!htmlRes.ok)return;\
                 const html=await htmlRes.text();\
                 const doc=new DOMParser().parseFromString(html,'text/html');\
                 const nextRoot=doc.getElementById('panel-root');\
                 const curRoot=document.getElementById('panel-root');\
                 if(nextRoot&&curRoot){{\
                   const prevWinY=window.scrollY;\
                   const prevTree=curRoot.querySelector('.tree-box');\
                   const prevTreeY=prevTree?prevTree.scrollTop:0;\
                   const prevGrid=document.getElementById('tgrid');\
                   const prevGridY=prevGrid?prevGrid.scrollTop:0;\
                   curRoot.innerHTML=nextRoot.innerHTML;\
                   lastSig=data.sig;\
                   bindAll();\
                   const newTree=curRoot.querySelector('.tree-box');\
                   if(newTree)newTree.scrollTop=prevTreeY;\
                   const newGrid=document.getElementById('tgrid');\
                   if(newGrid)newGrid.scrollTop=prevGridY;\
                   window.scrollTo(0,prevWinY);\
                 }}\
               }}\
             }}catch(_e){{}}finally{{ syncing=false; }}\
           }}\
           bindAll();\
           syncPanel(false);\
           setInterval(()=>syncPanel(false),1200);\
         }})();\
         </script></body></html>",
        html_esc(&p.name),
        html_esc(&p.name),
        html_esc(p.security_preset_label()),
        p.req_count,
        html_esc(&full_endpoint),
        html_esc(&full_endpoint),
        html_esc(&full_endpoint),
        html_esc(p.security_preset_label()),
    ))
    .into_response()
}

async fn mcp_panel_state_sig(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    if !is_loopback_request(&headers) {
        return (StatusCode::FORBIDDEN, "Solo localhost.").into_response();
    }
    let Some(p) = find_profile_any(&st, None, &uuid) else {
        return (StatusCode::NOT_FOUND, "Perfil no encontrado.").into_response();
    };
    let mut hidden: Vec<&String> = p.hidden_paths.iter().collect();
    hidden.sort();
    let hidden_joined: String = hidden.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("|");
    let pub_url = st.runtime.public_url().unwrap_or_default();
    let pending_len = st.runtime.list_pending_for(&p.id).len();
    let hist_len = st.runtime.recent_calls_for(&p.id).len();
    let folder_str = p
        .project_dir
        .as_ref()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    let raw = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        p.name,
        p.active,
        p.read_only,
        p.enable_shell,
        p.skip_jail,
        p.auto_approve,
        p.extra_slug,
        p.req_count,
        folder_str,
        hidden_joined,
        pub_url,
        pending_len,
        hist_len,
    );
    Json(json!({
        "sig": sha256_hex(&raw),
        "uptime": st.runtime.uptime_label(),
    }))
    .into_response()
}

#[derive(Deserialize)]
struct ApprovalActionForm {
    id: String,
}

#[derive(Deserialize)]
struct PresetForm {
    mode: String,
}

#[derive(Deserialize)]
struct ToggleForm {
    field: String,
}

#[derive(Deserialize)]
struct FolderForm {
    path: String,
}

#[derive(Deserialize)]
struct ToggleHiddenForm {
    path: String,
}

async fn mcp_panel_approve(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
    Form(form): Form<ApprovalActionForm>,
) -> Response {
    if !is_loopback_request(&headers) {
        return (StatusCode::FORBIDDEN, "Solo localhost.").into_response();
    }
    let _ = st.runtime.approve_request(&uuid, &form.id);
    Redirect::to(&format!("/mcp-panel/{uuid}")).into_response()
}

async fn mcp_panel_deny(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
    Form(form): Form<ApprovalActionForm>,
) -> Response {
    if !is_loopback_request(&headers) {
        return (StatusCode::FORBIDDEN, "Solo localhost.").into_response();
    }
    st.runtime.deny_request(&uuid, &form.id);
    Redirect::to(&format!("/mcp-panel/{uuid}")).into_response()
}

async fn mcp_panel_preset(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
    Form(form): Form<PresetForm>,
) -> Response {
    if !is_loopback_request(&headers) {
        return (StatusCode::FORBIDDEN, "Solo localhost.").into_response();
    }
    let snapshot = {
        let mut guard = st.registry.write().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = guard.iter_mut().find(|x| x.id == uuid) {
            match form.mode.as_str() {
                "safe" => p.apply_preset_safe_readonly(),
                "jailed" => p.apply_preset_jailed_coding(),
                "full" => p.apply_preset_full_pc(),
                _ => {}
            }
        }
        guard.clone()
    };
    save_mcp_profiles(&snapshot);
    Redirect::to(&format!("/mcp-panel/{uuid}")).into_response()
}

async fn mcp_panel_toggle(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
    Form(form): Form<ToggleForm>,
) -> Response {
    if !is_loopback_request(&headers) {
        return (StatusCode::FORBIDDEN, "Solo localhost.").into_response();
    }
    let snapshot = {
        let mut guard = st.registry.write().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = guard.iter_mut().find(|x| x.id == uuid) {
            match form.field.as_str() {
                "read_only" => p.read_only = !p.read_only,
                "enable_shell" => p.enable_shell = !p.enable_shell,
                "skip_jail" => p.skip_jail = !p.skip_jail,
                "auto_approve" => p.auto_approve = !p.auto_approve,
                _ => {}
            }
        }
        guard.clone()
    };
    save_mcp_profiles(&snapshot);
    Redirect::to(&format!("/mcp-panel/{uuid}")).into_response()
}

async fn mcp_panel_folder(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
    Form(form): Form<FolderForm>,
) -> Response {
    if !is_loopback_request(&headers) {
        return (StatusCode::FORBIDDEN, "Solo localhost.").into_response();
    }
    let raw = form.path.trim();
    let new_dir = if raw.is_empty() {
        None
    } else {
        let pb = PathBuf::from(raw);
        if pb.is_dir() {
            Some(pb)
        } else {
            return Redirect::to(&format!("/mcp-panel/{uuid}")).into_response();
        }
    };
    let snapshot = {
        let mut guard = st.registry.write().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = guard.iter_mut().find(|x| x.id == uuid) {
            p.project_dir = new_dir;
            p.hidden_paths.clear();
        }
        guard.clone()
    };
    save_mcp_profiles(&snapshot);
    Redirect::to(&format!("/mcp-panel/{uuid}")).into_response()
}

async fn mcp_panel_toggle_hidden(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
    Form(form): Form<ToggleHiddenForm>,
) -> Response {
    if !is_loopback_request(&headers) {
        return (StatusCode::FORBIDDEN, "Solo localhost.").into_response();
    }
    let norm = form.path.trim().trim_matches('/').replace('\\', "/");
    if norm.is_empty() {
        return Redirect::to(&format!("/mcp-panel/{uuid}")).into_response();
    }
    let snapshot = {
        let mut guard = st.registry.write().unwrap_or_else(|e| e.into_inner());
        if let Some(p) = guard.iter_mut().find(|x| x.id == uuid) {
            if !p.hidden_paths.remove(&norm) {
                p.hidden_paths.insert(norm);
            }
        }
        guard.clone()
    };
    save_mcp_profiles(&snapshot);
    Redirect::to(&format!("/mcp-panel/{uuid}")).into_response()
}
