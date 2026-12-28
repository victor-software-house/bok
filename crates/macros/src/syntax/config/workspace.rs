//! Finds enclosing Cargo workspaces and checks member paths.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Component, Path as FsPath, PathBuf};

use toml_edit::{Document, Item, Table};

use super::reader::{find_workspace_metadata_table, has_workspace_table};
use super::{StampList, file_stamp};

/// Caps how many manifests we read while tracing path deps.
const MAX_PATH_DEP_VISITS: usize = 256;

/// Caps how many directories we visit while expanding member globs.
const MAX_GLOB_DIRS: usize = 1024;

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
            if !is_dir_excluded(norm_manifest, ancestor, &membership) {
                return None;
            }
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
    if is_dir_excluded(target_manifest, ws_root, membership) {
        return false;
    }

    let ws_dep_paths = collect_workspace_dep_paths(ws_doc.as_table());
    let mut visited = BTreeSet::from([ws_root.to_path_buf()]);
    let mut queue = VecDeque::new();
    for dep_dir in resolve_dep_dirs(
        ws_root,
        ws_doc.as_table(),
        ws_root,
        &ws_dep_paths,
        membership,
    ) {
        if dep_dir == target_manifest {
            return true;
        }
        if visited.insert(dep_dir.clone()) {
            queue.push_back(dep_dir);
        }
    }
    for member_dir in expand_member_dirs(ws_root, membership, stamps) {
        if visited.insert(member_dir.clone()) {
            queue.push_back(member_dir);
        }
    }

    let mut manifests_read = 0usize;
    while let Some(dir) = queue.pop_front() {
        if manifests_read >= MAX_PATH_DEP_VISITS {
            break;
        }
        manifests_read += 1;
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
        for dep_dir in resolve_dep_dirs(&dir, doc.as_table(), ws_root, &ws_dep_paths, membership) {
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
    ws_dep_paths: &BTreeMap<String, String>,
    membership: &WorkspaceMembership,
) -> Vec<PathBuf> {
    collect_pkg_path_deps(root, crate_dir, ws_root, ws_dep_paths)
        .into_iter()
        .filter(|dep_dir| !is_dir_excluded(dep_dir, ws_root, membership))
        .collect()
}

fn is_dir_excluded(dir: &FsPath, ws_root: &FsPath, membership: &WorkspaceMembership) -> bool {
    dir.strip_prefix(ws_root)
        .ok()
        .and_then(|rel| rel.to_str())
        .is_some_and(|rel| {
            let under_literal_member = membership.members.as_ref().is_some_and(|list| {
                list.iter().any(|pat| {
                    !has_glob_meta(pat) && dir.starts_with(normalize_fs_path(&ws_root.join(pat)))
                })
            });
            !under_literal_member && membership.is_excluded(rel)
        })
}

fn expand_member_dirs(
    ws_root: &FsPath,
    membership: &WorkspaceMembership,
    stamps: &mut StampList,
) -> Vec<PathBuf> {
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
            let mut dirs_visited = 0usize;
            walk_glob_dirs(ws_root, &segs, &mut dirs_visited, stamps, &mut dirs);
        } else {
            let candidate = normalize_fs_path(&ws_root.join(&norm));
            let manifest = candidate.join("Cargo.toml");
            stamps.push((manifest.clone(), file_stamp(&manifest)));
            if manifest.is_file() {
                dirs.push(candidate);
            }
        }
    }
    dirs.retain(|dir| !is_dir_excluded(dir, ws_root, membership));
    dirs
}

fn walk_glob_dirs(
    base: &FsPath,
    segs: &[&str],
    dirs_visited: &mut usize,
    stamps: &mut StampList,
    out: &mut Vec<PathBuf>,
) {
    if out.len() >= MAX_PATH_DEP_VISITS || *dirs_visited >= MAX_GLOB_DIRS {
        return;
    }
    *dirs_visited += 1;
    let Some((first, rest)) = segs.split_first() else {
        let manifest = base.join("Cargo.toml");
        stamps.push((manifest.clone(), file_stamp(&manifest)));
        if manifest.is_file() {
            out.push(base.to_path_buf());
        }
        return;
    };
    match *first {
        "**" => {
            *dirs_visited = dirs_visited.saturating_sub(1);
            walk_glob_dirs(base, rest, dirs_visited, stamps, out);
            stamps.push((base.to_path_buf(), file_stamp(base)));
            if let Ok(entries) = fs::read_dir(base) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    let skip = name
                        .to_str()
                        .is_some_and(|n| n == "target" || n.starts_with('.'));
                    if !skip && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                        walk_glob_dirs(&entry.path(), segs, dirs_visited, stamps, out);
                    }
                }
            }
        }
        seg if !has_glob_meta(seg) => {
            let next = base.join(seg);
            stamps.push((next.clone(), file_stamp(&next)));
            if next.is_dir() {
                walk_glob_dirs(&next, rest, dirs_visited, stamps, out);
            }
        }
        seg => {
            stamps.push((base.to_path_buf(), file_stamp(base)));
            if let Ok(entries) = fs::read_dir(base) {
                for entry in entries.flatten() {
                    if entry
                        .file_name()
                        .to_str()
                        .is_some_and(|name| match_segment(seg, name))
                        && entry.path().is_dir()
                    {
                        walk_glob_dirs(&entry.path(), rest, dirs_visited, stamps, out);
                    }
                }
            }
        }
    }
}

fn collect_workspace_dep_paths(root: &Table) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Some(ws_deps) = root
        .get("workspace")
        .and_then(Item::as_table)
        .and_then(|ws| ws.get("dependencies"))
        .and_then(Item::as_table)
    else {
        return out;
    };
    for (name, item) in ws_deps {
        if let Some(path) = item
            .as_table_like()
            .and_then(|dep| dep.get("path"))
            .and_then(Item::as_str)
        {
            out.insert(name.to_owned(), path.to_owned());
        }
    }
    out
}

fn collect_pkg_path_deps(
    root: &Table,
    crate_dir: &FsPath,
    ws_root: &FsPath,
    ws_dep_paths: &BTreeMap<String, String>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(table) = root.get(key).and_then(Item::as_table) {
            push_dep_table_dirs(table, crate_dir, ws_root, ws_dep_paths, &mut dirs);
        }
    }
    if let Some(targets) = root.get("target").and_then(Item::as_table) {
        for (_, target_item) in targets {
            if let Some(target_tbl) = target_item.as_table() {
                for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
                    if let Some(table) = target_tbl.get(key).and_then(Item::as_table) {
                        push_dep_table_dirs(table, crate_dir, ws_root, ws_dep_paths, &mut dirs);
                    }
                }
            }
        }
    }
    dirs
}

fn push_dep_table_dirs(
    table: &Table,
    crate_dir: &FsPath,
    ws_root: &FsPath,
    ws_dep_paths: &BTreeMap<String, String>,
    out: &mut Vec<PathBuf>,
) {
    for (key, item) in table {
        let Some(dep) = item.as_table_like() else {
            continue;
        };
        if let Some(path) = dep.get("path").and_then(Item::as_str) {
            out.push(normalize_fs_path(&crate_dir.join(path)));
        } else if dep.get("workspace").and_then(Item::as_bool) == Some(true)
            && let Some(ws_path) = ws_dep_paths.get(key)
        {
            out.push(normalize_fs_path(&ws_root.join(ws_path)));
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
            Component::ParentDir
            | Component::Prefix(_)
            | Component::RootDir
            | Component::Normal(_) => {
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
