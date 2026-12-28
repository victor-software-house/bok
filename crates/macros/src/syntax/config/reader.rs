//! Typed reader over `toml_edit::Table` for `[package.metadata.bok]`.

use std::path::{Component, Path as FsPath};
use std::result::Result as StdResult;

use proc_macro2::Span;
use syn::{Ident, Path as RustPath, Result, parse_str};
use toml_edit::{Item, Table};

use crate::attr::PrefixPolicy;
use crate::error::MacroError;

/// Checked view of one TOML config table.
pub(crate) struct TableReader<'a> {
    table: &'a Table,
    section: String,
    span: Span,
}

impl<'a> TableReader<'a> {
    pub(crate) fn new(table: &'a Table, section: impl Into<String>, span: Span) -> Self {
        Self {
            table,
            section: section.into(),
            span,
        }
    }

    pub(crate) fn contains(&self, key: &str) -> bool {
        self.table.contains_key(key)
    }

    pub(crate) fn error(&self, detail: impl Into<String>, help: Option<String>) -> syn::Error {
        MacroError::InvalidConfig {
            section: self.section.clone(),
            detail: detail.into(),
            help,
            span: self.span,
        }
        .into()
    }

    /// Fails on the first key not in `allowed` and suggests a close match.
    pub(crate) fn reject_unknown(&self, allowed: &'static [&'static str]) -> Result<()> {
        for (key, _) in self.table {
            if !allowed.contains(&key) {
                return Err(MacroError::UnknownConfigKey {
                    key: key.to_owned(),
                    section: self.section.clone(),
                    allowed,
                    span: self.span,
                }
                .into());
            }
        }
        Ok(())
    }

    pub(crate) fn str(&self, key: &str) -> Result<Option<&'a str>> {
        self.table
            .get(key)
            .map(|item| {
                item.as_str()
                    .ok_or_else(|| self.error(format!("key `{key}` must be a string"), None))
            })
            .transpose()
    }

    pub(crate) fn non_empty_str(&self, key: &str) -> Result<Option<&'a str>> {
        match self.str(key)? {
            Some("") => Err(self.error(format!("key `{key}` must not be empty"), None)),
            other => Ok(other),
        }
    }

    /// Reads a crate-relative config file path (`config = "bok.toml"`),
    /// rejecting absolute paths, backslashes, and `..` segments so runtime
    /// reads and `include_bytes!` rebuild hooks resolve the same file.
    pub(crate) fn relative_config_path(&self, key: &str) -> Result<Option<&'a str>> {
        let Some(raw) = self.non_empty_str(key)? else {
            return Ok(None);
        };
        validate_relative_path(raw).map_err(|detail| {
            self.error(
                detail,
                Some(String::from(
                    r#"use a relative path inside the crate root such as `config = "bok.toml"`"#,
                )),
            )
        })?;
        Ok(Some(raw))
    }

    pub(crate) fn bool(&self, key: &str) -> Result<Option<bool>> {
        self.table
            .get(key)
            .map(|item| {
                item.as_bool()
                    .ok_or_else(|| self.error(format!("key `{key}` must be a boolean"), None))
            })
            .transpose()
    }

    pub(crate) fn toggle<T: Copy>(
        &self,
        key: &str,
        when_true: T,
        when_false: T,
    ) -> Result<Option<T>> {
        Ok(self
            .bool(key)?
            .map(|flag| if flag { when_true } else { when_false }))
    }

    pub(crate) fn str_map<T>(
        &self,
        key: &str,
        parse: impl FnOnce(&str) -> StdResult<T, String>,
    ) -> Result<Option<T>> {
        self.str(key)?
            .map(|raw| parse(raw).map_err(|detail| self.error(detail, None)))
            .transpose()
    }

    pub(crate) fn str_array(&self, key: &str) -> Result<Vec<String>> {
        let Some(item) = self.table.get(key) else {
            return Ok(Vec::new());
        };
        let arr = item
            .as_array()
            .ok_or_else(|| self.error(format!("key `{key}` must be an array of strings"), None))?;
        let mut out = Vec::with_capacity(arr.len());
        for elem in arr {
            let Some(text) = elem.as_str() else {
                return Err(self.error(format!("key `{key}` entries must be strings"), None));
            };
            if text.is_empty() {
                return Err(self.error(format!("key `{key}` entries must not be empty"), None));
            }
            out.push(text.to_owned());
        }
        Ok(out)
    }

    pub(crate) fn path_array(&self, key: &str) -> Result<Option<Vec<String>>> {
        if !self.contains(key) {
            return Ok(None);
        }
        let entries = self.str_array(key)?;
        for raw in &entries {
            parse_str::<RustPath>(raw)
                .map_err(|err| self.error(format!("invalid `{key}` path `{raw}`: {err}"), None))?;
        }
        Ok(Some(entries))
    }

    pub(crate) fn subtable(&self, key: &str) -> Result<Option<Self>> {
        self.table
            .get(key)
            .map(|item| {
                let tbl = item.as_table().ok_or_else(|| {
                    self.error(format!("section `{key}` must be a TOML table"), None)
                })?;
                Ok(Self::new(tbl, format!("{}.{key}", self.section), self.span))
            })
            .transpose()
    }

    /// Reads a `(<key>, <no_key>)` pair and rejects empty or bad names.
    pub(crate) fn affix_pair(
        &self,
        key: &str,
        no_key: &str,
        validate: fn(&str) -> bool,
    ) -> Result<Option<PrefixPolicy>> {
        let custom = match self.str(key)? {
            Some("") => {
                return Err(self.error(
                    format!("key `{key}` must not be empty"),
                    Some(format!("set `{no_key} = true` to omit the affix")),
                ));
            }
            Some(raw) => {
                if !validate(raw) {
                    return Err(self.error(
                        format!(
                            "key `{key}` value `{raw}` is not a valid Rust identifier fragment"
                        ),
                        None,
                    ));
                }
                Some(raw.to_owned())
            }
            None => None,
        };
        let disabled = self.bool(no_key)?;
        match (custom, disabled) {
            (Some(_), Some(true)) => Err(self.error(
                format!("cannot set both `{key}` and `{no_key} = true`"),
                None,
            )),
            (Some(text), Some(false) | None) => Ok(Some(PrefixPolicy::Custom(text))),
            (None, Some(true)) => Ok(Some(PrefixPolicy::None)),
            (None, Some(false)) => Ok(Some(PrefixPolicy::Default)),
            (None, None) => Ok(None),
        }
    }
}

fn validate_relative_path(raw: &str) -> StdResult<(), String> {
    if raw.contains('\\') {
        return Err(format!(
            "config path `{raw}` must use forward slashes relative to the crate root"
        ));
    }
    let mut has_normal = false;
    for component in FsPath::new(raw).components() {
        match component {
            Component::Prefix(_) | Component::RootDir => {
                return Err(format!(
                    "config path `{raw}` must be relative to the crate root"
                ));
            }
            Component::ParentDir => {
                return Err(format!(
                    "config path `{raw}` must not contain `..` parent directory segments"
                ));
            }
            Component::CurDir => {}
            Component::Normal(_) => has_normal = true,
        }
    }
    if !has_normal {
        return Err(format!("config path `{raw}` must name a file"));
    }
    Ok(())
}

/// Checks a non-empty Rust name prefix.
pub(crate) fn is_valid_prefix(raw: &str) -> bool {
    !raw.is_empty()
        && !raw.contains(char::is_whitespace)
        && !raw.starts_with("r#")
        && (parse_str::<Ident>(raw).is_ok()
            || parse_str::<Ident>(&format!("r#{raw}")).is_ok()
            || parse_str::<Ident>(&format!("{raw}_")).is_ok())
}

/// Checks a non-empty Rust name suffix.
pub(crate) fn is_valid_suffix(raw: &str) -> bool {
    !raw.is_empty()
        && !raw.contains(char::is_whitespace)
        && !raw.starts_with("r#")
        && parse_str::<Ident>(&format!("a{raw}")).is_ok()
}

/// Walks `Cargo.toml` to `[package.metadata.bok]` if present.
pub(crate) fn find_metadata_table(root: &Table) -> Option<&Table> {
    root.get("package")
        .and_then(Item::as_table)
        .and_then(|pkg| pkg.get("metadata"))
        .and_then(Item::as_table)
        .and_then(|meta| meta.get("bok"))
        .and_then(Item::as_table)
}

/// Walks `Cargo.toml` to `[workspace.metadata.bok]` if present.
pub(crate) fn find_workspace_metadata_table(root: &Table) -> Option<&Table> {
    root.get("workspace")
        .and_then(Item::as_table)
        .and_then(|ws| ws.get("metadata"))
        .and_then(Item::as_table)
        .and_then(|meta| meta.get("bok"))
        .and_then(Item::as_table)
}

/// Returns `true` when `Cargo.toml` declares a `[workspace]` table.
pub(crate) fn has_workspace_table(root: &Table) -> bool {
    root.get("workspace").and_then(Item::as_table).is_some()
}

/// Parsed `[workspace]` membership rules (`members` and `exclude`).
pub(crate) struct WorkspaceMembership {
    members: Option<Vec<String>>,
    exclude: Vec<String>,
}

impl WorkspaceMembership {
    /// Extracts `[workspace]` `members` and `exclude` arrays when present.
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

    /// Returns `true` when `rel_path` (normalized forward-slash path from the
    /// workspace root) belongs to this workspace.
    pub(crate) fn contains(&self, rel_path: &str) -> bool {
        let norm = normalize_rel_path(rel_path);
        if self.exclude.iter().any(|pat| is_excluded(&norm, pat)) {
            return false;
        }
        self.members
            .as_ref()
            .is_none_or(|list| list.iter().any(|pat| matches_glob(&norm, pat)))
    }
}

fn normalize_rel_path(raw: &str) -> String {
    raw.replace('\\', "/")
        .trim_start_matches("./")
        .trim_matches('/')
        .to_owned()
}

fn is_excluded(rel: &str, pattern: &str) -> bool {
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
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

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
            _ => {
                if let Some(star) = star_idx {
                    pi = star + 1;
                    match_idx += 1;
                    ti = match_idx;
                } else {
                    return false;
                }
            }
        }
    }

    while p.get(pi) == Some(&'*') {
        pi += 1;
    }
    pi == p.len()
}
