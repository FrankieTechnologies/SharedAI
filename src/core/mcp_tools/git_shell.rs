use super::{require_project_root, resolve_path};
use crate::core::mcp::{McpProfile, McpRuntimeState};
use regex::RegexBuilder;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

pub(super) fn tool_get_recent_tool_calls(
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

pub(super) fn tool_git_blame(profile: &McpProfile, args: &Value) -> Result<String, String> {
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

pub(super) fn tool_git_show(profile: &McpProfile, args: &Value) -> Result<String, String> {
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


pub(super) fn tool_git(profile: &McpProfile, git_args: &[&str]) -> Result<String, String> {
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

pub(super) fn tool_execute_command(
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
