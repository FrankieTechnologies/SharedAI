use crate::core::scanner::{to_posix_rel, ScanRules};
use crate::core::server::ServerLogEvent;
use crate::core::shares::{ShareRegistry, SharedFolder};
use crate::core::sync::SyncServerRuntime;
use axum::body::Bytes;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::UNIX_EPOCH;
use tokio::sync::mpsc;

#[derive(Clone)]
struct SyncAppState {
    shares: ShareRegistry,
    rules: Arc<RwLock<ScanRules>>,
    runtime: Arc<SyncServerRuntime>,
    log_tx: mpsc::UnboundedSender<ServerLogEvent>,
}

pub fn sync_router(
    shares: ShareRegistry,
    rules: Arc<RwLock<ScanRules>>,
    runtime: Arc<SyncServerRuntime>,
    log_tx: mpsc::UnboundedSender<ServerLogEvent>,
) -> Router {
    let st = SyncAppState {
        shares,
        rules,
        runtime,
        log_tx,
    };
    Router::new()
        .route("/{session}/{token}/_sync/handshake", post(sync_handshake))
        .route(
            "/{session}/{token}/_sync/file",
            get(sync_get_file)
                .put(sync_put_file)
                .delete(sync_delete_file),
        )
        .route("/{session}/{token}/_sync/mkdir", post(sync_mkdir))
        .route("/{session}/{token}/_sync/rename", post(sync_rename))
        .with_state(st)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime_ms: u64,
}

#[derive(Deserialize)]
struct HandshakeReq {
    sync_token: String,
    #[serde(default)]
    password: String,
    client_id: String,
    #[serde(default)]
    computer_name: String,
    #[serde(default)]
    os: String,
}

#[derive(Serialize)]
struct HandshakeResp {
    ok: bool,
    share_name: String,
    read_only: bool,
    manifest: Vec<ManifestEntry>,
}

#[derive(Deserialize)]
struct FileQuery {
    path: String,
}

#[derive(Deserialize)]
struct RenameQuery {
    from: String,
    to: String,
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

fn extract_client_ip(headers: &HeaderMap) -> String {
    for key in ["cf-connecting-ip", "x-real-ip", "x-forwarded-for"] {
        if let Some(val) = headers.get(key).and_then(|v| v.to_str().ok()) {
            let first = val.split(',').next().unwrap_or("").trim();
            if !first.is_empty() {
                return first.to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

fn verify_sync_auth(
    st: &SyncAppState,
    session: &str,
    secret_token: &str,
    sync_token: &str,
    password: &str,
    client_id: &str,
) -> Result<(SharedFolder, PathBuf), Response> {
    let guard = st.shares.read().unwrap_or_else(|e| e.into_inner());
    let Some(share) = guard
        .iter()
        .find(|s| s.active && s.session_name == session && s.secret_token == secret_token)
        .cloned()
    else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Shared no encontrado o inactivo." })),
        )
            .into_response());
    };
    drop(guard);

    if !share.sync_enabled {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "La sincronización está desactivada en este shared." })),
        )
            .into_response());
    }

    if share.sync_token.trim().is_empty() || !ct_eq(sync_token.trim(), share.sync_token.trim()) {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Token de sincronización inválido o regenerado." })),
        )
            .into_response());
    }

    if !client_id.is_empty() && st.runtime.is_revoked(&share.id, client_id) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "El acceso de este dispositivo fue revocado." })),
        )
            .into_response());
    }

    if share.sync_has_password() && !ct_eq(password, share.sync_password.trim()) {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Contraseña de sincronización requerida o incorrecta." })),
        )
            .into_response());
    }

    let Ok(root_canon) = fs::canonicalize(&share.root_dir) else {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "No se pudo acceder a la carpeta raíz." })),
        )
            .into_response());
    };

    Ok((share, root_canon))
}

fn verify_header_auth(
    st: &SyncAppState,
    session: &str,
    secret_token: &str,
    headers: &HeaderMap,
) -> Result<(SharedFolder, PathBuf), Response> {
    let sync_token = headers
        .get("x-sync-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let password = headers
        .get("x-sync-password")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let client_id = headers
        .get("x-sync-client")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    verify_sync_auth(st, session, secret_token, sync_token, password, client_id)
}

fn has_git_component(path: &Path) -> bool {
    path.components().any(|c| {
        matches!(c, Component::Normal(os) if os.to_string_lossy().eq_ignore_ascii_case(".git"))
    })
}

fn build_sync_manifest(
    root_canon: &Path,
    share: &SharedFolder,
    rules: &ScanRules,
) -> Vec<ManifestEntry> {
    let mut out = Vec::new();
    fn walk(
        root: &Path,
        dir: &Path,
        mount_prefix: Option<&str>,
        share: &SharedFolder,
        rules: &ScanRules,
        out: &mut Vec<ManifestEntry>,
    ) {
        if out.len() >= 10_000 {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd
            .filter_map(|e| e.ok())
            .filter(|e| !e.file_type().map(|ft| ft.is_symlink()).unwrap_or(true))
            .map(|e| e.path())
            .collect();
        entries.sort();

        for entry in entries {
            if out.len() >= 10_000 {
                break;
            }
            let sub_rel = to_posix_rel(root, &entry);
            if sub_rel.is_empty() {
                continue;
            }
            let rel = match mount_prefix {
                Some(mp) => format!("{mp}/{sub_rel}"),
                None => sub_rel,
            };
            if share.is_sync_virtual_path_hidden(&rel, root, &entry, rules) {
                continue;
            }
            let Ok(md) = fs::metadata(&entry) else {
                continue;
            };
            let mtime_ms = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            if md.is_dir() {
                out.push(ManifestEntry {
                    path: rel,
                    is_dir: true,
                    size: 0,
                    mtime_ms,
                });
                walk(root, &entry, mount_prefix, share, rules, out);
            } else if md.is_file() {
                out.push(ManifestEntry {
                    path: rel,
                    is_dir: false,
                    size: md.len(),
                    mtime_ms,
                });
            }
        }
    }
    if share.is_multi_root() {
        for (mount_name, mount_dir) in share.mounted_roots() {
            if out.len() >= 10_000 {
                break;
            }
            let Ok(rc) = fs::canonicalize(&mount_dir) else {
                continue;
            };
            if share.is_sync_virtual_path_hidden(&mount_name, &rc, &rc, rules) {
                continue;
            }
            let mtime_ms = fs::metadata(&rc)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            out.push(ManifestEntry {
                path: mount_name.clone(),
                is_dir: true,
                size: 0,
                mtime_ms,
            });
            walk(&rc, &rc, Some(&mount_name), share, rules, &mut out);
        }
    } else {
        walk(root_canon, root_canon, None, share, rules, &mut out);
    }
    out
}

async fn sync_handshake(
    State(st): State<SyncAppState>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Json(req): Json<HandshakeReq>,
) -> Response {
    let (share, root_canon) = match verify_sync_auth(
        &st,
        &session,
        &token,
        &req.sync_token,
        &req.password,
        &req.client_id,
    ) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let ip = extract_client_ip(&headers);
    let comp = if req.computer_name.trim().is_empty() {
        "Equipo remoto"
    } else {
        req.computer_name.trim()
    };
    let os = if req.os.trim().is_empty() {
        "Desconocido"
    } else {
        req.os.trim()
    };

    if let Some(public_ip) = st
        .runtime
        .register_or_touch(&share.id, &req.client_id, comp, &ip, os)
    {
        let rt_clone = st.runtime.clone();
        tokio::spawn(async move {
            let loc = resolve_geo_ip(&public_ip).await;
            rt_clone.set_geo_location(&public_ip, loc);
        });
    }

    let rules = st.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    let share_clone = share.clone();
    let manifest = tokio::task::spawn_blocking(move || {
        build_sync_manifest(&root_canon, &share_clone, &rules)
    })
    .await
    .unwrap_or_default();

    Json(HandshakeResp {
        ok: true,
        share_name: share.session_name,
        read_only: share.sync_read_only,
        manifest,
    })
    .into_response()
}

async fn resolve_geo_ip(ip: &str) -> String {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()
    {
        Ok(c) => c,
        Err(_) => return "Internet".to_string(),
    };
    let url = format!("https://ipwho.is/{ip}");
    let Ok(resp) = client.get(&url).send().await else {
        return "Internet".to_string();
    };
    let Ok(val) = resp.json::<serde_json::Value>().await else {
        return "Internet".to_string();
    };
    let city = val.get("city").and_then(|v| v.as_str()).unwrap_or("");
    let country = val.get("country").and_then(|v| v.as_str()).unwrap_or("");
    match (city.is_empty(), country.is_empty()) {
        (false, false) => format!("{city}, {country}"),
        (true, false) => country.to_string(),
        _ => "Internet".to_string(),
    }
}

async fn sync_get_file(
    State(st): State<SyncAppState>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<FileQuery>,
) -> Response {
    let (share, _root_canon) = match verify_header_auth(&st, &session, &token, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let Some((rel_posix, root_canon, target)) = share.resolve_virtual_path(&q.path) else {
        return (StatusCode::FORBIDDEN, "Ruta inválida.").into_response();
    };
    let rules = st.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    if !target.is_file()
        || share.is_sync_virtual_path_hidden(&rel_posix, &root_canon, &target, &rules)
    {
        return (StatusCode::NOT_FOUND, "Archivo no encontrado.").into_response();
    }

    let Ok(bytes) = tokio::fs::read(&target).await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Error leyendo archivo.").into_response();
    };

    let _ = st.log_tx.send(ServerLogEvent::Request(format!(
        "[{session}] SYNC ↓ {}",
        q.path
    )));

    let mut resp = Response::new(axum::body::Body::from(bytes));
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    resp
}

async fn sync_put_file(
    State(st): State<SyncAppState>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<FileQuery>,
    body: Bytes,
) -> Response {
    let (share, _root_canon) = match verify_header_auth(&st, &session, &token, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    if share.sync_read_only {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "Sincronización en modo Solo lectura." })),
        )
            .into_response();
    }

    let Some((rel_posix, root_canon, target)) = share.resolve_virtual_write_path(&q.path) else {
        return (StatusCode::FORBIDDEN, "Ruta inválida o protegida.").into_response();
    };
    if has_git_component(&target) {
        return (StatusCode::FORBIDDEN, "Ruta inválida o protegida.").into_response();
    }
    let rules = st.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    if share.is_sync_virtual_path_hidden(&rel_posix, &root_canon, &target, &rules) {
        return (StatusCode::FORBIDDEN, "Ruta oculta para sincronización.").into_response();
    }

    if let Some(parent) = target.parent() {
        if let Err(e) = tokio::fs::create_dir_all(parent).await {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("No se pudo crear carpeta: {e}"),
            )
                .into_response();
        }
    }

    if let Err(e) = tokio::fs::write(&target, &body).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Error escribiendo archivo: {e}"),
        )
            .into_response();
    }

    let _ = st.log_tx.send(ServerLogEvent::Request(format!(
        "[{session}] SYNC ↑ {} ({} B)",
        q.path,
        body.len()
    )));

    Json(json!({ "ok": true, "bytes": body.len() })).into_response()
}

async fn sync_delete_file(
    State(st): State<SyncAppState>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<FileQuery>,
) -> Response {
    let (share, _root_canon) = match verify_header_auth(&st, &session, &token, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    if share.sync_read_only {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "Sincronización en modo Solo lectura." })),
        )
            .into_response();
    }

    let Some((_rel_posix, root_canon, target)) = share.resolve_virtual_write_path(&q.path) else {
        return (StatusCode::FORBIDDEN, "Ruta inválida o protegida.").into_response();
    };
    if has_git_component(&target) || target == root_canon {
        return (StatusCode::FORBIDDEN, "No se puede borrar la raíz.").into_response();
    }

    let res = if target.is_dir() {
        tokio::fs::remove_dir_all(&target).await
    } else if target.exists() {
        tokio::fs::remove_file(&target).await
    } else {
        Ok(())
    };

    match res {
        Ok(()) => {
            let _ = st.log_tx.send(ServerLogEvent::Request(format!(
                "[{session}] SYNC ✕ {}",
                q.path
            )));
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Error eliminando: {e}"),
        )
            .into_response(),
    }
}

async fn sync_mkdir(
    State(st): State<SyncAppState>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<FileQuery>,
) -> Response {
    let (share, _root_canon) = match verify_header_auth(&st, &session, &token, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    if share.sync_read_only {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "Sincronización en modo Solo lectura." })),
        )
            .into_response();
    }

    let Some((_rel_posix, _root_canon, target)) = share.resolve_virtual_write_path(&q.path) else {
        return (StatusCode::FORBIDDEN, "Ruta inválida.").into_response();
    };
    if has_git_component(&target) {
        return (StatusCode::FORBIDDEN, "Ruta inválida.").into_response();
    }
    if let Err(e) = tokio::fs::create_dir_all(&target).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Error creando carpeta: {e}"),
        )
            .into_response();
    }
    Json(json!({ "ok": true })).into_response()
}

async fn sync_rename(
    State(st): State<SyncAppState>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<RenameQuery>,
) -> Response {
    let (share, _root_canon) = match verify_header_auth(&st, &session, &token, &headers) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    if share.sync_read_only {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "Sincronización en modo Solo lectura." })),
        )
            .into_response();
    }

    let Some((src_rel, src_root, src)) = share.resolve_virtual_write_path(&q.from) else {
        return (StatusCode::FORBIDDEN, "Ruta origen inválida o protegida.").into_response();
    };
    let Some((dst_rel, dst_root, dst)) = share.resolve_virtual_write_path(&q.to) else {
        return (StatusCode::FORBIDDEN, "Ruta destino inválida o protegida.").into_response();
    };
    if has_git_component(&src) || has_git_component(&dst) || src == src_root || dst == dst_root {
        return (StatusCode::FORBIDDEN, "No se puede renombrar la raíz.").into_response();
    }
    let rules = st.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    if share.is_sync_virtual_path_hidden(&src_rel, &src_root, &src, &rules)
        || share.is_sync_virtual_path_hidden(&dst_rel, &dst_root, &dst, &rules)
    {
        return (StatusCode::FORBIDDEN, "Ruta oculta para sincronización.").into_response();
    }
    if !src.exists() {
        return (StatusCode::NOT_FOUND, "Ruta origen no encontrada.").into_response();
    }
    if let Some(parent) = dst.parent() {
        if let Err(e) = tokio::fs::create_dir_all(parent).await {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("No se pudo crear carpeta destino: {e}"),
            )
                .into_response();
        }
    }
    match tokio::fs::rename(&src, &dst).await {
        Ok(()) => {
            let _ = st.log_tx.send(ServerLogEvent::Request(format!(
                "[{session}] SYNC ⇄ {} → {}",
                q.from, q.to
            )));
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Error renombrando: {e}"),
        )
            .into_response(),
    }
}
