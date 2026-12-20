use crate::core::mcp::McpProfile;
use crate::core::mcp_tools::{collect_files_pub, resolve_path_pub};
use regex::RegexBuilder;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, ToSocketAddrs};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// PAGINATED SEARCH SESSIONS (start_search / get_more_search_results / stop_search)
// ---------------------------------------------------------------------------

struct SearchSession {
    query: String,
    matches: Vec<String>,
    created_at: Instant,
}

fn search_store() -> &'static Mutex<HashMap<String, SearchSession>> {
    static STORE: OnceLock<Mutex<HashMap<String, SearchSession>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn gen_short_id(prefix: &str) -> String {
    use rand::Rng;
    let n: u32 = rand::thread_rng().gen();
    format!("{prefix}_{n:08x}")
}

pub fn tool_start_search(profile: &McpProfile, args: &Value) -> Result<String, String> {
    let query = args
        .get("query")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or("Parámetro 'query' requerido.")?;
    let base_arg = args.get("path").and_then(|v| v.as_str()).unwrap_or(".");
    let base = resolve_path_pub(profile, base_arg, false)?;
    let use_regex = args.get("regex").and_then(|v| v.as_bool()).unwrap_or(false);
    let case_insensitive = args
        .get("case_insensitive")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let page_size = args
        .get("page_size")
        .and_then(|v| v.as_u64())
        .unwrap_or(50)
        .clamp(1, 300) as usize;
    let file_pat = args.get("file_pattern").and_then(|v| v.as_str());

    let pattern = if use_regex {
        query.to_string()
    } else {
        regex::escape(query)
    };
    let re = RegexBuilder::new(&pattern)
        .case_insensitive(case_insensitive)
        .size_limit(2 * 1024 * 1024)
        .build()
        .map_err(|e| format!("Regex inválido: {e}"))?;

    let mut files = Vec::new();
    if base.is_file() {
        files.push(base.clone());
    } else {
        collect_files_pub(profile, &base, &base, &mut files, 5000);
    }

    let mut all_matches = Vec::new();
    const MAX_STORED: usize = 5000;

    for f in files {
        if all_matches.len() >= MAX_STORED {
            break;
        }
        if let Some(fp) = file_pat {
            let fname = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !fname.to_ascii_lowercase().contains(&fp.trim_matches('*').to_ascii_lowercase()) {
                continue;
            }
        }
        let Ok(meta) = fs::metadata(&f) else { continue };
        if meta.len() > 2 * 1024 * 1024 {
            continue;
        }
        let Ok(raw) = fs::read(&f) else { continue };
        if raw.iter().take(512).any(|&b| b == 0) {
            continue;
        }
        let text = String::from_utf8_lossy(&raw);
        let rel = f
            .strip_prefix(&base)
            .unwrap_or(&f)
            .to_string_lossy()
            .replace('\\', "/");
        for (idx, line) in text.lines().enumerate() {
            if re.is_match(line) {
                let clipped: String = line.chars().take(240).collect();
                all_matches.push(format!("{rel}:{}: {clipped}", idx + 1));
                if all_matches.len() >= MAX_STORED {
                    break;
                }
            }
        }
    }

    let total = all_matches.len();
    let first_end = total.min(page_size);
    let slice = all_matches[..first_end].join("\n");
    let search_id = gen_short_id("srch");

    if let Ok(mut map) = search_store().lock() {
        // Limpiar sesiones viejas (> 15 min)
        map.retain(|_, s| s.created_at.elapsed() < Duration::from_secs(900));
        map.insert(
            search_id.clone(),
            SearchSession {
                query: query.to_string(),
                matches: all_matches,
                created_at: Instant::now(),
            },
        );
    }

    Ok(format!(
        "search_id: {search_id}\nquery: {query}\ntotal_matches: {total}\nshowing: 0..{first_end}\n\n{}",
        if slice.is_empty() {
            "(Sin coincidencias)".to_string()
        } else {
            slice
        }
    ))
}

pub fn tool_get_more_search_results(args: &Value) -> Result<String, String> {
    let search_id = args
        .get("search_id")
        .and_then(|v| v.as_str())
        .ok_or("Parámetro 'search_id' requerido.")?;
    let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(50)
        .clamp(1, 300) as usize;

    let map = search_store()
        .lock()
        .map_err(|_| "Error interno en sesiones de búsqueda.")?;
    let session = map
        .get(search_id)
        .ok_or_else(|| format!("Sesión de búsqueda no encontrada o expirada: {search_id}"))?;
    let total = session.matches.len();
    let start = offset.min(total);
    let end = (start + limit).min(total);
    let body = session.matches[start..end].join("\n");
    Ok(format!(
        "search_id: {search_id} (query: '{}')\ntotal_matches: {total}\nshowing: {start}..{end}\n\n{}",
        session.query,
        if body.is_empty() {
            "(Sin más resultados)".to_string()
        } else {
            body
        }
    ))
}

pub fn tool_stop_search(args: &Value) -> Result<String, String> {
    let search_id = args
        .get("search_id")
        .and_then(|v| v.as_str())
        .ok_or("Parámetro 'search_id' requerido.")?;
    let removed = search_store()
        .lock()
        .ok()
        .and_then(|mut m| m.remove(search_id))
        .is_some();
    if removed {
        Ok(format!("Sesión de búsqueda '{search_id}' cerrada y liberada."))
    } else {
        Ok(format!("Sesión '{search_id}' ya no existía."))
    }
}

// ---------------------------------------------------------------------------
// BACKGROUND JOBS / INTERACTIVE REPL PROCESSES
// ---------------------------------------------------------------------------

struct BackgroundJob {
    command: String,
    child: Child,
    stdin: Option<ChildStdin>,
    output: Arc<Mutex<Vec<String>>>,
    started_at: Instant,
    exit_status: Option<i32>,
}

fn job_store() -> &'static Mutex<HashMap<String, BackgroundJob>> {
    static JOBS: OnceLock<Mutex<HashMap<String, BackgroundJob>>> = OnceLock::new();
    JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn format_job_slice(lines: &[String], offset: i64, limit: usize) -> (usize, usize, String) {
    let total = lines.len();
    let start = if offset < 0 {
        total.saturating_sub((-offset) as usize)
    } else {
        (offset as usize).min(total)
    };
    let end = (start + limit).min(total);
    (start, end, lines[start..end].join("\n"))
}

pub fn tool_start_job(profile: &McpProfile, args: &Value) -> Result<String, String> {
    if !profile.enable_shell {
        return Err("Ejecución de comandos bloqueada: activa 'Enable Shell' en este perfil MCP.".to_string());
    }
    let command = args
        .get("command")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or("Parámetro 'command' requerido.")?;
    let cwd = if let Some(ref dir) = profile.project_dir {
        dir.clone()
    } else {
        std::env::current_dir().map_err(|e| e.to_string())?
    };

    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x08000000);
        }
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c
    };

    let mut child = cmd
        .current_dir(&cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar job: {e}"))?;

    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let output = Arc::new(Mutex::new(Vec::<String>::new()));

    if let Some(out) = stdout {
        let buf = output.clone();
        thread::spawn(move || {
            let reader = BufReader::new(out);
            for line in reader.lines().map_while(Result::ok) {
                if let Ok(mut v) = buf.lock() {
                    if v.len() >= 5000 {
                        v.remove(0);
                    }
                    v.push(line);
                }
            }
        });
    }
    if let Some(err) = stderr {
        let buf = output.clone();
        thread::spawn(move || {
            let reader = BufReader::new(err);
            for line in reader.lines().map_while(Result::ok) {
                if let Ok(mut v) = buf.lock() {
                    if v.len() >= 5000 {
                        v.remove(0);
                    }
                    v.push(format!("[stderr] {line}"));
                }
            }
        });
    }

    let job_id = gen_short_id("job");
    let pid = child.id();

    if let Ok(mut map) = job_store().lock() {
        map.insert(
            job_id.clone(),
            BackgroundJob {
                command: command.to_string(),
                child,
                stdin,
                output: output.clone(),
                started_at: Instant::now(),
                exit_status: None,
            },
        );
    }

    thread::sleep(Duration::from_millis(250));
    let preview = output
        .lock()
        .map(|v| v.iter().take(40).cloned().collect::<Vec<_>>().join("\n"))
        .unwrap_or_default();

    Ok(format!(
        "job_id: {job_id}\npid: {pid}\ncommand: {command}\nstatus: running\n\n{}",
        if preview.is_empty() {
            "(Sin salida inicial aún)".to_string()
        } else {
            preview
        }
    ))
}

pub fn tool_interact_with_process(profile: &McpProfile, args: &Value) -> Result<String, String> {
    if !profile.enable_shell {
        return Err("Interacción con procesos bloqueada: activa 'Enable Shell'.".to_string());
    }
    let job_id = args
        .get("job_id")
        .and_then(|v| v.as_str())
        .ok_or("Parámetro 'job_id' requerido.")?;
    let input = args.get("input").and_then(|v| v.as_str()).unwrap_or("");
    let send_newline = args
        .get("send_newline")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let wait_ms = args
        .get("wait_ms")
        .and_then(|v| v.as_u64())
        .unwrap_or(400)
        .clamp(50, 10_000);
    let offset = args.get("offset").and_then(|v| v.as_i64()).unwrap_or(-50);
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(100)
        .clamp(1, 500) as usize;

    let output_arc = {
        let mut map = job_store().lock().map_err(|_| "Error interno en jobs.")?;
        let job = map
            .get_mut(job_id)
            .ok_or_else(|| format!("Job no encontrado: {job_id}"))?;
        if let Some(ref mut stdin) = job.stdin {
            stdin
                .write_all(input.as_bytes())
                .map_err(|e| format!("Error escribiendo en stdin: {e}"))?;
            if send_newline && !input.ends_with('\n') {
                stdin
                    .write_all(b"\n")
                    .map_err(|e| format!("Error escribiendo newline en stdin: {e}"))?;
            }
            let _ = stdin.flush();
        } else {
            return Err(format!("El job '{job_id}' no tiene stdin disponible."));
        }
        job.output.clone()
    };

    thread::sleep(Duration::from_millis(wait_ms));

    let status_str = {
        let mut map = job_store().lock().map_err(|_| "Error interno en jobs.")?;
        if let Some(job) = map.get_mut(job_id) {
            if job.exit_status.is_none() {
                if let Ok(Some(st)) = job.child.try_wait() {
                    job.exit_status = Some(st.code().unwrap_or(-1));
                }
            }
            match job.exit_status {
                Some(code) => format!("exited({code})"),
                None => "running".to_string(),
            }
        } else {
            "unknown".to_string()
        }
    };

    let lines = output_arc.lock().map(|v| v.clone()).unwrap_or_default();
    let (s, e, body) = format_job_slice(&lines, offset, limit);
    Ok(format!(
        "job_id: {job_id}\nstatus: {status_str}\nlines: {s}..{e} / {}\n\n{}",
        lines.len(),
        if body.is_empty() {
            "(Sin salida)".to_string()
        } else {
            body
        }
    ))
}

pub fn tool_job_status(args: &Value) -> Result<String, String> {
    let job_id = args
        .get("job_id")
        .and_then(|v| v.as_str())
        .ok_or("Parámetro 'job_id' requerido.")?;
    let offset = args.get("offset").and_then(|v| v.as_i64()).unwrap_or(-50);
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(100)
        .clamp(1, 500) as usize;

    let mut map = job_store().lock().map_err(|_| "Error interno en jobs.")?;
    let job = map
        .get_mut(job_id)
        .ok_or_else(|| format!("Job no encontrado: {job_id}"))?;
    if job.exit_status.is_none() {
        if let Ok(Some(st)) = job.child.try_wait() {
            job.exit_status = Some(st.code().unwrap_or(-1));
        }
    }
    let status = match job.exit_status {
        Some(code) => format!("exited({code})"),
        None => "running".to_string(),
    };
    let elapsed = job.started_at.elapsed().as_secs();
    let lines = job.output.lock().map(|v| v.clone()).unwrap_or_default();
    let (s, e, body) = format_job_slice(&lines, offset, limit);

    Ok(format!(
        "job_id: {job_id}\ncommand: {}\nstatus: {status}\nelapsed: {elapsed}s\nlines: {s}..{e} / {}\n\n{}",
        job.command,
        lines.len(),
        if body.is_empty() {
            "(Sin salida)".to_string()
        } else {
            body
        }
    ))
}

pub fn tool_stop_job(args: &Value) -> Result<String, String> {
    let job_id = args
        .get("job_id")
        .and_then(|v| v.as_str())
        .ok_or("Parámetro 'job_id' requerido.")?;
    let mut map = job_store().lock().map_err(|_| "Error interno en jobs.")?;
    let mut job = map
        .remove(job_id)
        .ok_or_else(|| format!("Job no encontrado: {job_id}"))?;
    let _ = job.child.kill();
    let _ = job.child.wait();
    Ok(format!("Job '{job_id}' detenido y eliminado."))
}

pub fn tool_list_jobs() -> Result<String, String> {
    let mut map = job_store().lock().map_err(|_| "Error interno en jobs.")?;
    if map.is_empty() {
        return Ok("No hay jobs en segundo plano.".to_string());
    }
    let mut out = Vec::new();
    for (id, job) in map.iter_mut() {
        if job.exit_status.is_none() {
            if let Ok(Some(st)) = job.child.try_wait() {
                job.exit_status = Some(st.code().unwrap_or(-1));
            }
        }
        let status = match job.exit_status {
            Some(c) => format!("exited({c})"),
            None => "running".to_string(),
        };
        let nlines = job.output.lock().map(|v| v.len()).unwrap_or(0);
        out.push(format!(
            "{id} | {status} | {}s | {nlines} lines | {}",
            job.started_at.elapsed().as_secs(),
            job.command
        ));
    }
    Ok(out.join("\n"))
}

// ---------------------------------------------------------------------------
// SYSTEM PROCESSES (list_processes / kill_process)
// ---------------------------------------------------------------------------

pub fn tool_list_processes(args: &Value) -> Result<String, String> {
    let filter = args
        .get("filter")
        .and_then(|v| v.as_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(50)
        .clamp(1, 200) as usize;

    #[cfg(windows)]
    let raw = {
        use std::os::windows::process::CommandExt;
        let ps = "Get-CimInstance Win32_Process | Sort-Object WorkingSetSize -Descending | ForEach-Object { $mb = [math]::Round($_.WorkingSetSize / 1MB, 1); \"$($_.ProcessId)`t$($_.Name)`t${mb}MB`t$($_.CommandLine)\" }";
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", ps])
            .creation_flags(0x08000000)
            .output()
            .map_err(|e| format!("Error listando procesos: {e}"))?;
        String::from_utf8_lossy(&out.stdout).to_string()
    };

    #[cfg(not(windows))]
    let raw = {
        let out = Command::new("ps")
            .args(["-eo", "pid,comm,rss,args", "--sort=-rss"])
            .output()
            .map_err(|e| format!("Error listando procesos: {e}"))?;
        String::from_utf8_lossy(&out.stdout).to_string()
    };

    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !filter.is_empty() && !trimmed.to_ascii_lowercase().contains(&filter) {
            continue;
        }
        let clipped: String = trimmed.chars().take(240).collect();
        lines.push(clipped);
        if lines.len() >= limit {
            break;
        }
    }

    if lines.is_empty() {
        return Ok("No se encontraron procesos con ese filtro.".to_string());
    }
    Ok(format!("PID\tNAME\tMEM\tCMD\n{}", lines.join("\n")))
}

pub fn tool_kill_process(profile: &McpProfile, args: &Value) -> Result<String, String> {
    if !profile.enable_shell {
        return Err("kill_process bloqueado: activa 'Enable Shell' en este perfil MCP.".to_string());
    }
    let pid = args
        .get("pid")
        .and_then(|v| v.as_u64())
        .ok_or("Parámetro 'pid' (entero) requerido.")? as u32;
    if pid <= 1 || pid == std::process::id() {
        return Err(format!(
            "Rechazado: no se permite terminar el proceso protegido PID {pid}."
        ));
    }

    #[cfg(windows)]
    let out = {
        use std::os::windows::process::CommandExt;
        Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .creation_flags(0x08000000)
            .output()
            .map_err(|e| format!("Error ejecutando taskkill: {e}"))?
    };

    #[cfg(not(windows))]
    let out = Command::new("kill")
        .args(["-9", &pid.to_string()])
        .output()
        .map_err(|e| format!("Error ejecutando kill: {e}"))?;

    if out.status.success() {
        Ok(format!("Proceso PID {pid} terminado."))
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        Err(format!("No se pudo terminar PID {pid}: {err}{stdout}"))
    }
}

// ---------------------------------------------------------------------------
// SSRF-PROTECTED FETCH_URL (https only, blocks private/loopback/link-local IPs)
// ---------------------------------------------------------------------------

fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0b1100_0000) == 64) // CGNAT 100.64.0.0/10
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // ULA fc00::/7
                || (v6.segments()[0] & 0xffc0) == 0xfe80 // Link-local fe80::/10
        }
    }
}

fn shared_fetch_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(25))
                .redirect(reqwest::redirect::Policy::limited(5))
                .user_agent("SharedAI-MCP/1.0")
                .build()
                .map_err(|e| format!("Error creando cliente HTTP: {e}"))
        })
        .as_ref()
        .map_err(|e| e.clone())
}

pub fn tool_fetch_url(args: &Value) -> Result<String, String> {
    let url = args
        .get("url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("Parámetro 'url' requerido.")?;
    if !url.starts_with("https://") {
        return Err("Solo se permiten URLs https:// por seguridad (protección SSRF).".to_string());
    }
    let after_scheme = &url[8..];
    let host_port = after_scheme.split('/').next().unwrap_or("");
    let host = host_port
        .split('@')
        .next_back()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .trim_matches(|c| c == '[' || c == ']');
    if host.is_empty()
        || host.eq_ignore_ascii_case("localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return Err("Acceso denegado: host local/privado bloqueado por protección SSRF.".to_string());
    }
    let port: u16 = host_port
        .rsplit_once(':')
        .and_then(|(_, p)| p.parse().ok())
        .unwrap_or(443);

    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("No se pudo resolver DNS para '{host}': {e}"))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("DNS no devolvió direcciones para '{host}'."));
    }
    for addr in &addrs {
        if is_blocked_ip(addr.ip()) {
            return Err(format!(
                "Acceso denegado: la IP {} está en un rango privado/loopback bloqueado.",
                addr.ip()
            ));
        }
    }

    let max_chars = args
        .get("max_chars")
        .and_then(|v| v.as_u64())
        .unwrap_or(24_000)
        .clamp(500, 100_000) as usize;
    let url_owned = url.to_string();

    let rt = tokio::runtime::Handle::current();
    rt.block_on(async move {
        let client = shared_fetch_client()?;
        let resp = client
            .get(&url_owned)
            .send()
            .await
            .map_err(|e| format!("Error en fetch_url: {e}"))?;
        let status = resp.status();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Error leyendo respuesta: {e}"))?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("Respuesta demasiado grande (> 2 MB).".to_string());
        }
        let body = String::from_utf8_lossy(&bytes).to_string();
        let clipped: String = body.chars().take(max_chars).collect();
        let trunc = if body.chars().count() > max_chars {
            format!("\n... [truncado a {max_chars} caracteres]")
        } else {
            String::new()
        };
        Ok(format!(
            "HTTP {status} ({content_type})\nURL: {url_owned}\n\n{clipped}{trunc}"
        ))
    })
}
