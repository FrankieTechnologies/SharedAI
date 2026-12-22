mod handlers;
mod templates;

use crate::core::mcp::{mcp_router, McpRegistry, McpRuntimeState};
use crate::core::scanner::ScanRules;
use crate::core::shares::{AccessProfile, ShareRegistry, SharedFolder};
use crate::core::sync::{sync_router, SyncServerRuntime};
use anyhow::{Context, Result};
use axum::extract::{Form, Path as AxumPath, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use handlers::{
    browse_path, browse_root, download_raw, download_zip_path, download_zip_root,
    download_zip_selected, get_bundle, get_share_state, view_inline,
};
use rand::distributions::Alphanumeric;
use rand::Rng;
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use templates::{render_login_page, render_status_page, StatusPageKind};
use tokio::sync::{mpsc, oneshot};

#[derive(Clone, Debug)]
pub enum ServerLogEvent {
    Info(String),
    Request(String),
}

pub fn generate_random_token() -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(12)
        .map(char::from)
        .collect()
}

pub(super) struct AppState {
    shares: ShareRegistry,
    rules: Arc<RwLock<ScanRules>>,
    log_tx: mpsc::UnboundedSender<ServerLogEvent>,
}

pub struct RunningServer {
    pub port: u16,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl RunningServer {
    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub async fn start_server(
    port: u16,
    shares: ShareRegistry,
    rules: Arc<RwLock<ScanRules>>,
    mcp_profiles: McpRegistry,
    mcp_runtime: Arc<McpRuntimeState>,
    sync_runtime: Arc<SyncServerRuntime>,
    log_tx: mpsc::UnboundedSender<ServerLogEvent>,
) -> Result<RunningServer> {
    let addr = format!("127.0.0.1:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("El puerto {port} ya está en uso o no disponible"))?;

    let shares_for_sync = shares.clone();
    let rules_for_sync = rules.clone();
    let state = Arc::new(AppState {
        shares,
        rules,
        log_tx: log_tx.clone(),
    });

    let app = Router::new()
        .route("/", get(root_blocked))
        .route("/{session}/{token}", get(browse_root))
        .route("/{session}/{token}/", get(browse_root))
        .route("/{session}/{token}/login", get(get_login))
        .route("/{session}/{token}/auth", post(post_auth))
        .route("/{session}/{token}/logout", get(get_logout))
        .route("/{session}/{token}/bundle.txt", get(get_bundle))
        .route("/{session}/{token}/_state", get(get_share_state))
        .route("/{session}/{token}/browse/{*rel_path}", get(browse_path))
        .route("/{session}/{token}/view/{*rel_path}", get(view_inline))
        .route("/{session}/{token}/raw/{*rel_path}", get(download_raw))
        .route("/{session}/{token}/zip", get(download_zip_root))
        .route("/{session}/{token}/zip/{*rel_path}", get(download_zip_path))
        .route("/{session}/{token}/zip-selected", post(download_zip_selected))
        .with_state(state)
        .merge(sync_router(
            shares_for_sync,
            rules_for_sync,
            sync_runtime,
            log_tx.clone(),
        ))
        .merge(mcp_router(mcp_profiles, mcp_runtime, log_tx.clone()))
        .fallback(not_found_fallback);

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let _ = log_tx.send(ServerLogEvent::Info(format!(
        "Servidor HTTP multi-carpeta escuchando en http://{addr}"
    )));

    tokio::spawn(async move {
        let server = axum::serve(listener, app).with_graceful_shutdown(async move {
            let _ = shutdown_rx.await;
        });
        if let Err(e) = server.await {
            let _ = log_tx.send(ServerLogEvent::Info(format!(
                "Error del servidor HTTP: {e}"
            )));
        }
    });

    Ok(RunningServer {
        port,
        shutdown_tx: Some(shutdown_tx),
    })
}

pub(super) fn cookie_name(session: &str) -> String {
    format!("sharedxai_key_{session}")
}

fn encode_cred_cookie(mode: &str, profile_id: &str, username: &str, password: &str) -> String {
    let m = urlencoding::encode(mode.trim());
    let id = urlencoding::encode(profile_id.trim());
    let u = urlencoding::encode(username.trim());
    let p = urlencoding::encode(password);
    format!("m={m}&id={id}&u={u}&p={p}")
}

struct CookieCreds {
    mode: String,
    profile_id: Option<String>,
    username: Option<String>,
    password: Option<String>,
}

fn decode_cred_cookie(raw: &str) -> Option<CookieCreds> {
    if raw.contains("m=") || raw.contains("p=") {
        let mut mode = String::new();
        let mut profile_id = None;
        let mut username = None;
        let mut password = None;
        for part in raw.split('&') {
            if let Some(v) = part.strip_prefix("m=") {
                if let Ok(d) = urlencoding::decode(v) {
                    mode = d.into_owned();
                }
            } else if let Some(v) = part.strip_prefix("id=") {
                if let Ok(d) = urlencoding::decode(v) {
                    if !d.is_empty() {
                        profile_id = Some(d.into_owned());
                    }
                }
            } else if let Some(v) = part.strip_prefix("u=") {
                if let Ok(d) = urlencoding::decode(v) {
                    if !d.is_empty() {
                        username = Some(d.into_owned());
                    }
                }
            } else if let Some(v) = part.strip_prefix("p=") {
                if let Ok(d) = urlencoding::decode(v) {
                    if !d.is_empty() {
                        password = Some(d.into_owned());
                    }
                }
            }
        }
        if !mode.is_empty() || profile_id.is_some() || password.is_some() || username.is_some() {
            return Some(CookieCreds {
                mode,
                profile_id,
                username,
                password,
            });
        }
    }
    None
}

fn extract_creds_from_request(
    headers: &HeaderMap,
    query_user: Option<&str>,
    query_key: Option<&str>,
    session: &str,
) -> Option<CookieCreds> {
    let q_user = query_user
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let q_key = query_key
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if q_user.is_some() || q_key.is_some() {
        return Some(CookieCreds {
            mode: "other".to_string(),
            profile_id: None,
            username: q_user,
            password: q_key,
        });
    }
    let h_user = headers
        .get("x-share-user")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let h_key = headers
        .get("x-share-key")
        .and_then(|v| v.to_str().ok())
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if h_user.is_some() || h_key.is_some() {
        return Some(CookieCreds {
            mode: "other".to_string(),
            profile_id: None,
            username: h_user,
            password: h_key,
        });
    }
    let cname = cookie_name(session);
    if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_hdr.split(';') {
            let trimmed = part.trim();
            if let Some(val) = trimmed.strip_prefix(&format!("{cname}=")) {
                if let Some(c) = decode_cred_cookie(val) {
                    return Some(c);
                }
            }
        }
    }
    None
}

pub(super) enum AuthOutcome {
    Allowed {
        share: Box<SharedFolder>,
        root_canon: PathBuf,
        profile: Option<Box<AccessProfile>>,
        used_query_user: Option<String>,
        used_query_key: Option<String>,
    },
    NeedPassword {
        share: Box<SharedFolder>,
        wrong_attempt: bool,
    },
    Paused {
        share_name: String,
    },
    Forbidden,
}

pub(super) fn resolve_share_and_auth(
    state: &AppState,
    session: &str,
    token: &str,
    headers: &HeaderMap,
    query_user: Option<&str>,
    query_key: Option<&str>,
) -> AuthOutcome {
    let mut guard = state.shares.write().unwrap_or_else(|e| e.into_inner());
    let Some(share) = guard
        .iter_mut()
        .find(|s| s.session_name == session && s.secret_token == token)
    else {
        return AuthOutcome::Forbidden;
    };
    if !share.active {
        return AuthOutcome::Paused {
            share_name: share.session_name.clone(),
        };
    }

    let Ok(root_canon) = fs::canonicalize(&share.root_dir) else {
        return AuthOutcome::Forbidden;
    };

    if !share.requires_password() {
        share.req_count = share.req_count.saturating_add(1);
        return AuthOutcome::Allowed {
            share: Box::new(share.clone()),
            root_canon,
            profile: None,
            used_query_user: None,
            used_query_key: None,
        };
    }

    if let Some(creds) = extract_creds_from_request(headers, query_user, query_key, session) {
        if let Some(prof_opt) = share.authenticate(
            &creds.mode,
            creds.profile_id.as_deref(),
            creds.username.as_deref(),
            creds.password.as_deref(),
        ) {
            let prof_cloned = prof_opt.cloned().map(Box::new);
            share.req_count = share.req_count.saturating_add(1);
            return AuthOutcome::Allowed {
                share: Box::new(share.clone()),
                root_canon,
                profile: prof_cloned,
                used_query_user: query_user
                    .map(str::trim)
                    .filter(|u| !u.is_empty())
                    .map(|u| u.to_string()),
                used_query_key: query_key.filter(|k| !k.is_empty()).map(|k| k.to_string()),
            };
        }
        return AuthOutcome::NeedPassword {
            share: Box::new(share.clone()),
            wrong_attempt: true,
        };
    }

    AuthOutcome::NeedPassword {
        share: Box::new(share.clone()),
        wrong_attempt: false,
    }
}

pub(super) fn resolve_share_and_auth_readonly(
    state: &AppState,
    session: &str,
    token: &str,
    headers: &HeaderMap,
    query_user: Option<&str>,
    query_key: Option<&str>,
) -> AuthOutcome {
    let guard = state.shares.read().unwrap_or_else(|e| e.into_inner());
    let Some(share) = guard
        .iter()
        .find(|s| s.session_name == session && s.secret_token == token)
    else {
        return AuthOutcome::Forbidden;
    };
    if !share.active {
        return AuthOutcome::Paused {
            share_name: share.session_name.clone(),
        };
    }

    let Ok(root_canon) = fs::canonicalize(&share.root_dir) else {
        return AuthOutcome::Forbidden;
    };

    if !share.requires_password() {
        return AuthOutcome::Allowed {
            share: Box::new(share.clone()),
            root_canon,
            profile: None,
            used_query_user: None,
            used_query_key: None,
        };
    }

    if let Some(creds) = extract_creds_from_request(headers, query_user, query_key, session) {
        if let Some(prof_opt) = share.authenticate(
            &creds.mode,
            creds.profile_id.as_deref(),
            creds.username.as_deref(),
            creds.password.as_deref(),
        ) {
            return AuthOutcome::Allowed {
                share: Box::new(share.clone()),
                root_canon,
                profile: prof_opt.cloned().map(Box::new),
                used_query_user: query_user
                    .map(str::trim)
                    .filter(|u| !u.is_empty())
                    .map(|u| u.to_string()),
                used_query_key: query_key.filter(|k| !k.is_empty()).map(|k| k.to_string()),
            };
        }
        return AuthOutcome::NeedPassword {
            share: Box::new(share.clone()),
            wrong_attempt: true,
        };
    }

    AuthOutcome::NeedPassword {
        share: Box::new(share.clone()),
        wrong_attempt: false,
    }
}

pub(super) fn compute_share_signature(
    share: &SharedFolder,
    rules: &ScanRules,
    profile: Option<&AccessProfile>,
) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    fn hash_sorted_set(h: &mut DefaultHasher, set: &std::collections::HashSet<String>) {
        let mut v: Vec<&str> = set.iter().map(String::as_str).collect();
        v.sort_unstable();
        v.len().hash(h);
        for s in v {
            s.hash(h);
        }
    }

    let mut h = DefaultHasher::new();
    share.active.hash(&mut h);
    share.allow_downloads.hash(&mut h);
    share.multi_user.hash(&mut h);
    share.show_user_list.hash(&mut h);
    share.global_access_enabled.hash(&mut h);
    share.global_require_password.hash(&mut h);
    share.global_password.hash(&mut h);
    hash_sorted_set(&mut h, &share.hidden_paths);
    hash_sorted_set(&mut h, &share.unhidden_paths);
    hash_sorted_set(&mut h, &share.no_download_paths);

    if let Some(p) = profile {
        true.hash(&mut h);
        p.id.hash(&mut h);
        p.label.hash(&mut h);
        p.icon.hash(&mut h);
        p.allow_downloads.hash(&mut h);
        hash_sorted_set(&mut h, &p.hidden_paths);
        hash_sorted_set(&mut h, &p.unhidden_paths);
        hash_sorted_set(&mut h, &p.no_download_paths);
        hash_sorted_set(&mut h, &p.allow_download_paths);
    } else {
        false.hash(&mut h);
    }

    hash_sorted_set(&mut h, &rules.ignored_dirs);
    hash_sorted_set(&mut h, &rules.ignored_files);
    rules.max_file_bytes.hash(&mut h);

    format!("{:016x}", h.finish())
}

async fn root_blocked(headers: HeaderMap) -> Response {
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if accept.contains("text/html") || accept.is_empty() || accept.contains("*/*") {
        render_status_page(StatusPageKind::RootBlocked)
    } else {
        (
            StatusCode::FORBIDDEN,
            "Se requiere el link completo con el nombre de sesión y token secreto.",
        )
            .into_response()
    }
}

async fn not_found_fallback(headers: HeaderMap) -> Response {
    let accept = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if accept.contains("text/html") {
        render_status_page(StatusPageKind::NotFound { back_url: None })
    } else {
        (StatusCode::NOT_FOUND, "Ruta no encontrada.").into_response()
    }
}

async fn get_login(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token)): AxumPath<(String, String)>,
) -> Response {
    let guard = state.shares.read().unwrap_or_else(|e| e.into_inner());
    let Some(share) = guard
        .iter()
        .find(|s| s.session_name == session && s.secret_token == token)
        .cloned()
    else {
        return render_status_page(StatusPageKind::InvalidLink);
    };
    drop(guard);
    if !share.active {
        return render_status_page(StatusPageKind::Paused {
            share_name: share.session_name,
            state_url: format!("/{session}/{token}/_state"),
        });
    }
    let next = format!("{}/", share.base_prefix());
    render_login_page(&share, &next, false).into_response()
}

#[derive(Deserialize)]
struct AuthForm {
    #[serde(default)]
    mode: String,
    #[serde(default)]
    profile_id: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    next: String,
}

async fn post_auth(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    Form(form): Form<AuthForm>,
) -> Response {
    let guard = state.shares.read().unwrap_or_else(|e| e.into_inner());
    let Some(share) = guard
        .iter()
        .find(|s| s.session_name == session && s.secret_token == token)
        .cloned()
    else {
        return render_status_page(StatusPageKind::InvalidLink);
    };
    drop(guard);
    if !share.active {
        return render_status_page(StatusPageKind::Paused {
            share_name: share.session_name,
            state_url: format!("/{session}/{token}/_state"),
        });
    }

    let mode = if form.mode.trim().is_empty() {
        "global"
    } else {
        form.mode.trim()
    };
    let pid = if form.profile_id.trim().is_empty() {
        None
    } else {
        Some(form.profile_id.trim())
    };
    let uname = if form.username.trim().is_empty() {
        None
    } else {
        Some(form.username.trim())
    };
    let pass = if form.password.is_empty() {
        None
    } else {
        Some(form.password.as_str())
    };

    if share.authenticate(mode, pid, uname, pass).is_none() {
        return render_login_page(&share, &form.next, true).into_response();
    }

    let target = if form.next.starts_with(&share.base_prefix()) {
        form.next
    } else {
        format!("{}/", share.base_prefix())
    };
    let encoded_cred = encode_cred_cookie(mode, &form.profile_id, &form.username, &form.password);
    let cookie = format!(
        "{}={encoded_cred}; Path={}; HttpOnly; SameSite=Lax",
        cookie_name(&session),
        share.base_prefix()
    );

    let mut resp = Redirect::to(&target).into_response();
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    resp
}

async fn get_logout(
    AxumPath((session, token)): AxumPath<(String, String)>,
) -> Response {
    let prefix = format!("/{session}/{token}");
    let cookie = format!(
        "{}=; Path={prefix}; Max-Age=0; HttpOnly; SameSite=Lax",
        cookie_name(&session)
    );
    let mut resp = Redirect::to(&format!("{prefix}/")).into_response();
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().insert(header::SET_COOKIE, v);
    }
    resp
}
