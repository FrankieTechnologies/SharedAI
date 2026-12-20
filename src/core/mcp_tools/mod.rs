mod fs;
mod git_shell;

use crate::core::mcp::{McpProfile, McpRuntimeState};
use crate::core::{mcp_docs, mcp_ext};
use fs::{
    tool_delete_file, tool_directory_tree, tool_edit_file, tool_find_files, tool_get_file_info,
    tool_list_directory, tool_move_file, tool_multi_edit_file, tool_read_file, tool_read_files,
    tool_search_files, tool_write_file, tool_write_files,
};
use git_shell::{
    tool_execute_command, tool_get_recent_tool_calls, tool_git, tool_git_blame, tool_git_show,
};
use serde_json::{json, Value};
use std::fs as stdfs;
use std::path::{Component, Path, PathBuf};

pub(super) const SKIP_DIRS: &[&str] = &[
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

pub(super) fn require_project_root(profile: &McpProfile) -> Result<PathBuf, String> {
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
    stdfs::canonicalize(dir).map_err(|e| format!("No se pudo acceder a la carpeta del proyecto: {e}"))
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

pub(super) fn is_hidden_abs(profile: &McpProfile, root: Option<&Path>, abs_path: &Path) -> bool {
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

pub(super) fn resolve_path(profile: &McpProfile, raw: &str, for_write: bool) -> Result<PathBuf, String> {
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
            let root_canon = stdfs::canonicalize(root).unwrap_or_else(|_| normalize_lexical(root));
            let abs_cmp = if abs.exists() {
                stdfs::canonicalize(&abs).unwrap_or_else(|_| abs.clone())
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
        stdfs::canonicalize(&candidate).map_err(|e| format!("Ruta inválida: {e}"))?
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
        let mut base = stdfs::canonicalize(anc).map_err(|e| format!("Ruta padre inválida: {e}"))?;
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


pub(super) fn project_root_canon(profile: &McpProfile) -> Option<PathBuf> {
    profile
        .project_dir
        .as_ref()
        .map(|d| stdfs::canonicalize(d).unwrap_or_else(|_| normalize_lexical(d)))
}


pub(super) fn collect_files(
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
        let Ok(rd) = stdfs::read_dir(dir) else { return };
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

