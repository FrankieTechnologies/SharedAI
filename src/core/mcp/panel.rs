use super::rpc::find_profile_any;
use super::{
    html_esc, is_loopback_request, request_origin, save_mcp_profiles, sha256_hex, McpAppState,
    McpProfile,
};
use crate::config::APP_NAME;
use crate::core::mcp_tools::list_tools_json;
use axum::extract::{Form, Path as AxumPath, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

// Loopback Web Panel (/mcp-panel/{uuid})
// ---------------------------------------------------------------------------

pub(super) async fn mcp_panel_get(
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
    const EYE_SVG: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0'/><circle cx='12' cy='12' r='3'/></svg>";
    const EYE_OFF_SVG: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.747 10.747 0 0 1-1.444 2.49'/><path d='M14.084 14.158a3 3 0 0 1-4.242-4.242'/><path d='M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143'/><path d='m2 2 20 20'/></svg>";

    fn web_file_icon_svg(name: &str) -> &'static str {
        const FILE_IMAGE: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><circle cx='10' cy='12' r='2'/><path d='m20 17-1.296-1.296a2.41 2.41 0 0 0-3.408 0L9 22'/></svg>";
        const FILE_PLAY: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><path d='m10 11 5 3-5 3v-6Z'/></svg>";
        const FILE_MUSIC: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><circle cx='10' cy='16' r='2'/><path d='M12 16v-5l4-1'/></svg>";
        const FILE_ARCHIVE: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M10 12v-1'/><path d='M10 18v-2'/><path d='M10 7V6'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><path d='M15.5 22H18a2 2 0 0 0 2-2V7l-5-5H6a2 2 0 0 0-2 2v16a2 2 0 0 0 .274 1.01'/><circle cx='10' cy='20' r='2'/></svg>";
        const FILE_CODE: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M10 12.5 8 15l2 2.5'/><path d='m14 12.5 2 2.5-2 2.5'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z'/></svg>";
        const FILE_TEXT: &str = "<svg width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><path d='M10 9H8'/><path d='M16 13H8'/><path d='M16 17H8'/></svg>";

        let ext = Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" | "bmp" | "svg" | "tif" | "tiff"
            | "avif" | "heic" | "heif" => FILE_IMAGE,
            "mp4" | "webm" | "mov" | "m4v" | "ogv" | "avi" | "mkv" | "wmv" | "flv" | "mpg"
            | "mpeg" | "3gp" => FILE_PLAY,
            "mp3" | "wav" | "ogg" | "m4a" | "flac" | "aac" | "wma" | "opus" | "aiff" | "mid"
            | "midi" => FILE_MUSIC,
            "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "lz" | "lz4"
            | "cab" | "iso" | "dmg" => FILE_ARCHIVE,
            "rs" | "py" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "toml" | "json" | "jsonc"
            | "yaml" | "yml" | "html" | "htm" | "css" | "scss" | "sass" | "less" | "c" | "cpp"
            | "cc" | "cxx" | "h" | "hpp" | "cs" | "go" | "java" | "kt" | "kts" | "swift" | "php"
            | "rb" | "lua" | "sh" | "bash" | "zsh" | "ps1" | "bat" | "cmd" | "sql" | "xml" | "vue"
            | "svelte" | "astro" | "dart" | "zig" | "nim" | "md" => FILE_CODE,
            _ => FILE_TEXT,
        }
    }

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
                    let file_svg = web_file_icon_svg(&label);
                    out.push_str(&format!(
                        "<div class='{row_cls}'>\
                           <div class='tleft'>\
                             <span class='tchev-sp'></span>\
                             <span class='tic file'>{file_svg}</span>\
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

pub(super) fn render_mcp_dashboard(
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

pub(super) async fn mcp_panel_state_sig(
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
pub(super) struct ApprovalActionForm {
    id: String,
}

#[derive(Deserialize)]
pub(super) struct PresetForm {
    mode: String,
}

#[derive(Deserialize)]
pub(super) struct ToggleForm {
    field: String,
}

#[derive(Deserialize)]
pub(super) struct FolderForm {
    path: String,
}

#[derive(Deserialize)]
pub(super) struct ToggleHiddenForm {
    path: String,
}

pub(super) async fn mcp_panel_approve(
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

pub(super) async fn mcp_panel_deny(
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

pub(super) async fn mcp_panel_preset(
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

pub(super) async fn mcp_panel_toggle(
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

pub(super) async fn mcp_panel_folder(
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

pub(super) async fn mcp_panel_toggle_hidden(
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
