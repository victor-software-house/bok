//! Finds enclosing Cargo workspaces and checks member paths.

#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::path::{Component, Path as FsPath, PathBuf};

use toml_edit::{Document, Item, Table};

use super::reader::{find_workspace_metadata_table, has_workspace_table};
use super::{StampList, file_stamp};

/// Caps how many manifests we read while tracing path deps.
const MAX_PATH_DEP_VISITS: usize = 256;

/// Enclosing workspace manifest for a crate.
pub(crate) struct WorkspaceScope {
    pub(crate) root_dir: PathBuf,
    pub(crate) raw_cargo: String,
    pub(crate) rel_prefix: Option<String>,
    pub(crate) has_bok_table: bool,
    pub(crate) same_manifest: bool,
}

/// Parsed `[workspace]` `members` and `exclude` lists.
pub(crate) struct WorkspaceMembership {
    members: Option<Vec<String>>,
    exclude: Vec<String>,
}

impl WorkspaceMembership {
    /// Reads `[workspace]` `members` and `exclude` arrays if present.
    pub(crate) fn from_manifest(root: &Table) -> Option<Self> {
        let ws = root.get("workspace").and_then(Item::as_table)?;
        let members = ws.get("members").and_then(Item::as_array).map(|arr| {
            arr.iter()
                .filter_map(|elem| elem.as_str().map(str::to_owned))
                .collect()
        });
        let exclude = ws
            .get("exclude")
            .and_then(Item::as_array)
            .map_or_default(|arr| {
                arr.iter()
                    .filter_map(|elem| elem.as_str().map(str::to_owned))
                    .collect()
            });
        Some(Self { members, exclude })
    }

    /// Returns `true` if `rel_path` matches a literal `members` entry.
    pub(crate) fn is_explicit_member(&self, rel_path: &str) -> bool {
        let norm = normalize_rel_path(rel_path);
        self.members.as_ref().is_some_and(|list| {
            list.iter()
                .any(|pat| !has_glob_meta(pat) && normalize_rel_path(pat) == norm)
        })
    }

    /// Returns `true` if `rel_path` matches `[workspace.exclude]`.
    pub(crate) fn is_excluded(&self, rel_path: &str) -> bool {
        let norm = normalize_rel_path(rel_path);
        self.exclude.iter().any(|pat| is_excluded_by(&norm, pat))
    }

    /// Returns `true` if `rel_path` is in `[workspace.members]`.
    ///
    /// Literal `members` entries beat `exclude`, like Cargo.
    /// Missing `members` matches no subpath here; path deps are checked later.
    pub(crate) fn contains(&self, rel_path: &str) -> bool {
        let norm = normalize_rel_path(rel_path);
        if self.is_explicit_member(&norm) {
            return true;
        }
        if self.is_excluded(&norm) {
            return false;
        }
        self.members
            .as_ref()
            .is_some_and(|list| list.iter().any(|pat| matches_glob(&norm, pat)))
    }
}

/// Finds the Cargo workspace for `manifest_dir`.
///
/// Checks in Cargo order:
/// 1. The crate's own `[workspace]` table.
/// 2. `[package] workspace = "<rel>"`.
/// 3. The closest parent `Cargo.toml` with `[workspace]`, checking `members`,
///    `exclude`, and local path deps.
pub(crate) fn discover_workspace(
    manifest_dir: &FsPath,
    raw_crate_cargo: &str,
    stamps: &mut StampList,
) -> Option<WorkspaceScope> {
    let norm_manifest = normalize_fs_path(manifest_dir);
    if let Ok(doc) = Document::parse(raw_crate_cargo.to_owned()) {
        if has_workspace_table(doc.as_table()) {
            let has_bok_table = find_workspace_metadata_table(doc.as_table()).is_some();
            return Some(WorkspaceScope {
                root_dir: norm_manifest,
                raw_cargo: raw_crate_cargo.to_owned(),
                rel_prefix: Some(String::new()),
                has_bok_table,
                same_manifest: true,
            });
        }
        if let Some(rel_ws) = package_workspace_path(doc.as_table()) {
            return load_explicit_workspace(&norm_manifest, rel_ws, stamps);
        }
    }

    discover_ancestor_workspace(&norm_manifest, stamps)
}

fn package_workspace_path(root: &Table) -> Option<&str> {
    root.get("package")
        .and_then(Item::as_table)
        .and_then(|pkg| pkg.get("workspace"))
        .and_then(Item::as_str)
}

fn load_explicit_workspace(
    norm_manifest: &FsPath,
    rel_ws: &str,
    stamps: &mut StampList,
) -> Option<WorkspaceScope> {
    let ws_root = normalize_fs_path(&norm_manifest.join(rel_ws));
    let ws_cargo = ws_root.join("Cargo.toml");
    let stamp = file_stamp(&ws_cargo);
    stamps.push((ws_cargo.clone(), stamp));
    let raw = fs::read_to_string(&ws_cargo).ok()?;
    let doc = Document::parse(raw.clone()).ok()?;
    if !has_workspace_table(doc.as_table()) {
        return None;
    }
    let has_bok_table = find_workspace_metadata_table(doc.as_table()).is_some();
    let rel_prefix = relative_prefix(norm_manifest, &ws_root);
    Some(WorkspaceScope {
        root_dir: ws_root,
        raw_cargo: raw,
        rel_prefix,
        has_bok_table,
        same_manifest: false,
    })
}

fn discover_ancestor_workspace(
    norm_manifest: &FsPath,
    stamps: &mut StampList,
) -> Option<WorkspaceScope> {
    let mut current = norm_manifest.parent();
    while let Some(ancestor) = current {
        let candidate = ancestor.join("Cargo.toml");
        let stamp = file_stamp(&candidate);
        stamps.push((candidate.clone(), stamp));
        if stamp.is_some()
            && let Ok(raw) = fs::read_to_string(&candidate)
            && let Ok(doc) = Document::parse(raw.clone())
            && let Some(membership) = WorkspaceMembership::from_manifest(doc.as_table())
        {
            let rel = norm_manifest
                .strip_prefix(ancestor)
                .ok()
                .and_then(|p| p.to_str())
                .unwrap_or("");
            let is_member = membership.contains(rel)
                || is_path_dep_member(ancestor, &doc, &membership, norm_manifest, stamps);
            if is_member {
                let has_bok_table = find_workspace_metadata_table(doc.as_table()).is_some();
                return Some(WorkspaceScope {
                    root_dir: ancestor.to_path_buf(),
                    raw_cargo: raw,
                    rel_prefix: relative_prefix(norm_manifest, ancestor),
                    has_bok_table,
                    same_manifest: false,
                });
            }
            return None;
        }
        current = ancestor.parent();
    }
    None
}

fn is_path_dep_member(
    ws_root: &FsPath,
    ws_doc: &Document<String>,
    membership: &WorkspaceMembership,
    target_manifest: &FsPath,
    stamps: &mut StampList,
) -> bool {
    if let Ok(rel) = target_manifest.strip_prefix(ws_root)
        && let Some(rel_str) = rel.to_str()
        && membership.is_excluded(rel_str)
    {
        return false;
    }

    let mut visited = BTreeSet::from([ws_root.to_path_buf()]);
    let mut queue = VecDeque::new();
    for dep_dir in resolve_dep_dirs(ws_root, ws_doc.as_table(), ws_root, membership) {
        if dep_dir == target_manifest {
            return true;
        }
        if visited.insert(dep_dir.clone()) {
            queue.push_back(dep_dir);
        }
    }
    for member_dir in expand_member_dirs(ws_root, membership) {
        if visited.insert(member_dir.clone()) {
            queue.push_back(member_dir);
        }
    }

    while let Some(dir) = queue.pop_front() {
        if visited.len() > MAX_PATH_DEP_VISITS {
            break;
        }
        let manifest = dir.join("Cargo.toml");
        let stamp = file_stamp(&manifest);
        stamps.push((manifest.clone(), stamp));
        let Ok(raw) = fs::read_to_string(&manifest) else {
            continue;
        };
        let Ok(doc) = Document::parse(raw) else {
            continue;
        };
        if has_workspace_table(doc.as_table()) {
            continue;
        }
        for dep_dir in resolve_dep_dirs(&dir, doc.as_table(), ws_root, membership) {
            if dep_dir == target_manifest {
                return true;
            }
            if visited.insert(dep_dir.clone()) {
                queue.push_back(dep_dir);
            }
        }
    }

    false
}

fn resolve_dep_dirs(
    crate_dir: &FsPath,
    root: &Table,
    ws_root: &FsPath,
    membership: &WorkspaceMembership,
) -> Vec<PathBuf> {
    collect_path_deps(root)
        .into_iter()
        .map(|rel| normalize_fs_path(&crate_dir.join(rel)))
        .filter(|dep_dir| !is_dir_excluded(dep_dir, ws_root, membership))
        .collect()
}

fn is_dir_excluded(dir: &FsPath, ws_root: &FsPath, membership: &WorkspaceMembership) -> bool {
    dir.strip_prefix(ws_root)
        .ok()
        .and_then(|rel| rel.to_str())
        .is_some_and(|rel| !membership.is_explicit_member(rel) && membership.is_excluded(rel))
}

fn expand_member_dirs(ws_root: &FsPath, membership: &WorkspaceMembership) -> Vec<PathBuf> {
    let Some(members) = &membership.members else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for pattern in members {
        let norm = normalize_rel_path(pattern);
        if norm.is_empty() {
            continue;
        }
        if has_glob_meta(&norm) {
            let segs: Vec<&str> = norm.split('/').collect();
            walk_glob_dirs(ws_root, &segs, &mut dirs);
        } else {
            let candidate = normalize_fs_path(&ws_root.join(&norm));
            if candidate.join("Cargo.toml").is_file() {
                dirs.push(candidate);
            }
        }
    }
    dirs.retain(|dir| !is_dir_excluded(dir, ws_root, membership));
    dirs
}

fn walk_glob_dirs(base: &FsPath, segs: &[&str], out: &mut Vec<PathBuf>) {
    if out.len() >= MAX_PATH_DEP_VISITS {
        return;
    }
    let Some((first, rest)) = segs.split_first() else {
        if base.join("Cargo.toml").is_file() {
            out.push(base.to_path_buf());
        }
        return;
    };
    match *first {
        "**" => {
            walk_glob_dirs(base, rest, out);
            if let Ok(entries) = fs::read_dir(base) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        walk_glob_dirs(&path, segs, out);
                    }
                }
            }
        }
        seg if !has_glob_meta(seg) => {
            let next = base.join(seg);
            if next.is_dir() {
                walk_glob_dirs(&next, rest, out);
            }
        }
        seg => {
            if let Ok(entries) = fs::read_dir(base) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir()
                        && entry
                            .file_name()
                            .to_str()
                            .is_some_and(|name| match_segment(seg, name))
                    {
                        walk_glob_dirs(&path, rest, out);
                    }
                }
            }
        }
    }
}

fn collect_path_deps(root: &Table) -> Vec<String> {
    let mut paths = Vec::new();
    for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(table) = root.get(key).and_then(Item::as_table) {
            push_dep_table_paths(table, &mut paths);
        }
    }
    if let Some(ws_deps) = root
        .get("workspace")
        .and_then(Item::as_table)
        .and_then(|ws| ws.get("dependencies"))
        .and_then(Item::as_table)
    {
        push_dep_table_paths(ws_deps, &mut paths);
    }
    if let Some(targets) = root.get("target").and_then(Item::as_table) {
        for (_, target_item) in targets {
            if let Some(target_tbl) = target_item.as_table() {
                for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
                    if let Some(table) = target_tbl.get(key).and_then(Item::as_table) {
                        push_dep_table_paths(table, &mut paths);
                    }
                }
            }
        }
    }
    paths
}

fn push_dep_table_paths(table: &Table, out: &mut Vec<String>) {
    for (_, item) in table {
        if let Some(path) = item
            .as_table_like()
            .and_then(|dep| dep.get("path"))
            .and_then(Item::as_str)
        {
            out.push(path.to_owned());
        }
    }
}

fn normalize_fs_path(path: &FsPath) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(out.components().next_back(), Some(Component::Normal(_))) =>
            {
                out.pop();
            }
            Component::ParentDir => out.push(comp),
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => {
                out.push(comp);
            }
        }
    }
    out
}

fn relative_prefix(from: &FsPath, to: &FsPath) -> Option<String> {
    let from_comps: Vec<Component<'_>> = from.components().collect();
    let to_comps: Vec<Component<'_>> = to.components().collect();
    let common = from_comps
        .iter()
        .zip(to_comps.iter())
        .take_while(|(a, b)| a == b)
        .count();

    let from_rest = from_comps.get(common..)?;
    let to_rest = to_comps.get(common..)?;

    let mut out = String::new();
    for comp in from_rest {
        match comp {
            Component::Normal(_) => out.push_str("../"),
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir | Component::ParentDir => return None,
        }
    }
    for comp in to_rest {
        match comp {
            Component::Normal(seg) => {
                out.push_str(seg.to_str()?);
                out.push('/');
            }
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir | Component::ParentDir => return None,
        }
    }
    Some(out)
}

fn has_glob_meta(pattern: &str) -> bool {
    pattern.contains(['*', '?'])
}

fn normalize_rel_path(raw: &str) -> String {
    raw.replace('\\', "/")
        .trim_start_matches("./")
        .trim_matches('/')
        .to_owned()
}

fn is_excluded_by(rel: &str, pattern: &str) -> bool {
    let pat = normalize_rel_path(pattern);
    if pat.is_empty() {
        return false;
    }
    if matches_glob(rel, &pat) {
        return true;
    }
    let rel_segs: Vec<&str> = rel.split('/').collect();
    let pat_segs: Vec<&str> = pat.split('/').collect();
    rel_segs.len() > pat_segs.len()
        && pat_segs
            .iter()
            .zip(rel_segs.iter())
            .all(|(p, r)| match_segment(p, r))
}

fn matches_glob(rel: &str, pattern: &str) -> bool {
    let pat = normalize_rel_path(pattern);
    let rel_segs: Vec<&str> = if rel.is_empty() { Vec::new() } else { rel.split('/').collect() };
    let pat_segs: Vec<&str> = if pat.is_empty() { Vec::new() } else { pat.split('/').collect() };
    match_segments(&pat_segs, &rel_segs)
}

fn match_segments(pat: &[&str], rel: &[&str]) -> bool {
    match (pat.split_first(), rel.split_first()) {
        (None, None) => true,
        (Some((&"**", rest_pat)), _) => {
            match_segments(rest_pat, rel)
                || rel
                    .split_first()
                    .is_some_and(|(_, rest_rel)| match_segments(pat, rest_rel))
        }
        (Some((p, rest_pat)), Some((r, rest_rel))) => {
            match_segment(p, r) && match_segments(rest_pat, rest_rel)
        }
        (Some(_), None) | (None, Some(_)) => false,
    }
}

fn match_segment(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti, mut star_idx, mut match_idx) = (0usize, 0usize, None, 0usize);

    while ti < t.len() {
        match p.get(pi) {
            Some(&'*') => {
                star_idx = Some(pi);
                match_idx = ti;
                pi += 1;
            }
            Some(&'?') => {
                pi += 1;
                ti += 1;
            }
            Some(&ch) if t.get(ti) == Some(&ch) => {
                pi += 1;
                ti += 1;
            }
            _ => match star_idx {
                Some(star) => {
                    pi = star + 1;
                    match_idx += 1;
                    ti = match_idx;
                }
                None => return false,
            },
        }
    }

    while p.get(pi) == Some(&'*') {
        pi += 1;
    }
    pi == p.len()
}
