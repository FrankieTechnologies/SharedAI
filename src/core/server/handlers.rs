use super::templates::render_browse;
use super::{
    compute_share_signature, resolve_share_and_auth, resolve_share_and_auth_readonly, AppState,
    AuthOutcome, ServerLogEvent,
};
use crate::core::scanner::{build_bundle_markdown_filtered, to_posix_rel, ScanRules};
use crate::core::shares::{AccessProfile, SharedFolder};
use anyhow::Result;
use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Deserialize)]
pub(super) struct BundleQuery {
    #[serde(default)]
    dir: String,
    #[serde(default)]
    user: String,
    #[serde(default)]
    key: String,
}

pub(super) async fn get_bundle(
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
        AuthOutcome::Paused { .. } => {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                "Este compartido está pausado temporalmente.",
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
    let body = if q.dir.is_empty() && share.is_multi_root() {
        let mut combined = String::new();
        for (mount_name, mount_dir) in share.mounted_roots() {
            if share.is_hidden_effective(&mount_name, false, profile.as_deref()) {
                continue;
            }
            let Ok(rc) = fs::canonicalize(&mount_dir) else {
                continue;
            };
            let part = build_bundle_markdown_filtered(
                &rc,
                &rc,
                &rules,
                &share,
                profile.as_deref(),
            );
            if !combined.is_empty() {
                combined.push_str("\n\n---\n\n");
            }
            combined.push_str(&format!("# Carpeta: {mount_name}\n\n{part}"));
        }
        combined
    } else if q.dir.is_empty() {
        build_bundle_markdown_filtered(
            &root_canon,
            &root_canon,
            &rules,
            &share,
            profile.as_deref(),
        )
    } else {
        match share.resolve_virtual_path(&q.dir) {
            Some((virt_rel, rc, p)) if p.is_dir() => {
                if share.is_virtual_path_hidden(&virt_rel, &rc, &p, &rules, profile.as_deref()) {
                    return (StatusCode::NOT_FOUND, "Subcarpeta no encontrada.").into_response();
                }
                build_bundle_markdown_filtered(&rc, &p, &rules, &share, profile.as_deref())
            }
            _ => return (StatusCode::NOT_FOUND, "Subcarpeta no encontrada.").into_response(),
        }
    };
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
pub(super) struct KeyQuery {
    #[serde(default)]
    user: String,
    #[serde(default)]
    key: String,
}

pub(super) async fn get_share_state(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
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
    let (share, profile) =
        match resolve_share_and_auth_readonly(&state, &session, &token, &headers, quser, qkey) {
            AuthOutcome::Allowed { share, profile, .. } => (share, profile),
            AuthOutcome::NeedPassword { .. } => {
                return (StatusCode::UNAUTHORIZED, "{\"status\":\"auth\"}").into_response();
            }
            AuthOutcome::Paused { .. } => {
                return (StatusCode::SERVICE_UNAVAILABLE, "{\"status\":\"paused\"}").into_response();
            }
            AuthOutcome::Forbidden => {
                return (StatusCode::FORBIDDEN, "{\"status\":\"forbidden\"}").into_response();
            }
        };
    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    let sig = compute_share_signature(&share, &rules, profile.as_deref());
    let body = format!("{{\"sig\":\"{sig}\"}}");
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json; charset=utf-8"),
            ),
            (
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-store, no-cache, must-revalidate"),
            ),
        ],
        body,
    )
        .into_response()
}

pub(super) async fn view_inline(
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

pub(super) async fn download_raw(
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
    let (share, profile) =
        match resolve_share_and_auth(state, session, token, headers, quser, qkey) {
            AuthOutcome::Allowed { share, profile, .. } => (share, profile),
            AuthOutcome::NeedPassword { .. } => {
                return (StatusCode::UNAUTHORIZED, "Contraseña requerida.").into_response();
            }
            AuthOutcome::Paused { .. } => {
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Este compartido está pausado temporalmente.",
                )
                    .into_response();
            }
            AuthOutcome::Forbidden => {
                return (StatusCode::FORBIDDEN, "Sesión o token inválido o expirado.")
                    .into_response();
            }
        };

    let Some((rel_posix, root_canon, fpath)) = share.resolve_virtual_path(rel_path) else {
        return (StatusCode::FORBIDDEN, "Acceso denegado.").into_response();
    };
    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    if !fpath.is_file()
        || share.is_virtual_path_hidden(&rel_posix, &root_canon, &fpath, &rules, profile.as_deref())
    {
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

pub(super) async fn browse_root(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Response {
    render_browse(&state, &session, &token, "", &headers, &q.user, &q.key)
}

pub(super) async fn browse_path(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token, rel_path)): AxumPath<(String, String, String)>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Response {
    render_browse(&state, &session, &token, &rel_path, &headers, &q.user, &q.key)
}

pub(super) async fn download_zip_root(
    State(state): State<Arc<AppState>>,
    AxumPath((session, token)): AxumPath<(String, String)>,
    headers: HeaderMap,
    Query(q): Query<KeyQuery>,
) -> Response {
    serve_zip_folder(&state, &session, &token, "", &headers, &q.user, &q.key).await
}

pub(super) async fn download_zip_path(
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
    mount_prefix: Option<&str>,
    zip_prefix: &str,
    base_dir: &Path,
    file_path: &Path,
    rules: &ScanRules,
    share: &SharedFolder,
    profile: Option<&AccessProfile>,
    added: &mut HashSet<String>,
) -> usize {
    let inner_rel = to_posix_rel(root_canon, file_path);
    let virt_rel = match mount_prefix {
        Some(mp) if !inner_rel.is_empty() => format!("{mp}/{inner_rel}"),
        Some(mp) => mp.to_string(),
        None => inner_rel,
    };
    if share.is_virtual_path_hidden(&virt_rel, root_canon, file_path, rules, profile) {
        return 0;
    }
    if !share.is_download_allowed_for(&virt_rel, profile) {
        return 0;
    }
    let rel_zip = file_path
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
    let zip_name = if zip_prefix.is_empty() {
        rel_zip
    } else {
        format!("{zip_prefix}/{rel_zip}")
    };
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
    mount_prefix: Option<&str>,
    zip_prefix: &str,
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
        let inner_rel = to_posix_rel(root_canon, &entry);
        let virt_rel = match mount_prefix {
            Some(mp) if !inner_rel.is_empty() => format!("{mp}/{inner_rel}"),
            Some(mp) => mp.to_string(),
            None => inner_rel,
        };
        if share.is_virtual_path_hidden(&virt_rel, root_canon, &entry, rules, profile) {
            continue;
        }
        if entry.is_dir() {
            count += add_dir_to_zip(
                writer,
                root_canon,
                mount_prefix,
                zip_prefix,
                base_dir,
                &entry,
                rules,
                share,
                profile,
                added,
            );
        } else if entry.is_file() {
            count += add_file_to_zip(
                writer,
                root_canon,
                mount_prefix,
                zip_prefix,
                base_dir,
                &entry,
                rules,
                share,
                profile,
                added,
            );
        }
    }
    count
}

struct ZipTarget {
    root_canon: PathBuf,
    mount_prefix: Option<String>,
    zip_prefix: String,
    base_dir: PathBuf,
    target: PathBuf,
    virt_rel: String,
}

fn build_zip_bytes(
    targets: &[ZipTarget],
    rules: &ScanRules,
    share: &SharedFolder,
    profile: Option<&AccessProfile>,
) -> Result<(Vec<u8>, usize)> {
    let cursor = Cursor::new(Vec::new());
    let mut writer = ZipWriter::new(cursor);
    let mut added = HashSet::new();
    let mut count = 0usize;

    for t in targets {
        if !t.virt_rel.is_empty()
            && share.is_virtual_path_hidden(&t.virt_rel, &t.root_canon, &t.target, rules, profile)
        {
            continue;
        }
        if t.target.is_dir() {
            count += add_dir_to_zip(
                &mut writer,
                &t.root_canon,
                t.mount_prefix.as_deref(),
                &t.zip_prefix,
                &t.base_dir,
                &t.target,
                rules,
                share,
                profile,
                &mut added,
            );
        } else if t.target.is_file() {
            count += add_file_to_zip(
                &mut writer,
                &t.root_canon,
                t.mount_prefix.as_deref(),
                &t.zip_prefix,
                &t.base_dir,
                &t.target,
                rules,
                share,
                profile,
                &mut added,
            );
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
    let (share, profile) =
        match resolve_share_and_auth(state, session, token, headers, quser, qkey) {
            AuthOutcome::Allowed { share, profile, .. } => (share, profile),
            AuthOutcome::NeedPassword { .. } => {
                return (StatusCode::UNAUTHORIZED, "Contraseña requerida.").into_response();
            }
            AuthOutcome::Paused { .. } => {
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Este compartido está pausado temporalmente.",
                )
                    .into_response();
            }
            AuthOutcome::Forbidden => {
                return (StatusCode::FORBIDDEN, "Sesión o token inválido o expirado.")
                    .into_response();
            }
        };

    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    let (zip_name, targets, rel_log) = if rel_path.is_empty() && share.is_multi_root() {
        if !share.is_download_allowed_for("", profile.as_deref()) {
            return (
                StatusCode::FORBIDDEN,
                "La descarga de esta carpeta está desactivada.",
            )
                .into_response();
        }
        let mut list = Vec::new();
        for (mount_name, mount_dir) in share.mounted_roots() {
            if share.is_hidden_effective(&mount_name, false, profile.as_deref()) {
                continue;
            }
            let Ok(rc) = fs::canonicalize(&mount_dir) else {
                continue;
            };
            list.push(ZipTarget {
                root_canon: rc.clone(),
                mount_prefix: Some(mount_name.clone()),
                zip_prefix: mount_name.clone(),
                base_dir: rc.clone(),
                target: rc,
                virt_rel: mount_name,
            });
        }
        (share.session_name.clone(), list, String::new())
    } else {
        let Some((rel_posix, root_canon, target)) = share.resolve_virtual_path(rel_path) else {
            return (StatusCode::FORBIDDEN, "Acceso denegado.").into_response();
        };
        if !target.is_dir()
            || (!rel_posix.is_empty()
                && share.is_virtual_path_hidden(
                    &rel_posix,
                    &root_canon,
                    &target,
                    &rules,
                    profile.as_deref(),
                ))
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
        let mount_prefix = if share.is_multi_root() {
            rel_posix.split('/').next().map(str::to_string)
        } else {
            None
        };
        let zname = if share.is_multi_root() && !rel_posix.contains('/') {
            rel_posix.clone()
        } else {
            target
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "carpeta".to_string())
        };
        let zt = ZipTarget {
            root_canon,
            mount_prefix,
            zip_prefix: String::new(),
            base_dir: target.clone(),
            target,
            virt_rel: rel_posix.clone(),
        };
        (zname, vec![zt], rel_posix)
    };

    let _ = state.log_tx.send(ServerLogEvent::Request(format!(
        "[{session}] GET /zip/{rel_log}"
    )));

    let built = tokio::task::spawn_blocking(move || {
        build_zip_bytes(&targets, &rules, &share, profile.as_deref())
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

pub(super) async fn download_zip_selected(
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
    let (share, profile) =
        match resolve_share_and_auth(&state, &session, &token, &headers, quser, qkey) {
            AuthOutcome::Allowed { share, profile, .. } => (share, profile),
            AuthOutcome::NeedPassword { .. } => {
                return (StatusCode::UNAUTHORIZED, "Contraseña requerida.").into_response();
            }
            AuthOutcome::Paused { .. } => {
                return (
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Este compartido está pausado temporalmente.",
                )
                    .into_response();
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

    let dir_norm = dir_rel.trim_matches('/').to_string();
    let is_multi = share.is_multi_root();

    let mut targets: Vec<ZipTarget> = Vec::new();
    for rel in &raw_paths {
        let Some((virt_rel, rc, target)) = share.resolve_virtual_path(rel) else {
            continue;
        };
        if !target.exists() {
            continue;
        }
        let mount_prefix = if is_multi {
            virt_rel.split('/').next().map(|s| s.to_string())
        } else {
            None
        };
        let rel_from_dir = if !dir_norm.is_empty() {
            let prefix = format!("{dir_norm}/");
            virt_rel.strip_prefix(&prefix).unwrap_or(virt_rel.as_str())
        } else {
            virt_rel.as_str()
        };
        let (base_dir, zip_prefix) = if target.is_dir() {
            (target.clone(), rel_from_dir.to_string())
        } else {
            let b = target
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| rc.clone());
            let zp = rel_from_dir
                .rsplit_once('/')
                .map(|(p, _)| p.to_string())
                .unwrap_or_default();
            (b, zp)
        };
        targets.push(ZipTarget {
            root_canon: rc,
            mount_prefix,
            zip_prefix,
            base_dir,
            target,
            virt_rel,
        });
    }
    if targets.is_empty() {
        return (
            StatusCode::NOT_FOUND,
            "No se encontraron los elementos seleccionados.",
        )
            .into_response();
    }

    let _ = state.log_tx.send(ServerLogEvent::Request(format!(
        "[{session}] POST /zip-selected ({} elementos)",
        targets.len()
    )));

    let zip_name = if targets.len() == 1 {
        targets[0]
            .virt_rel
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .or_else(|| {
                targets[0]
                    .target
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
            })
            .unwrap_or_else(|| "seleccion".to_string())
    } else if !dir_norm.is_empty() {
        let dir_label = dir_norm.rsplit('/').next().unwrap_or(&dir_norm);
        format!("{dir_label}-seleccion")
    } else if is_multi {
        format!("{}-seleccion", share.session_name)
    } else {
        share
            .root_dir
            .file_name()
            .map(|n| format!("{}-seleccion", n.to_string_lossy()))
            .unwrap_or_else(|| "seleccion".to_string())
    };

    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    let built = tokio::task::spawn_blocking(move || {
        build_zip_bytes(&targets, &rules, &share, profile.as_deref())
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

