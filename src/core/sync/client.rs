use crate::config::AppConfig;
use crate::core::sync::drive::{
    local_computer_name, local_os_label, register_explorer_context_menu, set_drive_explorer_label,
    unmount_virtual_drive,
};
use crate::core::sync::server::ManifestEntry;
use crate::core::sync::vfs::{normalize_rel, VfsMount, VfsState};
use crate::core::sync::{
    save_sync_mounts, SyncCliCommand, SyncMountRegistry, SyncStatus,
};
use chrono::Local;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;

struct RunningMountWorker {
    letter: Option<char>,
    vfs_state: Arc<VfsState>,
    _vfs_mount: Option<VfsMount>,
    stop_tx: Option<oneshot::Sender<()>>,
}

pub struct SyncClientManager {
    rt: tokio::runtime::Handle,
    mounts: SyncMountRegistry,
    workers: Arc<Mutex<HashMap<String, RunningMountWorker>>>,
    cmd_stop_tx: Mutex<Option<oneshot::Sender<()>>>,
}

impl SyncClientManager {
    pub fn new(rt: tokio::runtime::Handle, mounts: SyncMountRegistry) -> Self {
        register_explorer_context_menu();

        let workers: Arc<Mutex<HashMap<String, RunningMountWorker>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let (cmd_tx, cmd_rx) = oneshot::channel::<()>();

        let workers_bg = workers.clone();
        let mounts_bg = mounts.clone();
        let rt_bg = rt.clone();
        rt.spawn(async move {
            run_cli_command_poller(workers_bg, mounts_bg, rt_bg, cmd_rx).await;
        });

        Self {
            rt,
            mounts,
            workers,
            cmd_stop_tx: Mutex::new(Some(cmd_tx)),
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

        let http = match reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
        {
            Ok(c) => c,
            Err(e) => {
                set_mount_status(&self.mounts, mount_id, SyncStatus::Error(format!("HTTP: {e}")));
                return;
            }
        };

        let base_url = normalize_remote_base(&entry.remote_url);
        let vfs_state = VfsState::new(
            entry.id.clone(),
            entry.display_name.clone(),
            base_url,
            entry.sync_token.clone(),
            entry.sync_password.clone(),
            entry.client_id.clone(),
            entry.cache_dir.clone(),
            entry.pinned_paths.clone(),
            self.rt.clone(),
            http.clone(),
            self.mounts.clone(),
        );

        let vfs_mount = if let Some(letter) = entry.drive_letter {
            // Limpiar cualquier mapeo antiguo (DefineDosDeviceW) en la misma letra
            let _ = unmount_virtual_drive(letter);
            match VfsMount::mount(letter, vfs_state.clone()) {
                Ok(m) => {
                    set_drive_explorer_label(letter, &entry.display_name);
                    Some(m)
                }
                Err(e) => {
                    set_mount_status(&self.mounts, mount_id, SyncStatus::Error(e));
                    return;
                }
            }
        } else {
            None
        };

        let (stop_tx, stop_rx) = oneshot::channel::<()>();
        if let Ok(mut w) = self.workers.lock() {
            w.insert(
                mount_id.to_string(),
                RunningMountWorker {
                    letter: entry.drive_letter,
                    vfs_state: vfs_state.clone(),
                    _vfs_mount: vfs_mount,
                    stop_tx: Some(stop_tx),
                },
            );
        }

        let mounts_arc = self.mounts.clone();
        let id_owned = mount_id.to_string();
        self.rt.spawn(async move {
            run_sync_loop(mounts_arc, id_owned, vfs_state, http, stop_rx).await;
        });
    }

    pub fn stop_mount(&self, mount_id: &str) {
        if let Ok(mut w) = self.workers.lock() {
            if let Some(mut worker) = w.remove(mount_id) {
                if let Some(tx) = worker.stop_tx.take() {
                    let _ = tx.send(());
                }
                // Drop VfsMount first to cleanly stop WinFsp dispatcher & unmount drive
                drop(worker._vfs_mount);
                if let Some(letter) = worker.letter {
                    let _ = unmount_virtual_drive(letter);
                }
            }
        }
    }

    pub fn update_drive_label(&self, mount_id: &str, new_name: &str) {
        if let Ok(w) = self.workers.lock() {
            if let Some(worker) = w.get(mount_id) {
                worker.vfs_state.set_display_name(new_name);
            }
        }
        let letter = self
            .mounts
            .read()
            .ok()
            .and_then(|g| g.iter().find(|m| m.id == mount_id).and_then(|m| m.drive_letter));
        if let Some(ch) = letter {
            set_drive_explorer_label(ch, new_name);
        }
    }

    /// Libera inmediatamente todos los archivos del caché temporal (sin tocar los fijados en offline).
    pub fn clear_temp_cache(&self, mount_id: &str) -> usize {
        if let Ok(w) = self.workers.lock() {
            if let Some(worker) = w.get(mount_id) {
                return worker.vfs_state.clear_temp_cache();
            }
        }
        // Si el mount está pausado, limpiar archivos no fijados directamente en disco
        let snapshot = self
            .mounts
            .read()
            .ok()
            .and_then(|g| g.iter().find(|m| m.id == mount_id).cloned());
        let Some(entry) = snapshot else {
            return 0;
        };
        let pinned: std::collections::HashSet<String> = entry
            .pinned_paths
            .iter()
            .map(|p| normalize_rel(p))
            .collect();
        let mut freed = 0usize;
        clear_unpinned_recursive(&entry.cache_dir, &entry.cache_dir, &pinned, &mut freed);
        if let Ok(mut g) = self.mounts.write() {
            if let Some(m) = g.iter_mut().find(|x| x.id == mount_id) {
                let (cnt, bytes) = count_disk_cache(&entry.cache_dir);
                m.file_count = cnt;
                m.cache_bytes = bytes;
            }
        }
        freed
    }

    pub fn stop_all(&self) {
        if let Ok(mut g) = self.cmd_stop_tx.lock() {
            if let Some(tx) = g.take() {
                let _ = tx.send(());
            }
        }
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

/// Polls `AppConfig::sync_cmd_dir()` for `--sync-pin` / `--sync-unpin` CLI commands from Explorer context menu.
async fn run_cli_command_poller(
    workers: Arc<Mutex<HashMap<String, RunningMountWorker>>>,
    mounts: SyncMountRegistry,
    rt: tokio::runtime::Handle,
    mut stop_rx: oneshot::Receiver<()>,
) {
    let cmd_dir = AppConfig::sync_cmd_dir();
    loop {
        if cmd_dir.exists() {
            if let Ok(rd) = fs::read_dir(&cmd_dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|s| s.to_str()) != Some("json") {
                        continue;
                    }
                    let Ok(raw) = fs::read_to_string(&p) else {
                        let _ = fs::remove_file(&p);
                        continue;
                    };
                    let _ = fs::remove_file(&p);
                    if let Ok(cmd) = serde_json::from_str::<SyncCliCommand>(&raw) {
                        process_cli_command(&workers, &mounts, &rt, &cmd);
                    }
                }
            }
        }

        if tokio::select! {
            _ = &mut stop_rx => true,
            _ = tokio::time::sleep(Duration::from_millis(500)) => false,
        } {
            break;
        }
    }
}

fn process_cli_command(
    workers: &Arc<Mutex<HashMap<String, RunningMountWorker>>>,
    _mounts: &SyncMountRegistry,
    rt: &tokio::runtime::Handle,
    cmd: &SyncCliCommand,
) {
    let raw_path = cmd.path.trim().trim_matches('"');
    let bytes = raw_path.as_bytes();
    if bytes.len() < 2 || bytes[1] != b':' {
        return;
    }
    let drive_char = (bytes[0] as char).to_ascii_uppercase();
    let rel = normalize_rel(&raw_path[2..]);
    if rel.is_empty() {
        return;
    }

    let matched_state: Option<Arc<VfsState>> = workers.lock().ok().and_then(|w| {
        w.values()
            .find(|worker| {
                worker
                    .letter
                    .map(|c| c.to_ascii_uppercase() == drive_char)
                    .unwrap_or(false)
            })
            .map(|worker| worker.vfs_state.clone())
    });

    let Some(vfs) = matched_state else {
        return;
    };

    match cmd.action.as_str() {
        "pin" => {
            let files_to_hydrate = vfs.pin_path(&rel);
            if !files_to_hydrate.is_empty() {
                let vfs_clone = vfs.clone();
                rt.spawn_blocking(move || {
                    for f in files_to_hydrate {
                        let _ = vfs_clone.ensure_hydrated(&f);
                    }
                });
            }
        }
        "unpin" => {
            let _ = vfs.unpin_path(&rel);
        }
        _ => {}
    }
}

async fn run_sync_loop(
    mounts: SyncMountRegistry,
    mount_id: String,
    vfs: Arc<VfsState>,
    client: reqwest::Client,
    mut stop_rx: oneshot::Receiver<()>,
) {
    let comp_name = local_computer_name();
    let os_label = local_os_label();
    let mut first_pass = true;
    let mut tick_count: u64 = 0;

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

        // Actualizar display_name si era temporal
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
        if let Some(ref lbl) = label_updated {
            vfs.set_display_name(lbl);
            if let Some(ch) = entry.drive_letter {
                set_drive_explorer_label(ch, lbl);
            }
        }

        // Actualizar árbol virtual en memoria (0 bytes descargados por adelantado)
        let pinned_to_hydrate = vfs.update_from_manifest(hs.manifest, hs.read_only);

        // Si hay archivos fijados en offline que necesitan hidratación/actualización, descargarlos
        if !pinned_to_hydrate.is_empty() {
            let vfs_clone = vfs.clone();
            let _ = tokio::task::spawn_blocking(move || {
                for rel in pinned_to_hydrate {
                    let _ = vfs_clone.ensure_hydrated(&rel);
                }
            })
            .await;
        }

        // Limpieza periódica de caché temporal (LRU + TTL) cada ~32s (o en el primer ciclo)
        if first_pass || tick_count.is_multiple_of(8) {
            let global_cfg = AppConfig::load();
            let eff_max_mb = entry.cache_max_mb.unwrap_or(global_cfg.sync_cache_max_mb);
            let eff_ttl_hours = entry
                .cache_ttl_hours
                .unwrap_or(global_cfg.sync_cache_ttl_hours);
            let vfs_evict = vfs.clone();
            let _ = tokio::task::spawn_blocking(move || {
                vfs_evict.evict_temp_cache(eff_max_mb, eff_ttl_hours);
            })
            .await;
        }

        let now_str = Local::now().format("%H:%M:%S").to_string();
        if let Ok(mut g) = mounts.write() {
            if let Some(m) = g.iter_mut().find(|x| x.id == mount_id) {
                m.last_sync = Some(now_str);
                m.status = Some(SyncStatus::Synced);
            }
        }

        first_pass = false;
        tick_count = tick_count.wrapping_add(1);

        if tokio::select! {
            _ = &mut stop_rx => true,
            _ = tokio::time::sleep(Duration::from_secs(4)) => false,
        } {
            break;
        }
    }
}

fn clear_unpinned_recursive(
    root: &std::path::Path,
    dir: &std::path::Path,
    pinned: &std::collections::HashSet<String>,
    freed: &mut usize,
) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            clear_unpinned_recursive(root, &p, pinned, freed);
            let empty = fs::read_dir(&p)
                .map(|mut i| i.next().is_none())
                .unwrap_or(false);
            if empty && p != root {
                let _ = fs::remove_dir(&p);
            }
        } else if let Ok(rel_p) = p.strip_prefix(root) {
            let rel = normalize_rel(&rel_p.to_string_lossy());
            let mut is_pin = pinned.contains(&rel);
            if !is_pin {
                let mut cur = rel.as_str();
                while let Some(idx) = cur.rfind('/') {
                    let parent = &cur[..idx];
                    if pinned.contains(parent) {
                        is_pin = true;
                        break;
                    }
                    cur = parent;
                }
            }
            if !is_pin && fs::remove_file(&p).is_ok() {
                *freed += 1;
            }
        }
    }
}

fn count_disk_cache(root: &std::path::Path) -> (usize, u64) {
    let mut cnt = 0usize;
    let mut bytes = 0u64;
    fn walk(dir: &std::path::Path, cnt: &mut usize, bytes: &mut u64) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, cnt, bytes);
            } else if let Ok(md) = entry.metadata() {
                *cnt += 1;
                *bytes += md.len();
            }
        }
    }
    if root.exists() {
        walk(root, &mut cnt, &mut bytes);
    }
    (cnt, bytes)
}
