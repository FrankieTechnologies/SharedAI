use super::{resolve_share_and_auth, AppState, AuthOutcome, ServerLogEvent};
use crate::core::scanner::{
    safe_resolve, to_posix_rel, AUDIO_EXTS, DESIGN_EXTS, IMAGE_EXTS, PDF_EXTS, VIDEO_EXTS,
};
use crate::core::shares::SharedFolder;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use std::fs;
use std::path::PathBuf;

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

pub(super) fn render_login_page(share: &SharedFolder, next_url: &str, wrong: bool) -> Html<String> {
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

pub(super) fn render_browse(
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
         <div class='header-actions'>{dir_actions_desktop}<a class='btn-sec' href='{bundle_url}' target='_blank'>Ver bundle.txt</a></div></div>\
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
