use crate::core::sync::drive::{
    local_computer_name, local_os_label, mount_virtual_drive, set_drive_explorer_label,
    unmount_virtual_drive,
};
use crate::core::sync::server::ManifestEntry;
use crate::core::sync::{
    save_sync_mounts, SyncMountRegistry, SyncStatus, TransferDirection, TransferLogEntry,
    TransferStatus,
};
use chrono::Local;
use serde::Deserialize;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};
use tokio::sync::oneshot;

struct RunningMountWorker {
    letter: Option<char>,
    stop_tx: Option<oneshot::Sender<()>>,
}

pub struct SyncClientManager {
    rt: tokio::runtime::Handle,
    mounts: SyncMountRegistry,
    workers: Arc<Mutex<HashMap<String, RunningMountWorker>>>,
}

impl SyncClientManager {
    pub fn new(rt: tokio::runtime::Handle, mounts: SyncMountRegistry) -> Self {
        Self {
            rt,
            mounts,
            workers: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn start_all_active(&self) {
        let ids: Vec<String> = self
            .mounts
            .read()
            .map(|g| g.iter().filter(|m| m.active).map(|m| m.id.clone()).collect())
            .unwrap_or_default();
        for id in ids {
            self.start_mount(&id);
        }
    }

    pub fn start_mount(&self, mount_id: &str) {
        self.stop_mount(mount_id);

        let entry = self
            .mounts
            .read()
            .ok()
            .and_then(|g| g.iter().find(|m| m.id == mount_id).cloned());
        let Some(entry) = entry else {
            return;
        };

        if let Some(letter) = entry.drive_letter {
            if let Err(e) = mount_virtual_drive(letter, &entry.cache_dir, &entry.display_name) {
                set_mount_status(&self.mounts, mount_id, SyncStatus::Error(e));
                return;
            }
        } else {
            let _ = fs::create_dir_all(&entry.cache_dir);
        }

        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        if let Ok(mut w) = self.workers.lock() {
            w.insert(
                mount_id.to_string(),
                RunningMountWorker {
                    letter: entry.drive_letter,
                    stop_tx: Some(stop_tx),
                },
            );
        }

        let mounts_arc = self.mounts.clone();
        let id_owned = mount_id.to_string();
        self.rt.spawn(async move {
            run_sync_loop(mounts_arc, id_owned, stop_rx).await;
        });
    }

    pub fn stop_mount(&self, mount_id: &str) {
        if let Ok(mut w) = self.workers.lock() {
            if let Some(mut worker) = w.remove(mount_id) {
                if let Some(tx) = worker.stop_tx.take() {
                    let _ = tx.send(());
                }
                if let Some(letter) = worker.letter {
                    let _ = unmount_virtual_drive(letter);
                }
            }
        }
    }

    pub fn update_drive_label(&self, mount_id: &str, new_name: &str) {
        let letter = self
            .mounts
            .read()
            .ok()
            .and_then(|g| g.iter().find(|m| m.id == mount_id).and_then(|m| m.drive_letter));
        if let Some(ch) = letter {
            set_drive_explorer_label(ch, new_name);
        }
    }

    pub fn stop_all(&self) {
        let ids: Vec<String> = self
            .workers
            .lock()
            .map(|w| w.keys().cloned().collect())
            .unwrap_or_default();
        for id in ids {
            self.stop_mount(&id);
        }
    }
}

impl Drop for SyncClientManager {
    fn drop(&mut self) {
        self.stop_all();
    }
}

#[derive(Deserialize)]
struct HandshakeResp {
    ok: bool,
    share_name: String,
    read_only: bool,
    manifest: Vec<ManifestEntry>,
}

fn normalize_remote_base(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    // Si pegaron /browse/... o /bundle.txt, recortar a /{session}/{token}
    if let Some(idx) = trimmed.find("/browse/") {
        return trimmed[..idx].to_string();
    }
    if let Some(idx) = trimmed.find("/bundle.txt") {
        return trimmed[..idx].to_string();
    }
    if let Some(idx) = trimmed.find('?') {
        return trimmed[..idx].trim_end_matches('/').to_string();
    }
    trimmed.to_string()
}

fn set_mount_status(mounts: &SyncMountRegistry, id: &str, status: SyncStatus) {
    if let Ok(mut g) = mounts.write() {
        if let Some(m) = g.iter_mut().find(|x| x.id == id) {
            m.status = Some(status);
        }
    }
}

fn push_transfer(
    mounts: &SyncMountRegistry,
    id: &str,
    rel_path: &str,
    direction: TransferDirection,
    bytes: u64,
    status: TransferStatus,
) {
    if let Ok(mut g) = mounts.write() {
        if let Some(m) = g.iter_mut().find(|x| x.id == id) {
            m.transfers.insert(
                0,
                TransferLogEntry {
                    time: Local::now().format("%H:%M:%S").to_string(),
                    rel_path: rel_path.to_string(),
                    direction,
                    bytes,
                    status,
                },
            );
            if m.transfers.len() > 200 {
                m.transfers.truncate(200);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct FileMeta {
    size: u64,
    mtime_ms: u64,
}

fn scan_local_cache(cache_dir: &Path) -> (HashMap<String, FileMeta>, HashSet<String>, u64) {
    let mut files = HashMap::new();
    let mut dirs = HashSet::new();
    let mut total_bytes = 0u64;

    fn walk(
        root: &Path,
        dir: &Path,
        files: &mut HashMap<String, FileMeta>,
        dirs: &mut HashSet<String>,
        total_bytes: &mut u64,
    ) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for entry in rd.flatten() {
            let p = entry.path();
            let Ok(rel_p) = p.strip_prefix(root) else {
                continue;
            };
            let rel = rel_p.to_string_lossy().replace('\\', "/");
            if rel.is_empty() {
                continue;
            }
            let Ok(md) = entry.metadata() else { continue };
            if md.is_dir() {
                dirs.insert(rel);
                walk(root, &p, files, dirs, total_bytes);
            } else if md.is_file() {
                let mtime_ms = md
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                *total_bytes += md.len();
                files.insert(
                    rel,
                    FileMeta {
                        size: md.len(),
                        mtime_ms,
                    },
                );
            }
        }
    }

    if cache_dir.exists() {
        walk(cache_dir, cache_dir, &mut files, &mut dirs, &mut total_bytes);
    }
    (files, dirs, total_bytes)
}

async fn run_sync_loop(
    mounts: SyncMountRegistry,
    mount_id: String,
    mut stop_rx: oneshot::Receiver<()>,
) {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            set_mount_status(&mounts, &mount_id, SyncStatus::Error(format!("HTTP: {e}")));
            return;
        }
    };

    let comp_name = local_computer_name();
    let os_label = local_os_label();
    // Baseline de la última versión sincronizada: rel_path -> (remote_mtime, local_mtime, size)
    let mut baseline: HashMap<String, (u64, u64, u64)> = HashMap::new();
    let mut first_pass = true;

    loop {
        if stop_rx.try_recv().is_ok() {
            break;
        }

        let snapshot = mounts
            .read()
            .ok()
            .and_then(|g| g.iter().find(|m| m.id == mount_id).cloned());
        let Some(entry) = snapshot else {
            break;
        };
        if !entry.active {
            set_mount_status(&mounts, &mount_id, SyncStatus::Paused);
            break;
        }

        let base_url = normalize_remote_base(&entry.remote_url);
        let hs_url = format!("{base_url}/_sync/handshake");

        if first_pass {
            set_mount_status(&mounts, &mount_id, SyncStatus::Connecting);
        }

        let hs_res = client
            .post(&hs_url)
            .json(&json!({
                "sync_token": entry.sync_token,
                "password": entry.sync_password,
                "client_id": entry.client_id,
                "computer_name": comp_name,
                "os": os_label,
            }))
            .send()
            .await;

        let resp = match hs_res {
            Ok(r) => r,
            Err(e) => {
                set_mount_status(
                    &mounts,
                    &mount_id,
                    SyncStatus::Error(format!("Sin conexión: {e}")),
                );
                if tokio::select! {
                    _ = &mut stop_rx => true,
                    _ = tokio::time::sleep(Duration::from_secs(4)) => false,
                } {
                    break;
                }
                continue;
            }
        };

        let status_code = resp.status();
        if status_code == reqwest::StatusCode::UNAUTHORIZED
            || status_code == reqwest::StatusCode::FORBIDDEN
        {
            set_mount_status(&mounts, &mount_id, SyncStatus::Revoked);
            if let Ok(mut g) = mounts.write() {
                if let Some(m) = g.iter_mut().find(|x| x.id == mount_id) {
                    m.active = false;
                }
                save_sync_mounts(&g);
            }
            if let Some(ch) = entry.drive_letter {
                let _ = unmount_virtual_drive(ch);
            }
            break;
        }

        if !status_code.is_success() {
            set_mount_status(
                &mounts,
                &mount_id,
                SyncStatus::Error(format!("HTTP {}", status_code.as_u16())),
            );
            if tokio::select! {
                _ = &mut stop_rx => true,
                _ = tokio::time::sleep(Duration::from_secs(4)) => false,
            } {
                break;
            }
            continue;
        }

        let Ok(hs) = resp.json::<HandshakeResp>().await else {
            set_mount_status(
                &mounts,
                &mount_id,
                SyncStatus::Error("Respuesta inválida del servidor.".to_string()),
            );
            if tokio::select! {
                _ = &mut stop_rx => true,
                _ = tokio::time::sleep(Duration::from_secs(4)) => false,
            } {
                break;
            }
            continue;
        };

        if !hs.ok {
            set_mount_status(
                &mounts,
                &mount_id,
                SyncStatus::Error("Handshake rechazado.".to_string()),
            );
            break;
        }

        // Si el display_name estaba vacío o era temporal, asignar el nombre real del shared
        let mut label_updated = None;
        if let Ok(mut g) = mounts.write() {
            if let Some(m) = g.iter_mut().find(|x| x.id == mount_id) {
                m.remote_read_only = hs.read_only;
                if (m.display_name.trim().is_empty() || m.display_name == "Nuevo Sync")
                    && !hs.share_name.trim().is_empty()
                {
                    m.display_name = hs.share_name.clone();
                    label_updated = Some(hs.share_name.clone());
                }
            }
            if label_updated.is_some() {
                save_sync_mounts(&g);
            }
        }
        if let (Some(ch), Some(lbl)) = (entry.drive_letter, label_updated) {
            set_drive_explorer_label(ch, &lbl);
        }

        // Separar directorios y archivos remotos
        let mut remote_files: HashMap<String, ManifestEntry> = HashMap::new();
        let mut remote_dirs: HashSet<String> = HashSet::new();
        for item in hs.manifest {
            if item.is_dir {
                remote_dirs.insert(item.path);
            } else {
                remote_files.insert(item.path.clone(), item);
            }
        }

        let _ = fs::create_dir_all(&entry.cache_dir);
        for d in &remote_dirs {
            let _ = fs::create_dir_all(entry.cache_dir.join(d));
        }

        let (local_files, _local_dirs, _) = scan_local_cache(&entry.cache_dir);
        let mut did_work = false;

        // 1) Procesar archivos remotos (descargar nuevos/actualizados o subir ediciones locales)
        for (rel, rmeta) in &remote_files {
            let local_path = entry.cache_dir.join(rel);
            let lmeta = local_files.get(rel).copied();
            let base = baseline.get(rel).copied();

            let need_upload = if let (Some(lm), Some((b_rm, b_lm, b_sz))) = (lmeta, base) {
                let local_changed = lm.mtime_ms != b_lm || lm.size != b_sz;
                let remote_unchanged = rmeta.mtime_ms == b_rm && rmeta.size == b_sz;
                local_changed && remote_unchanged
            } else {
                false
            };

            if need_upload {
                if hs.read_only {
                    // Bloqueado por Solo lectura: restaurar versión remota
                    push_transfer(
                        &mounts,
                        &mount_id,
                        rel,
                        TransferDirection::Upload,
                        lmeta.map(|m| m.size).unwrap_or(0),
                        TransferStatus::BlockedReadOnly,
                    );
                    did_work = true;
                    set_mount_status(&mounts, &mount_id, SyncStatus::Syncing);
                    if let Ok(bytes) = download_remote_file(
                        &client,
                        &base_url,
                        &entry,
                        rel,
                    )
                    .await
                    {
                        if let Some(p) = local_path.parent() {
                            let _ = fs::create_dir_all(p);
                        }
                        if fs::write(&local_path, &bytes).is_ok() {
                            let lm_now = file_mtime_ms(&local_path);
                            baseline.insert(rel.clone(), (rmeta.mtime_ms, lm_now, bytes.len() as u64));
                        }
                    }
                } else if let Ok(bytes) = fs::read(&local_path) {
                    did_work = true;
                    set_mount_status(&mounts, &mount_id, SyncStatus::Syncing);
                    match upload_remote_file(&client, &base_url, &entry, rel, bytes.clone()).await {
                        Ok(()) => {
                            let lm_now = file_mtime_ms(&local_path);
                            // Actualizar baseline con mtime local; en el próximo handshake remoto se igualará
                            baseline.insert(rel.clone(), (rmeta.mtime_ms, lm_now, bytes.len() as u64));
                            push_transfer(
                                &mounts,
                                &mount_id,
                                rel,
                                TransferDirection::Upload,
                                bytes.len() as u64,
                                TransferStatus::Completed,
                            );
                        }
                        Err(err) => {
                            push_transfer(
                                &mounts,
                                &mount_id,
                                rel,
                                TransferDirection::Upload,
                                bytes.len() as u64,
                                TransferStatus::Error(err),
                            );
                        }
                    }
                }
                continue;
            }

            let need_download = match (lmeta, base) {
                (None, None) => true,
                (None, Some(_)) => {
                    // Existía en baseline pero se borró localmente
                    if hs.read_only {
                        push_transfer(
                            &mounts,
                            &mount_id,
                            rel,
                            TransferDirection::DeleteRemote,
                            0,
                            TransferStatus::BlockedReadOnly,
                        );
                        true
                    } else {
                        // Borrar en el emisor
                        did_work = true;
                        set_mount_status(&mounts, &mount_id, SyncStatus::Syncing);
                        match delete_remote_file(&client, &base_url, &entry, rel).await {
                            Ok(()) => {
                                baseline.remove(rel);
                                push_transfer(
                                    &mounts,
                                    &mount_id,
                                    rel,
                                    TransferDirection::DeleteRemote,
                                    0,
                                    TransferStatus::Completed,
                                );
                            }
                            Err(err) => {
                                push_transfer(
                                    &mounts,
                                    &mount_id,
                                    rel,
                                    TransferDirection::DeleteRemote,
                                    0,
                                    TransferStatus::Error(err),
                                );
                            }
                        }
                        false
                    }
                }
                (Some(lm), Some((b_rm, _, b_sz))) => {
                    rmeta.mtime_ms != b_rm || rmeta.size != b_sz || lm.size != rmeta.size
                }
                (Some(lm), None) => lm.size != rmeta.size,
            };

            if need_download {
                did_work = true;
                set_mount_status(&mounts, &mount_id, SyncStatus::Syncing);
                match download_remote_file(&client, &base_url, &entry, rel).await {
                    Ok(bytes) => {
                        if let Some(p) = local_path.parent() {
                            let _ = fs::create_dir_all(p);
                        }
                        if fs::write(&local_path, &bytes).is_ok() {
                            let lm_now = file_mtime_ms(&local_path);
                            baseline.insert(rel.clone(), (rmeta.mtime_ms, lm_now, bytes.len() as u64));
                            push_transfer(
                                &mounts,
                                &mount_id,
                                rel,
                                TransferDirection::Download,
                                bytes.len() as u64,
                                TransferStatus::Completed,
                            );
                        }
                    }
                    Err(err) => {
                        push_transfer(
                            &mounts,
                            &mount_id,
                            rel,
                            TransferDirection::Download,
                            0,
                            TransferStatus::Error(err),
                        );
                    }
                }
            } else if let Some(lm) = lmeta {
                baseline
                    .entry(rel.clone())
                    .or_insert((rmeta.mtime_ms, lm.mtime_ms, lm.size));
            }
        }

        // 2) Archivos que existen solo localmente (creados localmente o borrados remotamente)
        for (rel, lmeta) in &local_files {
            if remote_files.contains_key(rel) {
                continue;
            }
            let local_path = entry.cache_dir.join(rel);
            if baseline.contains_key(rel) {
                // Fue eliminado en el servidor remoto
                let _ = fs::remove_file(&local_path);
                baseline.remove(rel);
                push_transfer(
                    &mounts,
                    &mount_id,
                    rel,
                    TransferDirection::DeleteLocal,
                    0,
                    TransferStatus::Completed,
                );
            } else if !first_pass {
                // Archivo creado localmente por el usuario
                if hs.read_only {
                    push_transfer(
                        &mounts,
                        &mount_id,
                        rel,
                        TransferDirection::Upload,
                        lmeta.size,
                        TransferStatus::BlockedReadOnly,
                    );
                } else if let Ok(bytes) = fs::read(&local_path) {
                    did_work = true;
                    set_mount_status(&mounts, &mount_id, SyncStatus::Syncing);
                    match upload_remote_file(&client, &base_url, &entry, rel, bytes.clone()).await {
                        Ok(()) => {
                            baseline.insert(rel.clone(), (lmeta.mtime_ms, lmeta.mtime_ms, bytes.len() as u64));
                            push_transfer(
                                &mounts,
                                &mount_id,
                                rel,
                                TransferDirection::Upload,
                                bytes.len() as u64,
                                TransferStatus::Completed,
                            );
                        }
                        Err(err) => {
                            push_transfer(
                                &mounts,
                                &mount_id,
                                rel,
                                TransferDirection::Upload,
                                bytes.len() as u64,
                                TransferStatus::Error(err),
                            );
                        }
                    }
                }
            }
        }

        let (final_files, _, total_bytes) = scan_local_cache(&entry.cache_dir);
        let now_str = Local::now().format("%H:%M:%S").to_string();
        if let Ok(mut g) = mounts.write() {
            if let Some(m) = g.iter_mut().find(|x| x.id == mount_id) {
                m.file_count = final_files.len();
                m.cache_bytes = total_bytes;
                m.last_sync = Some(now_str);
                m.status = Some(SyncStatus::Synced);
            }
        }

        let _ = did_work;
        first_pass = false;

        if tokio::select! {
            _ = &mut stop_rx => true,
            _ = tokio::time::sleep(Duration::from_secs(3)) => false,
        } {
            break;
        }
    }
}

fn file_mtime_ms(path: &Path) -> u64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

async fn download_remote_file(
    client: &reqwest::Client,
    base_url: &str,
    entry: &crate::core::sync::SyncMountEntry,
    rel: &str,
) -> Result<Vec<u8>, String> {
    let url = format!("{base_url}/_sync/file?path={}", urlencoding::encode(rel));
    let resp = client
        .get(&url)
        .header("x-sync-token", &entry.sync_token)
        .header("x-sync-password", &entry.sync_password)
        .header("x-sync-client", &entry.client_id)
        .send()
        .await
        .map_err(|e| format!("{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    resp.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| format!("{e}"))
}

async fn upload_remote_file(
    client: &reqwest::Client,
    base_url: &str,
    entry: &crate::core::sync::SyncMountEntry,
    rel: &str,
    bytes: Vec<u8>,
) -> Result<(), String> {
    let url = format!("{base_url}/_sync/file?path={}", urlencoding::encode(rel));
    let resp = client
        .put(&url)
        .header("x-sync-token", &entry.sync_token)
        .header("x-sync-password", &entry.sync_password)
        .header("x-sync-client", &entry.client_id)
        .body(bytes)
        .send()
        .await
        .map_err(|e| format!("{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    Ok(())
}

async fn delete_remote_file(
    client: &reqwest::Client,
    base_url: &str,
    entry: &crate::core::sync::SyncMountEntry,
    rel: &str,
) -> Result<(), String> {
    let url = format!("{base_url}/_sync/file?path={}", urlencoding::encode(rel));
    let resp = client
        .delete(&url)
        .header("x-sync-token", &entry.sync_token)
        .header("x-sync-password", &entry.sync_password)
        .header("x-sync-client", &entry.client_id)
        .send()
        .await
        .map_err(|e| format!("{e}"))?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    Ok(())
}
