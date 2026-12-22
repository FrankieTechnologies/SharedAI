use crate::config::AppConfig;
use crate::core::sync::server::ManifestEntry;
use crate::core::sync::{
    save_sync_mounts, SyncMountRegistry, TransferDirection, TransferLogEntry, TransferStatus,
};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------
// Shared VFS state (manifest tree, on-demand cache, pinning, LRU/TTL eviction)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct CachedFileRecord {
    pub remote_mtime_ms: u64,
    pub size: u64,
    pub last_accessed_secs: u64,
}

#[derive(Clone, Debug)]
pub struct RemoteNode {
    pub rel_path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub mtime_ms: u64,
}

#[derive(Default)]
pub struct RemoteTree {
    /// Canonical relative path (forward slashes, no leading slash) -> node.
    pub nodes: HashMap<String, RemoteNode>,
    /// Lowercase relative path -> canonical relative path (for Windows case-insensitive lookups).
    pub lower_index: HashMap<String, String>,
    /// Canonical parent dir ("" for root) -> sorted list of child canonical relative paths.
    pub children: HashMap<String, Vec<String>>,
    pub total_remote_files: usize,
    pub total_remote_bytes: u64,
}

impl RemoteTree {
    pub fn from_manifest(manifest: Vec<ManifestEntry>) -> Self {
        let mut tree = Self::default();
        let mut dir_set: HashSet<String> = HashSet::new();

        for item in manifest {
            let rel = normalize_rel(&item.path);
            if rel.is_empty() {
                continue;
            }
            // Ensure all ancestor directories exist in the tree
            let mut cur = rel.as_str();
            while let Some(idx) = cur.rfind('/') {
                let parent = &cur[..idx];
                if !parent.is_empty() {
                    dir_set.insert(parent.to_string());
                }
                cur = parent;
            }

            if item.is_dir {
                dir_set.insert(rel.clone());
            } else {
                tree.total_remote_files += 1;
                tree.total_remote_bytes = tree.total_remote_bytes.saturating_add(item.size);
            }

            let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
            tree.lower_index.insert(rel.to_lowercase(), rel.clone());
            tree.nodes.insert(
                rel.clone(),
                RemoteNode {
                    rel_path: rel,
                    name,
                    is_dir: item.is_dir,
                    size: item.size,
                    mtime_ms: item.mtime_ms,
                },
            );
        }

        for d in dir_set {
            if !tree.nodes.contains_key(&d) {
                let name = d.rsplit('/').next().unwrap_or(&d).to_string();
                tree.lower_index.insert(d.to_lowercase(), d.clone());
                tree.nodes.insert(
                    d.clone(),
                    RemoteNode {
                        rel_path: d,
                        name,
                        is_dir: true,
                        size: 0,
                        mtime_ms: now_unix_ms(),
                    },
                );
            }
        }

        tree.rebuild_children();
        tree
    }

    pub fn rebuild_children(&mut self) {
        self.children.clear();
        for rel in self.nodes.keys() {
            let parent = parent_rel(rel);
            self.children
                .entry(parent.to_string())
                .or_default()
                .push(rel.clone());
        }
        for list in self.children.values_mut() {
            list.sort_by_key(|a| a.to_lowercase());
        }
    }

    pub fn resolve(&self, raw_rel: &str) -> Option<&RemoteNode> {
        let norm = normalize_rel(raw_rel);
        if norm.is_empty() {
            return None;
        }
        if let Some(n) = self.nodes.get(&norm) {
            return Some(n);
        }
        let canon = self.lower_index.get(&norm.to_lowercase())?;
        self.nodes.get(canon)
    }

    pub fn insert_node(&mut self, node: RemoteNode) {
        let rel = normalize_rel(&node.rel_path);
        if rel.is_empty() {
            return;
        }
        let was_file = self.nodes.get(&rel).map(|n| !n.is_dir).unwrap_or(false);
        if !was_file && !node.is_dir {
            self.total_remote_files += 1;
        }
        self.lower_index.insert(rel.to_lowercase(), rel.clone());
        self.nodes.insert(rel, node);
        self.rebuild_children();
    }

    pub fn remove_node(&mut self, raw_rel: &str) {
        let norm = normalize_rel(raw_rel);
        let key = self
            .lower_index
            .get(&norm.to_lowercase())
            .cloned()
            .unwrap_or(norm);
        if let Some(old) = self.nodes.remove(&key) {
            if !old.is_dir {
                self.total_remote_files = self.total_remote_files.saturating_sub(1);
            }
        }
        self.lower_index.remove(&key.to_lowercase());
        self.rebuild_children();
    }
}

pub struct VfsState {
    pub mount_id: String,
    pub display_name: RwLock<String>,
    pub base_url: String,
    pub sync_token: String,
    pub sync_password: String,
    pub client_id: String,
    pub cache_dir: PathBuf,
    pub rt: tokio::runtime::Handle,
    pub http: reqwest::Client,
    pub mounts: SyncMountRegistry,
    pub tree: RwLock<RemoteTree>,
    pub read_only: AtomicBool,
    pub cache_meta: RwLock<HashMap<String, CachedFileRecord>>,
    pub pinned: RwLock<HashSet<String>>,
    hydrating: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

impl VfsState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mount_id: String,
        display_name: String,
        base_url: String,
        sync_token: String,
        sync_password: String,
        client_id: String,
        cache_dir: PathBuf,
        pinned_initial: Vec<String>,
        rt: tokio::runtime::Handle,
        http: reqwest::Client,
        mounts: SyncMountRegistry,
    ) -> Arc<Self> {
        let _ = fs::create_dir_all(&cache_dir);
        let meta = load_cache_meta(&mount_id);
        let pinned_set: HashSet<String> = pinned_initial
            .into_iter()
            .map(|p| normalize_rel(&p))
            .filter(|p| !p.is_empty())
            .collect();

        Arc::new(Self {
            mount_id,
            display_name: RwLock::new(display_name),
            base_url,
            sync_token,
            sync_password,
            client_id,
            cache_dir,
            rt,
            http,
            mounts,
            tree: RwLock::new(RemoteTree::default()),
            read_only: AtomicBool::new(true),
            cache_meta: RwLock::new(meta),
            pinned: RwLock::new(pinned_set),
            hydrating: Mutex::new(HashMap::new()),
        })
    }

    pub fn set_display_name(&self, name: &str) {
        if let Ok(mut g) = self.display_name.write() {
            *g = name.to_string();
        }
    }

    pub fn local_path(&self, rel: &str) -> PathBuf {
        self.cache_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))
    }

    pub fn is_pinned(&self, rel: &str) -> bool {
        let norm = normalize_rel(rel);
        let Ok(g) = self.pinned.read() else {
            return false;
        };
        if g.contains(&norm) {
            return true;
        }
        // Check if any ancestor folder is pinned
        let mut cur = norm.as_str();
        while let Some(idx) = cur.rfind('/') {
            let parent = &cur[..idx];
            if g.contains(parent) {
                return true;
            }
            cur = parent;
        }
        false
    }

    pub fn is_hydrated(&self, rel: &str) -> bool {
        let norm = normalize_rel(rel);
        let local = self.local_path(&norm);
        if !local.is_file() {
            return false;
        }
        if let Ok(meta) = self.cache_meta.read() {
            if let Some(rec) = meta.get(&norm) {
                if let Ok(tree) = self.tree.read() {
                    if let Some(node) = tree.nodes.get(&norm) {
                        return rec.remote_mtime_ms == node.mtime_ms && rec.size == node.size;
                    }
                }
            }
        }
        true
    }

    /// Updates in-memory remote tree from handshake without downloading files upfront.
    /// Invalidates stale cached files whose remote version changed; re-downloads pinned files if stale.
    pub fn update_from_manifest(&self, manifest: Vec<ManifestEntry>, read_only: bool) -> Vec<String> {
        self.read_only.store(read_only, Ordering::Relaxed);
        let new_tree = RemoteTree::from_manifest(manifest);
        let mut pinned_to_hydrate = Vec::new();

        // Invalidate stale or deleted cached files
        let cached_keys: Vec<String> = self
            .cache_meta
            .read()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();

        let mut removed_keys = Vec::new();
        for rel in cached_keys {
            match new_tree.nodes.get(&rel) {
                None => {
                    let _ = fs::remove_file(self.local_path(&rel));
                    removed_keys.push(rel);
                }
                Some(node) if !node.is_dir => {
                    let stale = self
                        .cache_meta
                        .read()
                        .ok()
                        .and_then(|m| m.get(&rel).cloned())
                        .map(|r| r.remote_mtime_ms != node.mtime_ms || r.size != node.size)
                        .unwrap_or(false);
                    if stale {
                        let _ = fs::remove_file(self.local_path(&rel));
                        removed_keys.push(rel.clone());
                        if self.is_pinned(&rel) {
                            pinned_to_hydrate.push(rel);
                        }
                    }
                }
                _ => {}
            }
        }

        // Also ensure any newly-discovered files under pinned folders are queued for hydration
        for (rel, node) in &new_tree.nodes {
            if !node.is_dir && self.is_pinned(rel) && !self.local_path(rel).is_file() {
                pinned_to_hydrate.push(rel.clone());
            }
        }

        if !removed_keys.is_empty() {
            if let Ok(mut meta) = self.cache_meta.write() {
                for k in &removed_keys {
                    meta.remove(k);
                }
                save_cache_meta(&self.mount_id, &meta);
            }
        }

        let remote_count = new_tree.total_remote_files;
        if let Ok(mut t) = self.tree.write() {
            *t = new_tree;
        }

        self.refresh_mount_stats(Some(remote_count));
        pinned_to_hydrate
    }

    /// Ensures the file is present & fresh in `cache_dir`, downloading it on-demand if needed.
    pub fn ensure_hydrated(&self, rel: &str) -> Result<PathBuf, String> {
        let norm = normalize_rel(rel);
        let local = self.local_path(&norm);

        let expected = self
            .tree
            .read()
            .ok()
            .and_then(|t| t.resolve(&norm).cloned());

        let needs_download = if !local.is_file() {
            true
        } else if let Some(ref node) = expected {
            self.cache_meta
                .read()
                .ok()
                .and_then(|m| m.get(&norm).cloned())
                .map(|r| r.remote_mtime_ms != node.mtime_ms || r.size != node.size)
                .unwrap_or(false)
        } else {
            false
        };

        if !needs_download {
            self.touch_access(&norm);
            return Ok(local);
        }

        // Per-file lock so concurrent reads wait for a single download
        let file_lock = {
            let mut map = self.hydrating.lock().unwrap_or_else(|e| e.into_inner());
            map.entry(norm.clone())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        let _guard = file_lock.lock().unwrap_or_else(|e| e.into_inner());

        // Re-check after acquiring lock
        if local.is_file() {
            let fresh = expected
                .as_ref()
                .and_then(|node| {
                    self.cache_meta
                        .read()
                        .ok()
                        .and_then(|m| m.get(&norm).cloned())
                        .map(|r| r.remote_mtime_ms == node.mtime_ms && r.size == node.size)
                })
                .unwrap_or(true);
            if fresh {
                self.touch_access(&norm);
                return Ok(local);
            }
        }

        let bytes = self.rt.block_on(self.download_remote_bytes(&norm))?;
        if let Some(parent) = local.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir: {e}"))?;
        }
        // Write atomically via temp file
        let tmp = local.with_extension("sharedxai_part");
        fs::write(&tmp, &bytes).map_err(|e| format!("write cache: {e}"))?;
        let _ = fs::rename(&tmp, &local).or_else(|_| {
            let _ = fs::remove_file(&local);
            fs::rename(&tmp, &local)
        });

        let remote_mtime = expected.as_ref().map(|n| n.mtime_ms).unwrap_or_else(now_unix_ms);
        let rec = CachedFileRecord {
            remote_mtime_ms: remote_mtime,
            size: bytes.len() as u64,
            last_accessed_secs: now_unix_secs(),
        };
        if let Ok(mut meta) = self.cache_meta.write() {
            meta.insert(norm.clone(), rec);
            save_cache_meta(&self.mount_id, &meta);
        }

        self.push_transfer(
            &norm,
            TransferDirection::Download,
            bytes.len() as u64,
            TransferStatus::Completed,
        );
        self.refresh_mount_stats(None);
        Ok(local)
    }

    pub fn touch_access(&self, rel: &str) {
        let norm = normalize_rel(rel);
        let now = now_unix_secs();
        if let Ok(mut meta) = self.cache_meta.write() {
            if let Some(rec) = meta.get_mut(&norm) {
                if now.saturating_sub(rec.last_accessed_secs) >= 60 {
                    rec.last_accessed_secs = now;
                    save_cache_meta(&self.mount_id, &meta);
                }
            }
        }
    }

    pub fn upload_local_file(&self, rel: &str) -> Result<(), String> {
        if self.read_only.load(Ordering::Relaxed) {
            self.push_transfer(
                rel,
                TransferDirection::Upload,
                0,
                TransferStatus::BlockedReadOnly,
            );
            return Err("Solo lectura".to_string());
        }
        let norm = normalize_rel(rel);
        let local = self.local_path(&norm);
        let bytes = fs::read(&local).map_err(|e| format!("read local: {e}"))?;
        let len = bytes.len() as u64;
        self.rt.block_on(self.upload_remote_bytes(&norm, bytes))?;

        let now_ms = now_unix_ms();
        if let Ok(mut t) = self.tree.write() {
            let name = norm.rsplit('/').next().unwrap_or(&norm).to_string();
            t.insert_node(RemoteNode {
                rel_path: norm.clone(),
                name,
                is_dir: false,
                size: len,
                mtime_ms: now_ms,
            });
        }
        if let Ok(mut meta) = self.cache_meta.write() {
            meta.insert(
                norm.clone(),
                CachedFileRecord {
                    remote_mtime_ms: now_ms,
                    size: len,
                    last_accessed_secs: now_unix_secs(),
                },
            );
            save_cache_meta(&self.mount_id, &meta);
        }
        self.push_transfer(&norm, TransferDirection::Upload, len, TransferStatus::Completed);
        self.refresh_mount_stats(None);
        Ok(())
    }

    pub fn delete_remote_and_local(&self, rel: &str) -> Result<(), String> {
        if self.read_only.load(Ordering::Relaxed) {
            self.push_transfer(
                rel,
                TransferDirection::DeleteRemote,
                0,
                TransferStatus::BlockedReadOnly,
            );
            return Err("Solo lectura".to_string());
        }
        let norm = normalize_rel(rel);
        self.rt.block_on(self.delete_remote_http(&norm))?;
        let local = self.local_path(&norm);
        if local.is_dir() {
            let _ = fs::remove_dir_all(&local);
        } else if local.exists() {
            let _ = fs::remove_file(&local);
        }
        if let Ok(mut t) = self.tree.write() {
            t.remove_node(&norm);
        }
        if let Ok(mut meta) = self.cache_meta.write() {
            meta.remove(&norm);
            save_cache_meta(&self.mount_id, &meta);
        }
        self.push_transfer(
            &norm,
            TransferDirection::DeleteRemote,
            0,
            TransferStatus::Completed,
        );
        self.refresh_mount_stats(None);
        Ok(())
    }

    pub fn mkdir_remote(&self, rel: &str) -> Result<(), String> {
        if self.read_only.load(Ordering::Relaxed) {
            return Err("Solo lectura".to_string());
        }
        let norm = normalize_rel(rel);
        if norm.is_empty() {
            return Err("Ruta inválida".to_string());
        }
        self.rt.block_on(self.mkdir_remote_http(&norm))?;
        Ok(())
    }

    pub fn rename_remote_and_local(&self, old_rel: &str, new_rel: &str) -> Result<(), String> {
        if self.read_only.load(Ordering::Relaxed) {
            return Err("Solo lectura".to_string());
        }
        let old_norm = normalize_rel(old_rel);
        let new_norm = normalize_rel(new_rel);
        if old_norm.is_empty() || new_norm.is_empty() {
            return Err("Ruta inválida".to_string());
        }

        // 1) Renombrado atómico en el emisor (funciona para archivos sin hidratar y carpetas)
        match self.rt.block_on(self.rename_remote_http(&old_norm, &new_norm)) {
            Ok(()) => {
                // Mover copia local en caché si existe
                let old_local = self.local_path(&old_norm);
                let new_local = self.local_path(&new_norm);
                if old_local.exists() {
                    if let Some(p) = new_local.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    let _ = fs::rename(&old_local, &new_local);
                }

                // Migrar metadatos de caché (archivo o subárbol)
                let old_prefix = format!("{old_norm}/");
                if let Ok(mut meta) = self.cache_meta.write() {
                    let keys: Vec<String> = meta
                        .keys()
                        .filter(|k| *k == &old_norm || k.starts_with(&old_prefix))
                        .cloned()
                        .collect();
                    let mut changed = false;
                    for k in keys {
                        if let Some(rec) = meta.remove(&k) {
                            let next_k = if k == old_norm {
                                new_norm.clone()
                            } else {
                                format!("{new_norm}/{}", &k[old_prefix.len()..])
                            };
                            meta.insert(next_k, rec);
                            changed = true;
                        }
                    }
                    if changed {
                        save_cache_meta(&self.mount_id, &meta);
                    }
                }

                // Migrar rutas fijadas en offline
                let mut pinned_changed = false;
                if let Ok(mut pinned) = self.pinned.write() {
                    let matches: Vec<String> = pinned
                        .iter()
                        .filter(|k| *k == &old_norm || k.starts_with(&old_prefix))
                        .cloned()
                        .collect();
                    for k in matches {
                        pinned.remove(&k);
                        let next_k = if k == old_norm {
                            new_norm.clone()
                        } else {
                            format!("{new_norm}/{}", &k[old_prefix.len()..])
                        };
                        pinned.insert(next_k);
                        pinned_changed = true;
                    }
                }
                if pinned_changed {
                    self.sync_pinned_to_registry();
                }

                // Migrar árbol virtual en memoria
                if let Ok(mut tree) = self.tree.write() {
                    let keys: Vec<String> = tree
                        .nodes
                        .keys()
                        .filter(|k| *k == &old_norm || k.starts_with(&old_prefix))
                        .cloned()
                        .collect();
                    let mut moved = Vec::new();
                    for k in keys {
                        if let Some(mut node) = tree.nodes.remove(&k) {
                            tree.lower_index.remove(&k.to_lowercase());
                            let next_k = if k == old_norm {
                                new_norm.clone()
                            } else {
                                format!("{new_norm}/{}", &k[old_prefix.len()..])
                            };
                            node.name = next_k.rsplit('/').next().unwrap_or(&next_k).to_string();
                            node.rel_path = next_k.clone();
                            moved.push((next_k, node));
                        }
                    }
                    for (k, node) in moved {
                        tree.lower_index.insert(k.to_lowercase(), k.clone());
                        tree.nodes.insert(k, node);
                    }
                    tree.rebuild_children();
                }

                self.refresh_mount_stats(None);
                Ok(())
            }
            Err(err) if err == "HTTP 404" => {
                // Respaldo seguro para emisores antiguos sin /_sync/rename (solo archivos)
                let is_dir = self
                    .tree
                    .read()
                    .ok()
                    .and_then(|t| t.resolve(&old_norm).map(|n| n.is_dir))
                    .unwrap_or(false);
                if is_dir {
                    return Err("El emisor no soporta renombrar carpetas.".to_string());
                }
                let old_local = self.ensure_hydrated(&old_norm)?;
                let new_local = self.local_path(&new_norm);
                if let Some(p) = new_local.parent() {
                    let _ = fs::create_dir_all(p);
                }
                fs::rename(&old_local, &new_local).map_err(|e| format!("rename local: {e}"))?;
                if let Err(e) = self.upload_local_file(&new_norm) {
                    // Revertir localmente si falla la subida para no perder datos
                    let _ = fs::rename(&new_local, &old_local);
                    return Err(e);
                }
                let _ = self.delete_remote_and_local(&old_norm);
                Ok(())
            }
            Err(err) => Err(err),
        }
    }

    /// Pin a file or folder as "Mantener en offline" and return files to hydrate.
    pub fn pin_path(&self, rel: &str) -> Vec<String> {
        let norm = normalize_rel(rel);
        if norm.is_empty() {
            return Vec::new();
        }
        if let Ok(mut p) = self.pinned.write() {
            p.insert(norm.clone());
        }
        self.sync_pinned_to_registry();

        // Collect all files matching this path or inside this folder
        let mut to_hydrate = Vec::new();
        if let Ok(t) = self.tree.read() {
            if let Some(node) = t.resolve(&norm) {
                let canon = node.rel_path.clone();
                if !node.is_dir {
                    to_hydrate.push(canon);
                } else {
                    let prefix = format!("{canon}/");
                    for (k, n) in &t.nodes {
                        if !n.is_dir && k.starts_with(&prefix) {
                            to_hydrate.push(k.clone());
                        }
                    }
                }
            }
        }
        to_hydrate
    }

    /// Unpin a file or folder and immediately free its local cached copy ("Liberar espacio").
    pub fn unpin_path(&self, rel: &str) -> usize {
        let norm = normalize_rel(rel);
        if norm.is_empty() {
            return 0;
        }
        let prefix = format!("{norm}/");
        if let Ok(mut p) = self.pinned.write() {
            p.retain(|x| x != &norm && !x.starts_with(&prefix));
        }
        self.sync_pinned_to_registry();

        let mut freed = 0usize;
        let local = self.local_path(&norm);
        if local.is_file() {
            if fs::remove_file(&local).is_ok() {
                freed += 1;
            }
        } else if local.is_dir() {
            freed += remove_all_files_in_dir(&local);
            let _ = remove_empty_dirs(&self.cache_dir);
        }

        if let Ok(mut meta) = self.cache_meta.write() {
            meta.retain(|k, _| k != &norm && !k.starts_with(&prefix));
            save_cache_meta(&self.mount_id, &meta);
        }
        self.refresh_mount_stats(None);
        freed
    }

    /// Evicts unpinned temporary cache files according to `max_mb` (0 = unlimited) and `ttl_hours` (0 = never expire).
    pub fn evict_temp_cache(&self, max_mb: u64, ttl_hours: u64) -> usize {
        if max_mb == 0 && ttl_hours == 0 {
            return 0;
        }
        let now = now_unix_secs();
        let ttl_secs = ttl_hours.saturating_mul(3600);
        let max_bytes = max_mb.saturating_mul(1024 * 1024);

        let disk_files = list_cached_files(&self.cache_dir);
        let mut unpinned: Vec<(String, PathBuf, u64, u64)> = Vec::new();
        let mut evicted = 0usize;

        let meta_snapshot = self
            .cache_meta
            .read()
            .map(|m| m.clone())
            .unwrap_or_default();

        for (rel, path, size, mtime_secs) in disk_files {
            if self.is_pinned(&rel) {
                continue;
            }
            let last_access = meta_snapshot
                .get(&rel)
                .map(|r| r.last_accessed_secs)
                .unwrap_or(mtime_secs);

            // 1) TTL eviction
            if ttl_secs > 0 && now.saturating_sub(last_access) >= ttl_secs {
                if fs::remove_file(&path).is_ok() {
                    evicted += 1;
                }
                continue;
            }
            unpinned.push((rel, path, size, last_access));
        }

        // 2) LRU size-cap eviction (only counts unpinned temporary cache)
        if max_bytes > 0 {
            let mut total_unpinned: u64 = unpinned.iter().map(|x| x.2).sum();
            if total_unpinned > max_bytes {
                // Oldest accessed first
                unpinned.sort_by_key(|x| x.3);
                for (_rel, path, size, _) in unpinned {
                    if total_unpinned <= max_bytes {
                        break;
                    }
                    if fs::remove_file(&path).is_ok() {
                        total_unpinned = total_unpinned.saturating_sub(size);
                        evicted += 1;
                    }
                }
            }
        }

        if evicted > 0 {
            let _ = remove_empty_dirs(&self.cache_dir);
            self.prune_cache_meta();
            self.refresh_mount_stats(None);
        }
        evicted
    }

    /// Immediately clears all unpinned temporary cache files.
    pub fn clear_temp_cache(&self) -> usize {
        let disk_files = list_cached_files(&self.cache_dir);
        let mut freed = 0usize;
        for (rel, path, _, _) in disk_files {
            if self.is_pinned(&rel) {
                continue;
            }
            if fs::remove_file(&path).is_ok() {
                freed += 1;
            }
        }
        if freed > 0 {
            let _ = remove_empty_dirs(&self.cache_dir);
            self.prune_cache_meta();
            self.refresh_mount_stats(None);
        }
        freed
    }

    fn prune_cache_meta(&self) {
        if let Ok(mut meta) = self.cache_meta.write() {
            meta.retain(|rel, _| self.local_path(rel).is_file());
            save_cache_meta(&self.mount_id, &meta);
        }
    }

    fn sync_pinned_to_registry(&self) {
        let list: Vec<String> = self
            .pinned
            .read()
            .map(|p| {
                let mut v: Vec<String> = p.iter().cloned().collect();
                v.sort();
                v
            })
            .unwrap_or_default();
        if let Ok(mut g) = self.mounts.write() {
            if let Some(m) = g.iter_mut().find(|x| x.id == self.mount_id) {
                m.pinned_paths = list;
            }
            save_sync_mounts(&g);
        }
    }

    pub fn refresh_mount_stats(&self, remote_count_override: Option<usize>) {
        let disk_files = list_cached_files(&self.cache_dir);
        let cached_count = disk_files.len();
        let cached_bytes: u64 = disk_files.iter().map(|x| x.2).sum();
        let remote_count = remote_count_override.unwrap_or_else(|| {
            self.tree
                .read()
                .map(|t| t.total_remote_files)
                .unwrap_or(0)
        });
        if let Ok(mut g) = self.mounts.write() {
            if let Some(m) = g.iter_mut().find(|x| x.id == self.mount_id) {
                m.file_count = cached_count;
                m.remote_file_count = remote_count;
                m.cache_bytes = cached_bytes;
            }
        }
    }

    fn push_transfer(
        &self,
        rel_path: &str,
        direction: TransferDirection,
        bytes: u64,
        status: TransferStatus,
    ) {
        if let Ok(mut g) = self.mounts.write() {
            if let Some(m) = g.iter_mut().find(|x| x.id == self.mount_id) {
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

    async fn download_remote_bytes(&self, rel: &str) -> Result<Vec<u8>, String> {
        let url = format!(
            "{}/_sync/file?path={}",
            self.base_url,
            urlencoding::encode(rel)
        );
        let resp = self
            .http
            .get(&url)
            .header("x-sync-token", &self.sync_token)
            .header("x-sync-password", &self.sync_password)
            .header("x-sync-client", &self.client_id)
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

    async fn upload_remote_bytes(&self, rel: &str, bytes: Vec<u8>) -> Result<(), String> {
        let url = format!(
            "{}/_sync/file?path={}",
            self.base_url,
            urlencoding::encode(rel)
        );
        let resp = self
            .http
            .put(&url)
            .header("x-sync-token", &self.sync_token)
            .header("x-sync-password", &self.sync_password)
            .header("x-sync-client", &self.client_id)
            .body(bytes)
            .send()
            .await
            .map_err(|e| format!("{e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status().as_u16()));
        }
        Ok(())
    }

    async fn delete_remote_http(&self, rel: &str) -> Result<(), String> {
        let url = format!(
            "{}/_sync/file?path={}",
            self.base_url,
            urlencoding::encode(rel)
        );
        let resp = self
            .http
            .delete(&url)
            .header("x-sync-token", &self.sync_token)
            .header("x-sync-password", &self.sync_password)
            .header("x-sync-client", &self.client_id)
            .send()
            .await
            .map_err(|e| format!("{e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status().as_u16()));
        }
        Ok(())
    }

    async fn mkdir_remote_http(&self, rel: &str) -> Result<(), String> {
        let url = format!(
            "{}/_sync/mkdir?path={}",
            self.base_url,
            urlencoding::encode(rel)
        );
        let resp = self
            .http
            .post(&url)
            .header("x-sync-token", &self.sync_token)
            .header("x-sync-password", &self.sync_password)
            .header("x-sync-client", &self.client_id)
            .send()
            .await
            .map_err(|e| format!("{e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status().as_u16()));
        }
        Ok(())
    }

    async fn rename_remote_http(&self, from: &str, to: &str) -> Result<(), String> {
        let url = format!(
            "{}/_sync/rename?from={}&to={}",
            self.base_url,
            urlencoding::encode(from),
            urlencoding::encode(to)
        );
        let resp = self
            .http
            .post(&url)
            .header("x-sync-token", &self.sync_token)
            .header("x-sync-password", &self.sync_password)
            .header("x-sync-client", &self.client_id)
            .send()
            .await
            .map_err(|e| format!("{e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status().as_u16()));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

pub fn normalize_rel(raw: &str) -> String {
    raw.replace('\\', "/")
        .trim_matches('/')
        .to_string()
}

fn parent_rel(rel: &str) -> &str {
    match rel.rfind('/') {
        Some(idx) => &rel[..idx],
        None => "",
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn cache_meta_path(mount_id: &str) -> PathBuf {
    AppConfig::sync_meta_dir().join(format!("{mount_id}.json"))
}

fn load_cache_meta(mount_id: &str) -> HashMap<String, CachedFileRecord> {
    let path = cache_meta_path(mount_id);
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_cache_meta(mount_id: &str, meta: &HashMap<String, CachedFileRecord>) {
    let dir = AppConfig::sync_meta_dir();
    let _ = fs::create_dir_all(&dir);
    let path = cache_meta_path(mount_id);
    if let Ok(raw) = serde_json::to_string(meta) {
        let _ = fs::write(path, raw);
    }
}

fn list_cached_files(cache_dir: &Path) -> Vec<(String, PathBuf, u64, u64)> {
    let mut out = Vec::new();
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf, u64, u64)>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for entry in rd.flatten() {
            let p = entry.path();
            let Ok(md) = entry.metadata() else { continue };
            if md.is_dir() {
                walk(root, &p, out);
            } else if md.is_file() {
                if let Ok(rel_p) = p.strip_prefix(root) {
                    let rel = normalize_rel(&rel_p.to_string_lossy());
                    if rel.ends_with(".sharedxai_part") {
                        continue;
                    }
                    let mtime_secs = md
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    out.push((rel, p, md.len(), mtime_secs));
                }
            }
        }
    }
    if cache_dir.exists() {
        walk(cache_dir, cache_dir, &mut out);
    }
    out
}

fn remove_all_files_in_dir(dir: &Path) -> usize {
    let mut count = 0;
    let Ok(rd) = fs::read_dir(dir) else { return 0 };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            count += remove_all_files_in_dir(&p);
            let _ = fs::remove_dir(&p);
        } else if fs::remove_file(&p).is_ok() {
            count += 1;
        }
    }
    count
}

fn remove_empty_dirs(root: &Path) -> std::io::Result<()> {
    fn walk(root: &Path, dir: &Path) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(root, &p);
                let is_empty = fs::read_dir(&p)
                    .map(|mut i| i.next().is_none())
                    .unwrap_or(false);
                if is_empty && p != root {
                    let _ = fs::remove_dir(&p);
                }
            }
        }
    }
    if root.exists() {
        walk(root, root);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Windows WinFsp Mount Implementation
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod win_mount {
    use super::*;
    use crate::core::sync::winfsp_ffi::*;
    use std::ffi::c_void;
    use std::fs::OpenOptions;
    use std::io::{Read, Seek, SeekFrom, Write};

    struct OpenHandle {
        rel_path: String,
        is_dir: bool,
        dirty: AtomicBool,
        delete_on_close: AtomicBool,
        local_file: Mutex<Option<fs::File>>,
    }

    pub struct VfsMount {
        api: &'static WinFspApi,
        fs_ptr: *mut FspFileSystem,
        state_ptr: *const VfsState,
    }

    unsafe impl Send for VfsMount {}
    unsafe impl Sync for VfsMount {}

    static VFS_INTERFACE: FspFileSystemInterface = FspFileSystemInterface {
        get_volume_info: Some(cb_get_volume_info),
        set_volume_label: None,
        get_security_by_name: Some(cb_get_security_by_name),
        create: Some(cb_create),
        open: Some(cb_open),
        overwrite: Some(cb_overwrite),
        cleanup: Some(cb_cleanup),
        close: Some(cb_close),
        read: Some(cb_read),
        write: Some(cb_write),
        flush: Some(cb_flush),
        get_file_info: Some(cb_get_file_info),
        set_basic_info: Some(cb_set_basic_info),
        set_file_size: Some(cb_set_file_size),
        can_delete: Some(cb_can_delete),
        rename: Some(cb_rename),
        get_security: Some(cb_get_security),
        set_security: None,
        read_directory: Some(cb_read_directory),
        resolve_reparse_points: std::ptr::null(),
        get_reparse_point: std::ptr::null(),
        set_reparse_point: std::ptr::null(),
        delete_reparse_point: std::ptr::null(),
        get_stream_info: std::ptr::null(),
        get_dir_info_by_name: std::ptr::null(),
        control: std::ptr::null(),
        set_delete: Some(cb_set_delete),
        create_ex: std::ptr::null(),
        overwrite_ex: std::ptr::null(),
        get_ea: std::ptr::null(),
        set_ea: std::ptr::null(),
        obsolete0: std::ptr::null(),
        dispatcher_stopped: None,
        reserved: [std::ptr::null(); 31],
    };

    impl VfsMount {
        pub fn mount(letter: char, state: Arc<VfsState>) -> Result<Self, String> {
            let api = WinFspApi::load()?;
            let mount_point = format!("{}:", letter.to_ascii_uppercase());
            let device_w = to_wide_null("WinFsp.Disk");
            let mount_w = to_wide_null(&mount_point);

            let pre = unsafe { (api.preflight)(device_w.as_ptr(), mount_w.as_ptr()) };
            if pre != STATUS_SUCCESS {
                return Err(format!(
                    "No se pudo preparar la unidad {mount_point} con WinFsp (NTSTATUS 0x{:08X}).",
                    pre as u32
                ));
            }

            let mut params = FspFsctlVolumeParams {
                version: std::mem::size_of::<FspFsctlVolumeParams>() as u16,
                sector_size: 4096,
                sectors_per_allocation_unit: 1,
                max_component_length: 255,
                volume_creation_time: unix_ms_to_filetime(now_unix_ms()),
                volume_serial_number: 0x5348_4149,
                file_info_timeout: 1000,
                flags0: VP_CASE_PRESERVED_NAMES
                    | VP_UNICODE_ON_DISK
                    | VP_POST_CLEANUP_WHEN_MODIFIED_ONLY
                    | VP_FLUSH_AND_PURGE_ON_CLEANUP
                    | VP_SUPPORTS_POSIX_UNLINK_RENAME,
                ..Default::default()
            };

            let fs_name: Vec<u16> = "SharedxAI".encode_utf16().collect();
            for (i, ch) in fs_name.iter().take(15).enumerate() {
                params.file_system_name[i] = *ch;
            }

            let mut fs_ptr: *mut FspFileSystem = std::ptr::null_mut();
            let rc = unsafe {
                (api.create)(device_w.as_ptr(), &params, &VFS_INTERFACE, &mut fs_ptr)
            };
            if rc != STATUS_SUCCESS || fs_ptr.is_null() {
                return Err(format!(
                    "Error creando sistema de archivos WinFsp (NTSTATUS 0x{:08X}).",
                    rc as u32
                ));
            }

            let state_ptr = Arc::into_raw(state);
            unsafe {
                (*fs_ptr).user_context = state_ptr as *mut c_void;
            }

            let mp_rc = unsafe { (api.set_mount_point)(fs_ptr, mount_w.as_ptr()) };
            if mp_rc != STATUS_SUCCESS {
                unsafe {
                    (api.delete)(fs_ptr);
                    drop(Arc::from_raw(state_ptr));
                }
                return Err(format!(
                    "No se pudo montar la letra {mount_point} (NTSTATUS 0x{:08X}).",
                    mp_rc as u32
                ));
            }

            let start_rc = unsafe { (api.start_dispatcher)(fs_ptr, 0) };
            if start_rc != STATUS_SUCCESS {
                unsafe {
                    (api.delete)(fs_ptr);
                    drop(Arc::from_raw(state_ptr));
                }
                return Err(format!(
                    "Error iniciando dispatcher WinFsp (NTSTATUS 0x{:08X}).",
                    start_rc as u32
                ));
            }

            Ok(Self {
                api,
                fs_ptr,
                state_ptr,
            })
        }
    }

    impl Drop for VfsMount {
        fn drop(&mut self) {
            unsafe {
                if !self.fs_ptr.is_null() {
                    (self.api.stop_dispatcher)(self.fs_ptr);
                    (self.api.delete)(self.fs_ptr);
                    self.fs_ptr = std::ptr::null_mut();
                }
                if !self.state_ptr.is_null() {
                    drop(Arc::from_raw(self.state_ptr));
                    self.state_ptr = std::ptr::null();
                }
            }
        }
    }

    unsafe fn state_from_fs<'a>(fs: *mut FspFileSystem) -> &'a VfsState {
        &*((*fs).user_context as *const VfsState)
    }

    fn fill_file_info(state: &VfsState, rel: &str, is_dir: bool, size: u64, mtime_ms: u64) -> FspFsctlFileInfo {
        let ro = state.read_only.load(Ordering::Relaxed);
        let mut attrs = if is_dir {
            FILE_ATTRIBUTE_DIRECTORY
        } else {
            let mut a = FILE_ATTRIBUTE_ARCHIVE;
            if !state.is_hydrated(rel) {
                a |= FILE_ATTRIBUTE_OFFLINE;
            }
            a
        };
        if ro && !is_dir {
            attrs |= FILE_ATTRIBUTE_READONLY;
        }
        let ft = unix_ms_to_filetime(mtime_ms);
        let alloc = if is_dir {
            0
        } else {
            (size + 4095) & !4095
        };
        FspFsctlFileInfo {
            file_attributes: attrs,
            reparse_tag: 0,
            allocation_size: alloc,
            file_size: if is_dir { 0 } else { size },
            creation_time: ft,
            last_access_time: ft,
            last_write_time: ft,
            change_time: ft,
            index_number: hash_path(rel),
            hard_links: 0,
            ea_size: 0,
        }
    }

    fn hash_path(s: &str) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in s.to_lowercase().as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }

    unsafe extern "system" fn cb_get_volume_info(
        fs: *mut FspFileSystem,
        vol: *mut FspFsctlVolumeInfo,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        let used = state
            .tree
            .read()
            .map(|t| t.total_remote_bytes)
            .unwrap_or(0);
        let total = used.saturating_add(64 * 1024 * 1024 * 1024);
        let free = total.saturating_sub(used);

        (*vol).total_size = total;
        (*vol).free_size = free;
        let label = state
            .display_name
            .read()
            .map(|s| s.clone())
            .unwrap_or_else(|_| "SharedxAI".to_string());
        let label_w: Vec<u16> = label.encode_utf16().take(32).collect();
        (*vol).volume_label_length = (label_w.len() * 2) as u16;
        for i in 0..32 {
            (*vol).volume_label[i] = *label_w.get(i).unwrap_or(&0);
        }
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_get_security_by_name(
        fs: *mut FspFileSystem,
        file_name: *mut u16,
        p_file_attributes: *mut u32,
        _security_descriptor: *mut c_void,
        p_security_descriptor_size: *mut usize,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        let raw = wide_ptr_to_string(file_name);
        let rel = normalize_rel(&raw);

        let attrs = if rel.is_empty() {
            FILE_ATTRIBUTE_DIRECTORY
        } else {
            let Ok(tree) = state.tree.read() else {
                return STATUS_IO_DEVICE_ERROR;
            };
            let Some(node) = tree.resolve(&rel) else {
                return STATUS_OBJECT_NAME_NOT_FOUND;
            };
            let info = fill_file_info(state, &node.rel_path, node.is_dir, node.size, node.mtime_ms);
            info.file_attributes
        };

        if !p_file_attributes.is_null() {
            *p_file_attributes = attrs;
        }
        if !p_security_descriptor_size.is_null() {
            *p_security_descriptor_size = 0;
        }
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_get_security(
        _fs: *mut FspFileSystem,
        _file_context: *mut c_void,
        _security_descriptor: *mut c_void,
        p_security_descriptor_size: *mut usize,
    ) -> NtStatus {
        if !p_security_descriptor_size.is_null() {
            *p_security_descriptor_size = 0;
        }
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_open(
        fs: *mut FspFileSystem,
        file_name: *mut u16,
        create_options: u32,
        _granted_access: u32,
        p_file_context: *mut *mut c_void,
        file_info: *mut FspFsctlFileInfo,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        let raw = wide_ptr_to_string(file_name);
        let rel = normalize_rel(&raw);

        if rel.is_empty() {
            if (create_options & FILE_NON_DIRECTORY_FILE) != 0 {
                return STATUS_FILE_IS_A_DIRECTORY;
            }
            let handle = Box::new(OpenHandle {
                rel_path: String::new(),
                is_dir: true,
                dirty: AtomicBool::new(false),
                delete_on_close: AtomicBool::new(false),
                local_file: Mutex::new(None),
            });
            *p_file_context = Box::into_raw(handle) as *mut c_void;
            *file_info = fill_file_info(state, "", true, 0, now_unix_ms());
            return STATUS_SUCCESS;
        }

        let node = {
            let Ok(tree) = state.tree.read() else {
                return STATUS_IO_DEVICE_ERROR;
            };
            tree.resolve(&rel).cloned()
        };

        let Some(node) = node else {
            return STATUS_OBJECT_NAME_NOT_FOUND;
        };

        if node.is_dir && (create_options & FILE_NON_DIRECTORY_FILE) != 0 {
            return STATUS_FILE_IS_A_DIRECTORY;
        }
        if !node.is_dir && (create_options & FILE_DIRECTORY_FILE) != 0 {
            return STATUS_NOT_A_DIRECTORY;
        }

        let handle = Box::new(OpenHandle {
            rel_path: node.rel_path.clone(),
            is_dir: node.is_dir,
            dirty: AtomicBool::new(false),
            delete_on_close: AtomicBool::new(false),
            local_file: Mutex::new(None),
        });
        *p_file_context = Box::into_raw(handle) as *mut c_void;
        *file_info = fill_file_info(state, &node.rel_path, node.is_dir, node.size, node.mtime_ms);
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_close(_fs: *mut FspFileSystem, file_context: *mut c_void) {
        if !file_context.is_null() {
            drop(Box::from_raw(file_context as *mut OpenHandle));
        }
    }

    unsafe extern "system" fn cb_read(
        fs: *mut FspFileSystem,
        file_context: *mut c_void,
        buffer: *mut c_void,
        offset: u64,
        length: u32,
        p_bytes_transferred: *mut u32,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        let handle = &*(file_context as *const OpenHandle);
        if handle.is_dir {
            return STATUS_FILE_IS_A_DIRECTORY;
        }
        if length == 0 {
            *p_bytes_transferred = 0;
            return STATUS_SUCCESS;
        }

        let local_path = match state.ensure_hydrated(&handle.rel_path) {
            Ok(p) => p,
            Err(_) => return STATUS_IO_DEVICE_ERROR,
        };

        let mut file_guard = handle.local_file.lock().unwrap_or_else(|e| e.into_inner());
        if file_guard.is_none() {
            match OpenOptions::new().read(true).open(&local_path) {
                Ok(f) => *file_guard = Some(f),
                Err(_) => return STATUS_IO_DEVICE_ERROR,
            }
        }
        let Some(ref mut f) = *file_guard else {
            return STATUS_IO_DEVICE_ERROR;
        };

        let file_len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if offset >= file_len {
            *p_bytes_transferred = 0;
            return STATUS_END_OF_FILE;
        }

        if f.seek(SeekFrom::Start(offset)).is_err() {
            return STATUS_IO_DEVICE_ERROR;
        }

        let dst = std::slice::from_raw_parts_mut(buffer as *mut u8, length as usize);
        match f.read(dst) {
            Ok(0) => {
                *p_bytes_transferred = 0;
                STATUS_END_OF_FILE
            }
            Ok(n) => {
                *p_bytes_transferred = n as u32;
                STATUS_SUCCESS
            }
            Err(_) => STATUS_IO_DEVICE_ERROR,
        }
    }

    unsafe extern "system" fn cb_get_file_info(
        fs: *mut FspFileSystem,
        file_context: *mut c_void,
        file_info: *mut FspFsctlFileInfo,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        let handle = &*(file_context as *const OpenHandle);
        if handle.rel_path.is_empty() {
            *file_info = fill_file_info(state, "", true, 0, now_unix_ms());
            return STATUS_SUCCESS;
        }
        let local = state.local_path(&handle.rel_path);
        if !handle.is_dir && handle.dirty.load(Ordering::Relaxed) && local.is_file() {
            let sz = fs::metadata(&local).map(|m| m.len()).unwrap_or(0);
            *file_info = fill_file_info(state, &handle.rel_path, false, sz, now_unix_ms());
            return STATUS_SUCCESS;
        }
        if let Ok(tree) = state.tree.read() {
            if let Some(node) = tree.resolve(&handle.rel_path) {
                *file_info = fill_file_info(
                    state,
                    &node.rel_path,
                    node.is_dir,
                    node.size,
                    node.mtime_ms,
                );
                return STATUS_SUCCESS;
            }
        }
        *file_info = fill_file_info(state, &handle.rel_path, handle.is_dir, 0, now_unix_ms());
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_read_directory(
        fs: *mut FspFileSystem,
        file_context: *mut c_void,
        _pattern: *mut u16,
        marker: *mut u16,
        buffer: *mut c_void,
        length: u32,
        p_bytes_transferred: *mut u32,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        let handle = &*(file_context as *const OpenHandle);
        if !handle.is_dir {
            return STATUS_NOT_A_DIRECTORY;
        }
        let Ok(api) = WinFspApi::load() else {
            return STATUS_IO_DEVICE_ERROR;
        };

        let marker_str = if marker.is_null() {
            None
        } else {
            Some(wide_ptr_to_string(marker))
        };

        let mut entries: Vec<(String, FspFsctlFileInfo)> = Vec::new();
        // Add "." and ".." for non-root directories
        if !handle.rel_path.is_empty() {
            let dir_info = fill_file_info(state, &handle.rel_path, true, 0, now_unix_ms());
            entries.push((".".to_string(), dir_info));
            entries.push(("..".to_string(), dir_info));
        }

        if let Ok(tree) = state.tree.read() {
            if let Some(child_keys) = tree.children.get(&handle.rel_path) {
                for key in child_keys {
                    if let Some(node) = tree.nodes.get(key) {
                        let fi = fill_file_info(
                            state,
                            &node.rel_path,
                            node.is_dir,
                            node.size,
                            node.mtime_ms,
                        );
                        entries.push((node.name.clone(), fi));
                    }
                }
            }
        }

        let start_idx = if let Some(ref m) = marker_str {
            match entries.iter().position(|(name, _)| name.eq_ignore_ascii_case(m)) {
                Some(idx) => idx + 1,
                None => entries.len(),
            }
        } else {
            0
        };

        *p_bytes_transferred = 0;
        let header_size = std::mem::size_of::<FspFsctlDirInfoHeader>();

        let mut completed = true;
        for (name, fi) in entries.into_iter().skip(start_idx) {
            let name_w: Vec<u16> = name.encode_utf16().collect();
            let total_size = header_size + name_w.len() * 2;
            let mut buf = vec![0u8; total_size];
            let hdr = FspFsctlDirInfoHeader {
                size: total_size as u16,
                file_info: fi,
                padding: [0u8; 24],
            };
            std::ptr::copy_nonoverlapping(
                (&hdr as *const FspFsctlDirInfoHeader) as *const u8,
                buf.as_mut_ptr(),
                header_size,
            );
            std::ptr::copy_nonoverlapping(
                name_w.as_ptr() as *const u8,
                buf.as_mut_ptr().add(header_size),
                name_w.len() * 2,
            );

            let added = (api.add_dir_info)(
                buf.as_ptr() as *const FspFsctlDirInfoHeader,
                buffer,
                length,
                p_bytes_transferred,
            );
            if added == 0 {
                completed = false;
                break;
            }
        }

        // Signal end of directory only if we finished all items (otherwise WinFsp must paginate)
        if completed {
            let _ = (api.add_dir_info)(std::ptr::null(), buffer, length, p_bytes_transferred);
        }
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_create(
        fs: *mut FspFileSystem,
        file_name: *mut u16,
        create_options: u32,
        _granted_access: u32,
        _file_attributes: u32,
        _security_descriptor: *mut c_void,
        _allocation_size: u64,
        p_file_context: *mut *mut c_void,
        file_info: *mut FspFsctlFileInfo,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        if state.read_only.load(Ordering::Relaxed) {
            return STATUS_MEDIA_WRITE_PROTECTED;
        }
        let raw = wide_ptr_to_string(file_name);
        let rel = normalize_rel(&raw);
        if rel.is_empty() {
            return STATUS_OBJECT_NAME_COLLISION;
        }
        let is_dir = (create_options & FILE_DIRECTORY_FILE) != 0;
        let local = state.local_path(&rel);
        if is_dir {
            if state.mkdir_remote(&rel).is_err() {
                return STATUS_IO_DEVICE_ERROR;
            }
            let _ = fs::create_dir_all(&local);
        } else {
            if let Some(p) = local.parent() {
                let _ = fs::create_dir_all(p);
            }
            if fs::write(&local, []).is_err() {
                return STATUS_IO_DEVICE_ERROR;
            }
        }
        let now_ms = now_unix_ms();
        let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
        if let Ok(mut tree) = state.tree.write() {
            tree.insert_node(RemoteNode {
                rel_path: rel.clone(),
                name,
                is_dir,
                size: 0,
                mtime_ms: now_ms,
            });
        }

        let handle = Box::new(OpenHandle {
            rel_path: rel.clone(),
            is_dir,
            dirty: AtomicBool::new(!is_dir),
            delete_on_close: AtomicBool::new(false),
            local_file: Mutex::new(None),
        });
        *p_file_context = Box::into_raw(handle) as *mut c_void;
        *file_info = fill_file_info(state, &rel, is_dir, 0, now_ms);
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_overwrite(
        fs: *mut FspFileSystem,
        file_context: *mut c_void,
        _file_attributes: u32,
        _replace_file_attributes: u8,
        _allocation_size: u64,
        file_info: *mut FspFsctlFileInfo,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        if state.read_only.load(Ordering::Relaxed) {
            return STATUS_MEDIA_WRITE_PROTECTED;
        }
        let handle = &*(file_context as *const OpenHandle);
        let local = state.local_path(&handle.rel_path);
        if let Some(p) = local.parent() {
            let _ = fs::create_dir_all(p);
        }
        if fs::write(&local, []).is_err() {
            return STATUS_IO_DEVICE_ERROR;
        }
        *handle.local_file.lock().unwrap_or_else(|e| e.into_inner()) = None;
        handle.dirty.store(true, Ordering::Relaxed);
        *file_info = fill_file_info(state, &handle.rel_path, false, 0, now_unix_ms());
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_write(
        fs: *mut FspFileSystem,
        file_context: *mut c_void,
        buffer: *mut c_void,
        offset: u64,
        length: u32,
        write_to_eof: u8,
        _constrained_io: u8,
        p_bytes_transferred: *mut u32,
        file_info: *mut FspFsctlFileInfo,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        if state.read_only.load(Ordering::Relaxed) {
            return STATUS_MEDIA_WRITE_PROTECTED;
        }
        let handle = &*(file_context as *const OpenHandle);
        if handle.is_dir {
            return STATUS_FILE_IS_A_DIRECTORY;
        }
        let local = match state.ensure_hydrated(&handle.rel_path) {
            Ok(p) => p,
            Err(_) => {
                let p = state.local_path(&handle.rel_path);
                if let Some(par) = p.parent() {
                    let _ = fs::create_dir_all(par);
                }
                p
            }
        };

        let mut f = match OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&local) {
            Ok(f) => f,
            Err(_) => return STATUS_IO_DEVICE_ERROR,
        };
        let seek_pos = if write_to_eof != 0 {
            SeekFrom::End(0)
        } else {
            SeekFrom::Start(offset)
        };
        if f.seek(seek_pos).is_err() {
            return STATUS_IO_DEVICE_ERROR;
        }
        let src = std::slice::from_raw_parts(buffer as *const u8, length as usize);
        match f.write_all(src) {
            Ok(()) => {
                handle.dirty.store(true, Ordering::Relaxed);
                *p_bytes_transferred = length;
                let sz = f.metadata().map(|m| m.len()).unwrap_or(0);
                *file_info = fill_file_info(state, &handle.rel_path, false, sz, now_unix_ms());
                STATUS_SUCCESS
            }
            Err(_) => STATUS_IO_DEVICE_ERROR,
        }
    }

    unsafe extern "system" fn cb_set_file_size(
        fs: *mut FspFileSystem,
        file_context: *mut c_void,
        new_size: u64,
        set_allocation_size: u8,
        file_info: *mut FspFsctlFileInfo,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        if state.read_only.load(Ordering::Relaxed) {
            return STATUS_MEDIA_WRITE_PROTECTED;
        }
        let handle = &*(file_context as *const OpenHandle);
        if set_allocation_size == 0 && !handle.is_dir {
            let local = state.local_path(&handle.rel_path);
            if let Ok(f) = OpenOptions::new().write(true).create(true).truncate(false).open(&local) {
                let _ = f.set_len(new_size);
                handle.dirty.store(true, Ordering::Relaxed);
            }
        }
        *file_info = fill_file_info(state, &handle.rel_path, handle.is_dir, new_size, now_unix_ms());
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_set_basic_info(
        fs: *mut FspFileSystem,
        file_context: *mut c_void,
        _file_attributes: u32,
        _creation_time: u64,
        _last_access_time: u64,
        _last_write_time: u64,
        _change_time: u64,
        file_info: *mut FspFsctlFileInfo,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        if state.read_only.load(Ordering::Relaxed) {
            return STATUS_MEDIA_WRITE_PROTECTED;
        }
        cb_get_file_info(fs, file_context, file_info)
    }

    unsafe extern "system" fn cb_flush(
        fs: *mut FspFileSystem,
        file_context: *mut c_void,
        file_info: *mut FspFsctlFileInfo,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        if !file_context.is_null() {
            let handle = &*(file_context as *const OpenHandle);
            if handle.dirty.swap(false, Ordering::Relaxed) && !handle.is_dir {
                *handle.local_file.lock().unwrap_or_else(|e| e.into_inner()) = None;
                let _ = state.upload_local_file(&handle.rel_path);
            }
            if !file_info.is_null() {
                let _ = cb_get_file_info(fs, file_context, file_info);
            }
        }
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_cleanup(
        fs: *mut FspFileSystem,
        file_context: *mut c_void,
        _file_name: *mut u16,
        flags: u32,
    ) {
        if file_context.is_null() {
            return;
        }
        let state = state_from_fs(fs);
        let handle = &*(file_context as *const OpenHandle);
        *handle.local_file.lock().unwrap_or_else(|e| e.into_inner()) = None;

        if (flags & FSP_CLEANUP_DELETE) != 0 || handle.delete_on_close.load(Ordering::Relaxed) {
            let _ = state.delete_remote_and_local(&handle.rel_path);
        } else if handle.dirty.swap(false, Ordering::Relaxed) && !handle.is_dir {
            let _ = state.upload_local_file(&handle.rel_path);
        }
    }

    unsafe extern "system" fn cb_can_delete(
        fs: *mut FspFileSystem,
        _file_context: *mut c_void,
        _file_name: *mut u16,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        if state.read_only.load(Ordering::Relaxed) {
            return STATUS_MEDIA_WRITE_PROTECTED;
        }
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_set_delete(
        fs: *mut FspFileSystem,
        file_context: *mut c_void,
        _file_name: *mut u16,
        delete_file: u8,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        if state.read_only.load(Ordering::Relaxed) {
            return STATUS_MEDIA_WRITE_PROTECTED;
        }
        if !file_context.is_null() {
            let handle = &*(file_context as *const OpenHandle);
            handle
                .delete_on_close
                .store(delete_file != 0, Ordering::Relaxed);
        }
        STATUS_SUCCESS
    }

    unsafe extern "system" fn cb_rename(
        fs: *mut FspFileSystem,
        _file_context: *mut c_void,
        file_name: *mut u16,
        new_file_name: *mut u16,
        _replace_if_exists: u8,
    ) -> NtStatus {
        let state = state_from_fs(fs);
        if state.read_only.load(Ordering::Relaxed) {
            return STATUS_MEDIA_WRITE_PROTECTED;
        }
        let old_rel = normalize_rel(&wide_ptr_to_string(file_name));
        let new_rel = normalize_rel(&wide_ptr_to_string(new_file_name));
        if old_rel.is_empty() || new_rel.is_empty() {
            return STATUS_INVALID_PARAMETER;
        }
        match state.rename_remote_and_local(&old_rel, &new_rel) {
            Ok(()) => STATUS_SUCCESS,
            Err(_) => STATUS_IO_DEVICE_ERROR,
        }
    }
}

#[cfg(windows)]
pub use win_mount::VfsMount;

#[cfg(not(windows))]
pub struct VfsMount;

#[cfg(not(windows))]
impl VfsMount {
    pub fn mount(_letter: char, _state: Arc<VfsState>) -> Result<Self, String> {
        Err("El disco virtual WinFsp solo está disponible en Windows.".to_string())
    }
}
