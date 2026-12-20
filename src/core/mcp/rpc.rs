use super::panel::render_mcp_dashboard;
use super::{
    ct_eq, effective_origin, is_loopback_request, sanitize_extra_slug, with_cors, McpAppState,
    McpProfile,
};
use crate::config::APP_NAME;
use crate::core::mcp_tools::{execute_tool, list_tools_json};
use crate::core::server::ServerLogEvent;
use axum::extract::{Path as AxumPath, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::time::Instant;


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

fn unauthorized_mcp_response(
    st: &McpAppState,
    headers: &HeaderMap,
    endpoint_path: &str,
) -> Response {
    let origin = effective_origin(st, headers);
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
        return Err(unauthorized_mcp_response(st, headers, &profile.endpoint_path()));
    };
    let valid = ct_eq(&bearer, &profile.token) || st.runtime.verify_oauth_token(&profile.id, &bearer);
    if !valid {
        return Err(unauthorized_mcp_response(st, headers, &profile.endpoint_path()));
    }
    Ok(profile)
}

pub(super) async fn mcp_get_simple(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    handle_mcp_get(&st, &headers, None, &uuid)
}

pub(super) async fn mcp_get_extra(
    State(st): State<McpAppState>,
    AxumPath((extra, uuid)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    handle_mcp_get(&st, &headers, Some(&extra), &uuid)
}

pub(super) fn find_profile_any(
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

pub(super) async fn mcp_delete_simple(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    match authorize_mcp(&st, &headers, None, &uuid) {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(resp) => resp,
    }
}

pub(super) async fn mcp_delete_extra(
    State(st): State<McpAppState>,
    AxumPath((extra, uuid)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> Response {
    match authorize_mcp(&st, &headers, Some(&extra), &uuid) {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(resp) => resp,
    }
}

pub(super) async fn mcp_post_simple(
    State(st): State<McpAppState>,
    AxumPath(uuid): AxumPath<String>,
    headers: HeaderMap,
    body: String,
) -> Response {
    handle_mcp_post(&st, &headers, None, &uuid, &body).await
}

pub(super) async fn mcp_post_extra(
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
