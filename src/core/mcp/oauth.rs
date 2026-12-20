use super::{
    ct_eq, effective_origin, generate_mcp_token, html_esc, pkce_s256, sha256_hex, with_cors,
    McpAppState, McpProfile, OAuthAccessToken, OAuthAuthCode, OAuthClient,
};
use crate::config::APP_NAME;
use crate::core::server::ServerLogEvent;
use axum::extract::{Form, Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// OAuth 2.1 + PKCE handlers
// ---------------------------------------------------------------------------

pub(super) async fn well_known_protected_root(
    State(st): State<McpAppState>,
    headers: HeaderMap,
) -> Response {
    let origin = effective_origin(&st, &headers);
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

pub(super) async fn well_known_protected_path(
    State(st): State<McpAppState>,
    AxumPath(rest): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let origin = effective_origin(&st, &headers);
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

pub(super) async fn well_known_auth_server(
    State(st): State<McpAppState>,
    headers: HeaderMap,
) -> Response {
    let origin = effective_origin(&st, &headers);
    build_auth_server_metadata(&origin, &origin)
}

pub(super) async fn well_known_auth_server_path(
    State(st): State<McpAppState>,
    AxumPath(rest): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let origin = effective_origin(&st, &headers);
    let clean_rest = rest.trim_matches('/');
    let issuer = if clean_rest.is_empty() {
        origin.clone()
    } else {
        format!("{origin}/{clean_rest}")
    };
    build_auth_server_metadata(&origin, &issuer)
}

#[derive(Deserialize)]
pub(super) struct RegisterReq {
    #[serde(default)]
    redirect_uris: Vec<String>,
    #[serde(default)]
    client_name: String,
}

pub(super) async fn oauth_register(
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
pub(super) struct AuthorizeQuery {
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

pub(super) async fn oauth_authorize_get(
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
pub(super) struct AuthorizePostForm {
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

pub(super) async fn oauth_authorize_post(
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
pub(super) struct TokenForm {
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

pub(super) async fn oauth_token(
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
