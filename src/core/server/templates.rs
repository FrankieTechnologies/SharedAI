use super::{compute_share_signature, resolve_share_and_auth, AppState, AuthOutcome, ServerLogEvent};
use crate::config::APP_NAME;
use crate::core::scanner::{
    to_posix_rel, AUDIO_EXTS, DESIGN_EXTS, IMAGE_EXTS, PDF_EXTS, VIDEO_EXTS,
};
use crate::core::shares::SharedFolder;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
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
const LUCIDE_HOME_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8'/><path d='M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z'/></svg>";
const LUCIDE_FOLDER_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z'/></svg>";
const LUCIDE_CHEVRON_RIGHT_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='m9 18 6-6-6-6'/></svg>";
const LUCIDE_CORNER_LEFT_UP_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><polyline points='14 9 9 4 4 9'/><path d='M20 20h-7a4 4 0 0 1-4-4V4'/></svg>";
const LUCIDE_LIST_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><line x1='8' x2='21' y1='6' y2='6'/><line x1='8' x2='21' y1='12' y2='12'/><line x1='8' x2='21' y1='18' y2='18'/><line x1='3' x2='3.01' y1='6' y2='6'/><line x1='3' x2='3.01' y1='12' y2='12'/><line x1='3' x2='3.01' y1='18' y2='18'/></svg>";
const LUCIDE_GRID_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><rect width='7' height='7' x='3' y='3' rx='1'/><rect width='7' height='7' x='14' y='3' rx='1'/><rect width='7' height='7' x='14' y='14' rx='1'/><rect width='7' height='7' x='3' y='14' rx='1'/></svg>";
const LUCIDE_FILE_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/></svg>";
const LUCIDE_FILE_TEXT_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><path d='M10 9H8'/><path d='M16 13H8'/><path d='M16 17H8'/></svg>";
const LUCIDE_FILE_CODE_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M10 12.5 8 15l2 2.5'/><path d='m14 12.5 2 2.5-2 2.5'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/></svg>";
const LUCIDE_FILE_IMAGE_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><circle cx='10' cy='12' r='2'/><path d='m20 17-1.296-1.296a2.41 2.41 0 0 0-3.408 0L9 22'/></svg>";
const LUCIDE_FILE_VIDEO_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><path d='m10 11 5 3-5 3v-6Z'/></svg>";
const LUCIDE_FILE_AUDIO_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><circle cx='11' cy='16' r='2'/><path d='M13 16V10l4-1'/></svg>";
const LUCIDE_FILE_ARCHIVE_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><path d='M10 12h.01'/><path d='M10 16h.01'/><path d='M10 8h.01'/></svg>";

fn web_file_icon(ext: &str) -> (&'static str, &'static str) {
    if IMAGE_EXTS.contains(&ext) {
        (LUCIDE_FILE_IMAGE_SVG, "ic-img")
    } else if VIDEO_EXTS.contains(&ext) {
        (LUCIDE_FILE_VIDEO_SVG, "ic-vid")
    } else if AUDIO_EXTS.contains(&ext) {
        (LUCIDE_FILE_AUDIO_SVG, "ic-aud")
    } else if matches!(
        ext,
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "java" | "c" | "cpp" | "h" | "cs"
            | "html" | "css" | "scss" | "json" | "toml" | "yaml" | "yml" | "xml" | "sql" | "sh"
            | "bat" | "ps1"
    ) {
        (LUCIDE_FILE_CODE_SVG, "ic-code")
    } else if matches!(ext, "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz") {
        (LUCIDE_FILE_ARCHIVE_SVG, "ic-zip")
    } else if matches!(ext, "md" | "txt" | "pdf" | "doc" | "docx" | "csv" | "xls" | "xlsx") {
        (LUCIDE_FILE_TEXT_SVG, "ic-doc")
    } else {
        (LUCIDE_FILE_SVG, "ic-file")
    }
}

fn render_path_navbar(
    base_prefix: &str,
    rel_posix: &str,
    key_q_only: &str,
    is_file: bool,
) -> String {
    let root_href = format!("{base_prefix}/{key_q_only}");
    let mut crumbs = String::new();
    if rel_posix.is_empty() {
        crumbs.push_str(&format!(
            "<span class='crumb current'>{LUCIDE_HOME_SVG}<span>Inicio</span></span>"
        ));
    } else {
        crumbs.push_str(&format!(
            "<a class='crumb' href='{root_href}'>{LUCIDE_HOME_SVG}<span>Inicio</span></a>"
        ));
        let parts: Vec<&str> = rel_posix.split('/').filter(|s| !s.is_empty()).collect();
        let mut acc = String::new();
        for (idx, part) in parts.iter().enumerate() {
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(part);
            let is_last = idx + 1 == parts.len();
            crumbs.push_str(&format!("<span class='crumb-sep'>{LUCIDE_CHEVRON_RIGHT_SVG}</span>"));
            if is_last {
                let last_ic = if is_file {
                    let ext = part.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
                    web_file_icon(&ext).0
                } else {
                    LUCIDE_FOLDER_SVG
                };
                crumbs.push_str(&format!(
                    "<span class='crumb current'>{last_ic}<span>{}</span></span>",
                    html_escape(part)
                ));
            } else {
                let href = format!(
                    "{base_prefix}/browse/{}{key_q_only}",
                    encode_path_segments(&acc)
                );
                crumbs.push_str(&format!(
                    "<a class='crumb' href='{href}'>{LUCIDE_FOLDER_SVG}<span>{}</span></a>",
                    html_escape(part)
                ));
            }
        }
    }

    let up_html = if rel_posix.is_empty() {
        String::new()
    } else {
        let parent_rel = rel_posix.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
        let up_href = if parent_rel.is_empty() {
            root_href
        } else {
            format!(
                "{base_prefix}/browse/{}{key_q_only}",
                encode_path_segments(parent_rel)
            )
        };
        format!(
            "<a class='up-btn' href='{up_href}'>{LUCIDE_CORNER_LEFT_UP_SVG}<span>Subir nivel</span></a>"
        )
    };

    format!(
        "<nav class='path-bar' aria-label='Ruta actual'><div class='path-crumbs'>{crumbs}</div>{up_html}</nav>"
    )
}

const STYLE: &str = r#"
<meta name="viewport" content="width=device-width, initial-scale=1.0">
<style>
  *, *::before, *::after { box-sizing: border-box; }
  html { -webkit-text-size-adjust: 100%; scrollbar-gutter: stable; scrollbar-width: thin; scrollbar-color: #363945 #121212; }
  ::-webkit-scrollbar { width: 10px; height: 10px; }
  ::-webkit-scrollbar-track { background: #121212; }
  ::-webkit-scrollbar-thumb { background: #2d3038; border-radius: 999px; border: 2px solid #121212; }
  ::-webkit-scrollbar-thumb:hover { background: #454957; }
  ::-webkit-scrollbar-corner { background: #121212; }
  body { font-family: system-ui, -apple-system, sans-serif; background: #121212; color: #f3f0ef; max-width: 1060px; margin: 0 auto; padding: 24px; overflow-x: clip; }
  a { color: #60a5fa; text-decoration: none; }
  a:hover { text-decoration: underline; }
  .header { display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap; padding-bottom: 14px; margin-bottom: 14px; }
  .header > div { min-width: 0; max-width: 100%; }
  .header-meta { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; }
  .header-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .path-bar { display: flex; align-items: center; justify-content: space-between; gap: 12px; flex-wrap: nowrap; background: #141720; border: 1px solid #262c3a; border-radius: 10px; padding: 8px 14px; min-height: 44px; margin-bottom: 18px; }
  .path-crumbs { display: flex; align-items: center; flex-wrap: nowrap; flex: 1; gap: 6px; min-width: 0; overflow-x: auto; overflow-y: hidden; white-space: nowrap; scrollbar-width: none; -ms-overflow-style: none; -webkit-overflow-scrolling: touch; touch-action: pan-x; }
  .path-crumbs::-webkit-scrollbar { display: none; }
  .crumb { display: inline-flex; align-items: center; gap: 6px; font-size: 13.5px; color: #9ca3af; padding: 3px 6px; border-radius: 6px; flex-shrink: 0; white-space: nowrap; transition: background 0.12s, color 0.12s; }
  a.crumb:hover { background: rgba(255,255,255,0.06); color: #f3f4f6; text-decoration: none; }
  .crumb.current { color: #ffffff; font-weight: 600; }
  .crumb svg { width: 15px; height: 15px; flex-shrink: 0; opacity: 0.85; }
  .crumb-sep { display: inline-flex; align-items: center; color: #6b7280; flex-shrink: 0; }
  .crumb-sep svg { width: 14px; height: 14px; }
  .up-btn { display: inline-flex; align-items: center; gap: 6px; font-size: 13px; font-weight: 500; color: #60a5fa; padding: 4px 8px; border-radius: 6px; white-space: nowrap; flex-shrink: 0; }
  .up-btn:hover { background: rgba(96,165,250,0.12); text-decoration: none; }
  .up-btn svg { width: 14px; height: 14px; }
  .view-switch { display: inline-flex; align-items: center; background: #1c1c1e; border: 1px solid #313030; border-radius: 8px; padding: 2px; gap: 2px; }
  .view-btn { background: transparent; color: #adabaa; border: none; border-radius: 6px; padding: 7px 9px; display: inline-flex; align-items: center; justify-content: center; cursor: pointer; }
  .view-btn:hover { color: #f3f0ef; background: #262626; }
  .view-btn.active { background: #3b82f6; color: #fff; }
  .view-btn svg { width: 16px; height: 16px; }
  .btn { background: #3b82f6; color: #fff; padding: 9px 14px; border-radius: 8px; font-weight: 600; font-size: 13.5px; display: inline-flex; align-items: center; justify-content: center; gap: 8px; border: none; cursor: pointer; text-align: center; }
  .btn:hover { background: #2563eb; text-decoration: none; }
  .btn:disabled { opacity: 0.45; cursor: not-allowed; }
  .btn svg, .btn-sec svg { width: 16px; height: 16px; flex-shrink: 0; }
  .btn-sec { background: #262626; color: #f3f0ef; padding: 9px 14px; border-radius: 8px; font-weight: 600; font-size: 13.5px; display: inline-flex; align-items: center; justify-content: center; gap: 8px; border: 1px solid #313030; cursor: pointer; text-align: center; }
  .btn-sec:hover { background: #313030; text-decoration: none; }
  .dl-mobile { display: none; margin-top: 16px; }
  .dl-mobile .btn { width: 100%; padding: 12px 14px; font-size: 15px; }
  .badge { display: inline-block; font-size: 12px; padding: 2px 8px; border-radius: 999px; background: #262626; border: 1px solid #313030; color: #adabaa; white-space: nowrap; }
  .entries-wrap { border: 1px solid #313030; border-radius: 10px; overflow: hidden; background: #1e1e1e; }
  .group-label { display: none; font-size: 12px; font-weight: 600; color: #9ca3af; letter-spacing: 0.04em; text-transform: uppercase; margin: 16px 0 8px 2px; }
  .group-label:first-child { margin-top: 0; }
  .list { list-style: none; padding: 0; margin: 0; }
  .list li { padding: 11px 14px; border: 0 solid transparent; border-bottom: 1px solid #262626; display: flex; justify-content: space-between; align-items: center; gap: 10px; }
  .entries-wrap > .list:last-of-type li:last-child { border-bottom: none; }
  .list li:hover { background: #262626; }
  .entry-head { display: flex; align-items: center; gap: 10px; flex: 1; min-width: 0; }
  .entry-link { display: flex; align-items: center; gap: 10px; flex: 1; min-width: 0; color: #e5e7eb; }
  .entry-link:hover { color: #60a5fa; text-decoration: none; }
  .entry-name { overflow-wrap: anywhere; word-break: break-word; line-height: 1.35; }
  .entry-ic { width: 17px; height: 17px; flex-shrink: 0; display: inline-flex; align-items: center; justify-content: center; }
  .entry-ic svg { width: 17px; height: 17px; }
  .ic-dir { color: #eab308; }
  .ic-img { color: #38bdf8; }
  .ic-vid { color: #c084fc; }
  .ic-aud { color: #f472b6; }
  .ic-code { color: #60a5fa; }
  .ic-doc { color: #4ade80; }
  .ic-zip { color: #fb923c; }
  .ic-file { color: #9ca3af; }
  .card-preview { display: none; }
  .list li .meta { flex-shrink: 0; white-space: nowrap; }
  .list li.selectable { -webkit-touch-callout: none; }
  .sel-cb { display: none; appearance: none; -webkit-appearance: none; width: 18px; height: 18px; border-radius: 5px; border: 1.5px solid #4b505e; background: #141519; cursor: pointer; flex-shrink: 0; margin: 0; transition: background 0.12s, border-color 0.12s, box-shadow 0.12s; }
  .sel-cb:hover { border-color: #60a5fa; background: #1c1f29; }
  .sel-cb:checked { background-color: #3b82f6; border-color: #3b82f6; background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16' fill='none' stroke='%23ffffff' stroke-width='2.2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M3.5 8.5 6.5 11.5 12.5 4.5'/%3E%3C/svg%3E"); background-repeat: no-repeat; background-position: center; background-size: 13px 13px; }
  .sel-cb:focus-visible { outline: none; box-shadow: 0 0 0 2px rgba(59, 130, 246, 0.35); }
  body.select-mode .list li.selectable { cursor: pointer; user-select: none; -webkit-user-select: none; }
  body.select-mode .sel-cb { display: inline-block; }
  body.select-mode .list li.selected { background: rgba(59, 130, 246, 0.16); border-color: #3b82f6; }
  body.select-mode .list li.selected:hover { background: rgba(59, 130, 246, 0.24); }
  /* Grid view (Google Drive style) */
  body.grid-view .entries-wrap { border: none; background: transparent; overflow: visible; border-radius: 0; }
  body.grid-view .group-label { display: block; }
  body.grid-view .list.list-folders { display: grid; grid-template-columns: repeat(auto-fill, minmax(195px, 1fr)); gap: 10px; }
  body.grid-view .list.list-files { display: grid; grid-template-columns: repeat(auto-fill, minmax(210px, 1fr)); gap: 12px; }
  body.grid-view .list li { border: 1px solid transparent; border-radius: 12px; background: #1b1c21; transition: border-color 0.12s, background 0.12s; }
  body.grid-view .list li:hover { background: #23252d; border-color: rgba(255, 255, 255, 0.08); }
  body.grid-view .list.list-folders li { padding: 12px 14px; }
  body.grid-view .list.list-folders li .meta { display: none; }
  body.grid-view .list.list-files li { flex-direction: column; align-items: stretch; padding: 10px; gap: 10px; }
  body.grid-view .list.list-files li .entry-head { width: 100%; }
  body.grid-view .list.list-files li .entry-name,
  body.grid-view .list.list-folders li .entry-name { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; overflow-wrap: normal; word-break: normal; font-size: 13.5px; font-weight: 500; }
  body.grid-view .list.list-files li .meta { display: none; }
  body.grid-view .list.list-files li .card-preview { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 6px; height: 124px; border-radius: 8px; background: #131418; border: none; overflow: hidden; text-decoration: none; color: #9ca3af; }
  body.grid-view .list.list-files li .card-preview img { width: 100%; height: 100%; object-fit: cover; display: block; }
  body.grid-view .list.list-files li .card-preview .pv-ic svg { width: 32px; height: 32px; opacity: 0.9; }
  body.grid-view .list.list-files li .card-preview .pv-meta { font-size: 11px; color: #8c8f99; font-weight: 500; }
  .sel-bar { display: none; position: sticky; bottom: 0; margin-top: 16px; padding: 12px 14px; background: #181818; border: 1px solid #313030; border-radius: 10px; align-items: center; justify-content: space-between; gap: 10px; flex-wrap: wrap; z-index: 20; box-shadow: 0 -4px 18px rgba(0,0,0,0.45); }
  body.select-mode .sel-bar { display: flex; }
  .sel-bar-info { font-size: 14px; font-weight: 600; color: #f3f0ef; }
  .sel-bar-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  pre { background: #181818; border: 1px solid #313030; padding: 16px; border-radius: 10px; overflow-x: auto; -webkit-overflow-scrolling: touch; font-size: 13px; line-height: 1.5; margin: 0; tab-size: 4; }
  body.no-copy pre, body.no-copy code { -webkit-user-select: none; -moz-user-select: none; -ms-user-select: none; user-select: none; -webkit-touch-callout: none; }
  .preview-box { background: #181818; border: 1px solid #313030; border-radius: 10px; padding: 16px; text-align: center; }
  .preview-box img { max-width: 100%; max-height: 75vh; border-radius: 6px; }
  .preview-box video { width: 100%; max-height: 75vh; border-radius: 6px; background: #000; }
  .preview-box audio { width: 100%; max-width: 600px; }
  .preview-box iframe { width: 100%; height: 80vh; border: none; border-radius: 6px; background: #fff; }
  .meta { color: #adabaa; font-size: 13px; }
  .badge-ic { display: inline-flex; align-items: center; gap: 5px; vertical-align: middle; }
  .badge-ic svg { width: 13px; height: 13px; flex-shrink: 0; }
  .user-btn { display: inline-flex; align-items: center; gap: 8px; }
  .user-btn .u-ic { display: inline-flex; align-items: center; color: #adabaa; }
  .user-btn svg { width: 15px; height: 15px; flex-shrink: 0; }
  .login-card { width: 100%; max-width: 380px; margin: 72px auto; background: #1e1e1e; border: 1px solid #313030; border-radius: 10px; padding: 24px; }
  .login-card input { width: 100%; padding: 10px 12px; border-radius: 8px; border: 1px solid #313030; background: #121212; color: #f3f0ef; margin: 12px 0; font-size: 14px; }
  .err { color: #ff8982; font-size: 13px; margin-bottom: 8px; }
  @media (max-width: 640px) {
    body { padding: 14px; }
    body.file-view, body.dir-view { min-height: 100vh; min-height: 100dvh; display: flex; flex-direction: column; padding-bottom: 0; }
    .header { flex-direction: column; align-items: stretch; gap: 12px; padding-bottom: 10px; margin-bottom: 12px; flex-shrink: 0; }
    .header-actions { width: 100%; }
    .header .btn, .header .btn-sec { flex: 1; padding: 10px 12px; font-size: 14px; }
    .dl-desktop, .sel-toggle-desktop { display: none; }
    .dl-mobile { display: block; position: sticky; bottom: 0; margin-top: auto; margin-left: -14px; margin-right: -14px; padding: 12px 14px calc(14px + env(safe-area-inset-bottom, 0px)); background: #121212; border-top: 1px solid #262626; z-index: 10; }
    body.select-mode .dl-mobile { display: none; }
    .sel-bar { margin-top: auto; margin-left: -14px; margin-right: -14px; border-radius: 0; border-left: none; border-right: none; border-bottom: none; padding: 12px 14px calc(14px + env(safe-area-inset-bottom, 0px)); background: #121212; border-top: 1px solid #262626; flex-direction: column; align-items: stretch; gap: 10px; }
    .sel-bar-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
    .sel-bar-actions { width: 100%; }
    .sel-bar-actions .btn { flex: 1; padding: 12px 14px; font-size: 15px; }
    .sel-bar-actions .btn-sec { padding: 11px 12px; font-size: 14px; }
    .entries-wrap { margin-bottom: 14px; }
    .list li { padding: 13px 14px; font-size: 15px; }
    .list li .meta { font-size: 12px; }
    body.grid-view .list.list-folders, body.grid-view .list.list-files { grid-template-columns: repeat(2, minmax(0, 1fr)); }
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
            let ic_svg = user_icon_svg(&p.icon);
            let ic_style = if p.icon_color.trim().is_empty() {
                String::new()
            } else {
                format!(" style='color:{};'", html_escape(p.icon_color.trim()))
            };
            user_buttons_html.push_str(&format!(
                "<button type='button' class='user-btn' onclick=\"selectUser('{id_esc}', '{lbl_esc}', {req_u}, {req_p})\"><span class='u-ic'{ic_style}>{ic_svg}</span><span>{lbl_esc}</span></button>"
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

pub(super) enum StatusPageKind {
    Paused {
        share_name: String,
        state_url: String,
    },
    InvalidLink,
    RootBlocked,
    NotFound {
        back_url: Option<String>,
    },
}

pub(super) fn render_status_page(kind: StatusPageKind) -> Response {
    let (
        status,
        page_title,
        badge_text,
        heading,
        description,
        icon_svg,
        accent_bg,
        accent_border,
        accent_color,
        action_html,
        extra_script,
    ) = match kind {
        StatusPageKind::Paused {
            share_name,
            state_url,
        } => {
            let safe_name = html_escape(&share_name);
            let safe_state_js = state_url.replace('\\', "\\\\").replace('\'', "\\'");
            let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><circle cx='12' cy='12' r='10'/><line x1='10' x2='10' y1='15' y2='9'/><line x1='14' x2='14' y1='15' y2='9'/></svg>";
            let desc = format!(
                "El compartido <strong>{safe_name}</strong> fue pausado por el propietario. En cuanto vuelva a activarse, esta página se recargará automáticamente."
            );
            let act = "<button type='button' class='btn' onclick='location.reload()'>Reintentar ahora</button><div class='live-hint'><span class='dot'></span>Comprobando reconexión cada 5s...</div>".to_string();
            let script = format!(
                "<script>setInterval(function(){{fetch('{safe_state_js}',{{cache:'no-store'}}).then(function(r){{if(r.status===200||r.status===401)location.reload();}}).catch(function(){{}});}},5000);</script>"
            );
            (
                StatusCode::SERVICE_UNAVAILABLE,
                format!("Compartido pausado — {APP_NAME}"),
                "COMPARTIDO PAUSADO",
                "Compartido pausado temporalmente",
                desc,
                svg,
                "rgba(245,158,11,0.14)",
                "rgba(245,158,11,0.35)",
                "#fbbf24",
                act,
                script,
            )
        }
        StatusPageKind::InvalidLink => {
            let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M9 17H7A5 5 0 0 1 7 7'/><path d='M15 7h2a5 5 0 0 1 4 8'/><line x1='8' x2='12' y1='12' y2='12'/><line x1='2' x2='22' y1='2' y2='22'/></svg>";
            let act = "<button type='button' class='btn-sec' onclick='location.reload()'>Reintentar</button>".to_string();
            (
                StatusCode::FORBIDDEN,
                format!("Enlace no disponible — {APP_NAME}"),
                "ACCESO NO DISPONIBLE",
                "Enlace inválido o expirado",
                "Esta sesión no existe, fue eliminada o el token secreto ya no es válido. Solicita un nuevo enlace al propietario.".to_string(),
                svg,
                "rgba(239,68,68,0.14)",
                "rgba(239,68,68,0.35)",
                "#f87171",
                act,
                String::new(),
            )
        }
        StatusPageKind::RootBlocked => {
            let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><rect width='18' height='11' x='3' y='11' rx='2' ry='2'/><path d='M7 11V7a5 5 0 0 1 10 0v4'/></svg>";
            (
                StatusCode::FORBIDDEN,
                format!("Acceso restringido — {APP_NAME}"),
                "ACCESO RESTRINGIDO",
                "Enlace incompleto",
                "Se requiere el enlace completo con el nombre de sesión y el token secreto para acceder a una carpeta compartida.".to_string(),
                svg,
                "rgba(59,130,246,0.14)",
                "rgba(59,130,246,0.35)",
                "#60a5fa",
                String::new(),
                String::new(),
            )
        }
        StatusPageKind::NotFound { back_url } => {
            let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><path d='M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z'/><path d='M14 2v4a2 2 0 0 0 2 2h4'/><path d='M9.1 9a3 3 0 0 1 5.82 1c0 2-3 3-3 3'/><path d='M12 17h.01'/></svg>";
            let act = match back_url {
                Some(url) => format!(
                    "<a class='btn' href='{}'>Volver al inicio del compartido</a>",
                    html_escape(&url)
                ),
                None => "<button type='button' class='btn-sec' onclick='history.back()'>Volver atrás</button>".to_string(),
            };
            (
                StatusCode::NOT_FOUND,
                format!("No encontrado — {APP_NAME}"),
                "ERROR 404",
                "Página o archivo no encontrado",
                "La ruta solicitada no existe, fue movida o está oculta para tu perfil. Verifica que la URL esté completa.".to_string(),
                svg,
                "rgba(99,102,241,0.14)",
                "rgba(99,102,241,0.35)",
                "#93c5fd",
                act,
                String::new(),
            )
        }
    };

    let code_num = status.as_u16();
    let app_esc = html_escape(APP_NAME);
    let html = format!(
        "<!doctype html><html lang='es'><head><meta charset='utf-8'>\
         <meta name='viewport' content='width=device-width,initial-scale=1'>\
         <title>{}</title>\
         <style>\
           *,*::before,*::after{{box-sizing:border-box;}}\
           body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#121212;color:#f3f0ef;font-family:system-ui,-apple-system,sans-serif;padding:20px;}}\
           .card{{width:100%;max-width:440px;background:#1e1e1e;border:1px solid #313030;border-radius:14px;padding:28px 26px 22px;text-align:center;box-shadow:0 18px 42px rgba(0,0,0,.45);}}\
           .ic-wrap{{width:54px;height:54px;margin:0 auto 14px;border-radius:14px;display:flex;align-items:center;justify-content:center;background:{accent_bg};border:1px solid {accent_border};color:{accent_color};}}\
           .ic-wrap svg{{width:26px;height:26px;}}\
           .badge{{display:inline-block;font-size:11px;font-weight:700;letter-spacing:.06em;padding:3px 10px;border-radius:999px;background:{accent_bg};border:1px solid {accent_border};color:{accent_color};margin-bottom:12px;}}\
           h1{{margin:0 0 10px;font-size:20px;line-height:1.25;color:#f3f0ef;}}\
           p{{margin:0 0 20px;font-size:13.5px;line-height:1.55;color:#adabaa;}}\
           p strong{{color:#f3f0ef;font-weight:600;}}\
           .btn{{display:inline-flex;align-items:center;justify-content:center;width:100%;background:#3b82f6;color:#fff;border:none;border-radius:9px;padding:10px 16px;font-size:13.5px;font-weight:600;cursor:pointer;text-decoration:none;transition:background .15s;}}\
           .btn:hover{{background:#2563eb;}}\
           .btn-sec{{display:inline-flex;align-items:center;justify-content:center;width:100%;background:#262626;color:#f3f0ef;border:1px solid #3a3939;border-radius:9px;padding:10px 16px;font-size:13.5px;font-weight:600;cursor:pointer;text-decoration:none;transition:background .15s;}}\
           .btn-sec:hover{{background:#303030;}}\
           .live-hint{{margin-top:12px;display:inline-flex;align-items:center;gap:7px;font-size:12px;color:#adabaa;}}\
           .dot{{width:7px;height:7px;border-radius:50%;background:#fbbf24;display:inline-block;animation:pulse 1.6s infinite;}}\
           @keyframes pulse{{0%,100%{{opacity:.35;}}50%{{opacity:1;}}}}\
           .foot{{margin-top:20px;padding-top:14px;border-top:1px solid #2b2a2a;display:flex;align-items:center;justify-content:space-between;font-size:11.5px;color:#787574;}}\
           .code{{font-family:ui-monospace,Consolas,monospace;background:#161616;border:1px solid #2b2a2a;padding:2px 7px;border-radius:6px;color:#adabaa;}}\
         </style></head><body>\
         <div class='card'>\
           <div class='ic-wrap'>{icon_svg}</div>\
           <div class='badge'>{badge_text}</div>\
           <h1>{heading}</h1>\
           <p>{description}</p>\
           {action_html}\
           <div class='foot'><span>{app_esc}</span><span class='code'>HTTP {code_num}</span></div>\
         </div>\
         {extra_script}\
         </body></html>",
        html_escape(&page_title),
    );

    let mut resp = (status, Html(html)).into_response();
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-cache, must-revalidate"),
    );
    resp.headers_mut()
        .insert("x-sharedxai-page", HeaderValue::from_static("status"));
    resp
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
            AuthOutcome::Paused { share_name } => {
                let state_url = format!("/{session}/{token}/_state");
                return render_status_page(StatusPageKind::Paused {
                    share_name,
                    state_url,
                });
            }
            AuthOutcome::Forbidden => {
                return render_status_page(StatusPageKind::InvalidLink);
            }
        };

    let _ = state.log_tx.send(ServerLogEvent::Request(format!(
        "[{session}] GET /browse/{rel_path}"
    )));

    let rules = state.rules.read().unwrap_or_else(|e| e.into_inner()).clone();
    let is_multi_root = share.is_multi_root();
    let is_virtual_root = rel_path.is_empty() && is_multi_root;

    let (rel_posix, active_root_canon, target_opt, mount_prefix) = if is_virtual_root {
        (String::new(), root_canon.clone(), None, None)
    } else {
        let Some((rp, rc, t)) = share.resolve_virtual_path(rel_path) else {
            return render_status_page(StatusPageKind::NotFound {
                back_url: Some(format!("{}/", share.base_prefix())),
            });
        };
        if !t.exists()
            || (!rp.is_empty()
                && share.is_virtual_path_hidden(&rp, &rc, &t, &rules, profile.as_deref()))
        {
            return render_status_page(StatusPageKind::NotFound {
                back_url: Some(format!("{}/", share.base_prefix())),
            });
        }
        let mp = if is_multi_root {
            rp.split('/').next().map(|s| s.to_string())
        } else {
            None
        };
        (rp, rc, Some(t), mp)
    };

    let root_name = if is_multi_root {
        format!(
            "{} ({} carpetas)",
            share.session_name,
            share.mounted_roots().len()
        )
    } else {
        root_canon
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Carpeta".to_string())
    };
    let base_prefix = share.base_prefix();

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
        let ic_svg = user_icon_svg(&p.icon);
        let ic_style = if p.icon_color.trim().is_empty() {
            String::new()
        } else {
            format!(" style='color:{};'", html_escape(p.icon_color.trim()))
        };
        format!(
            " <span class='badge badge-ic'><span style='display:inline-flex;align-items:center;'{ic_style}>{ic_svg}</span><span>{}</span></span> <a class='meta' style='margin-left:8px;' href='{base_prefix}/login'>Cambiar usuario</a> <a class='meta' style='margin-left:8px;' href='{base_prefix}/logout'>Salir</a>",
            html_escape(&p.label)
        )
    } else if share.multi_user {
        format!(
            " <span class='badge badge-ic'>{LUCIDE_GLOBE_SVG}<span>Global</span></span> <a class='meta' style='margin-left:8px;' href='{base_prefix}/login'>Cambiar usuario</a>"
        )
    } else if share.global_has_password() {
        format!(
            " <span class='badge badge-ic'>{LUCIDE_GLOBE_SVG}<span>Global</span></span> <a class='meta' style='margin-left:8px;' href='{base_prefix}/logout'>Salir</a>"
        )
    } else {
        String::new()
    };

    let state_url = format!("{base_prefix}/_state{key_q_only}");
    let initial_sig = compute_share_signature(&share, &rules, profile.as_deref());

    if let Some(ref target) = target_opt
        && target.is_file() {
            let allow_dl = share.is_download_allowed_for(&rel_posix, profile.as_deref());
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
                format!(
                    "<div class='preview-box'><iframe src='{view_url}#toolbar={tb}'></iframe></div>"
                )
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
            } else if rules.is_readable_text(target) {
                let text = fs::read(target)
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

            let path_nav = render_path_navbar(&base_prefix, &rel_posix, &key_q_only, true);
            let live_script = render_live_sync_script(&state_url, &initial_sig, "file-view");
            let body_cls = if allow_dl {
                "file-view"
            } else {
                "file-view no-copy"
            };
            return Html(format!(
                "<!doctype html><html><head><meta charset='utf-8'><title>{}</title>{STYLE}</head><body class='{body_cls}'>\
                 <div class='header'><div><div class='meta header-meta'><span>Carpeta compartida: {}</span>{logout_html}</div></div>{dl_header_html}</div>\
                 {path_nav}{content_html}{dl_mobile_html}{live_script}</body></html>",
                html_escape(&fname),
                html_escape(&root_name)
            ))
            .into_response();
        }

    let mode_badge = if share.allow_downloads {
        "Lectura y descargas"
    } else {
        "Solo lectura"
    };

    let entries: Vec<(String, String, PathBuf)> = if is_virtual_root {
        share
            .mounted_roots()
            .into_iter()
            .filter(|(mname, mdir)| {
                mdir.is_dir() && !share.is_hidden_effective(mname, false, profile.as_deref())
            })
            .map(|(mname, mdir)| (mname.clone(), mname, mdir))
            .collect()
    } else if let Some(ref target) = target_opt {
        let mut list: Vec<(String, String, PathBuf)> = fs::read_dir(target)
            .ok()
            .map(|rd| {
                rd.filter_map(|e| e.ok().map(|x| x.path()))
                    .filter_map(|p| {
                        let sub_rel = to_posix_rel(&active_root_canon, &p);
                        let entry_rel_posix = match &mount_prefix {
                            Some(mp) => {
                                if sub_rel.is_empty() {
                                    mp.clone()
                                } else {
                                    format!("{mp}/{sub_rel}")
                                }
                            }
                            None => sub_rel,
                        };
                        if share.is_virtual_path_hidden(
                            &entry_rel_posix,
                            &active_root_canon,
                            &p,
                            &rules,
                            profile.as_deref(),
                        ) {
                            return None;
                        }
                        let name = p
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        Some((name, entry_rel_posix, p))
                    })
                    .collect()
            })
            .unwrap_or_default();

        list.sort_by(|a, b| {
            b.2.is_dir()
                .cmp(&a.2.is_dir())
                .then_with(|| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()))
        });
        list
    } else {
        Vec::new()
    };

    let allow_dir_dl = share.is_download_allowed_for(&rel_posix, profile.as_deref());
    let mut downloadable_count = 0usize;

    let mut folders_html = String::new();
    let mut files_html = String::new();

    for (name, entry_rel_posix, entry) in entries {
        let erel = encode_path_segments(&entry_rel_posix);
        let name_esc = html_escape(&name);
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
        let href = format!("{base_prefix}/browse/{erel}{key_q_only}");
        if entry.is_dir() {
            folders_html.push_str(&format!(
                "<li{li_attrs}><div class='entry-head'>{cb_html}<a class='entry-link' href='{href}' title='{name_esc}'><span class='entry-ic ic-dir'>{LUCIDE_FOLDER_SVG}</span><span class='entry-name'>{name_esc}/</span></a></div><span class='meta'>Carpeta</span></li>"
            ));
        } else {
            let size_kb = fs::metadata(&entry)
                .map(|m| (m.len() / 1024).max(1))
                .unwrap_or(1);
            let ext = entry
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let (ic_svg, ic_cls) = web_file_icon(&ext);
            let preview_inner = if IMAGE_EXTS.contains(&ext.as_str()) {
                let thumb_url = format!("{base_prefix}/view/{erel}{key_q_only}");
                format!("<img src='{thumb_url}' loading='lazy' alt='{name_esc}' />")
            } else {
                let ext_label = if ext.is_empty() {
                    format!("{size_kb} KB")
                } else {
                    format!("{} · {size_kb} KB", html_escape(&ext.to_ascii_uppercase()))
                };
                format!(
                    "<span class='pv-ic {ic_cls}'>{ic_svg}</span><span class='pv-meta'>{ext_label}</span>"
                )
            };
            files_html.push_str(&format!(
                "<li{li_attrs}><div class='entry-head'>{cb_html}<a class='entry-link' href='{href}' title='{name_esc}'><span class='entry-ic {ic_cls}'>{ic_svg}</span><span class='entry-name'>{name_esc}</span></a></div><a class='card-preview' href='{href}' tabindex='-1'>{preview_inner}</a><span class='meta'>{size_kb} KB</span></li>"
            ));
        }
    }

    let entries_body_html = if folders_html.is_empty() && files_html.is_empty() {
        "<div class='entries-wrap'><ul class='list'><li class='meta'>Carpeta vacía o sin archivos visibles para tu perfil.</li></ul></div>".to_string()
    } else {
        let mut s = String::from("<div class='entries-wrap'>");
        if !folders_html.is_empty() {
            s.push_str("<div class='group-label'>Carpetas</div><ul class='list list-folders'>");
            s.push_str(&folders_html);
            s.push_str("</ul>");
        }
        if !files_html.is_empty() {
            s.push_str("<div class='group-label'>Archivos</div><ul class='list list-files'>");
            s.push_str(&files_html);
            s.push_str("</ul>");
        }
        s.push_str("</div>");
        s
    };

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
             <form id='zip-form' method='POST' action='{zip_selected_url}' style='display:none;'></form>"
        );
        (desktop_btns, mobile_bar, sel_footer)
    } else {
        (String::new(), String::new(), String::new())
    };

    let path_nav = render_path_navbar(&base_prefix, &rel_posix, &key_q_only, false);
    let view_switch_html = format!(
        "<div class='view-switch' role='group' aria-label='Modo de vista'>\
           <button type='button' class='view-btn active' id='btn-view-list' title='Vista de lista' aria-label='Vista de lista'>{LUCIDE_LIST_SVG}</button>\
           <button type='button' class='view-btn' id='btn-view-grid' title='Vista de cuadrícula' aria-label='Vista de cuadrícula'>{LUCIDE_GRID_SVG}</button>\
         </div>"
    );
    let dir_json = serde_json::to_string(&rel_posix).unwrap_or_else(|_| "\"\"".to_string());
    let dir_script = format!(
        "<script>\
         (function(){{\
           const currentDir = {dir_json};\
           window.__sharedxaiSetSelect = function(on){{ document.body.classList.toggle('select-mode', !!on); }};\
           window.__sharedxaiBind = function(){{\
             const b = document.body;\
             const bl = document.getElementById('btn-view-list');\
             const bg = document.getElementById('btn-view-grid');\
             function applyView(m){{\
               const g = m === 'grid';\
               b.classList.toggle('grid-view', g);\
               if(bl) bl.classList.toggle('active', !g);\
               if(bg) bg.classList.toggle('active', g);\
             }}\
             try{{ applyView(localStorage.getItem('sharedai_view_mode') || 'list'); }}catch(_){{ applyView('list'); }}\
             if(bl) bl.addEventListener('click', () => {{ applyView('list'); try{{ localStorage.setItem('sharedai_view_mode', 'list'); }}catch(_){{}} }});\
             if(bg) bg.addEventListener('click', () => {{ applyView('grid'); try{{ localStorage.setItem('sharedai_view_mode', 'grid'); }}catch(_){{}} }});\
             const items = Array.from(document.querySelectorAll('li.selectable'));\
             const toggleBtn = document.getElementById('btn-toggle-select');\
             const countEl = document.getElementById('sel-count');\
             const allBtn = document.getElementById('btn-sel-all');\
             const cancelBtn = document.getElementById('btn-sel-cancel');\
             const zipBtn = document.getElementById('btn-sel-zip');\
             const zipLabel = document.getElementById('btn-sel-zip-label');\
             const form = document.getElementById('zip-form');\
             if(!items.length || !countEl || !allBtn || !cancelBtn || !zipBtn || !zipLabel || !form){{\
               b.classList.remove('select-mode');\
               window.__sharedxaiSetSelect = function(){{ b.classList.remove('select-mode'); }};\
               return;\
             }}\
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
               b.classList.toggle('select-mode', on);\
               if(toggleBtn){{ toggleBtn.querySelector('span').textContent = on ? 'Cancelar' : 'Seleccionar'; }}\
               if(!on){{ items.forEach(li => {{ li.querySelector('.sel-cb').checked = false; }}); }}\
               updateUI();\
             }}\
             window.__sharedxaiSetSelect = setSelectMode;\
             if(toggleBtn){{ toggleBtn.addEventListener('click', () => setSelectMode(!b.classList.contains('select-mode'))); }}\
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
                 if(b.classList.contains('select-mode') || e.touches.length !== 1) return;\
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
                 if(pressTimer || suppressClick || b.classList.contains('select-mode')){{ e.preventDefault(); }}\
               }});\
               li.addEventListener('click', (e) => {{\
                 if(suppressClick){{ e.preventDefault(); return; }}\
                 if(!b.classList.contains('select-mode')) return;\
                 if(e.target !== cb){{ e.preventDefault(); cb.checked = !cb.checked; }}\
                 updateUI();\
               }});\
             }});\
             updateUI();\
           }};\
           if(!window.__sharedxaiEscBound){{\
             window.__sharedxaiEscBound = true;\
             document.addEventListener('keydown', (e) => {{\
               if(e.key === 'Escape' && document.body.classList.contains('select-mode')){{ window.__sharedxaiSetSelect(false); }}\
             }});\
           }}\
           window.__sharedxaiBind();\
         }})();\
         </script>"
    );
    let live_script = render_live_sync_script(&state_url, &initial_sig, "dir-view");

    Html(format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>{}</title>{STYLE}</head><body class='dir-view'>\
         <script>try{{if(localStorage.getItem('sharedai_view_mode')==='grid')document.body.classList.add('grid-view');}}catch(_){{}}</script>\
         <div class='header'><div><div class='meta header-meta'><span>Carpeta compartida: {}</span><span class='badge'>{mode_badge}</span>{logout_html}</div></div>\
         <div class='header-actions'>{view_switch_html}{dir_actions_desktop}<a class='btn-sec' href='{bundle_url}' target='_blank'>Ver bundle.txt</a></div></div>\
         {path_nav}{entries_body_html}{dir_dl_mobile}{dir_select_footer}{dir_script}{live_script}</body></html>",
        html_escape(&root_name),
        html_escape(&root_name)
    ))
    .into_response()
}

fn render_live_sync_script(state_url: &str, initial_sig: &str, view_kind: &str) -> String {
    let url_json = serde_json::to_string(state_url).unwrap_or_else(|_| "\"\"".to_string());
    let sig_json = serde_json::to_string(initial_sig).unwrap_or_else(|_| "\"\"".to_string());
    let kind_json = serde_json::to_string(view_kind).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        "<script>\
         (function(){{\
           const stateUrl = {url_json};\
           const viewKind = {kind_json};\
           let curSig = {sig_json};\
           let busy = false;\
           function bindPathBar(){{\
             const el = document.querySelector('.path-crumbs');\
             if(!el) return;\
             el.scrollLeft = el.scrollWidth;\
             el.addEventListener('wheel', (e) => {{\
               if(el.scrollWidth <= el.clientWidth) return;\
               if(Math.abs(e.deltaY) > Math.abs(e.deltaX)){{\
                 e.preventDefault();\
                 el.scrollLeft += e.deltaY;\
               }}\
             }}, {{ passive: false }});\
           }}\
           bindPathBar();\
           function isNoCopy(){{ return document.body && document.body.classList.contains('no-copy'); }}\
           document.addEventListener('copy', (e) => {{ if(isNoCopy()){{ e.preventDefault(); }} }});\
           document.addEventListener('cut', (e) => {{ if(isNoCopy()){{ e.preventDefault(); }} }});\
           document.addEventListener('selectstart', (e) => {{\
             if(isNoCopy() && e.target && e.target.closest && e.target.closest('pre')){{ e.preventDefault(); }}\
           }});\
           document.addEventListener('dragstart', (e) => {{\
             if(isNoCopy() && e.target && e.target.closest && e.target.closest('pre')){{ e.preventDefault(); }}\
           }});\
           document.addEventListener('contextmenu', (e) => {{\
             if(isNoCopy() && e.target && e.target.closest && e.target.closest('pre')){{ e.preventDefault(); }}\
           }});\
           document.addEventListener('keydown', (e) => {{\
             if(!isNoCopy()) return;\
             if(e.ctrlKey || e.metaKey){{\
               const k = (e.key || '').toLowerCase();\
               if(k === 'c' || k === 'x' || k === 'a' || k === 's'){{ e.preventDefault(); }}\
             }}\
           }});\
           async function refreshDom(){{\
             const res = await fetch(window.location.href, {{ cache: 'no-store', credentials: 'same-origin' }});\
             if(!res.ok){{ window.location.reload(); return; }}\
             const html = await res.text();\
             const doc = new DOMParser().parseFromString(html, 'text/html');\
             if(!doc.body || !doc.body.classList.contains(viewKind)){{ window.location.reload(); return; }}\
             const y = window.scrollY;\
             const keepGrid = document.body.classList.contains('grid-view');\
             const keepSel = document.body.classList.contains('select-mode') && !!doc.getElementById('btn-toggle-select');\
             const nextNoCopy = doc.body.classList.contains('no-copy');\
             doc.body.querySelectorAll('script').forEach(s => s.remove());\
             document.body.innerHTML = doc.body.innerHTML;\
             document.body.classList.toggle('grid-view', keepGrid);\
             document.body.classList.toggle('select-mode', keepSel);\
             document.body.classList.toggle('no-copy', nextNoCopy);\
             if(nextNoCopy && window.getSelection){{ try{{ window.getSelection().removeAllRanges(); }}catch(_){{}} }}\
             bindPathBar();\
             if(window.__sharedxaiBind) window.__sharedxaiBind();\
             if(keepSel && window.__sharedxaiSetSelect) window.__sharedxaiSetSelect(true);\
             window.scrollTo(0, y);\
           }}\
           async function poll(){{\
             if(busy || document.visibilityState !== 'visible') return;\
             busy = true;\
             try{{\
               const r = await fetch(stateUrl, {{ cache: 'no-store', credentials: 'same-origin' }});\
               if(r.status === 401 || r.status === 403){{ window.location.reload(); return; }}\
               if(r.ok){{\
                 const data = await r.json();\
                 if(data && data.sig && data.sig !== curSig){{\
                   curSig = data.sig;\
                   await refreshDom();\
                 }}\
               }}\
             }}catch(_){{}}\
             finally{{ busy = false; }}\
           }}\
           setInterval(poll, 1200);\
           document.addEventListener('visibilitychange', () => {{ if(document.visibilityState === 'visible') poll(); }});\
         }})();\
         </script>"
    )
}

fn encode_path_segments(rel_posix: &str) -> String {
    rel_posix
        .split('/')
        .map(|seg| urlencoding::encode(seg).into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

const LUCIDE_GLOBE_SVG: &str = "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><circle cx='12' cy='12' r='10'/><path d='M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20'/><path d='M2 12h20'/></svg>";

fn user_icon_svg(id: &str) -> &'static str {
    match id {
        "shield" => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z'/></svg>",
        "code" => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><polyline points='16 18 22 12 16 6'/><polyline points='8 6 2 12 8 18'/></svg>",
        "terminal" => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><polyline points='4 17 10 11 4 5'/><line x1='12' x2='20' y1='19' y2='19'/></svg>",
        "briefcase" => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M16 20V4a2 2 0 0 0-2-2h-4a2 2 0 0 0-2 2v16'/><rect width='20' height='14' x='2' y='6' rx='2'/></svg>",
        "crown" => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M11.562 3.266a.5.5 0 0 1 .876 0L15.39 8.87a1 1 0 0 0 1.516.294L21.183 5.5a.5.5 0 0 1 .798.519l-2.834 10.246a1 1 0 0 1-.956.734H5.81a1 1 0 0 1-.957-.734L2.02 6.02a.5.5 0 0 1 .798-.519l4.276 3.664a1 1 0 0 0 1.516-.294z'/><path d='M5 21h14'/></svg>",
        "star" => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.123 2.123 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.123 2.123 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.122 2.122 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.122 2.122 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.122 2.122 0 0 0 1.597-1.16z'/></svg>",
        "bot" => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M12 8V4H8'/><rect width='16' height='12' x='4' y='8' rx='2'/><path d='M2 14h2'/><path d='M20 14h2'/><path d='M15 13v2'/><path d='M9 13v2'/></svg>",
        "laptop" => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M20 16V7a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v9m16 0H4m16 0 1.28 2.55a1 1 0 0 1-.9 1.45H3.62a1 1 0 0 1-.9-1.45L4 16'/></svg>",
        "key" => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z'/><circle cx='16.5' cy='7.5' r='.5' fill='currentColor'/></svg>",
        "wrench" => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z'/></svg>",
        "heart" => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M19 14c1.49-1.46 3-3.21 3-5.5A5.5 5.5 0 0 0 16.5 3c-1.76 0-3 .5-4.5 2-1.5-1.5-2.74-2-4.5-2A5.5 5.5 0 0 0 2 8.5c0 2.3 1.5 4.05 3 5.5l7 7Z'/></svg>",
        _ => "<svg viewBox='0 0 24 24' fill='none' stroke='currentColor' stroke-width='2' stroke-linecap='round' stroke-linejoin='round' aria-hidden='true'><path d='M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2'/><circle cx='12' cy='7' r='4'/></svg>",
    }
}
