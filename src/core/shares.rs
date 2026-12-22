use crate::config::AppConfig;
use crate::core::scanner::{to_posix_rel, ScanRules};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

fn default_true() -> bool {
    true
}

fn default_user_icon() -> String {
    "user".to_string()
}

pub const USER_ICON_OPTIONS: &[(&str, &str)] = &[
    ("user", "Usuario"),
    ("shield", "Escudo"),
    ("code", "Código"),
    ("terminal", "Terminal"),
    ("briefcase", "Trabajo"),
    ("crown", "Admin"),
    ("star", "Destacado"),
    ("bot", "Bot / IA"),
    ("laptop", "Equipo"),
    ("key", "Llave"),
    ("wrench", "Soporte"),
    ("heart", "Favorito"),
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AccessProfile {
    pub id: String,
    /// Nombre visible ("Usuario") — puede mostrarse en la lista de acceso web.
    pub label: String,
    /// Identificador de acceso ("Username") — nunca se muestra en la lista web.
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default = "default_user_icon")]
    pub icon: String,
    #[serde(default)]
    pub require_username: bool,
    #[serde(default = "default_true")]
    pub require_password: bool,
    #[serde(default = "default_true")]
    pub allow_downloads: bool,
    #[serde(default)]
    pub hidden_paths: HashSet<String>,
    #[serde(default)]
    pub unhidden_paths: HashSet<String>,
    #[serde(default)]
    pub no_download_paths: HashSet<String>,
    #[serde(default)]
    pub allow_download_paths: HashSet<String>,
}

impl AccessProfile {
    pub fn effective_username(&self) -> &str {
        let u = self.username.trim();
        if u.is_empty() {
            self.label.trim()
        } else {
            u
        }
    }

    pub fn matches_credentials(&self, username: Option<&str>, password: Option<&str>) -> bool {
        if self.require_username {
            let expected = self.effective_username();
            let Some(u) = username.map(str::trim).filter(|s| !s.is_empty()) else {
                return false;
            };
            if expected.is_empty() || !u.eq_ignore_ascii_case(expected) {
                return false;
            }
        }
        if self.require_password {
            let Some(p) = password.filter(|s| !s.is_empty()) else {
                return false;
            };
            if self.password != p {
                return false;
            }
        }
        true
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SharedFolder {
    pub id: String,
    pub root_dir: PathBuf,
    pub session_name: String,
    pub secret_token: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub auto_start: bool,
    #[serde(default)]
    pub allow_downloads: bool,
    #[serde(default)]
    pub multi_user: bool,
    #[serde(default = "default_true")]
    pub show_user_list: bool,
    #[serde(default = "default_true")]
    pub global_access_enabled: bool,
    #[serde(default)]
    pub global_require_password: bool,
    #[serde(default)]
    pub global_password: String,
    #[serde(default)]
    pub hidden_paths: HashSet<String>,
    #[serde(default)]
    pub unhidden_paths: HashSet<String>,
    #[serde(default)]
    pub no_download_paths: HashSet<String>,
    #[serde(default)]
    pub passwords: Vec<AccessProfile>,
    #[serde(default)]
    pub sync_enabled: bool,
    #[serde(default)]
    pub sync_token: String,
    #[serde(default = "default_true")]
    pub sync_read_only: bool,
    #[serde(default)]
    pub sync_require_password: bool,
    #[serde(default)]
    pub sync_password: String,
    #[serde(default)]
    pub sync_hidden_paths: HashSet<String>,
    #[serde(default)]
    pub sync_unhidden_paths: HashSet<String>,
    #[serde(skip)]
    pub req_count: u64,
}

impl SharedFolder {
    pub fn base_prefix(&self) -> String {
        format!("/{}/{}", self.session_name, self.secret_token)
    }

    pub fn global_has_password(&self) -> bool {
        self.global_require_password && !self.global_password.trim().is_empty()
    }

    /// Indica si entrar al enlace principal requiere mostrar la ventana de acceso.
    pub fn requires_password(&self) -> bool {
        !self.global_access_enabled
            || self.global_has_password()
            || (self.multi_user && !self.passwords.is_empty())
    }

    /// Autentica contra Global o contra un usuario (si `multi_user` está activo).
    /// Devuelve `Some(Some(profile))` si autenticó un usuario, `Some(None)` si autenticó Global,
    /// o `None` si falló.
    pub fn authenticate(
        &self,
        mode: &str,
        profile_id: Option<&str>,
        username: Option<&str>,
        password: Option<&str>,
    ) -> Option<Option<&AccessProfile>> {
        // 1) Acceso explícito como Global
        if mode == "global" {
            if !self.global_access_enabled {
                return None;
            }
            if !self.global_has_password() {
                return Some(None);
            }
            if password.is_some_and(|p| p == self.global_password.trim()) {
                return Some(None);
            }
            return None;
        }

        // 2) Acceso por perfil seleccionado de la lista (solo si multi_user está activo)
        if self.multi_user {
            if let Some(pid) = profile_id.map(str::trim).filter(|s| !s.is_empty()) {
                let prof = self.passwords.iter().find(|p| p.id == pid)?;
                if prof.matches_credentials(username, password) {
                    return Some(Some(prof));
                }
                return None;
            }

            // 3) Modo manual ("Otro usuario") o query ?user=...&key=...
            for p in &self.passwords {
                if !p.require_username && !p.require_password {
                    continue;
                }
                if p.matches_credentials(username, password) {
                    return Some(Some(p));
                }
            }
        }

        // 4) Fallback a Global por contraseña (ej. query ?key=<global_pass>)
        if self.global_access_enabled
            && self.global_has_password()
            && username.map(str::trim).unwrap_or("").is_empty()
            && password.is_some_and(|p| p == self.global_password.trim())
        {
            return Some(None);
        }

        None
    }

    pub fn is_hidden_effective(
        &self,
        rel_posix: &str,
        is_excluded_default: bool,
        profile: Option<&AccessProfile>,
    ) -> bool {
        if rel_posix.is_empty() {
            return false;
        }
        // Las reglas por usuario tienen prioridad sobre Global para poder sobrescribirlo.
        if let Some(p) = profile {
            if let Some(user_hidden) =
                eval_override_pair(&p.hidden_paths, &p.unhidden_paths, rel_posix)
            {
                return user_hidden;
            }
        }
        if let Some(global_hidden) =
            eval_override_pair(&self.hidden_paths, &self.unhidden_paths, rel_posix)
        {
            return global_hidden;
        }
        is_excluded_default
    }

    pub fn is_path_hidden(
        &self,
        root: &Path,
        path: &Path,
        rules: &ScanRules,
        profile: Option<&AccessProfile>,
    ) -> bool {
        let rel = to_posix_rel(root, path);
        if rel.is_empty() {
            return false;
        }
        let is_excl = rules.is_ignored_path(root, path);
        self.is_hidden_effective(&rel, is_excl, profile)
    }

    /// Evalúa solo las reglas por ruta de descarga (ignorando el permiso general de descargas).
    pub fn is_path_download_allowed(&self, rel_posix: &str, profile: Option<&AccessProfile>) -> bool {
        if let Some(p) = profile {
            if let Some(user_blocked) =
                eval_override_pair(&p.no_download_paths, &p.allow_download_paths, rel_posix)
            {
                return !user_blocked;
            }
        }
        !matches_path_or_ancestor(&self.no_download_paths, rel_posix)
    }

    pub fn is_download_allowed_for(&self, rel_posix: &str, profile: Option<&AccessProfile>) -> bool {
        let base_allowed = match profile {
            Some(p) => p.allow_downloads,
            None => self.allow_downloads,
        };
        if !base_allowed {
            return false;
        }
        self.is_path_download_allowed(rel_posix, profile)
    }

    pub fn sync_has_password(&self) -> bool {
        self.sync_require_password && !self.sync_password.trim().is_empty()
    }

    pub fn is_sync_hidden_effective(&self, rel_posix: &str, is_excluded_default: bool) -> bool {
        if rel_posix.is_empty() {
            return false;
        }
        if matches_path_or_ancestor(&self.sync_hidden_paths, rel_posix) {
            return true;
        }
        if is_excluded_default {
            return !matches_path_or_ancestor(&self.sync_unhidden_paths, rel_posix);
        }
        false
    }

    pub fn is_sync_path_hidden(&self, root: &Path, path: &Path, rules: &ScanRules) -> bool {
        let rel = to_posix_rel(root, path);
        if rel.is_empty() {
            return false;
        }
        let is_excl = rules.is_ignored_path(root, path);
        self.is_sync_hidden_effective(&rel, is_excl)
    }
}

pub fn load_shares_on_startup() -> Vec<SharedFolder> {
    let path = AppConfig::shares_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut list: Vec<SharedFolder> = serde_json::from_str(&raw).unwrap_or_default();
    // Al abrir la app: solo arrancan activos los que tienen auto_start = true;
    // el resto aparecen desactivados (inactivos) listos para volver a activar.
    for sh in &mut list {
        sh.active = sh.auto_start;
        sh.req_count = 0;
    }
    list
}

pub fn save_shares(shares: &[SharedFolder]) {
    let path = AppConfig::shares_path();
    if let Ok(raw) = serde_json::to_string_pretty(shares) {
        let _ = fs::write(path, raw);
    }
}

pub fn matches_path_or_ancestor(set: &HashSet<String>, rel_posix: &str) -> bool {
    longest_match_len(set, rel_posix).is_some()
}

fn longest_match_len(set: &HashSet<String>, rel_posix: &str) -> Option<usize> {
    if set.is_empty() || rel_posix.is_empty() {
        return None;
    }
    if set.contains(rel_posix) {
        return Some(rel_posix.len());
    }
    let mut current = rel_posix;
    while let Some(pos) = current.rfind('/') {
        current = &current[..pos];
        if set.contains(current) {
            return Some(current.len());
        }
    }
    None
}

/// Evalúa un par de conjuntos (`deny_set` vs `allow_set`) ganando la ruta más específica.
/// Devuelve `Some(true)` si gana `deny_set`, `Some(false)` si gana `allow_set`, o `None` si ninguno aplica.
fn eval_override_pair(
    deny_set: &HashSet<String>,
    allow_set: &HashSet<String>,
    rel_posix: &str,
) -> Option<bool> {
    match (
        longest_match_len(deny_set, rel_posix),
        longest_match_len(allow_set, rel_posix),
    ) {
        (Some(d), Some(a)) => Some(d > a),
        (Some(_), None) => Some(true),
        (None, Some(_)) => Some(false),
        (None, None) => None,
    }
}

pub type ShareRegistry = Arc<RwLock<Vec<SharedFolder>>>;

#[derive(Clone, Debug)]
pub struct TreeRow {
    pub rel_posix: String,
    pub name: String,
    pub is_dir: bool,
    pub depth: usize,
    pub ancestor_has_next: Vec<bool>,
    pub is_last: bool,
    pub has_children: bool,
    pub is_excluded_default: bool,
}

pub fn build_interactive_tree(
    root: &Path,
    rules: &ScanRules,
    expanded_dirs: &HashSet<String>,
) -> Vec<TreeRow> {
    let Ok(root_canon) = fs::canonicalize(root) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    let mut ancestors = Vec::new();
    walk_tree_rows(
        &root_canon,
        &root_canon,
        rules,
        expanded_dirs,
        0,
        &mut ancestors,
        &mut rows,
    );
    rows
}

fn walk_tree_rows(
    root: &Path,
    dir: &Path,
    rules: &ScanRules,
    expanded_dirs: &HashSet<String>,
    depth: usize,
    ancestors: &mut Vec<bool>,
    out: &mut Vec<TreeRow>,
) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|x| x.path())).collect();

    entries.sort_by(|a, b| {
        b.is_dir().cmp(&a.is_dir()).then_with(|| {
            a.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase()
                .cmp(
                    &b.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_ascii_lowercase(),
                )
        })
    });

    let total = entries.len();
    for (idx, entry) in entries.into_iter().enumerate() {
        let is_last = idx + 1 == total;
        let is_dir = entry.is_dir();
        let rel_posix = to_posix_rel(root, &entry);
        let name = entry
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let is_excluded_default = rules.is_ignored_path(root, &entry);

        let has_children = if is_dir {
            fs::read_dir(&entry)
                .ok()
                .map(|mut rd| rd.next().is_some())
                .unwrap_or(false)
        } else {
            false
        };

        out.push(TreeRow {
            rel_posix: rel_posix.clone(),
            name,
            is_dir,
            depth,
            ancestor_has_next: ancestors.clone(),
            is_last,
            has_children,
            is_excluded_default,
        });

        if is_dir && has_children && expanded_dirs.contains(&rel_posix) {
            ancestors.push(!is_last);
            walk_tree_rows(root, &entry, rules, expanded_dirs, depth + 1, ancestors, out);
            ancestors.pop();
        }
    }
}
