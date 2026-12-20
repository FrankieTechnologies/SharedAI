use crate::core::shares::{AccessProfile, SharedFolder};
use globset::{Glob, GlobSet, GlobSetBuilder};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "ico", "bmp", "svg"];
pub const VIDEO_EXTS: &[&str] = &["mp4", "webm", "mov", "m4v", "ogv"];
pub const AUDIO_EXTS: &[&str] = &["mp3", "wav", "ogg", "m4a", "flac"];
pub const PDF_EXTS: &[&str] = &["pdf"];
pub const DESIGN_EXTS: &[&str] = &["ai", "psd", "af", "afdesign", "afphoto", "afpub", "eps"];
pub const OTHER_BINARY_EXTS: &[&str] = &[
    "avi", "mkv", "zip", "rar", "7z", "tar", "gz", "exe", "dll", "so", "bin", "iso", "docx",
    "xlsx",
];

#[derive(Clone, Debug)]
pub struct ScanRules {
    pub ignored_dirs: HashSet<String>,
    pub ignored_files: HashSet<String>,
    pub max_file_bytes: u64,
}

impl ScanRules {
    pub fn from_lists(dirs: &[String], files: &[String], max_file_bytes: u64) -> Self {
        Self {
            ignored_dirs: dirs.iter().cloned().collect(),
            ignored_files: files.iter().cloned().collect(),
            max_file_bytes,
        }
    }

    pub fn is_ignored_path(&self, root: &Path, path: &Path) -> bool {
        let Ok(rel) = path.strip_prefix(root) else {
            return true;
        };
        for comp in rel.components() {
            if let Some(name) = comp.as_os_str().to_str() {
                if self.ignored_dirs.contains(name) || self.ignored_files.contains(name) {
                    return true;
                }
            }
        }
        if let Some(fname) = path.file_name().and_then(|n| n.to_str()) {
            if self.ignored_files.contains(fname)
                || self.ignored_dirs.contains(fname)
                || fname.starts_with(".env.")
            {
                return true;
            }
        }
        false
    }

    pub fn is_readable_text(&self, path: &Path) -> bool {
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            let lower = ext.to_ascii_lowercase();
            if is_binary_ext(&lower) {
                return false;
            }
        }
        let Ok(meta) = fs::metadata(path) else {
            return false;
        };
        if !meta.is_file() || meta.len() > self.max_file_bytes {
            return false;
        }
        let Ok(mut f) = File::open(path) else {
            return false;
        };
        let mut buf = [0u8; 1024];
        let Ok(n) = f.read(&mut buf) else {
            return false;
        };
        !buf[..n].contains(&0)
    }
}

pub fn is_binary_ext(ext_no_dot_lower: &str) -> bool {
    IMAGE_EXTS.contains(&ext_no_dot_lower)
        || VIDEO_EXTS.contains(&ext_no_dot_lower)
        || AUDIO_EXTS.contains(&ext_no_dot_lower)
        || PDF_EXTS.contains(&ext_no_dot_lower)
        || DESIGN_EXTS.contains(&ext_no_dot_lower)
        || OTHER_BINARY_EXTS.contains(&ext_no_dot_lower)
}

pub fn safe_resolve(root: &Path, rel_path: &str) -> Option<PathBuf> {
    let root_canon = fs::canonicalize(root).ok()?;
    let trimmed = rel_path.trim_start_matches(['/', '\\']);
    let candidate = if trimmed.is_empty() {
        root_canon.clone()
    } else {
        fs::canonicalize(root_canon.join(trimmed)).ok()?
    };
    if candidate.starts_with(&root_canon) {
        Some(candidate)
    } else {
        None
    }
}

pub fn to_posix_rel(root: &Path, path: &Path) -> String {
    let Ok(rel) = path.strip_prefix(root) else {
        return String::new();
    };
    rel.components()
        .filter_map(|c| c.as_os_str().to_str())
        .collect::<Vec<_>>()
        .join("/")
}

pub fn build_tree_lines_filtered(
    root: &Path,
    base_dir: &Path,
    rules: &ScanRules,
    share: &SharedFolder,
    profile: Option<&AccessProfile>,
    prefix: &str,
) -> Vec<String> {
    let mut lines = Vec::new();
    let Ok(rd) = fs::read_dir(base_dir) else {
        return lines;
    };
    let mut entries: Vec<PathBuf> = rd
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| !share.is_path_hidden(root, p, rules, profile))
        .collect();

    entries.sort_by(|a, b| {
        let a_dir = a.is_dir();
        let b_dir = b.is_dir();
        b_dir.cmp(&a_dir).then_with(|| {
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
        let connector = if is_last { "└── " } else { "├── " };
        let name = entry
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if entry.is_dir() {
            lines.push(format!("{prefix}{connector}{name}/"));
            let next_prefix = if is_last {
                format!("{prefix}    ")
            } else {
                format!("{prefix}│   ")
            };
            lines.extend(build_tree_lines_filtered(
                root,
                &entry,
                rules,
                share,
                profile,
                &next_prefix,
            ));
        } else {
            lines.push(format!("{prefix}{connector}{name}"));
        }
    }
    lines
}

pub fn collect_file_blocks(
    root: &Path,
    base_dir: &Path,
    rules: &ScanRules,
    include_patterns: Option<&[String]>,
) -> Vec<(String, String)> {
    let matcher = include_patterns.and_then(build_globset);
    let mut blocks = Vec::new();
    collect_recursive(root, base_dir, rules, None, None, matcher.as_ref(), &mut blocks);
    blocks
}

fn build_globset(patterns: &[String]) -> Option<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    let mut any = false;
    for pat in patterns {
        let p = pat.trim();
        if p.is_empty() {
            continue;
        }
        if let Ok(g) = Glob::new(p) {
            builder.add(g);
            any = true;
        }
    }
    if any {
        builder.build().ok()
    } else {
        None
    }
}

fn collect_recursive(
    root: &Path,
    dir: &Path,
    rules: &ScanRules,
    share: Option<&SharedFolder>,
    profile: Option<&AccessProfile>,
    matcher: Option<&GlobSet>,
    out: &mut Vec<(String, String)>,
) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for entry in rd.filter_map(|e| e.ok()) {
        let p = entry.path();
        if let Some(sh) = share {
            if sh.is_path_hidden(root, &p, rules, profile) {
                continue;
            }
        } else if rules.is_ignored_path(root, &p) {
            continue;
        }
        if p.is_dir() {
            dirs.push(p);
        } else if p.is_file() {
            files.push(p);
        }
    }
    dirs.sort();
    files.sort();

    for fpath in files {
        if !rules.is_readable_text(&fpath) {
            continue;
        }
        let rel = to_posix_rel(root, &fpath);
        let fname = fpath
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if let Some(m) = matcher {
            if !m.is_match(&rel) && !m.is_match(fname) {
                continue;
            }
        }
        let Ok(bytes) = fs::read(&fpath) else {
            continue;
        };
        let content = String::from_utf8_lossy(&bytes);
        let ext = fpath
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        let block = format!("### Archivo: `{rel}`\n```{ext}\n{content}\n```\n");
        out.push((rel, block));
    }

    for subdir in dirs {
        collect_recursive(root, &subdir, rules, share, profile, matcher, out);
    }
}

pub fn build_bundle_markdown_filtered(
    root: &Path,
    base_dir: &Path,
    rules: &ScanRules,
    share: &SharedFolder,
    profile: Option<&AccessProfile>,
) -> String {
    let root_name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "proyecto".to_string());
    let base_name = base_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| root_name.clone());
    let rel_label = if base_dir == root {
        "/".to_string()
    } else {
        format!("/{}", to_posix_rel(root, base_dir))
    };

    let tree = build_tree_lines_filtered(root, base_dir, rules, share, profile, "");
    let mut blocks = Vec::new();
    collect_recursive(root, base_dir, rules, Some(share), profile, None, &mut blocks);

    let mut out = String::with_capacity(4096);
    out.push_str(&format!("# Proyecto: {root_name}\n"));
    out.push_str(&format!("# Carpeta incluida: {rel_label}\n\n"));
    out.push_str("## Estructura de archivos\n```text\n");
    out.push_str(&format!("{base_name}/\n"));
    for line in tree {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("```\n\n## Contenido de los archivos\n\n");
    for (_, block) in blocks {
        out.push_str(&block);
        out.push('\n');
    }
    out
}

pub fn split_blocks_into_chunks(
    root_name: &str,
    blocks: &[(String, String)],
    max_bytes: usize,
) -> Vec<String> {
    if blocks.is_empty() {
        return Vec::new();
    }
    let header_reserve = 120usize;
    let mut chunks: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    let mut current_size = 0usize;

    for (_, block) in blocks {
        let b_size = block.len();
        if !current.is_empty() && (current_size + b_size + header_reserve > max_bytes) {
            chunks.push(current);
            current = vec![block.as_str()];
            current_size = b_size;
        } else {
            current.push(block.as_str());
            current_size += b_size;
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }

    let total = chunks.len();
    chunks
        .into_iter()
        .enumerate()
        .map(|(idx, ch)| {
            let title = if total > 1 {
                format!("# Proyecto: {root_name} (Parte {}/{total})", idx + 1)
            } else {
                format!("# Proyecto: {root_name}")
            };
            format!("{title}\n\n## Contenido de los archivos\n\n{}", ch.join("\n"))
        })
        .collect()
}
