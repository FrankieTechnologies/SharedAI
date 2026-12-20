use anyhow::{Context, Result};
use regex::Regex;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TunnelProvider {
    CloudflareQuick,
    CloudflareNamed,
    CloudflareWorker,
    Ngrok,
    TailscaleFunnel,
    TailscaleMultiNode,
    Pinggy,
    LocalhostRun,
    Serveo,
    Localtunnel,
}

impl TunnelProvider {
    pub const ALL: [Self; 10] = [
        Self::CloudflareQuick,
        Self::CloudflareNamed,
        Self::CloudflareWorker,
        Self::Ngrok,
        Self::TailscaleFunnel,
        Self::TailscaleMultiNode,
        Self::Pinggy,
        Self::LocalhostRun,
        Self::Serveo,
        Self::Localtunnel,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::CloudflareQuick => "cloudflare_quick",
            Self::CloudflareNamed => "cloudflare_named",
            Self::CloudflareWorker => "cloudflare_worker",
            Self::Ngrok => "ngrok",
            Self::TailscaleFunnel => "tailscale_funnel",
            Self::TailscaleMultiNode => "tailscale_multinode",
            Self::Pinggy => "pinggy",
            Self::LocalhostRun => "localhost_run",
            Self::Serveo => "serveo",
            Self::Localtunnel => "localtunnel",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::CloudflareQuick => "Cloudflare Quick Tunnel",
            Self::CloudflareNamed => "Cloudflare Named Tunnel",
            Self::CloudflareWorker => "Cloudflare Worker (Tailscale)",
            Self::Ngrok => "ngrok",
            Self::TailscaleFunnel => "Tailscale Funnel",
            Self::TailscaleMultiNode => "Tailscale Multi-Nodo (Docker)",
            Self::Pinggy => "Pinggy (SSH)",
            Self::LocalhostRun => "localhost.run (SSH)",
            Self::Serveo => "Serveo (SSH)",
            Self::Localtunnel => "Localtunnel (npm)",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::CloudflareQuick => "trycloudflare.com · Sin cuenta",
            Self::CloudflareNamed => "Cuenta gratuita · Dominio propio",
            Self::CloudflareWorker => "*.workers.dev · Dominio estático gratis",
            Self::Ngrok => "Túnel rápido con Authtoken gratuito",
            Self::TailscaleFunnel => "Cuenta gratuita · Sin advertencias",
            Self::TailscaleMultiNode => "Hostname .ts.net propio por contenedor",
            Self::Pinggy => "Túnel directo por OpenSSH",
            Self::LocalhostRun => "Túnel gratuito por SSH (sin clave)",
            Self::Serveo => "Túnel SSH ligero en serveo.net",
            Self::Localtunnel => "Requiere Node.js / npm (lt)",
        }
    }

    pub fn binary_name(self) -> &'static str {
        match self {
            Self::CloudflareQuick | Self::CloudflareNamed => "cloudflared",
            Self::CloudflareWorker | Self::TailscaleFunnel => "tailscale",
            Self::TailscaleMultiNode => "docker",
            Self::Ngrok => "ngrok",
            Self::Pinggy | Self::LocalhostRun | Self::Serveo => "ssh",
            Self::Localtunnel => "lt",
        }
    }

    pub fn winget_id(self) -> Option<&'static str> {
        match self {
            Self::CloudflareQuick | Self::CloudflareNamed => Some("Cloudflare.cloudflared"),
            Self::Ngrok => Some("Ngrok.Ngrok"),
            Self::CloudflareWorker | Self::TailscaleFunnel => Some("Tailscale.Tailscale"),
            Self::TailscaleMultiNode => Some("Docker.DockerDesktop"),
            _ => None,
        }
    }

    pub fn is_installed(self) -> bool {
        which::which(self.binary_name()).is_ok()
    }

    pub fn url_regex(self) -> Option<&'static str> {
        match self {
            Self::CloudflareQuick => Some(r"https://[a-zA-Z0-9-]+\.trycloudflare\.com"),
            Self::CloudflareNamed | Self::CloudflareWorker => None,
            Self::Ngrok => Some(r"https://[a-zA-Z0-9-]+\.ngrok[a-zA-Z0-9-]*\.(?:app|dev|io)"),
            Self::TailscaleFunnel | Self::TailscaleMultiNode => {
                Some(r"https://[a-zA-Z0-9.-]+\.ts\.net(?::\d+)?")
            }
            Self::Pinggy => Some(r"https://[a-zA-Z0-9.-]+\.pinggy\.(?:link|io)"),
            Self::LocalhostRun => Some(r"https://[a-zA-Z0-9-]+\.(?:app\.)?lhr\.life"),
            Self::Serveo => Some(r"https://[a-zA-Z0-9-]+\.serveo(?:usercontent)?\.net"),
            Self::Localtunnel => Some(r"https://[a-zA-Z0-9-]+\.loca\.lt"),
        }
    }

    pub fn build_args(self, port: u16, extra_token: &str) -> (String, Vec<String>) {
        let p = port.to_string();
        match self {
            Self::CloudflareQuick => (
                "cloudflared".into(),
                vec!["tunnel".into(), "--url".into(), format!("http://127.0.0.1:{p}")],
            ),
            Self::CloudflareNamed => {
                let tok = extra_token.trim();
                let args = if tok.len() > 40 {
                    vec!["tunnel".into(), "run".into(), "--token".into(), tok.into()]
                } else {
                    vec!["tunnel".into(), "run".into(), tok.into()]
                };
                ("cloudflared".into(), args)
            }
            Self::Ngrok => (
                "ngrok".into(),
                vec![
                    "http".into(),
                    p,
                    "--log".into(),
                    "stdout".into(),
                    "--log-format".into(),
                    "logfmt".into(),
                ],
            ),
            Self::CloudflareWorker | Self::TailscaleFunnel => (
                "tailscale".into(),
                vec!["funnel".into(), format!("http://127.0.0.1:{p}")],
            ),
            Self::TailscaleMultiNode => {
                let mut parts = extra_token.splitn(2, '\n');
                let authkey = parts.next().unwrap_or("").trim();
                let raw_host = parts.next().unwrap_or("ftp-for-ai").trim();
                let host: String = raw_host
                    .chars()
                    .map(|c| {
                        if c.is_ascii_alphanumeric() || c == '-' {
                            c.to_ascii_lowercase()
                        } else {
                            '-'
                        }
                    })
                    .collect::<String>()
                    .trim_matches('-')
                    .to_string();
                let host = if host.is_empty() {
                    "ftp-for-ai".to_string()
                } else {
                    host
                };
                let container_name = format!("ftp-for-ai-ts-{host}");
                let script = format!(
                    "tailscaled --tun=userspace-networking --statedir=/tmp/ts & \
                     sleep 3 && \
                     tailscale up --authkey=\"$TS_AUTHKEY\" --hostname=\"$TS_HOSTNAME\" && \
                     tailscale funnel http://host.docker.internal:{p}"
                );
                (
                    "docker".into(),
                    vec![
                        "run".into(),
                        "--rm".into(),
                        "--name".into(),
                        container_name,
                        "-e".into(),
                        format!("TS_AUTHKEY={authkey}"),
                        "-e".into(),
                        format!("TS_HOSTNAME={host}"),
                        "--add-host=host.docker.internal:host-gateway".into(),
                        "tailscale/tailscale:latest".into(),
                        "sh".into(),
                        "-c".into(),
                        script,
                    ],
                )
            }
            Self::Pinggy => {
                let target = if extra_token.trim().is_empty() {
                    "a.pinggy.io".to_string()
                } else {
                    format!("{}@a.pinggy.io", extra_token.trim())
                };
                (
                    "ssh".into(),
                    vec![
                        "-tt".into(),
                        "-o".into(),
                        "StrictHostKeyChecking=no".into(),
                        "-o".into(),
                        "ServerAliveInterval=30".into(),
                        "-o".into(),
                        "NumberOfPasswordPrompts=0".into(),
                        "-p".into(),
                        "443".into(),
                        format!("-R0:127.0.0.1:{p}"),
                        target,
                    ],
                )
            }
            Self::LocalhostRun => (
                "ssh".into(),
                vec![
                    "-o".into(),
                    "StrictHostKeyChecking=no".into(),
                    "-o".into(),
                    "ServerAliveInterval=60".into(),
                    "-R".into(),
                    format!("80:127.0.0.1:{p}"),
                    "nokey@localhost.run".into(),
                ],
            ),
            Self::Serveo => (
                "ssh".into(),
                vec![
                    "-o".into(),
                    "StrictHostKeyChecking=no".into(),
                    "-o".into(),
                    "ServerAliveInterval=30".into(),
                    "-R".into(),
                    format!("80:127.0.0.1:{p}"),
                    "serveo.net".into(),
                ],
            ),
            Self::Localtunnel => ("lt".into(), vec!["--port".into(), p]),
        }
    }
}

#[derive(Clone, Debug)]
pub enum TunnelEvent {
    Log(String),
    PublicUrl(String),
    Exited(String),
}

pub struct RunningTunnel {
    pub provider: TunnelProvider,
    child: Child,
}

impl RunningTunnel {
    pub fn kill(&mut self) {
        let _ = self.child.start_kill();
    }
}

impl Drop for RunningTunnel {
    fn drop(&mut self) {
        self.kill();
    }
}

/// Consulta `tailscale funnel status` y devuelve el primer puerto HTTPS libre de los
/// tres soportados por Tailscale Funnel (`443`, `8443`, `10000`) para no colisionar
/// con otros servicios en segundo plano (p. ej. FxckMcp en el puerto `443`).
fn pick_free_tailscale_funnel_port() -> Option<u16> {
    let mut cmd = std::process::Command::new("tailscale");
    cmd.args(["funnel", "status"]);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let Ok(output) = cmd.output() else {
        return Some(443);
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut occupied = std::collections::HashSet::new();
    if let Ok(re) = Regex::new(r"https://[a-zA-Z0-9.-]+\.ts\.net(?::(\d+))?") {
        for cap in re.captures_iter(&stdout) {
            let port = cap
                .get(1)
                .and_then(|m| m.as_str().parse::<u16>().ok())
                .unwrap_or(443);
            occupied.insert(port);
        }
    }

    [443u16, 8443, 10000]
        .into_iter()
        .find(|p| !occupied.contains(p))
}

/// Lee `tailscale status --json` para obtener el `Self.DNSName` (p. ej. `hector-master.tailf1d264.ts.net`)
/// sin depender de que `tailscale funnel` imprima inmediatamente por stdout al estar en pipe.
pub fn detect_tailscale_dns_name() -> Option<String> {
    let mut cmd = std::process::Command::new("tailscale");
    cmd.args(["status", "--json"]);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let output = cmd.output().ok()?;
    let val: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let dns = val
        .get("Self")
        .and_then(|s| s.get("DNSName"))
        .and_then(|d| d.as_str())?
        .trim()
        .trim_end_matches('.');
    if dns.is_empty() {
        None
    } else {
        Some(dns.to_string())
    }
}

pub fn spawn_tunnel(
    provider: TunnelProvider,
    port: u16,
    extra_token: &str,
    ev_tx: mpsc::UnboundedSender<TunnelEvent>,
) -> Result<RunningTunnel> {
    let (program, mut args) = provider.build_args(port, extra_token);
    let mut tailscale_detected_url: Option<String> = None;
    if matches!(
        provider,
        TunnelProvider::TailscaleFunnel | TunnelProvider::CloudflareWorker
    ) {
        let Some(funnel_port) = pick_free_tailscale_funnel_port() else {
            anyhow::bail!(
                "Todos los puertos de Tailscale Funnel (443, 8443, 10000) están ocupados."
            );
        };
        if funnel_port != 443 {
            let _ = ev_tx.send(TunnelEvent::Log(format!(
                "Tailscale Funnel: puerto 443 en uso, usando --https={funnel_port}"
            )));
            args = vec![
                "funnel".into(),
                format!("--https={funnel_port}"),
                format!("http://127.0.0.1:{port}"),
            ];
        }
        if let Some(dns) = detect_tailscale_dns_name() {
            let ts_url = if funnel_port == 443 {
                format!("https://{dns}")
            } else {
                format!("https://{dns}:{funnel_port}")
            };
            if provider == TunnelProvider::CloudflareWorker {
                let _ = ev_tx.send(TunnelEvent::Log(format!(
                    "Upstream Tailscale Funnel activo para Worker: {ts_url}"
                )));
                let raw_worker = extra_token.trim().trim_end_matches('/');
                if !raw_worker.is_empty() {
                    let w_url = if raw_worker.starts_with("http://")
                        || raw_worker.starts_with("https://")
                    {
                        raw_worker.to_string()
                    } else {
                        format!("https://{raw_worker}")
                    };
                    tailscale_detected_url = Some(w_url);
                } else {
                    tailscale_detected_url = Some(ts_url);
                }
            } else {
                tailscale_detected_url = Some(ts_url);
            }
        }
    }
    let mut cmd = if cfg!(windows) && provider == TunnelProvider::Localtunnel {
        let mut c = Command::new("cmd");
        c.arg("/C").arg("lt").args(&args);
        c
    } else {
        let mut c = Command::new(&program);
        c.args(&args);
        c
    };

    if provider == TunnelProvider::Ngrok && !extra_token.trim().is_empty() {
        cmd.env("NGROK_AUTHTOKEN", extra_token.trim());
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }

    let mut child = cmd
        .spawn()
        .with_context(|| format!("No se pudo iniciar '{}'", program))?;

    if let Some(url) = tailscale_detected_url {
        let _ = ev_tx.send(TunnelEvent::PublicUrl(url));
    }

    let re = provider.url_regex().and_then(|pat| Regex::new(pat).ok());

    if let Some(stdout) = child.stdout.take() {
        let tx = ev_tx.clone();
        let re_out = re.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            let mut found = false;
            while let Ok(Some(line)) = lines.next_line().await {
                if !found {
                    if let Some(ref r) = re_out {
                        if let Some(m) = r.find(&line) {
                            found = true;
                            let _ = tx.send(TunnelEvent::PublicUrl(
                                m.as_str().trim_end_matches('/').to_string(),
                            ));
                        }
                    }
                }
                let _ = tx.send(TunnelEvent::Log(line));
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let tx = ev_tx.clone();
        let re_err = re;
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            let mut found = false;
            while let Ok(Some(line)) = lines.next_line().await {
                if !found {
                    if let Some(ref r) = re_err {
                        if let Some(m) = r.find(&line) {
                            found = true;
                            let _ = tx.send(TunnelEvent::PublicUrl(
                                m.as_str().trim_end_matches('/').to_string(),
                            ));
                        }
                    }
                }
                let _ = tx.send(TunnelEvent::Log(line));
            }
            let _ = tx.send(TunnelEvent::Exited(format!(
                "Flujo de salida de {} finalizado",
                provider.label()
            )));
        });
    }

    Ok(RunningTunnel { provider, child })
}
