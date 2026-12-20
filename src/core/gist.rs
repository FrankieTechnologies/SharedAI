use crate::config::AppConfig;
use crate::core::scanner::{collect_file_blocks, split_blocks_into_chunks, ScanRules};
use anyhow::{Context, Result};
use chrono::Local;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GistPart {
    pub id: String,
    pub label: String,
    pub html_url: String,
    pub raw_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GistBundle {
    pub name: String,
    pub created_at: String,
    pub public: bool,
    pub parts: Vec<GistPart>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RemoteGistFile {
    pub raw_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct RemoteGist {
    pub id: String,
    pub html_url: String,
    pub files: HashMap<String, RemoteGistFile>,
}

pub fn load_bundles() -> Vec<GistBundle> {
    let path = AppConfig::bundles_path();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_bundles(bundles: &[GistBundle]) -> Result<()> {
    let path = AppConfig::bundles_path();
    let raw = serde_json::to_string_pretty(bundles)?;
    std::fs::write(path, raw)?;
    Ok(())
}

pub fn format_bundle_for_ai(bundle: &GistBundle) -> String {
    let total = bundle.parts.len();
    let mut out = format!(
        "Aquí tienes el código del proyecto '{}' dividido en {} enlace(s) raw:\n",
        bundle.name, total
    );
    for (idx, part) in bundle.parts.iter().enumerate() {
        out.push_str(&format!("Parte {}/{}: {}\n", idx + 1, total, part.raw_url));
    }
    out
}

fn github_client() -> Result<&'static Client> {
    static CLIENT: std::sync::OnceLock<std::result::Result<Client, String>> =
        std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .user_agent("FTP-for-AI-Rust")
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| anyhow::anyhow!("{e}"))
}

pub struct GistUploadOpts<'a> {
    pub token: &'a str,
    pub root: &'a Path,
    pub subfolder: &'a str,
    pub patterns: Option<&'a [String]>,
    pub rules: &'a ScanRules,
    pub split_kb: Option<usize>,
    pub description_base: &'a str,
    pub is_public: bool,
}

pub async fn upload_folder_as_bundle(opts: GistUploadOpts<'_>) -> Result<GistBundle> {
    let GistUploadOpts {
        token,
        root,
        subfolder,
        patterns,
        rules,
        split_kb,
        description_base,
        is_public,
    } = opts;
    let target_root = if subfolder.trim().is_empty() {
        root.to_path_buf()
    } else {
        root.join(subfolder.trim())
    };
    if !target_root.exists() || !target_root.is_dir() {
        anyhow::bail!("La carpeta '{}' no existe.", target_root.display());
    }

    let blocks = collect_file_blocks(&target_root, &target_root, rules, patterns);
    if blocks.is_empty() {
        anyhow::bail!("No se encontraron archivos de texto con esos filtros.");
    }

    let total_bytes: usize = blocks.iter().map(|(_, b)| b.len()).sum();
    let max_bytes = match split_kb {
        Some(kb) if kb > 0 => kb * 1024,
        _ => total_bytes + 1024 * 1024,
    };

    let target_name = target_root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "proyecto".to_string());
    let desc_base = if description_base.trim().is_empty() {
        format!("Bundle IA: {target_name}")
    } else {
        description_base.trim().to_string()
    };

    let chunks = split_blocks_into_chunks(&target_name, &blocks, max_bytes);
    let total = chunks.len();
    let client = github_client()?;
    let mut parts = Vec::with_capacity(total);

    for (idx, content) in chunks.into_iter().enumerate() {
        let n = idx + 1;
        let desc = if total > 1 {
            format!("{desc_base} (Parte {n}/{total})")
        } else {
            desc_base.clone()
        };
        let fname = if total > 1 {
            format!("bundle_part_{n}.md")
        } else {
            "bundle.md".to_string()
        };

        let resp = client
            .post("https://api.github.com/gists")
            .bearer_auth(token)
            .header("Accept", "application/vnd.github+json")
            .json(&json!({
                "description": desc,
                "public": is_public,
                "files": { fname: { "content": content } }
            }))
            .send()
            .await
            .context("Error al conectar con GitHub API")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("GitHub API ({status}): {body}");
        }

        let created: RemoteGist = resp.json().await?;
        let raw_url = created
            .files
            .values()
            .next()
            .and_then(|f| f.raw_url.clone())
            .unwrap_or_default();

        parts.push(GistPart {
            id: created.id,
            label: if total > 1 {
                format!("Parte {n}/{total}")
            } else {
                "Único".to_string()
            },
            html_url: created.html_url,
            raw_url,
        });
    }

    Ok(GistBundle {
        name: desc_base,
        created_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
        public: is_public,
        parts,
    })
}

pub async fn delete_gist(token: &str, gist_id: &str) -> Result<()> {
    let client = github_client()?;
    let resp = client
        .delete(format!("https://api.github.com/gists/{gist_id}"))
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?;

    if resp.status().is_success() || resp.status().as_u16() == 404 {
        return Ok(());
    }
    anyhow::bail!("Error eliminando Gist ({}): {}", resp.status(), gist_id);
}
