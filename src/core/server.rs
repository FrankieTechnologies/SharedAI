use crate::core::mcp::{mcp_router, McpRegistry, McpRuntimeState};
use crate::core::scanner::{
    build_bundle_markdown_filtered, safe_resolve, to_posix_rel, ScanRules, AUDIO_EXTS, DESIGN_EXTS,
    IMAGE_EXTS, PDF_EXTS, VIDEO_EXTS,
};
use crate::core::shares::{AccessProfile, ShareRegistry, SharedFolder};
use anyhow::{Context, Result};
use axum::body::Body;
use axum::extract::{Form, Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use rand::distributions::Alphanumeric;
use rand::Rng;
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tokio::sync::{mpsc, oneshot};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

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

struct AppState {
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
    log_tx: mpsc::UnboundedSender<ServerLogEvent>,
) -> Result<RunningServer> {
    let addr = format!("127.0.0.1:{port}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("El puerto {port} ya está en uso o no disponible"))?;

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
        .route("/{session}/{token}/browse/{*rel_path}", get(browse_path))
        .route("/{session}/{token}/view/{*rel_path}", get(view_inline))
        .route("/{session}/{token}/raw/{*rel_path}", get(download_raw))
        .route("/{session}/{token}/zip", get(download_zip_root))
        .route("/{session}/{token}/zip/{*rel_path}", get(download_zip_path))
        .route("/{session}/{token}/zip-selected", post(download_zip_selected))
        .with_state(state)
        .merge(mcp_router(mcp_profiles, mcp_runtime, log_tx.clone()));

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

fn cookie_name(session: &str) -> String {
    format!("ftp_ai_key_{session}")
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

enum AuthOutcome {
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
    Forbidden,
}

fn resolve_share_and_auth(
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
        .find(|s| s.active && s.session_name == session && s.secret_token == token)
    else {
        return AuthOutcome::Forbidden;
    };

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

async fn root_blocked() -> impl IntoResponse {
    (
        StatusCode::FORBIDDEN,
        "Se requiere el link completo con el nombre de sesión y token secreto.",
    )
}

async fn get_login(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token)): AxumPath<(String, String)>,
) -> Response {
    let guard = state.shares.read().unwrap_or_else(|e| e.into_inner());
    let Some(share) = guard
        .iter()
        .find(|s| s.active && s.session_name == session && s.secret_token == token)
        .cloned()
    else {
        return (StatusCode::FORBIDDEN, "Sesión o token inválido.").into_response();
    };
    drop(guard);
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
        .find(|s| s.active && s.session_name == session && s.secret_token == token)
        .cloned()
    else {
        return (StatusCode::FORBIDDEN, "Sesión o token inválido.").into_response();
    };
    drop(guard);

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

#[derive(Deserialize)]
struct BundleQuery {
    #[serde(default)]
    dir: String,
    #[serde(default)]
    user: String,
    #[serde(default)]
    key: String,
}

async fn get_bundle(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<BundleQuery>,
) -> Response {
    let quser = if q.user.trim().is_empty() {
        None
    } else {
        Some(q.user.trim())
    };
    let qkey = if q.key.is_empty() {
        None
    } else {
        Some(q.key.as_str())
    };
    let (share, root_canon, profile) =
        match resolve_share_and_auth(&state, &session, &token, &headers, quser, qkey) {
        AuthOutcome::Allowed {
            share,
            root_canon,
            profile,
            ..
        } => (share, root_canon, profile),
        AuthOutcome::NeedPassword { .. } => {
            return (
                StatusCode::UNAUTHORIZED,
                "Contraseña requerida. Pasa ?key=<contraseña> o inicia sesión en la vista web.",
            )
                .into_response();
        }
        AuthOutcome::Forbidden => {
            return (StatusCode::FORBIDDEN, "Sesión o token inválido o expirado.").into_response();
        }
    };

    let _ = state.log_tx.send(ServerLogEvent::Request(format!(
        "[{session}] GET /bundle.txt{}",
        if q.dir.is_empty() {
            String::new()
        } else {
            format!("?dir={}", q.dir)
        }
    )));

    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    let base_dir = if q.dir.is_empty() {
        root_canon.clone()
    } else {
        match safe_resolve(&root_canon, &q.dir) {
            Some(p) if p.is_dir() => {
                if share.is_path_hidden(&root_canon, &p, &rules, profile.as_deref()) {
                    return (StatusCode::NOT_FOUND, "Subcarpeta no encontrada.").into_response();
                }
                p
            }
            _ => return (StatusCode::NOT_FOUND, "Subcarpeta no encontrada.").into_response(),
        }
    };

    let body = build_bundle_markdown_filtered(
        &root_canon,
        &base_dir,
        &rules,
        &share,
        profile.as_deref(),
    );
    (
        [(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/plain; charset=utf-8"),
        )],
        body,
    )
        .into_response()
}

#[derive(Deserialize)]
struct KeyQuery {
    #[serde(default)]
    user: String,
    #[serde(default)]
    key: String,
}

async fn view_inline(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token, rel_path)): AxumPath<(String, String, String)>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Response {
    serve_file(
        &state, &session, &token, &rel_path, &headers, &q.user, &q.key, false,
    )
    .await
}

async fn download_raw(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token, rel_path)): AxumPath<(String, String, String)>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Response {
    serve_file(
        &state, &session, &token, &rel_path, &headers, &q.user, &q.key, true,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn serve_file(
    state: &AppState,
    session: &str,
    token: &str,
    rel_path: &str,
    headers: &HeaderMap,
    query_user: &str,
    query_key: &str,
    attachment: bool,
) -> Response {
    let quser = if query_user.trim().is_empty() {
        None
    } else {
        Some(query_user.trim())
    };
    let qkey = if query_key.is_empty() {
        None
    } else {
        Some(query_key)
    };
    let (share, root_canon, profile) =
        match resolve_share_and_auth(state, session, token, headers, quser, qkey) {
            AuthOutcome::Allowed {
                share,
                root_canon,
                profile,
                ..
            } => (share, root_canon, profile),
            AuthOutcome::NeedPassword { .. } => {
                return (StatusCode::UNAUTHORIZED, "Contraseña requerida.").into_response();
            }
            AuthOutcome::Forbidden => {
                return (StatusCode::FORBIDDEN, "Sesión o token inválido o expirado.")
                    .into_response();
            }
        };

    let Some(fpath) = safe_resolve(&root_canon, rel_path) else {
        return (StatusCode::FORBIDDEN, "Acceso denegado.").into_response();
    };
    let rel_posix = to_posix_rel(&root_canon, &fpath);
    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    if !fpath.is_file() || share.is_path_hidden(&root_canon, &fpath, &rules, profile.as_deref()) {
        return (StatusCode::NOT_FOUND, "Archivo no encontrado.").into_response();
    }

    if attachment && !share.is_download_allowed_for(&rel_posix, profile.as_deref()) {
        return (
            StatusCode::FORBIDDEN,
            "La descarga de este archivo está desactivada.",
        )
            .into_response();
    }

    let _ = state.log_tx.send(ServerLogEvent::Request(format!(
        "[{session}] GET /{}/{rel_posix}",
        if attachment { "raw" } else { "view" }
    )));

    let Ok(bytes) = tokio::fs::read(&fpath).await else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            "No se pudo leer el archivo.",
        )
            .into_response();
    };
    let mime = mime_guess::from_path(&fpath)
        .first_or_octet_stream()
        .essence_str()
        .to_string();
    let fname = fpath
        .file_name()
        .map(|n| n.to_string_lossy().replace('"', "_"))
        .unwrap_or_else(|| "archivo".to_string());
    let disp = if attachment {
        format!("attachment; filename=\"{fname}\"")
    } else {
        format!("inline; filename=\"{fname}\"")
    };

    let mut resp = Response::new(Body::from(bytes));
    if let Ok(v) = HeaderValue::from_str(&mime) {
        resp.headers_mut().insert(header::CONTENT_TYPE, v);
    }
    if let Ok(v) = HeaderValue::from_str(&disp) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    resp
}

async fn browse_root(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Response {
    render_browse(&state, &session, &token, "", &headers, &q.user, &q.key)
}

async fn browse_path(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token, rel_path)): AxumPath<(String, String, String)>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Response {
    render_browse(&state, &session, &token, &rel_path, &headers, &q.user, &q.key)
}

async fn download_zip_root(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Response {
    serve_zip_folder(&state, &session, &token, "", &headers, &q.user, &q.key).await
}

async fn download_zip_path(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token, rel_path)): AxumPath<(String, String, String)>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Response {
    serve_zip_folder(&state, &session, &token, &rel_path, &headers, &q.user, &q.key).await
}

fn decode_form_component(s: &str) -> String {
    let plus_spaces = s.replace('+', " ");
    urlencoding::decode(&plus_spaces)
        .map(|c| c.into_owned())
        .unwrap_or(plus_spaces)
}

fn sanitize_zip_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '"' | '/' | '\\' | '\r' | '\n' => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "archivos.zip".to_string()
    } else if trimmed.to_ascii_lowercase().ends_with(".zip") {
        trimmed.to_string()
    } else {
        format!("{trimmed}.zip")
    }
}

fn is_already_compressed_ext(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "zip" | "gz" | "bz2" | "xz" | "7z" | "rar" | "jpg" | "jpeg" | "png" | "webp" | "gif"
            | "mp4" | "mkv" | "webm" | "mov" | "mp3" | "aac" | "ogg" | "flac" | "pdf"
    )
}

#[allow(clippy::too_many_arguments)]
fn add_file_to_zip(
    writer: &mut ZipWriter<Cursor<Vec<u8>>>,
    root_canon: &Path,
    base_dir: &Path,
    file_path: &Path,
    rules: &ScanRules,
    share: &SharedFolder,
    profile: Option<&AccessProfile>,
    added: &mut HashSet<String>,
) -> usize {
    if share.is_path_hidden(root_canon, file_path, rules, profile) {
        return 0;
    }
    let rel_posix = to_posix_rel(root_canon, file_path);
    if !share.is_download_allowed_for(&rel_posix, profile) {
        return 0;
    }
    let zip_name = file_path
        .strip_prefix(base_dir)
        .ok()
        .map(|p| {
            p.components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            file_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "archivo".to_string())
        });
    if !added.insert(zip_name.clone()) {
        return 0;
    }
    let Ok(bytes) = fs::read(file_path) else {
        return 0;
    };
    let method = if is_already_compressed_ext(file_path) {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    };
    let opts = SimpleFileOptions::default().compression_method(method);
    if writer.start_file(&zip_name, opts).is_ok() && writer.write_all(&bytes).is_ok() {
        1
    } else {
        0
    }
}

#[allow(clippy::too_many_arguments)]
fn add_dir_to_zip(
    writer: &mut ZipWriter<Cursor<Vec<u8>>>,
    root_canon: &Path,
    base_dir: &Path,
    dir_path: &Path,
    rules: &ScanRules,
    share: &SharedFolder,
    profile: Option<&AccessProfile>,
    added: &mut HashSet<String>,
) -> usize {
    let Ok(rd) = fs::read_dir(dir_path) else {
        return 0;
    };
    let mut entries: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .filter(|e| !e.file_type().map(|ft| ft.is_symlink()).unwrap_or(true))
        .map(|e| e.path())
        .collect();
    entries.sort();

    let mut count = 0usize;
    for entry in entries {
        if share.is_path_hidden(root_canon, &entry, rules, profile) {
            continue;
        }
        if entry.is_dir() {
            count += add_dir_to_zip(writer, root_canon, base_dir, &entry, rules, share, profile, added);
        } else if entry.is_file() {
            count += add_file_to_zip(writer, root_canon, base_dir, &entry, rules, share, profile, added);
        }
    }
    count
}

fn build_zip_bytes(
    root_canon: &Path,
    base_dir: &Path,
    targets: &[PathBuf],
    rules: &ScanRules,
    share: &SharedFolder,
    profile: Option<&AccessProfile>,
) -> Result<(Vec<u8>, usize)> {
    let cursor = Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(cursor);
    let mut added = HashSet::new();
    let mut count = 0usize;

    for target in targets {
        if target != root_canon && share.is_path_hidden(root_canon, target, rules, profile) {
            continue;
        }
        if target.is_dir() {
            count += add_dir_to_zip(&mut writer, root_canon, base_dir, target, rules, share, profile, &mut added);
        } else if target.is_file() {
            count += add_file_to_zip(&mut writer, root_canon, base_dir, target, rules, share, profile, &mut added);
        }
    }

    let cursor = writer.finish()?;
    Ok((cursor.into_inner(), count))
}

fn make_zip_response(bytes: Vec<u8>, filename: &str) -> Response {
    let safe_name = sanitize_zip_filename(filename);
    let disp = format!("attachment; filename=\"{safe_name}\"");
    let mut resp = Response::new(Body::from(bytes));
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    if let Ok(v) = HeaderValue::from_str(&disp) {
        resp.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    resp
}

async fn serve_zip_folder(
    state: &AppState,
    session: &str,
    token: &str,
    rel_path: &str,
    headers: &HeaderMap,
    query_user: &str,
    query_key: &str,
) -> Response {
    let quser = if query_user.trim().is_empty() {
        None
    } else {
        Some(query_user.trim())
    };
    let qkey = if query_key.is_empty() {
        None
    } else {
        Some(query_key)
    };
    let (share, root_canon, profile) =
        match resolve_share_and_auth(state, session, token, headers, quser, qkey) {
            AuthOutcome::Allowed {
                share,
                root_canon,
                profile,
                ..
            } => (share, root_canon, profile),
            AuthOutcome::NeedPassword { .. } => {
                return (StatusCode::UNAUTHORIZED, "Contraseña requerida.").into_response();
            }
            AuthOutcome::Forbidden => {
                return (StatusCode::FORBIDDEN, "Sesión o token inválido o expirado.")
                    .into_response();
            }
        };

    let target = if rel_path.is_empty() {
        root_canon.clone()
    } else {
        match safe_resolve(&root_canon, rel_path) {
            Some(p) => p,
            None => return (StatusCode::FORBIDDEN, "Acceso denegado.").into_response(),
        }
    };
    let rel_posix = to_posix_rel(&root_canon, &target);
    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    if !target.is_dir()
        || (target != root_canon
            && share.is_path_hidden(&root_canon, &target, &rules, profile.as_deref()))
    {
        return (StatusCode::NOT_FOUND, "Carpeta no encontrada.").into_response();
    }
    if !share.is_download_allowed_for(&rel_posix, profile.as_deref()) {
        return (
            StatusCode::FORBIDDEN,
            "La descarga de esta carpeta está desactivada.",
        )
            .into_response();
    }

    let _ = state.log_tx.send(ServerLogEvent::Request(format!(
        "[{session}] GET /zip/{rel_posix}"
    )));

    let zip_name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "carpeta".to_string());
    let base_dir = target.clone();
    let targets = vec![target];

    let built = tokio::task::spawn_blocking(move || {
        build_zip_bytes(
            &root_canon,
            &base_dir,
            &targets,
            &rules,
            &share,
            profile.as_deref(),
        )
    })
    .await;

    match built {
        Ok(Ok((bytes, count))) if count > 0 => make_zip_response(bytes, &zip_name),
        Ok(Ok(_)) => (
            StatusCode::NOT_FOUND,
            "La carpeta no contiene archivos descargables.",
        )
            .into_response(),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "No se pudo generar el archivo ZIP.",
        )
            .into_response(),
    }
}

async fn download_zip_selected(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
    body: String,
) -> Response {
    let quser = if q.user.trim().is_empty() {
        None
    } else {
        Some(q.user.trim())
    };
    let qkey = if q.key.is_empty() {
        None
    } else {
        Some(q.key.as_str())
    };
    let (share, root_canon, profile) =
        match resolve_share_and_auth(&state, &session, &token, &headers, quser, qkey) {
            AuthOutcome::Allowed {
                share,
                root_canon,
                profile,
                ..
            } => (share, root_canon, profile),
            AuthOutcome::NeedPassword { .. } => {
                return (StatusCode::UNAUTHORIZED, "Contraseña requerida.").into_response();
            }
            AuthOutcome::Forbidden => {
                return (StatusCode::FORBIDDEN, "Sesión o token inválido o expirado.")
                    .into_response();
            }
        };

    let mut dir_rel = String::new();
    let mut raw_paths: Vec<String> = Vec::new();
    for pair in body.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let key = decode_form_component(k);
            let val = decode_form_component(v);
            if key == "paths" && !val.is_empty() {
                raw_paths.push(val);
            } else if key == "dir" {
                dir_rel = val;
            }
        }
    }

    if raw_paths.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            "No se seleccionaron archivos ni carpetas.",
        )
            .into_response();
    }

    let base_dir = if dir_rel.is_empty() {
        root_canon.clone()
    } else {
        safe_resolve(&root_canon, &dir_rel)
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| root_canon.clone())
    };

    let mut targets = Vec::new();
    for rel in &raw_paths {
        if let Some(p) = safe_resolve(&root_canon, rel) {
            if p.exists() {
                targets.push(p);
            }
        }
    }
    if targets.is_empty() {
        return (StatusCode::NOT_FOUND, "No se encontraron los elementos seleccionados.")
            .into_response();
    }

    let _ = state.log_tx.send(ServerLogEvent::Request(format!(
        "[{session}] POST /zip-selected ({} elementos)",
        targets.len()
    )));

    let zip_name = if targets.len() == 1 {
        targets[0]
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "seleccion".to_string())
    } else {
        base_dir
            .file_name()
            .map(|n| format!("{}-seleccion", n.to_string_lossy()))
            .unwrap_or_else(|| "seleccion".to_string())
    };

    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    let built = tokio::task::spawn_blocking(move || {
        build_zip_bytes(
            &root_canon,
            &base_dir,
            &targets,
            &rules,
            &share,
            profile.as_deref(),
        )
    })
    .await;

    match built {
        Ok(Ok((bytes, count))) if count > 0 => make_zip_response(bytes, &zip_name),
        Ok(Ok(_)) => (
            StatusCode::FORBIDDEN,
            "Ninguno de los elementos seleccionados tiene permiso de descarga.",
        )
            .into_response(),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "No se pudo generar el archivo ZIP.",
        )
            .into_response(),
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

const LUCIDE_DOWNLOAD_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M12 15V3'/><path d='M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4'/><path d='m7 10 5 5 5-5'/></svg>";
const LUCIDE_CHECK_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><rect width='18' height='18' x='3' y='3' rx='2'/><path d='m9 12 2 2 4-4'/></svg>";

const STYLE: &str = r#"
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<style>
  *, *::before, *::after { box-sizing: border-box; }
  html { -webkit-text-size-adjust: 100%; }
  body { font-family: system-ui, -apple-system, sans-serif; background: #121212; color: #f3f0ef; max-width: 1000px; margin: 0 auto; padding: 24px; overflow-x: clip; }
  a { color: #60a5fa; text-decoration: none; }
  a:hover { text-decoration: underline; }
  .header { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; border-bottom: 1px solid #313030; padding-bottom: 16px; margin-bottom: 20px; }
  .header > div { min-width: 0; max-width: 100%; }
  .header h2 { margin: 6px 0 0 0; font-size: clamp(18px, 4.5vw, 24px); line-height: 1.25; overflow-wrap: anywhere; word-break: break-word; }
  .header-meta { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; }
  .header-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .btn { background: #3b82f6; color: #fff; padding: 10px 14px; border-radius: 8px; font-weight: 600; font-size: 14px; display: inline-flex; align-items: center; justify-content: center; gap: 8px; border: none; cursor: pointer; text-align: center; }
  .btn:hover { background: #2563eb; text-decoration: none; }
  .btn:disabled { opacity: 0.45; cursor: not-allowed; }
  .btn svg, .btn-sec svg { width: 16px; height: 16px; flex-shrink: 0; }
  .btn-sec { background: #262626; color: #f3f0ef; padding: 10px 14px; border-radius: 8px; font-weight: 600; font-size: 14px; display: inline-flex; align-items: center; justify-content: center; gap: 8px; border: 1px solid #313030; cursor: pointer; text-align: center; }
  .btn-sec:hover { background: #313030; text-decoration: none; }
  .dl-mobile { display: none; margin-top: 16px; }
  .dl-mobile .btn { width: 100%; padding: 12px 14px; font-size: 15px; }
  .badge { display: inline-block; font-size: 12px; padding: 2px 8px; border-radius: 999px; background: #262626; border: 1px solid #313030; color: #adabaa; white-space: nowrap; }
  .list { list-style: none; padding: 0; margin: 0; border: 1px solid #313030; border-radius: 10px; overflow: hidden; background: #1e1e1e; }
  .list li { padding: 11px 14px; border-bottom: 1px solid #262626; display: flex; justify-content: space-between; align-items: center; gap: 10px; }
  .list li:last-child { border-bottom: none; }
  .list li:hover { background: #262626; }
  .list li a { flex: 1; min-width: 0; overflow-wrap: anywhere; word-break: break-word; line-height: 1.35; }
  .list li .meta { flex-shrink: 0; white-space: nowrap; }
  .list li.selectable { -webkit-touch-callout: none; }
  .sel-cb { display: none; width: 18px; height: 18px; accent-color: #3b82f6; cursor: pointer; flex-shrink: 0; margin: 0; }
  body.select-mode .list li.selectable { cursor: pointer; user-select: none; -webkit-user-select: none; }
  body.select-mode .sel-cb { display: inline-block; }
  body.select-mode .list li.selected { background: rgba(59, 130, 246, 0.16); }
  body.select-mode .list li.selected:hover { background: rgba(59, 130, 246, 0.24); }
  .sel-bar { display: none; position: sticky; bottom: 0; margin-top: 16px; padding: 12px 14px; background: #181818; border: 1px solid #313030; border-radius: 10px; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap; z-index: 20; box-shadow: 0 -4px 18px rgba(0,0,0,0.45); }
  body.select-mode .sel-bar { display: flex; }
  .sel-bar-info { font-size: 14px; font-weight: 600; color: #f3f0ef; }
  .sel-bar-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  pre { background: #181818; border: 1px solid #313030; padding: 16px; border-radius: 10px; overflow-x: auto; -webkit-overflow-scrolling: touch; font-size: 13px; line-height: 1.5; margin: 0; tab-size: 4; }
  .preview-box { background: #181818; border: 1px solid #313030; border-radius: 10px; padding: 16px; text-align: center; }
  .preview-box img { max-width: 100%; max-height: 75vh; border-radius: 6px; }
  .preview-box video { width: 100%; max-height: 75vh; border-radius: 6px; background: #000; }
  .preview-box audio { width: 100%; max-width: 600px; }
  .preview-box iframe { width: 100%; height: 80vh; border: none; border-radius: 6px; background: #fff; }
  .meta { color: #adabaa; font-size: 13px; }
  .login-card { width: 100%; max-width: 380px; margin: 72px auto; background: #1e1e1e; border: 1px solid #313030; border-radius: 10px; padding: 24px; }
  .login-card input { width: 100%; padding: 10px 12px; border-radius: 8px; border: 1px solid #313030; background: #121212; color: #f3f0ef; margin: 12px 0; font-size: 14px; }
  .err { color: #ff8982; font-size: 13px; margin-bottom: 8px; }
  @media (max-width: 640px) {
    body { padding: 14px; }
    body.file-view, body.dir-view { min-height: 100vh; min-height: 100dvh; display: flex; flex-direction: column; padding-bottom: 0; }
    .header { flex-direction: column; align-items: stretch; gap: 12px; padding-bottom: 14px; margin-bottom: 16px; flex-shrink: 0; }
    .header-actions { width: 100%; }
    .header .btn, .header .btn-sec { width: 100%; padding: 11px 14px; font-size: 15px; }
    .dl-desktop, .sel-toggle-desktop { display: none; }
    .dl-mobile { display: block; position: sticky; bottom: 0; margin-top: auto; margin-left: -14px; margin-right: -14px; padding: 12px 14px calc(14px + env(safe-area-inset-bottom, 0px)); background: #121212; border-top: 1px solid #262626; z-index: 10; }
    body.select-mode .dl-mobile { display: none; }
    .sel-bar { margin-top: auto; margin-left: -14px; margin-right: -14px; border-radius: 0; border-left: none; border-right: none; border-bottom: none; padding: 12px 14px calc(14px + env(safe-area-inset-bottom, 0px)); background: #121212; border-top: 1px solid #262626; flex-direction: column; align-items: stretch; gap: 10px; }
    .sel-bar-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
    .sel-bar-actions { width: 100%; }
    .sel-bar-actions .btn { flex: 1; padding: 12px 14px; font-size: 15px; }
    .sel-bar-actions .btn-sec { padding: 11px 12px; font-size: 14px; }
    .list { margin-bottom: 14px; }
    .list li { padding: 13px 14px; font-size: 15px; }
    .list li .meta { font-size: 12px; }
    pre { padding: 12px; font-size: 12.5px; line-height: 1.55; flex: 1; margin-bottom: 14px; white-space: pre-wrap; overflow-wrap: anywhere; word-break: break-word; overflow-x: hidden; overflow-y: auto; }
    .preview-box { padding: 10px; margin-bottom: 14px; }
    .preview-box iframe { height: 70vh; }
    .login-card { margin: 24px auto; padding: 20px; }
    .login-card input, .login-card .btn-sec, .user-btn { font-size: 16px; padding: 12px; }
  }
</style>
"#;

fn render_login_page(share: &SharedFolder, next_url: &str, wrong: bool) -> Html<String> {
    let err_html = if wrong {
        "<div class='err'>Credenciales incorrectas. Intenta de nuevo.</div>"
    } else {
        ""
    };
    let prefix = share.base_prefix();
    let next_esc = html_escape(next_url);
    let global_pw_html = if share.global_has_password() {
        "<input type='password' name='password' placeholder='Contraseña global' autofocus required />"
    } else {
        "<div class='meta' style='margin:10px 0 14px 0;'>Acceso global sin contraseña.</div>"
    };

    let has_list = share.multi_user && share.show_user_list && !share.passwords.is_empty();
    let mut user_buttons_html = String::new();
    if has_list {
        for p in &share.passwords {
            let lbl_esc = html_escape(&p.label);
            let id_esc = html_escape(&p.id);
            let req_u = if p.require_username { "1" } else { "0" };
            let req_p = if p.require_password { "1" } else { "0" };
            user_buttons_html.push_str(&format!(
                "<button type='button' class='user-btn' onclick=\"selectUser('{id_esc}', '{lbl_esc}', {req_u}, {req_p})\">👤 {lbl_esc}</button>"
            ));
        }
    }

    let switch_btn_html = if share.multi_user {
        let target_fn = if has_list {
            "showView('list')"
        } else {
            "showView('other')"
        };
        format!(
            "<button type='button' class='btn-sec' style='width:100%;margin-top:10px;' onclick=\"{target_fn}\">Cambiar de usuario</button>"
        )
    } else {
        String::new()
    };

    let back_to_global_btn = if share.global_access_enabled {
        "<button type='button' class='btn-sec' style='width:100%;margin-top:6px;' onclick=\"showView('global')\">Volver a Global</button>"
    } else {
        ""
    };
    let back_from_other_btn = if has_list {
        "<button type='button' class='btn-sec' style='width:100%;margin-top:8px;' onclick=\"showView('list')\">Volver a la lista</button>"
    } else if share.global_access_enabled {
        "<button type='button' class='btn-sec' style='width:100%;margin-top:8px;' onclick=\"showView('global')\">Volver a Global</button>"
    } else {
        ""
    };

    // Campos de "Otro usuario": si todos los usuarios usan solo username o solo contraseña, mostrar solo el necesario
    let any_req_user = share.passwords.iter().any(|p| p.require_username);
    let any_req_pass = share.passwords.iter().any(|p| p.require_password);
    let show_other_user = any_req_user || (!any_req_user && !any_req_pass);
    let show_other_pass = any_req_pass || (!any_req_user && !any_req_pass);
    let other_user_input = if show_other_user {
        let ph = if any_req_pass { "Username (si aplica)" } else { "Username" };
        format!("<input type='text' name='username' placeholder='{ph}' autofocus />")
    } else {
        String::new()
    };
    let other_pass_input = if show_other_pass {
        let ph = if any_req_user { "Contraseña (si aplica)" } else { "Contraseña" };
        let af = if show_other_user { "" } else { "autofocus" };
        format!("<input type='password' name='password' placeholder='{ph}' {af} />")
    } else {
        String::new()
    };

    let initial_view = if share.global_access_enabled {
        "global"
    } else if has_list {
        "list"
    } else {
        "other"
    };
    let cls_global = if initial_view == "global" { "" } else { "hidden" };
    let cls_list = if initial_view == "list" { "" } else { "hidden" };
    let cls_other = if initial_view == "other" { "" } else { "hidden" };

    Html(format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>Acceso — {}</title>{STYLE}\
         <style>\
           .btn-sec {{ background:#262626; color:#f3f0ef; padding:10px 14px; border-radius:8px; font-weight:600; font-size:13px; border:1px solid #313030; cursor:pointer; }}\
           .btn-sec:hover {{ background:#313030; }}\
           .user-btn {{ width:100%; text-align:left; background:#181818; color:#f3f0ef; padding:10px 12px; border-radius:8px; border:1px solid #313030; cursor:pointer; margin:6px 0; font-size:14px; }}\
           .user-btn:hover {{ background:#262626; border-color:#3b82f6; }}\
           .hidden {{ display:none; }}\
         </style></head><body>\
         <div class='login-card'>\
           <h2 style='margin:0 0 6px 0;'>{}</h2>\
           {err_html}\
           <div id='view-global' class='{cls_global}'>\
             <div class='meta'>Acceso por defecto: <strong>Global</strong></div>\
             <form method='POST' action='{prefix}/auth'>\
               <input type='hidden' name='mode' value='global' />\
               <input type='hidden' name='next' value='{next_esc}' />\
               {global_pw_html}\
               <button class='btn' type='submit' style='width:100%;'>Entrar como Global</button>\
             </form>\
             {switch_btn_html}\
           </div>\
           <div id='view-list' class='{cls_list}'>\
             <div class='meta' style='margin-bottom:8px;'>Selecciona un usuario:</div>\
             {user_buttons_html}\
             <button type='button' class='btn-sec' style='width:100%;margin-top:8px;' onclick=\"showView('other')\">Otro usuario</button>\
             {back_to_global_btn}\
           </div>\
           <div id='view-selected' class='hidden'>\
             <div class='meta'>Iniciar sesión como <strong id='sel-label'></strong></div>\
             <form method='POST' action='{prefix}/auth'>\
               <input type='hidden' name='mode' value='profile' />\
               <input type='hidden' name='profile_id' id='sel-id' value='' />\
               <input type='hidden' name='next' value='{next_esc}' />\
               <input type='text' name='username' id='sel-user' placeholder='Username' />\
               <input type='password' name='password' id='sel-pass' placeholder='Contraseña' />\
               <button class='btn' type='submit' style='width:100%;'>Entrar</button>\
             </form>\
             <button type='button' class='btn-sec' style='width:100%;margin-top:8px;' onclick=\"showView('list')\">Volver a la lista</button>\
           </div>\
           <div id='view-other' class='{cls_other}'>\
             <div class='meta'>Ingresa tus credenciales de acceso:</div>\
             <form method='POST' action='{prefix}/auth'>\
               <input type='hidden' name='mode' value='other' />\
               <input type='hidden' name='next' value='{next_esc}' />\
               {other_user_input}\
               {other_pass_input}\
               <button class='btn' type='submit' style='width:100%;'>Entrar</button>\
             </form>\
             {back_from_other_btn}\
           </div>\
         </div>\
         <script>\
           function showView(v) {{\
             ['global','list','selected','other'].forEach(function(k) {{\
               var el = document.getElementById('view-' + k);\
               if (el) el.className = (k === v) ? '' : 'hidden';\
             }});\
           }}\
           function selectUser(id, lbl, reqU, reqP) {{\
             document.getElementById('sel-id').value = id;\
             document.getElementById('sel-label').textContent = lbl;\
             var iu = document.getElementById('sel-user');\
             var ip = document.getElementById('sel-pass');\
             iu.style.display = reqU ? 'block' : 'none';\
             iu.required = !!reqU;\
             iu.value = '';\
             ip.style.display = reqP ? 'block' : 'none';\
             ip.required = !!reqP;\
             ip.value = '';\
             showView('selected');\
           }}\
         </script>\
         </body></html>",
        html_escape(&share.session_name),
        html_escape(&share.session_name),
    ))
}

fn render_browse(
    state: &AppState,
    session: &str,
    token: &str,
    rel_path: &str,
    headers: &HeaderMap,
    query_user: &str,
    query_key: &str,
) -> Response {
    let quser = if query_user.trim().is_empty() {
        None
    } else {
        Some(query_user.trim())
    };
    let qkey = if query_key.is_empty() {
        None
    } else {
        Some(query_key)
    };
    let (share, root_canon, profile, used_query_user, used_query_key) =
        match resolve_share_and_auth(state, session, token, headers, quser, qkey) {
            AuthOutcome::Allowed {
                share,
                root_canon,
                profile,
                used_query_user,
                used_query_key,
            } => (share, root_canon, profile, used_query_user, used_query_key),
            AuthOutcome::NeedPassword {
                share,
                wrong_attempt,
            } => {
                let next = if rel_path.is_empty() {
                    format!("{}/", share.base_prefix())
                } else {
                    format!("{}/browse/{}", share.base_prefix(), encode_path_segments(rel_path))
                };
                return render_login_page(&share, &next, wrong_attempt).into_response();
            }
            AuthOutcome::Forbidden => {
                return (StatusCode::FORBIDDEN, "Sesión o token inválido o expirado.")
                    .into_response();
            }
        };

    let _ = state.log_tx.send(ServerLogEvent::Request(format!(
        "[{session}] GET /browse/{rel_path}"
    )));

    let target = if rel_path.is_empty() {
        root_canon.clone()
    } else {
        match safe_resolve(&root_canon, rel_path) {
            Some(p) => p,
            None => return (StatusCode::FORBIDDEN, "Acceso denegado.").into_response(),
        }
    };

    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    let rel_posix = to_posix_rel(&root_canon, &target);
    if !target.exists()
        || (target != root_canon
            && share.is_path_hidden(&root_canon, &target, &rules, profile.as_deref()))
    {
        return (StatusCode::NOT_FOUND, "Ruta no encontrada.").into_response();
    }

    let root_name = root_canon
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "Carpeta".to_string());
    let base_prefix = share.base_prefix();
    let rel_display = if rel_posix.is_empty() {
        "/".to_string()
    } else {
        format!("/{rel_posix}")
    };

    let key_suffix_q = match (&used_query_user, &used_query_key) {
        (Some(u), Some(k)) => format!(
            "user={}&key={}",
            urlencoding::encode(u),
            urlencoding::encode(k)
        ),
        (None, Some(k)) => format!("key={}", urlencoding::encode(k)),
        _ => String::new(),
    };
    let key_q_only = if key_suffix_q.is_empty() {
        String::new()
    } else {
        format!("?{key_suffix_q}")
    };
    let bundle_url = match (rel_posix.is_empty(), key_suffix_q.is_empty()) {
        (true, true) => format!("{base_prefix}/bundle.txt"),
        (true, false) => format!("{base_prefix}/bundle.txt?{key_suffix_q}"),
        (false, true) => format!("{base_prefix}/bundle.txt?dir={}", urlencoding::encode(&rel_posix)),
        (false, false) => format!(
            "{base_prefix}/bundle.txt?dir={}&{key_suffix_q}",
            urlencoding::encode(&rel_posix)
        ),
    };

    let logout_html = if let Some(ref p) = profile {
        format!(
            " <span class='badge'>👤 {}</span> <a class='meta' style='margin-left:8px;' href='{base_prefix}/login'>Cambiar usuario</a> <a class='meta' style='margin-left:8px;' href='{base_prefix}/logout'>Salir</a>",
            html_escape(&p.label)
        )
    } else if share.multi_user {
        format!(
            " <span class='badge'>🌐 Global</span> <a class='meta' style='margin-left:8px;' href='{base_prefix}/login'>Cambiar usuario</a>"
        )
    } else if share.global_has_password() {
        format!(
            " <span class='badge'>🌐 Global</span> <a class='meta' style='margin-left:8px;' href='{base_prefix}/logout'>Salir</a>"
        )
    } else {
        String::new()
    };

    if target.is_file() {
        let allow_dl = share.is_download_allowed_for(&rel_posix, profile.as_deref());
        let parent_rel = target
            .parent()
            .map(|p| to_posix_rel(&root_canon, p))
            .unwrap_or_default();
        let back_url = if parent_rel.is_empty() {
            format!("{base_prefix}/{key_q_only}")
        } else {
            format!(
                "{base_prefix}/browse/{}{key_q_only}",
                encode_path_segments(&parent_rel)
            )
        };
        let encoded_rel = encode_path_segments(&rel_posix);
        let view_url = format!("{base_prefix}/view/{encoded_rel}{key_q_only}");
        let raw_url = format!("{base_prefix}/raw/{encoded_rel}{key_q_only}");
        let ext = target
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let fname = target
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();

        let content_html = if IMAGE_EXTS.contains(&ext.as_str()) {
            format!(
                "<div class='preview-box'><img src='{view_url}' alt='{}' /></div>",
                html_escape(&fname)
            )
        } else if VIDEO_EXTS.contains(&ext.as_str()) {
            let nodl = if allow_dl { "" } else { "nodownload" };
            format!(
                "<div class='preview-box'><video controls preload='metadata' controlsList='{nodl}'><source src='{view_url}' /></video></div>"
            )
        } else if AUDIO_EXTS.contains(&ext.as_str()) {
            let nodl = if allow_dl { "" } else { "nodownload" };
            format!(
                "<div class='preview-box'><audio controls preload='metadata' controlsList='{nodl}'><source src='{view_url}' /></audio></div>"
            )
        } else if PDF_EXTS.contains(&ext.as_str()) {
            let tb = if allow_dl { 1 } else { 0 };
            format!("<div class='preview-box'><iframe src='{view_url}#toolbar={tb}'></iframe></div>")
        } else if DESIGN_EXTS.contains(&ext.as_str()) {
            if ext == "ai" {
                let tb = if allow_dl { 1 } else { 0 };
                format!(
                    "<div class='preview-box'><p class='meta'>Vista previa .ai:</p><iframe src='{view_url}#toolbar={tb}'></iframe></div>"
                )
            } else {
                let hint = if allow_dl {
                    format!(" Puedes <a href='{raw_url}'>descargarlo aquí</a>.")
                } else {
                    " Las descargas están desactivadas.".to_string()
                };
                format!(
                    "<div class='preview-box'><p class='meta'>Formato propietario <strong>.{}</strong>.{hint}</p></div>",
                    html_escape(&ext)
                )
            }
        } else if rules.is_readable_text(&target) {
            let text = fs::read(&target)
                .map(|b| String::from_utf8_lossy(&b).to_string())
                .unwrap_or_default();
            format!("<pre><code>{}</code></pre>", html_escape(&text))
        } else {
            let hint = if allow_dl {
                format!(" Puedes <a href='{raw_url}'>descargarlo aquí</a>.")
            } else {
                " Las descargas están desactivadas.".to_string()
            };
            format!("<p class='meta'>Archivo binario o mayor al límite configurado.{hint}</p>")
        };

        let (dl_header_html, dl_mobile_html) = if allow_dl {
            let btn = format!(
                "<a class='btn' href='{raw_url}'>{LUCIDE_DOWNLOAD_SVG}<span>Descargar archivo</span></a>"
            );
            (
                format!("<div class='dl-desktop'>{btn}</div>"),
                format!("<div class='dl-mobile'>{btn}</div>"),
            )
        } else {
            (
                "<div><span class='badge'>Solo lectura</span></div>".to_string(),
                String::new(),
            )
        };

        return Html(format!(
            "<!doctype html><html><head><meta charset='utf-8'><title>{}</title>{STYLE}</head><body class='file-view'>\
             <div class='header'><div><div class='meta header-meta'><a href='{back_url}'>← Volver</a>{logout_html}</div>\
             <h2>{}</h2></div>{dl_header_html}</div>\
             {content_html}{dl_mobile_html}</body></html>",
            html_escape(&fname),
            html_escape(&rel_display)
        ))
        .into_response();
    }

    let mode_badge = if share.allow_downloads {
        "Lectura y descargas"
    } else {
        "Solo lectura"
    };

    let mut entries: Vec<PathBuf> = fs::read_dir(&target)
        .ok()
        .map(|rd| {
            rd.filter_map(|e| e.ok().map(|x| x.path()))
                .filter(|p| !share.is_path_hidden(&root_canon, p, &rules, profile.as_deref()))
                .collect()
        })
        .unwrap_or_default();

    entries.sort_by(|a, b| {
        b.is_dir().cmp(&a.is_dir()).then_with(|| {
            a.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase()
                .cmp(
                    &b.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_ascii_lowercase(),
                )
        })
    });

    let allow_dir_dl = share.is_download_allowed_for(&rel_posix, profile.as_deref());
    let mut downloadable_count = 0usize;

    let mut items_html = String::new();
    if target != root_canon {
        let parent_rel = target
            .parent()
            .map(|p| to_posix_rel(&root_canon, p))
            .unwrap_or_default();
        let up_url = if parent_rel.is_empty() {
            format!("{base_prefix}/{key_q_only}")
        } else {
            format!(
                "{base_prefix}/browse/{}{key_q_only}",
                encode_path_segments(&parent_rel)
            )
        };
        items_html.push_str(&format!(
            "<li><a href='{up_url}'>.. (subir un nivel)</a><span class='meta'>Carpeta</span></li>"
        ));
    }

    for entry in entries {
        let entry_rel_posix = to_posix_rel(&root_canon, &entry);
        let erel = encode_path_segments(&entry_rel_posix);
        let name = entry
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let can_dl = allow_dir_dl && share.is_download_allowed_for(&entry_rel_posix, profile.as_deref());
        let (li_attrs, cb_html) = if can_dl {
            downloadable_count += 1;
            (
                format!(" class='selectable' data-path='{}'", html_escape(&entry_rel_posix)),
                "<input type='checkbox' class='sel-cb' aria-label='Seleccionar' />".to_string(),
            )
        } else {
            (String::new(), String::new())
        };
        if entry.is_dir() {
            items_html.push_str(&format!(
                "<li{li_attrs}>{cb_html}<a href='{base_prefix}/browse/{erel}{key_q_only}'>📁 {}/</a><span class='meta'>Carpeta</span></li>",
                html_escape(&name)
            ));
        } else {
            let size_kb = fs::metadata(&entry)
                .map(|m| (m.len() / 1024).max(1))
                .unwrap_or(1);
            items_html.push_str(&format!(
                "<li{li_attrs}>{cb_html}<a href='{base_prefix}/browse/{erel}{key_q_only}'>📄 {}</a><span class='meta'>{size_kb} KB</span></li>",
                html_escape(&name)
            ));
        }
    }

    if items_html.is_empty() {
        items_html.push_str(
            "<li class='meta'>Carpeta vacía o sin archivos visibles para tu perfil.</li>",
        );
    }

    let zip_url = if rel_posix.is_empty() {
        format!("{base_prefix}/zip{key_q_only}")
    } else {
        format!(
            "{base_prefix}/zip/{}{key_q_only}",
            encode_path_segments(&rel_posix)
        )
    };
    let zip_selected_url = format!("{base_prefix}/zip-selected{key_q_only}");

    let (dir_actions_desktop, dir_dl_mobile, dir_select_footer) = if allow_dir_dl && downloadable_count > 0 {
        let dl_folder_btn = format!(
            "<a class='btn' href='{zip_url}'>{LUCIDE_DOWNLOAD_SVG}<span>Descargar carpeta</span></a>"
        );
        let desktop_btns = format!(
            "<div class='dl-desktop'>{dl_folder_btn}</div>\
             <button type='button' class='btn-sec sel-toggle-desktop' id='btn-toggle-select'>{LUCIDE_CHECK_SVG}<span>Seleccionar</span></button>"
        );
        let mobile_bar = format!("<div class='dl-mobile'>{dl_folder_btn}</div>");
        let sel_footer = format!(
            "<div class='sel-bar' id='sel-bar'>\
               <div class='sel-bar-top'><span class='sel-bar-info' id='sel-count'>0 seleccionados</span></div>\
               <div class='sel-bar-actions'>\
                 <button type='button' class='btn-sec' id='btn-sel-all'>Todo</button>\
                 <button type='button' class='btn-sec' id='btn-sel-cancel'>Cancelar</button>\
                 <button type='button' class='btn' id='btn-sel-zip' disabled>{LUCIDE_DOWNLOAD_SVG}<span id='btn-sel-zip-label'>Descargar ZIP</span></button>\
               </div>\
             </div>\
             <form id='zip-form' method='POST' action='{zip_selected_url}' style='display:none;'></form>\
             <script>\
             (function(){{\
               const currentDir = {dir_json};\
               const items = Array.from(document.querySelectorAll('li.selectable'));\
               const toggleBtn = document.getElementById('btn-toggle-select');\
               const countEl = document.getElementById('sel-count');\
               const allBtn = document.getElementById('btn-sel-all');\
               const cancelBtn = document.getElementById('btn-sel-cancel');\
               const zipBtn = document.getElementById('btn-sel-zip');\
               const zipLabel = document.getElementById('btn-sel-zip-label');\
               const form = document.getElementById('zip-form');\
               let suppressClick = false;\
               function getChecked(){{ return items.filter(li => li.querySelector('.sel-cb').checked); }}\
               function updateUI(){{\
                 const checked = getChecked();\
                 items.forEach(li => li.classList.toggle('selected', li.querySelector('.sel-cb').checked));\
                 const n = checked.length;\
                 countEl.textContent = n === 1 ? '1 seleccionado' : n + ' seleccionados';\
                 zipBtn.disabled = n === 0;\
                 zipLabel.textContent = n > 0 ? 'Descargar ZIP (' + n + ')' : 'Descargar ZIP';\
                 allBtn.textContent = (n === items.length && n > 0) ? 'Ninguno' : 'Todo';\
               }}\
               function setSelectMode(on){{\
                 document.body.classList.toggle('select-mode', on);\
                 if(toggleBtn){{ toggleBtn.querySelector('span').textContent = on ? 'Cancelar' : 'Seleccionar'; }}\
                 if(!on){{ items.forEach(li => {{ li.querySelector('.sel-cb').checked = false; }}); }}\
                 updateUI();\
               }}\
               if(toggleBtn){{ toggleBtn.addEventListener('click', () => setSelectMode(!document.body.classList.contains('select-mode'))); }}\
               cancelBtn.addEventListener('click', () => setSelectMode(false));\
               allBtn.addEventListener('click', () => {{\
                 const allChecked = getChecked().length === items.length;\
                 items.forEach(li => {{ li.querySelector('.sel-cb').checked = !allChecked; }});\
                 updateUI();\
               }});\
               zipBtn.addEventListener('click', () => {{\
                 const checked = getChecked();\
                 if(!checked.length) return;\
                 form.innerHTML = '';\
                 const d = document.createElement('input');\
                 d.type = 'hidden'; d.name = 'dir'; d.value = currentDir;\
                 form.appendChild(d);\
                 checked.forEach(li => {{\
                   const inp = document.createElement('input');\
                   inp.type = 'hidden'; inp.name = 'paths'; inp.value = li.dataset.path;\
                   form.appendChild(inp);\
                 }});\
                 form.submit();\
                 setSelectMode(false);\
               }});\
               items.forEach(li => {{\
                 const cb = li.querySelector('.sel-cb');\
                 let pressTimer = null, startX = 0, startY = 0;\
                 li.addEventListener('touchstart', (e) => {{\
                   if(document.body.classList.contains('select-mode') || e.touches.length !== 1) return;\
                   const t = e.touches[0];\
                   startX = t.clientX; startY = t.clientY;\
                   pressTimer = setTimeout(() => {{\
                     pressTimer = null;\
                     suppressClick = true;\
                     setSelectMode(true);\
                     cb.checked = true;\
                     updateUI();\
                     if(navigator.vibrate) navigator.vibrate(20);\
                     setTimeout(() => {{ suppressClick = false; }}, 350);\
                   }}, 450);\
                 }}, {{ passive: true }});\
                 li.addEventListener('touchmove', (e) => {{\
                   if(!pressTimer) return;\
                   const t = e.touches[0];\
                   if(Math.hypot(t.clientX - startX, t.clientY - startY) > 10){{ clearTimeout(pressTimer); pressTimer = null; }}\
                 }}, {{ passive: true }});\
                 const clearPress = () => {{ if(pressTimer){{ clearTimeout(pressTimer); pressTimer = null; }} }};\
                 li.addEventListener('touchend', clearPress);\
                 li.addEventListener('touchcancel', clearPress);\
                 li.addEventListener('contextmenu', (e) => {{\
                   if(pressTimer || suppressClick || document.body.classList.contains('select-mode')){{ e.preventDefault(); }}\
                 }});\
                 li.addEventListener('click', (e) => {{\
                   if(suppressClick){{ e.preventDefault(); return; }}\
                   if(!document.body.classList.contains('select-mode')) return;\
                   if(e.target !== cb){{ e.preventDefault(); cb.checked = !cb.checked; }}\
                   updateUI();\
                 }});\
               }});\
               document.addEventListener('keydown', (e) => {{\
                 if(e.key === 'Escape' && document.body.classList.contains('select-mode')){{ setSelectMode(false); }}\
               }});\
             }})();\
             </script>",
            dir_json = serde_json::to_string(&rel_posix).unwrap_or_else(|_| "\"\"".to_string())
        );
        (desktop_btns, mobile_bar, sel_footer)
    } else {
        (String::new(), String::new(), String::new())
    };

    Html(format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>{}</title>{STYLE}</head><body class='dir-view'>\
         <div class='header'><div><div class='meta header-meta'><span>Carpeta compartida: {}</span><span class='badge'>{mode_badge}</span>{logout_html}</div>\
         <h2>{}</h2></div>\
         <div class='header-actions'>{dir_actions_desktop}<a class='btn-sec' href='{bundle_url}' target='_blank'>Ver bundle.txt (para IA)</a></div></div>\
         <ul class='list'>{items_html}</ul>{dir_dl_mobile}{dir_select_footer}</body></html>",
        html_escape(&root_name),
        html_escape(&root_name),
        html_escape(&rel_display)
    ))
    .into_response()
}

fn encode_path_segments(rel_posix: &str) -> String {
    rel_posix
        .split('/')
        .map(|seg| urlencoding::encode(seg).into_owned())
        .collect::<Vec<_>>()
        .join("/")
}
