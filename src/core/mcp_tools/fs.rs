use super::{
    collect_files, is_hidden_abs, project_root_canon, require_project_root, resolve_path,
    SKIP_DIRS,
};
use crate::core::mcp::McpProfile;
use crate::core::mcp_docs;
use globset::Glob;
use regex::RegexBuilder;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

pub(super) fn tool_read_files(profile: &McpProfile, args: &Value) -> Result<String, String> {
    let paths = args
        .get("paths")
        .and_then(|v| v.as_array())
        .ok_or("Falta el parámetro 'paths' (array de rutas).")?;
    if paths.is_empty() {
        return Err("La lista 'paths' está vacía.".to_string());
    }
    let max_lines = args
        .get("max_lines_per_file")
        .and_then(|v| v.as_u64())
        .unwrap_or(200)
        .clamp(10, 2000) as usize;

    let mut sections = Vec::new();
    for item in paths.iter().take(20) {
        let Some(p_str) = item.as_str() else { continue };
        match resolve_path(profile, p_str, false) {
            Err(e) => sections.push(format!("=== {p_str} ===\n[ERROR] {e}")),
            Ok(abs) => {
                let ext = abs
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(ext.as_str(), "pdf" | "docx" | "xlsx" | "xlsm") {
                    match mcp_docs::read_document(&abs, &json!({ "max_chars": 12000 })) {
                        Ok(txt) => sections.push(format!("=== {p_str} ===\n{txt}")),
                        Err(e) => sections.push(format!("=== {p_str} ===\n[ERROR] {e}")),
                    }
                } else {
                    let sub_args = json!({ "path": p_str, "start_line": 1, "end_line": max_lines });
                    match tool_read_file(profile, &sub_args) {
                        Ok(txt) => sections.push(format!("=== {p_str} ===\n{txt}")),
                        Err(e) => sections.push(format!("=== {p_str} ===\n[ERROR] {e}")),
                    }
                }
            }
        }
    }
    Ok(sections.join("\n\n"))
}

pub(super) fn tool_write_files(profile: &McpProfile, args: &Value) -> Result<String, String> {
    if profile.read_only {
        return Err("Modo solo lectura activo: escritura bloqueada.".to_string());
    }
    let files = args
        .get("files")
        .and_then(|v| v.as_array())
        .ok_or("Falta el parámetro 'files' (array de { path, content }).")?;
    if files.is_empty() {
        return Err("La lista 'files' está vacía.".to_string());
    }
    let mut results = Vec::new();
    for entry in files.iter().take(50) {
        let path_str = entry
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or("Cada elemento en 'files' requiere 'path'.")?;
        let content = entry
            .get("content")
            .and_then(|v| v.as_str())
            .ok_or("Cada elemento en 'files' requiere 'content'.")?;
        let abs = resolve_path(profile, path_str, true)?;
        if let Some(parent) = abs.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("No se pudo crear directorio para {path_str}: {e}"))?;
        }
        fs::write(&abs, content).map_err(|e| format!("Error escribiendo {path_str}: {e}"))?;
        results.push(format!("OK {path_str} ({} bytes)", content.len()));
    }
    Ok(results.join("\n"))
}


pub(super) fn tool_read_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
    let raw_path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or("Falta el parámetro 'path'.")?;
    let target = resolve_path(profile, raw_path, false)?;
    if !target.is_file() {
        return Err(format!("Archivo no encontrado: {raw_path}"));
    }
    let bytes = fs::read(&target).map_err(|e| format!("Error leyendo archivo: {e}"))?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err("Archivo demasiado grande (>2 MB) para lectura completa.".to_string());
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();

    let start_arg = args.get("start_line").and_then(|v| v.as_i64());
    let end_arg = args.get("end_line").and_then(|v| v.as_i64());

    let (start_idx, end_idx) = match start_arg {
        Some(s) if s < 0 => {
            let tail_n = (-s) as usize;
            (total.saturating_sub(tail_n), total)
        }
        Some(s) => {
            let st = (s.max(1) as usize).saturating_sub(1).min(total);
            let en = end_arg
                .map(|e| (e.max(1) as usize).min(total))
                .unwrap_or((st + 400).min(total));
            (st, en.max(st))
        }
        None => (0, total.min(400)),
    };

    let mut out = format!(
        "File: {} (lines {}-{} of {total})\n\n",
        raw_path,
        if total == 0 { 0 } else { start_idx + 1 },
        end_idx
    );
    for (idx, line) in lines[start_idx..end_idx].iter().enumerate() {
        out.push_str(&format!("{:>4} | {line}\n", start_idx + idx + 1));
    }
    Ok(out)
}

pub(super) fn tool_write_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
    if profile.read_only {
        return Err("Modo Solo Lectura activo: no se permiten escrituras.".to_string());
    }
    let raw_path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or("Falta el parámetro 'path'.")?;
    let content = args
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or("Falta el parámetro 'content'.")?;
    let target = resolve_path(profile, raw_path, true)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("No se pudo crear carpeta padre: {e}"))?;
    }
    fs::write(&target, content.as_bytes()).map_err(|e| format!("Error escribiendo archivo: {e}"))?;
    Ok(format!("Wrote {} ({} bytes)", raw_path, content.len()))
}

pub(super) fn tool_edit_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
    if profile.read_only {
        return Err("Modo Solo Lectura activo: no se permiten ediciones.".to_string());
    }
    let raw_path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or("Falta el parámetro 'path'.")?;
    let old_text = args
        .get("old_text")
        .and_then(|v| v.as_str())
        .ok_or("Falta el parámetro 'old_text'.")?;
    let new_text = args
        .get("new_text")
        .and_then(|v| v.as_str())
        .ok_or("Falta el parámetro 'new_text'.")?;
    let expected = args
        .get("expected_replacements")
        .and_then(|v| v.as_u64())
        .unwrap_or(1) as usize;

    let target = resolve_path(profile, raw_path, true)?;
    let raw_content = fs::read_to_string(&target).map_err(|e| format!("Error leyendo archivo: {e}"))?;
    let uses_crlf = raw_content.contains("\r\n");
    let norm_content = raw_content.replace("\r\n", "\n");
    let norm_old = old_text.replace("\r\n", "\n");
    let norm_new = new_text.replace("\r\n", "\n");

    let count = norm_content.matches(&norm_old).count();
    if count == 0 {
        return Err(format!("No se encontró 'old_text' en {raw_path}."));
    }
    if count != expected {
        return Err(format!(
            "Se encontraron {count} coincidencias en {raw_path}, se esperaban {expected}."
        ));
    }
    let replaced = norm_content.replace(&norm_old, &norm_new);
    let final_content = if uses_crlf {
        replaced.replace('\n', "\r\n")
    } else {
        replaced
    };
    fs::write(&target, final_content.as_bytes())
        .map_err(|e| format!("Error guardando edición: {e}"))?;
    Ok(format!("Edited {raw_path} ({count} replacement(s))"))
}

pub(super) fn tool_multi_edit_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
    if profile.read_only {
        return Err("Modo Solo Lectura activo: no se permiten ediciones.".to_string());
    }
    let raw_path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or("Falta el parámetro 'path'.")?;
    let edits = args
        .get("edits")
        .and_then(|v| v.as_array())
        .ok_or("Falta el arreglo 'edits'.")?;

    let target = resolve_path(profile, raw_path, true)?;
    let raw_content = fs::read_to_string(&target).map_err(|e| format!("Error leyendo archivo: {e}"))?;
    let uses_crlf = raw_content.contains("\r\n");
    let mut work = raw_content.replace("\r\n", "\n");

    for (idx, ed) in edits.iter().enumerate() {
        let old_t = ed
            .get("old_text")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("Edit #{}: falta old_text", idx + 1))?
            .replace("\r\n", "\n");
        let new_t = ed
            .get("new_text")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("Edit #{}: falta new_text", idx + 1))?
            .replace("\r\n", "\n");
        let c = work.matches(&old_t).count();
        if c == 0 {
            return Err(format!("Edit #{}: old_text no encontrado (sin cambios).", idx + 1));
        }
        if c > 1 {
            return Err(format!(
                "Edit #{}: old_text no es único ({c} coincidencias, sin cambios).",
                idx + 1
            ));
        }
        work = work.replacen(&old_t, &new_t, 1);
    }

    let final_content = if uses_crlf {
        work.replace('\n', "\r\n")
    } else {
        work
    };
    fs::write(&target, final_content.as_bytes())
        .map_err(|e| format!("Error guardando ediciones: {e}"))?;
    Ok(format!("Applied {} atomic edit(s) to {raw_path}", edits.len()))
}

pub(super) fn tool_delete_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
    if profile.read_only {
        return Err("Modo Solo Lectura activo: no se permiten eliminaciones.".to_string());
    }
    let raw_path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or("Falta el parámetro 'path'.")?;
    let recursive = args
        .get("recursive")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let target = resolve_path(profile, raw_path, true)?;
    if let Ok(root) = require_project_root(profile) {
        if target == root {
            return Err("No se puede eliminar la carpeta raíz del proyecto.".to_string());
        }
    }
    if target.is_dir() {
        if recursive {
            fs::remove_dir_all(&target).map_err(|e| format!("Error eliminando carpeta: {e}"))?;
        } else {
            fs::remove_dir(&target).map_err(|e| {
                format!("Error eliminando carpeta (usa recursive: true si no está vacía): {e}")
            })?;
        }
    } else if target.exists() {
        fs::remove_file(&target).map_err(|e| format!("Error eliminando archivo: {e}"))?;
    } else {
        return Err(format!("No existe: {raw_path}"));
    }
    Ok(format!("Deleted {raw_path}"))
}

pub(super) fn tool_move_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
    if profile.read_only {
        return Err("Modo Solo Lectura activo: no se permite mover archivos.".to_string());
    }
    let src_raw = args
        .get("source")
        .and_then(|v| v.as_str())
        .ok_or("Falta 'source'.")?;
    let dst_raw = args
        .get("destination")
        .and_then(|v| v.as_str())
        .ok_or("Falta 'destination'.")?;
    let src = resolve_path(profile, src_raw, true)?;
    let dst = resolve_path(profile, dst_raw, true)?;
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Error creando destino: {e}"))?;
    }
    fs::rename(&src, &dst).map_err(|e| format!("Error moviendo archivo: {e}"))?;
    Ok(format!("Moved {src_raw} -> {dst_raw}"))
}


pub(super) fn tool_list_directory(profile: &McpProfile, args: &Value) -> Result<String, String> {
    let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
    let target = resolve_path(profile, raw_path, false)?;
    if !target.is_dir() {
        return Err(format!("No es una carpeta: {raw_path}"));
    }
    let root_canon = project_root_canon(profile);
    let mut entries: Vec<_> = fs::read_dir(&target)
        .map_err(|e| format!("Error leyendo directorio: {e}"))?
        .filter_map(|e| e.ok())
        .filter(|e| !is_hidden_abs(profile, root_canon.as_deref(), &e.path()))
        .collect();
    entries.sort_by_key(|e| e.file_name());

    let mut out = format!("Directory: {raw_path}\n\n");
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        if let Ok(md) = e.metadata() {
            if md.is_dir() {
                out.push_str(&format!("[DIR]  {name}/\n"));
            } else {
                out.push_str(&format!("[FILE] {name} ({} bytes)\n", md.len()));
            }
        }
    }
    Ok(out)
}

pub(super) fn tool_directory_tree(profile: &McpProfile, args: &Value) -> Result<String, String> {
    let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
    let max_depth = args
        .get("max_depth")
        .and_then(|v| v.as_u64())
        .unwrap_or(3)
        .clamp(1, 8) as usize;
    let max_entries = args
        .get("max_entries")
        .and_then(|v| v.as_u64())
        .unwrap_or(200)
        .clamp(10, 1000) as usize;
    let target = resolve_path(profile, raw_path, false)?;
    if !target.is_dir() {
        return Err(format!("No es una carpeta: {raw_path}"));
    }
    let root_canon = project_root_canon(profile);

    let mut out = format!("{raw_path}/\n");
    let mut count = 0usize;

    #[allow(clippy::too_many_arguments)]
    fn walk_tree(
        dir: &Path,
        profile: &McpProfile,
        root_canon: Option<&Path>,
        prefix: &str,
        depth: usize,
        max_depth: usize,
        max_entries: usize,
        count: &mut usize,
        out: &mut String,
    ) {
        if depth > max_depth || *count >= max_entries {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        let mut items: Vec<_> = rd
            .filter_map(|e| e.ok())
            .filter(|e| !e.file_type().map(|ft| ft.is_symlink()).unwrap_or(true))
            .filter(|e| !is_hidden_abs(profile, root_canon, &e.path()))
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                !(e.file_type().map(|ft| ft.is_dir()).unwrap_or(false)
                    && SKIP_DIRS.contains(&name.as_str()))
            })
            .collect();
        items.sort_by(|a, b| {
            let ad = a.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
            let bd = b.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
            bd.cmp(&ad)
                .then_with(|| a.file_name().to_ascii_lowercase().cmp(&b.file_name().to_ascii_lowercase()))
        });
        let len = items.len();
        for (i, entry) in items.into_iter().enumerate() {
            if *count >= max_entries {
                out.push_str(&format!("... (truncated at {max_entries} entries)\n"));
                return;
            }
            *count += 1;
            let last = i + 1 == len;
            let branch = if last { "└── " } else { "├── " };
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
            if is_dir {
                out.push_str(&format!("{prefix}{branch}{name}/\n"));
                let next_prefix = format!("{prefix}{}", if last { "    " } else { "│   " });
                walk_tree(
                    &entry.path(),
                    profile,
                    root_canon,
                    &next_prefix,
                    depth + 1,
                    max_depth,
                    max_entries,
                    count,
                    out,
                );
            } else {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                out.push_str(&format!("{prefix}{branch}{name} ({size} B)\n"));
            }
        }
    }

    walk_tree(
        &target,
        profile,
        root_canon.as_deref(),
        "",
        1,
        max_depth,
        max_entries,
        &mut count,
        &mut out,
    );
    Ok(out)
}


pub(super) fn tool_find_files(profile: &McpProfile, args: &Value) -> Result<String, String> {
    let pattern = args
        .get("pattern")
        .and_then(|v| v.as_str())
        .ok_or("Falta el parámetro 'pattern'.")?;
    let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
    let max_results = args
        .get("max_results")
        .and_then(|v| v.as_u64())
        .unwrap_or(200)
        .clamp(1, 1000) as usize;
    let target = resolve_path(profile, raw_path, false)?;
    let glob_pat = if pattern.contains('/') || pattern.contains('*') {
        pattern.to_string()
    } else {
        format!("*{pattern}*")
    };
    let matcher = Glob::new(&glob_pat)
        .map_err(|e| format!("Patrón glob inválido: {e}"))?
        .compile_matcher();

    let root_canon = project_root_canon(profile);
    let files = collect_files(&target, 20_000, profile, root_canon.as_deref());
    let mut matches = Vec::new();
    for f in files {
        let rel = f
            .strip_prefix(&target)
            .unwrap_or(&f)
            .to_string_lossy()
            .replace('\\', "/");
        let fname = f
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if matcher.is_match(&rel) || matcher.is_match(&fname) {
            matches.push(rel);
            if matches.len() >= max_results {
                break;
            }
        }
    }
    if matches.is_empty() {
        Ok("No files matched.".to_string())
    } else {
        Ok(matches.join("\n"))
    }
}

pub(super) fn tool_search_files(profile: &McpProfile, args: &Value) -> Result<String, String> {
    let query = args
        .get("query")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or("Falta el parámetro 'query'.")?;
    let raw_path = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
    let is_regex = args.get("regex").and_then(|v| v.as_bool()).unwrap_or(false);
    let ci = args
        .get("case_insensitive")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let file_pat = args
        .get("file_pattern")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    let ctx_lines = args
        .get("context_lines")
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        .min(5) as usize;
    let max_results = args
        .get("max_results")
        .and_then(|v| v.as_u64())
        .unwrap_or(100)
        .clamp(1, 500) as usize;

    let target = resolve_path(profile, raw_path, false)?;
    let file_matcher = match file_pat {
        Some(p) => Some(
            Glob::new(p)
                .map_err(|e| format!("file_pattern inválido: {e}"))?
                .compile_matcher(),
        ),
        None => None,
    };
    let re = if is_regex {
        Some(
            RegexBuilder::new(query)
                .case_insensitive(ci)
                .size_limit(2 * 1024 * 1024)
                .build()
                .map_err(|e| format!("Regex inválido: {e}"))?,
        )
    } else {
        None
    };
    let q_low = query.to_ascii_lowercase();

    let root_canon = project_root_canon(profile);
    let files = collect_files(&target, 15_000, profile, root_canon.as_deref());
    let mut results = Vec::new();
    for f in files {
        let rel = f
            .strip_prefix(&target)
            .unwrap_or(&f)
            .to_string_lossy()
            .replace('\\', "/");
        if let Some(ref fm) = file_matcher {
            let fname = f
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if !fm.is_match(&rel) && !fm.is_match(&fname) {
                continue;
            }
        }
        let Ok(bytes) = fs::read(&f) else { continue };
        if bytes.len() > 1024 * 1024 || bytes.iter().take(4096).any(|&b| b == 0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let matched = if let Some(ref r) = re {
                r.is_match(line)
            } else if ci {
                line.to_ascii_lowercase().contains(&q_low)
            } else {
                line.contains(query)
            };
            if matched {
                if ctx_lines == 0 {
                    results.push(format!("{rel}:{}: {}", i + 1, line.trim_end()));
                } else {
                    let s = i.saturating_sub(ctx_lines);
                    let e = (i + ctx_lines + 1).min(lines.len());
                    let mut blk = String::new();
                    for (j, l) in lines[s..e].iter().enumerate() {
                        let sep = if s + j == i { ':' } else { '-' };
                        blk.push_str(&format!("{rel}{sep}{}{sep} {}\n", s + j + 1, l.trim_end()));
                    }
                    results.push(blk.trim_end().to_string());
                }
                if results.len() >= max_results {
                    return Ok(results.join("\n"));
                }
            }
        }
    }

    if results.is_empty() {
        Ok("No matches.".to_string())
    } else {
        Ok(results.join("\n"))
    }
}

pub(super) fn tool_get_file_info(profile: &McpProfile, args: &Value) -> Result<String, String> {
    let raw_path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or("Falta 'path'.")?;
    let target = resolve_path(profile, raw_path, false)?;
    let md = fs::metadata(&target).map_err(|e| format!("No se pudo leer metadata: {e}"))?;
    let kind = if md.is_dir() { "directory" } else { "file" };
    let mtime = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Ok(format!(
        "path: {raw_path}\ntype: {kind}\nsize: {} bytes\nmodified_unix: {mtime}",
        md.len()
    ))
}

