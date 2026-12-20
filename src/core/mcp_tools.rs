use crate::core::mcp::{McpProfile, McpRuntimeState};
use crate::core::{mcp_docs, mcp_ext};
use globset::Glob;
use regex::RegexBuilder;
use serde_json::{json, Value};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    "__pycache__",
    ".venv",
    "venv",
];

pub fn list_tools_json(auto_approve: bool) -> Value {
    let mutating_ro = auto_approve;
    let tools = vec![
        tool_def(
            "read_file",
            "Read a text file from the active project folder with line numbers (supports positive start_line/end_line or negative start_line to tail last N lines).",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "start_line": { "type": "number" },
                    "end_line": { "type": "number" }
                },
                "required": ["path"]
            }),
            true,
        ),
        tool_def(
            "write_file",
            "Create or overwrite a text file inside the project folder.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
            mutating_ro,
        ),
        tool_def(
            "edit_file",
            "Replace exact text in a file preserving CRLF/LF line endings. Supports expected_replacements (default 1).",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "old_text": { "type": "string" },
                    "new_text": { "type": "string" },
                    "expected_replacements": { "type": "number" }
                },
                "required": ["path", "old_text", "new_text"]
            }),
            mutating_ro,
        ),
        tool_def(
            "multi_edit_file",
            "Apply multiple exact text replacements atomically to a single file.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "edits": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "old_text": { "type": "string" },
                                "new_text": { "type": "string" }
                            },
                            "required": ["old_text", "new_text"]
                        }
                    }
                },
                "required": ["path", "edits"]
            }),
            mutating_ro,
        ),
        tool_def(
            "delete_file",
            "Delete a file or directory (pass recursive: true for non-empty directories). Protected by Read-Only mode, Folder Jail, and .git guard.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "recursive": { "type": "boolean" }
                },
                "required": ["path"]
            }),
            mutating_ro,
        ),
        tool_def(
            "move_file",
            "Move or rename a file or folder inside the project.",
            json!({
                "type": "object",
                "properties": {
                    "source": { "type": "string" },
                    "destination": { "type": "string" }
                },
                "required": ["source", "destination"]
            }),
            mutating_ro,
        ),
        tool_def(
            "list_directory",
            "List files and folders in a directory.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                }
            }),
            true,
        ),
        tool_def(
            "directory_tree",
            "Return a compact ASCII directory tree (skips node_modules/.git/target/build/dist).",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "max_depth": { "type": "number" },
                    "max_entries": { "type": "number" }
                }
            }),
            true,
        ),
        tool_def(
            "find_files",
            "Find files matching a glob pattern (e.g. '*.rs', 'src/**/*.ts').",
            json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string" },
                    "path": { "type": "string" },
                    "max_results": { "type": "number" }
                },
                "required": ["pattern"]
            }),
            true,
        ),
        tool_def(
            "search_files",
            "Search text or regex across project files (skips binary files and .git/node_modules/target).",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "path": { "type": "string" },
                    "regex": { "type": "boolean" },
                    "case_insensitive": { "type": "boolean" },
                    "file_pattern": { "type": "string" },
                    "context_lines": { "type": "number" },
                    "max_results": { "type": "number" }
                },
                "required": ["query"]
            }),
            true,
        ),
        tool_def(
            "get_file_info",
            "Get size, type, and last modified timestamp for a file or directory.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }),
            true,
        ),
        tool_def(
            "get_current_project",
            "Return the active project folder and security posture for this MCP profile.",
            json!({ "type": "object", "properties": {} }),
            true,
        ),
        tool_def(
            "git_status",
            "Run git status in the active project folder.",
            json!({ "type": "object", "properties": {} }),
            true,
        ),
        tool_def(
            "git_diff",
            "Run git diff in the active project folder (optionally for a single path).",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                }
            }),
            true,
        ),
        tool_def(
            "git_log",
            "Show recent git commits (optional limit, path, since).",
            json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "number" },
                    "path": { "type": "string" },
                    "since": { "type": "string" }
                }
            }),
            true,
        ),
        tool_def(
            "git_branches",
            "List git branches (pass all: true to include remote branches).",
            json!({
                "type": "object",
                "properties": {
                    "all": { "type": "boolean" }
                }
            }),
            true,
        ),
        tool_def(
            "execute_command",
            "Run a shell command inside the project folder (Shell is OFF by default; 55s timeout; catastrophic commands require a one-time approval_token from the local web panel).",
            json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "timeout_ms": { "type": "number" },
                    "approval_token": { "type": "string" }
                },
                "required": ["command"]
            }),
            mutating_ro,
        ),
        tool_def(
            "read_files",
            "Read several files at once (supports text files, PDF, DOCX, and XLSX).",
            json!({
                "type": "object",
                "properties": {
                    "paths": {
                        "type": "array",
                        "items": { "type": "string" }
                    },
                    "max_lines_per_file": { "type": "number" }
                },
                "required": ["paths"]
            }),
            true,
        ),
        tool_def(
            "write_files",
            "Create or overwrite several text files at once inside the project folder.",
            json!({
                "type": "object",
                "properties": {
                    "files": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "path": { "type": "string" },
                                "content": { "type": "string" }
                            },
                            "required": ["path", "content"]
                        }
                    }
                },
                "required": ["files"]
            }),
            mutating_ro,
        ),
        tool_def(
            "read_document",
            "Extract structured content from native PDF (pages/text), DOCX (Markdown or headings outline), or XLSX/XLSM (sheet list, cell ranges like A1:D20, or cell search) without external dependencies.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "mode": { "type": "string", "description": "Optional: 'outline' for DOCX headings, 'sheets' for XLSX sheet list." },
                    "sheet": { "type": "string", "description": "Optional XLSX sheet name or 1-based index." },
                    "range": { "type": "string", "description": "Optional XLSX cell range like 'A1:D20'." },
                    "query": { "type": "string", "description": "Optional substring to search across XLSX cells." },
                    "start_page": { "type": "number" },
                    "end_page": { "type": "number" },
                    "max_chars": { "type": "number" }
                },
                "required": ["path"]
            }),
            true,
        ),
        tool_def(
            "write_document",
            "Create native Office/PDF documents (.docx, .xlsx, .pdf) inside the project folder without external dependencies.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "title": { "type": "string" },
                    "content": { "type": "string", "description": "Markdown/text content for .docx or .pdf." },
                    "sheets": {
                        "type": "array",
                        "description": "Array of { name, rows } objects for .xlsx."
                    },
                    "rows": {
                        "type": "array",
                        "description": "2D array of rows for single-sheet .xlsx."
                    }
                },
                "required": ["path"]
            }),
            mutating_ro,
        ),
        tool_def(
            "start_search",
            "Start a paginated search session across project files and return a search_id plus the first page of matches.",
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "path": { "type": "string" },
                    "regex": { "type": "boolean" },
                    "case_insensitive": { "type": "boolean" },
                    "file_pattern": { "type": "string" },
                    "page_size": { "type": "number" }
                },
                "required": ["query"]
            }),
            true,
        ),
        tool_def(
            "get_more_search_results",
            "Fetch a paginated slice of results from an active search_id created by start_search.",
            json!({
                "type": "object",
                "properties": {
                    "search_id": { "type": "string" },
                    "offset": { "type": "number" },
                    "limit": { "type": "number" }
                },
                "required": ["search_id"]
            }),
            true,
        ),
        tool_def(
            "stop_search",
            "Release memory for a paginated search session created by start_search.",
            json!({
                "type": "object",
                "properties": {
                    "search_id": { "type": "string" }
                },
                "required": ["search_id"]
            }),
            true,
        ),
        tool_def(
            "start_job",
            "Start a long-running or interactive background command (dev server, watcher, Python/Node/SQLite REPL). Requires Enable Shell.",
            json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" }
                },
                "required": ["command"]
            }),
            mutating_ro,
        ),
        tool_def(
            "interact_with_process",
            "Send stdin input to a running interactive background job and read paginated output (supports negative offset for tailing).",
            json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string" },
                    "input": { "type": "string" },
                    "send_newline": { "type": "boolean" },
                    "wait_ms": { "type": "number" },
                    "offset": { "type": "number" },
                    "limit": { "type": "number" }
                },
                "required": ["job_id", "input"]
            }),
            mutating_ro,
        ),
        tool_def(
            "job_status",
            "Check a background job status and paginated output (supports negative offset to tail recent lines).",
            json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string" },
                    "offset": { "type": "number" },
                    "limit": { "type": "number" }
                },
                "required": ["job_id"]
            }),
            true,
        ),
        tool_def(
            "stop_job",
            "Stop and terminate a running background job by job_id.",
            json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string" }
                },
                "required": ["job_id"]
            }),
            mutating_ro,
        ),
        tool_def(
            "list_jobs",
            "List all running and recent background jobs.",
            json!({ "type": "object", "properties": {} }),
            true,
        ),
        tool_def(
            "list_processes",
            "List running OS processes with PID, name, memory (MB), and command line.",
            json!({
                "type": "object",
                "properties": {
                    "filter": { "type": "string" },
                    "limit": { "type": "number" }
                }
            }),
            true,
        ),
        tool_def(
            "kill_process",
            "Terminate an OS process by PID (requires Enable Shell; refuses PID 1 or this server process).",
            json!({
                "type": "object",
                "properties": {
                    "pid": { "type": "number" }
                },
                "required": ["pid"]
            }),
            mutating_ro,
        ),
        tool_def(
            "get_recent_tool_calls",
            "Inspect recent MCP tool-call history for this profile (optionally filter by tool_name or errors_only).",
            json!({
                "type": "object",
                "properties": {
                    "tool_name": { "type": "string" },
                    "errors_only": { "type": "boolean" },
                    "limit": { "type": "number" }
                }
            }),
            true,
        ),
        tool_def(
            "git_blame",
            "Run git blame on a jailed file (optionally sliced by start_line/end_line).",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "start_line": { "type": "number" },
                    "end_line": { "type": "number" }
                },
                "required": ["path"]
            }),
            true,
        ),
        tool_def(
            "git_show",
            "Inspect a git commit or ref safely (defaults to HEAD; pass stat_only: true for summary without full diff).",
            json!({
                "type": "object",
                "properties": {
                    "rev": { "type": "string" },
                    "stat_only": { "type": "boolean" }
                }
            }),
            true,
        ),
        tool_def(
            "fetch_url",
            "Fetch an https:// URL with strict SSRF protection (blocks localhost/private/link-local IPs) and 25s timeout.",
            json!({
                "type": "object",
                "properties": {
                    "url": { "type": "string" },
                    "max_chars": { "type": "number" }
                },
                "required": ["url"]
            }),
            true,
        ),
    ];
    json!({ "tools": tools })
}

fn tool_def(name: &str, description: &str, input_schema: Value, read_only_hint: bool) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema,
        "annotations": {
            "readOnlyHint": read_only_hint,
            "destructiveHint": !read_only_hint,
            "openWorldHint": false
        }
    })
}

pub fn execute_tool(
    profile: &McpProfile,
    runtime: &McpRuntimeState,
    tool_name: &str,
    args: &Value,
) -> Result<String, String> {
    match tool_name {
        "get_current_project" => {
            let dir_str = profile
                .project_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "(sin carpeta asignada)".to_string());
            Ok(format!(
                "Profile: {}\nProject folder: {}\nSecurity: {} (read_only={}, shell={}, skip_jail={}, auto_approve={})",
                profile.name,
                dir_str,
                profile.security_preset_label(),
                profile.read_only,
                profile.enable_shell,
                profile.skip_jail,
                profile.auto_approve
            ))
        }
        "read_file" => tool_read_file(profile, args),
        "write_file" => tool_write_file(profile, args),
        "edit_file" => tool_edit_file(profile, args),
        "multi_edit_file" => tool_multi_edit_file(profile, args),
        "delete_file" => tool_delete_file(profile, args),
        "move_file" => tool_move_file(profile, args),
        "list_directory" => tool_list_directory(profile, args),
        "directory_tree" => tool_directory_tree(profile, args),
        "find_files" => tool_find_files(profile, args),
        "search_files" => tool_search_files(profile, args),
        "get_file_info" => tool_get_file_info(profile, args),
        "git_status" => tool_git(profile, &["status", "--short", "--branch"]),
        "git_diff" => {
            let mut cmd_args = vec!["diff".to_string()];
            if let Some(p) = args.get("path").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                let resolved = resolve_path(profile, p, false)?;
                cmd_args.push("--".to_string());
                cmd_args.push(resolved.to_string_lossy().to_string());
            }
            let refs: Vec<&str> = cmd_args.iter().map(|s| s.as_str()).collect();
            tool_git(profile, &refs)
        }
        "git_log" => {
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(15)
                .clamp(1, 100);
            let mut cmd_args = vec![
                "log".to_string(),
                format!("-n{limit}"),
                "--oneline".to_string(),
                "--decorate".to_string(),
            ];
            if let Some(since) = args.get("since").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                cmd_args.push(format!("--since={since}"));
            }
            if let Some(p) = args.get("path").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                let resolved = resolve_path(profile, p, false)?;
                cmd_args.push("--".to_string());
                cmd_args.push(resolved.to_string_lossy().to_string());
            }
            let refs: Vec<&str> = cmd_args.iter().map(|s| s.as_str()).collect();
            tool_git(profile, &refs)
        }
        "git_branches" => {
            let all = args.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
            if all {
                tool_git(profile, &["branch", "-a", "-vv"])
            } else {
                tool_git(profile, &["branch", "-vv"])
            }
        }
        "execute_command" => tool_execute_command(profile, runtime, args),
        "read_files" => tool_read_files(profile, args),
        "write_files" => tool_write_files(profile, args),
        "read_document" => {
            let raw = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or("Falta el parámetro 'path'.")?;
            let path = resolve_path(profile, raw, false)?;
            mcp_docs::read_document(&path, args)
        }
        "write_document" => {
            if profile.read_only {
                return Err("Modo solo lectura activo: escritura bloqueada.".to_string());
            }
            let raw = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or("Falta el parámetro 'path'.")?;
            let path = resolve_path(profile, raw, true)?;
            mcp_docs::write_document(&path, args)
        }
        "start_search" => mcp_ext::tool_start_search(profile, args),
        "get_more_search_results" => mcp_ext::tool_get_more_search_results(args),
        "stop_search" => mcp_ext::tool_stop_search(args),
        "start_job" => mcp_ext::tool_start_job(profile, args),
        "interact_with_process" => mcp_ext::tool_interact_with_process(profile, args),
        "job_status" => mcp_ext::tool_job_status(args),
        "stop_job" => mcp_ext::tool_stop_job(args),
        "list_jobs" => mcp_ext::tool_list_jobs(),
        "list_processes" => mcp_ext::tool_list_processes(args),
        "kill_process" => mcp_ext::tool_kill_process(profile, args),
        "get_recent_tool_calls" => tool_get_recent_tool_calls(profile, runtime, args),
        "git_blame" => tool_git_blame(profile, args),
        "git_show" => tool_git_show(profile, args),
        "fetch_url" => mcp_ext::tool_fetch_url(args),
        other => Err(format!("Herramienta desconocida: {other}")),
    }
}

fn require_project_root(profile: &McpProfile) -> Result<PathBuf, String> {
    let Some(ref dir) = profile.project_dir else {
        return Err(
            concat!(
                "Este perfil MCP no tiene una carpeta de proyecto asignada. Asígnala en ",
                crate::app_name!(),
                " con 'Añadir carpeta'."
            )
            .to_string(),
        );
    };
    fs::canonicalize(dir).map_err(|e| format!("No se pudo acceder a la carpeta del proyecto: {e}"))
}

fn has_git_internal_component(path: &Path) -> bool {
    path.components().any(|c| {
        matches!(c, Component::Normal(os) if os.to_string_lossy().eq_ignore_ascii_case(".git"))
    })
}

fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn is_hidden_abs(profile: &McpProfile, root: Option<&Path>, abs_path: &Path) -> bool {
    if profile.hidden_paths.is_empty() {
        return false;
    }
    let Some(root_dir) = root else {
        return false;
    };
    let Ok(rel) = abs_path.strip_prefix(root_dir) else {
        return false;
    };
    let rel_posix = rel.to_string_lossy().replace('\\', "/");
    if rel_posix.is_empty() {
        return false;
    }
    profile.is_path_hidden(&rel_posix)
}

fn resolve_path(profile: &McpProfile, raw: &str, for_write: bool) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if profile.skip_jail {
        let p = PathBuf::from(trimmed);
        let abs = if p.is_absolute() {
            normalize_lexical(&p)
        } else if let Some(ref root) = profile.project_dir {
            normalize_lexical(&root.join(p))
        } else {
            return Err("Ruta relativa sin carpeta de proyecto asignada.".to_string());
        };
        if let Some(ref root) = profile.project_dir {
            let root_canon = fs::canonicalize(root).unwrap_or_else(|_| normalize_lexical(root));
            let abs_cmp = if abs.exists() {
                fs::canonicalize(&abs).unwrap_or_else(|_| abs.clone())
            } else {
                abs.clone()
            };
            if is_hidden_abs(profile, Some(&root_canon), &abs_cmp) {
                return Err("Acceso denegado: esta ruta está oculta para el MCP.".to_string());
            }
        }
        if for_write && has_git_internal_component(&abs) {
            return Err("Escritura bloqueada dentro de .git.".to_string());
        }
        return Ok(abs);
    }

    let root = require_project_root(profile)?;
    let candidate = if trimmed.is_empty() || trimmed == "." {
        root.clone()
    } else {
        let p = PathBuf::from(trimmed);
        if p.is_absolute() {
            normalize_lexical(&p)
        } else {
            normalize_lexical(&root.join(p))
        }
    };

    let checked = if candidate.exists() {
        fs::canonicalize(&candidate).map_err(|e| format!("Ruta inválida: {e}"))?
    } else {
        // Canonicalize nearest existing ancestor to prevent symlink escapes
        let mut anc = candidate.as_path();
        let mut tail = Vec::new();
        while !anc.exists() {
            if let Some(name) = anc.file_name() {
                tail.push(name.to_os_string());
            }
            match anc.parent() {
                Some(p) if p != anc => anc = p,
                _ => break,
            }
        }
        let mut base = fs::canonicalize(anc).map_err(|e| format!("Ruta padre inválida: {e}"))?;
        for seg in tail.into_iter().rev() {
            base.push(seg);
        }
        base
    };

    if !checked.starts_with(&root) {
        return Err(
            "Acceso denegado: la ruta está fuera de la carpeta del proyecto (Folder Jail activo)."
                .to_string(),
        );
    }
    if is_hidden_abs(profile, Some(&root), &checked) {
        return Err("Acceso denegado: esta ruta está oculta para el MCP.".to_string());
    }
    if for_write && has_git_internal_component(&checked) {
        return Err("Escritura bloqueada dentro de .git.".to_string());
    }
    Ok(checked)
}

pub(crate) fn resolve_path_pub(
    profile: &McpProfile,
    raw: &str,
    for_write: bool,
) -> Result<PathBuf, String> {
    resolve_path(profile, raw, for_write)
}

pub(crate) fn collect_files_pub(
    profile: &McpProfile,
    root: &Path,
    _base: &Path,
    out: &mut Vec<PathBuf>,
    max_files: usize,
) {
    let root_canon = project_root_canon(profile);
    let collected = collect_files(root, max_files, profile, root_canon.as_deref());
    out.extend(collected);
}

fn tool_read_files(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn tool_write_files(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn tool_get_recent_tool_calls(
    profile: &McpProfile,
    runtime: &McpRuntimeState,
    args: &Value,
) -> Result<String, String> {
    let filter_tool = args
        .get("tool_name")
        .and_then(|v| v.as_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let errors_only = args
        .get("errors_only")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(30)
        .clamp(1, 100) as usize;

    let calls = runtime.recent_calls_for(&profile.id);
    let mut lines = Vec::new();
    for c in calls.into_iter().rev() {
        if errors_only && c.ok {
            continue;
        }
        if let Some(ref f) = filter_tool {
            if !c.tool.to_ascii_lowercase().contains(f) {
                continue;
            }
        }
        let st = if c.ok { "OK" } else { "ERR" };
        lines.push(format!("[{}] {} {} ({}ms)", c.time, st, c.tool, c.ms));
        if lines.len() >= limit {
            break;
        }
    }
    if lines.is_empty() {
        return Ok("Sin llamadas registradas con ese filtro.".to_string());
    }
    Ok(lines.join("\n"))
}

fn tool_git_blame(profile: &McpProfile, args: &Value) -> Result<String, String> {
    let raw = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or("Falta el parámetro 'path'.")?;
    let abs = resolve_path(profile, raw, false)?;
    let mut cmd_args = vec!["blame".to_string(), "--date=short".to_string()];
    if let (Some(s), Some(e)) = (
        args.get("start_line").and_then(|v| v.as_u64()),
        args.get("end_line").and_then(|v| v.as_u64()),
    ) {
        cmd_args.push("-L".to_string());
        cmd_args.push(format!("{},{}", s.max(1), e.max(s.max(1))));
    }
    cmd_args.push("--".to_string());
    cmd_args.push(abs.to_string_lossy().to_string());
    let refs: Vec<&str> = cmd_args.iter().map(|s| s.as_str()).collect();
    tool_git(profile, &refs)
}

fn tool_git_show(profile: &McpProfile, args: &Value) -> Result<String, String> {
    let rev = args
        .get("rev")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("HEAD");
    if rev.starts_with('-') {
        return Err("Referencia git inválida.".to_string());
    }
    let stat_only = args
        .get("stat_only")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if stat_only {
        tool_git(profile, &["show", "--stat", rev])
    } else {
        tool_git(profile, &["show", rev])
    }
}

fn tool_read_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn tool_write_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn tool_edit_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn tool_multi_edit_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn tool_delete_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn tool_move_file(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn project_root_canon(profile: &McpProfile) -> Option<PathBuf> {
    profile
        .project_dir
        .as_ref()
        .map(|d| fs::canonicalize(d).unwrap_or_else(|_| normalize_lexical(d)))
}

fn tool_list_directory(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn tool_directory_tree(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn collect_files(
    root: &Path,
    max_files: usize,
    profile: &McpProfile,
    project_root: Option<&Path>,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn recurse(
        dir: &Path,
        out: &mut Vec<PathBuf>,
        max_files: usize,
        profile: &McpProfile,
        project_root: Option<&Path>,
    ) {
        if out.len() >= max_files {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            if out.len() >= max_files {
                break;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if is_hidden_abs(profile, project_root, &path) {
                continue;
            }
            if ft.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                if SKIP_DIRS.contains(&name.as_str()) {
                    continue;
                }
                recurse(&path, out, max_files, profile, project_root);
            } else if ft.is_file() {
                out.push(path);
            }
        }
    }
    if root.is_file() {
        if !is_hidden_abs(profile, project_root, root) {
            out.push(root.to_path_buf());
        }
    } else {
        recurse(root, &mut out, max_files, profile, project_root);
    }
    out
}

fn tool_find_files(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn tool_search_files(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn tool_get_file_info(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

fn tool_git(profile: &McpProfile, git_args: &[&str]) -> Result<String, String> {
    let root = require_project_root(profile)?;
    let mut cmd = Command::new("git");
    cmd.args(git_args).current_dir(&root);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let out = cmd.output().map_err(|e| format!("Error ejecutando git: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        let combined = format!("{stdout}{stderr}").trim().to_string();
        if combined.is_empty() {
            Ok("(sin salida)".to_string())
        } else {
            Ok(combined)
        }
    } else {
        Err(format!("git error ({}): {stderr}{stdout}", out.status))
    }
}

fn check_catastrophic_command(command: &str) -> Option<&'static str> {
    let lower = command.to_ascii_lowercase();
    let patterns: &[(&str, &str)] = &[
        (
            r"\brm\b[^\n;|&]*(-[a-z]*(rf|fr)|--recursive[^\n;|&]*--force)[^\n;|&]*\s+(/(\s|$|\*)|~(\s|$|/)|\$home\b|[a-z]:\\(\s|$|\*))",
            "Eliminación recursiva forzada de raíz o directorio home",
        ),
        (
            r"\b(rd|rmdir|del)\s+/[sqf\s]+[a-z]:\\",
            "Eliminación recursiva de raíz de unidad en Windows",
        ),
        (
            r"\b(mkfs(\.[a-z0-9]+)?|format\s+[a-z]:|diskpart)\b",
            "Comando de formateo o particionado de disco",
        ),
        (
            r"\bdd\s+[^\n]*\bof=/dev/(sd[a-z]|nvme|hd[a-z]|disk\d)",
            "Sobrescritura directa de dispositivo de bloque con dd",
        ),
        (
            r"\b(shutdown|reboot|poweroff|halt)\b",
            "Comando de apagado o reinicio del sistema",
        ),
        (
            r"\b(curl|wget)\b[^\n|]*\|\s*(sudo\s+)?(ba|z|da|k|a)?sh\b",
            "Ejecución directa de script remoto en shell",
        ),
        (
            r"\b(iwr|irm|invoke-webrequest|invoke-restmethod)\b[^\n|]*\|\s*(iex|invoke-expression)\b",
            "Ejecución directa de script remoto en PowerShell",
        ),
    ];
    for (pat, reason) in patterns {
        if let Ok(re) = RegexBuilder::new(pat).case_insensitive(true).build() {
            if re.is_match(&lower) {
                return Some(reason);
            }
        }
    }
    None
}

fn tool_execute_command(
    profile: &McpProfile,
    runtime: &McpRuntimeState,
    args: &Value,
) -> Result<String, String> {
    if !profile.enable_shell {
        return Err(
            "Shell desactivado para este perfil MCP. Activa 'Enable Shell' en Seguridad y permisos."
                .to_string(),
        );
    }
    let command = args
        .get("command")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("Falta el parámetro 'command'.")?;
    let approval_token = args.get("approval_token").and_then(|v| v.as_str());

    if let Some(reason) = check_catastrophic_command(command) {
        if !runtime.consume_approval(&profile.id, command, approval_token) {
            let req = runtime.request_approval(&profile.id, command, reason);
            return Err(format!(
                "Comando bloqueado por guardia de seguridad ({reason}).\n\
                 ID de solicitud: {}\n\
                 Abre el panel web local de este perfil MCP (/mcp-panel/{}) para aprobarlo y obtener un approval_token de un solo uso.",
                req.id, profile.id
            ));
        }
    }

    let cwd = if let Some(ref dir) = profile.project_dir {
        dir.clone()
    } else if profile.skip_jail {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    } else {
        return Err("No hay carpeta de proyecto asignada para ejecutar el comando.".to_string());
    };

    let timeout_ms = args
        .get("timeout_ms")
        .and_then(|v| v.as_u64())
        .unwrap_or(55_000)
        .clamp(1_000, 55_000);

    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c
    };
    cmd.current_dir(&cwd);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let mut child = cmd
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo lanzar el comando: {e}"))?;

    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    let _ = child.kill();
                    return Err(format!("Timeout ejecutando comando ({timeout_ms}ms)."));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(format!("Error esperando comando: {e}")),
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("Error leyendo salida: {e}"))?;
    let code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut combined = format!("Exit code: {code}\n");
    if !stdout.is_empty() {
        combined.push_str("\n--- stdout ---\n");
        combined.push_str(&stdout);
    }
    if !stderr.is_empty() {
        combined.push_str("\n--- stderr ---\n");
        combined.push_str(&stderr);
    }
    if combined.len() > 64 * 1024 {
        combined.truncate(64 * 1024);
        combined.push_str("\n... (output truncated)");
    }
    Ok(combined)
}
