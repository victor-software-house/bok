//! Crate-level global configuration loaded from `[package.metadata.bok]` in
//! `Cargo.toml` and an optional referenced `config = "bok.toml"` file.

#[rustfmt::skip]
mod generated;
pub(crate) mod reader;
#[cfg(test)]
mod tests;
mod workspace;

#[cfg(any(feature = "getter", feature = "builder"))]
use std::collections::BTreeSet;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path as FsPath, PathBuf},
    result::Result as StdResult,
    sync::{Arc, LazyLock, Mutex},
    time::SystemTime,
};

use proc_macro2::{Span, TokenStream};
use syn::{Error, Result};
#[cfg(any(
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use syn::{Path as RustPath, parse_str};

#[cfg(test)]
use self::generated::parse_crate_config_toml;
use self::{
    generated::{
        extract_external_config_path, extract_workspace_external_config_path,
        parse_layered_config_toml,
    },
    workspace::discover_workspace,
};
#[cfg(any(
    feature = "with",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use crate::attr::ConstMode;
#[cfg(any(
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use crate::attr::DefaultImplMode;
#[cfg(feature = "with")]
use crate::attr::NestedDefault;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "partial"
))]
use crate::attr::PrefixPolicy;
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
use crate::attr::UnknownPolicy;
#[cfg(feature = "partial")]
use crate::attr::WrapOptionMode;
use crate::attr::emit_dep_tracks;
#[cfg(any(feature = "with", feature = "builder"))]
use crate::attr::{BoolPolicy, IntoPolicy};
#[cfg(feature = "builder")]
use crate::attr::{BuilderGetterDefault, OverwritePolicy, ToBuilderMode};
#[cfg(feature = "enum-str")]
use crate::attr::{EmitToggle, MatchMode, ReceiverMode, TrimMode};
#[cfg(feature = "getter")]
use crate::attr::{GetterReturn, MutPolicy};
#[cfg(feature = "enum-str")]
use crate::defaults::CaseRule;

/// Crate-level defaults for `#[derive(bok::With)]`.
#[cfg(feature = "with")]
#[derive(Clone, Default)]
pub(crate) struct WithCrateConfig {
    pub(crate) prefix: PrefixPolicy,
    pub(crate) into: Option<IntoPolicy>,
    pub(crate) bool_policy: Option<BoolPolicy>,
    pub(crate) const_mode: Option<ConstMode>,
    pub(crate) nested: Option<NestedDefault>,
}

/// Crate-level defaults for `#[derive(bok::Builder)]` and `#[bok::builder]`.
#[cfg(feature = "builder")]
#[derive(Clone, Default)]
pub(crate) struct BuilderCrateConfig {
    pub(crate) setter_prefix: PrefixPolicy,
    pub(crate) getter_prefix: PrefixPolicy,
    pub(crate) into: Option<IntoPolicy>,
    pub(crate) bool_policy: Option<BoolPolicy>,
    pub(crate) const_mode: Option<ConstMode>,
    pub(crate) overwrite: Option<OverwritePolicy>,
    pub(crate) getter: Option<BuilderGetterDefault>,
    pub(crate) to_builder: Option<ToBuilderMode>,
    pub(crate) default_impl: Option<DefaultImplMode>,
}

/// Crate-level defaults for `#[derive(bok::Getter)]`.
#[cfg(feature = "getter")]
#[derive(Clone, Default)]
pub(crate) struct GetterCrateConfig {
    pub(crate) prefix: PrefixPolicy,
    pub(crate) suffix: PrefixPolicy,
    pub(crate) getter_return: Option<GetterReturn>,
    pub(crate) mut_policy: Option<MutPolicy>,
}

/// Crate-level defaults for `#[derive(bok::Defaults)]`.
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
#[derive(Clone, Default)]
pub(crate) struct DefaultsCrateConfig {
    pub(crate) const_mode: Option<ConstMode>,
    pub(crate) default_impl: Option<DefaultImplMode>,
    pub(crate) unknown_policy: Option<UnknownPolicy>,
}

/// Crate-level defaults for `#[derive(bok::EnumStr)]`.
#[cfg(feature = "enum-str")]
#[derive(Clone, Default)]
pub(crate) struct EnumStrCrateConfig {
    pub(crate) rename_all: Option<CaseRule>,
    pub(crate) match_mode: Option<MatchMode>,
    pub(crate) trim_mode: Option<TrimMode>,
    pub(crate) receiver_mode: Option<ReceiverMode>,
    pub(crate) display: Option<EmitToggle>,
    pub(crate) from_str: Option<EmitToggle>,
    pub(crate) serialize: Option<EmitToggle>,
    pub(crate) deserialize: Option<EmitToggle>,
    pub(crate) serde_crate: Option<String>,
}

/// Crate-level defaults for `#[derive(bok::Partial)]`.
#[cfg(feature = "partial")]
#[derive(Clone, Default)]
pub(crate) struct PartialCrateConfig {
    pub(crate) prefix: PrefixPolicy,
    pub(crate) suffix: PrefixPolicy,
    pub(crate) default_impl: Option<DefaultImplMode>,
    pub(crate) wrap_option: Option<WrapOptionMode>,
    pub(crate) derives: Vec<String>,
}

/// Resolved crate-level configuration loaded from `[workspace.metadata.bok]`
/// and `[package.metadata.bok]`.
#[derive(Clone, Default)]
pub(crate) struct CrateConfig {
    pub(crate) config_file: Option<String>,
    pub(crate) dep_files: Vec<String>,
    #[cfg(any(feature = "getter", feature = "builder"))]
    pub(crate) copy_idents: BTreeSet<String>,
    #[cfg(any(
        feature = "builder",
        feature = "enum-str",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(crate) crate_path: Option<String>,
    #[cfg(feature = "with")]
    pub(crate) with: WithCrateConfig,
    #[cfg(feature = "builder")]
    pub(crate) builder: BuilderCrateConfig,
    #[cfg(feature = "getter")]
    pub(crate) getter: GetterCrateConfig,
    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    pub(crate) defaults: DefaultsCrateConfig,
    #[cfg(feature = "enum-str")]
    pub(crate) enum_str: EnumStrCrateConfig,
    #[cfg(feature = "partial")]
    pub(crate) partial: PartialCrateConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

type StampList = Vec<(PathBuf, Option<FileStamp>)>;

struct CachedConfig {
    stamps: StampList,
    outcome: StdResult<Arc<CrateConfig>, String>,
}

static CACHE: LazyLock<Mutex<BTreeMap<PathBuf, CachedConfig>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

impl CrateConfig {
    /// Loads and caches `[workspace.metadata.bok]` and `[package.metadata.bok]`
    /// for the crate being compiled (`CARGO_MANIFEST_DIR`).
    pub(crate) fn for_current_crate(span: Span) -> Result<Arc<Self>> {
        let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") else {
            return Ok(Arc::new(Self::default()));
        };
        Self::for_manifest_dir(FsPath::new(&manifest_dir), span)
    }

    /// Loads and caches config for `manifest_dir`, checking file metadata so
    /// edits in long-lived proc-macro servers are never stale.
    pub(crate) fn for_manifest_dir(manifest_dir: &FsPath, span: Span) -> Result<Arc<Self>> {
        if let Ok(guard) = CACHE.lock()
            && let Some(entry) = guard.get(manifest_dir)
            && entry
                .stamps
                .iter()
                .all(|(path, stamp)| file_stamp(path) == *stamp)
        {
            return entry.outcome.clone().map_err(|msg| Error::new(span, msg));
        }

        let (loaded, stamps) = load_from_manifest_dir(manifest_dir);
        let outcome = loaded.map(Arc::new);

        if let Ok(mut guard) = CACHE.lock() {
            guard.insert(
                manifest_dir.to_path_buf(),
                CachedConfig {
                    stamps,
                    outcome: outcome.clone(),
                },
            );
        }

        outcome.map_err(|msg| Error::new(span, msg))
    }

    /// Emits zero-runtime-cost `include_bytes!` rebuild hooks for every
    /// contributing workspace or external config file.
    pub(crate) fn dep_track(&self) -> TokenStream {
        if !self.dep_files.is_empty() {
            return emit_dep_tracks(&self.dep_files);
        }
        self.config_file
            .as_deref()
            .map_or_else(TokenStream::new, |rel| emit_dep_tracks(&[rel.to_owned()]))
    }

    /// Parses the validated `crate = "..."` override into a `syn::Path`.
    #[cfg(any(
        feature = "builder",
        feature = "enum-str",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(crate) fn parsed_crate_path(&self) -> Option<RustPath> {
        self.crate_path
            .as_deref()
            .and_then(|raw| parse_str(raw).ok())
    }

    /// Parses the validated `[enum_str] serde_crate = "..."` override into a
    /// `syn::Path`.
    #[cfg(feature = "enum-str")]
    pub(crate) fn parsed_serde_crate(&self) -> Option<RustPath> {
        self.enum_str
            .serde_crate
            .as_deref()
            .and_then(|raw| parse_str(raw).ok())
    }

    #[cfg(test)]
    pub(crate) fn parse_metadata_str(raw: &str, label: &str) -> Result<Self> {
        parse_crate_config_toml(raw, None, label, Span::call_site())
    }

    #[cfg(test)]
    pub(crate) fn parse_with_external_str(
        raw_cargo: &str,
        ext_label: &str,
        ext_raw: &str,
    ) -> Result<Self> {
        parse_crate_config_toml(
            raw_cargo,
            Some((ext_label, ext_raw)),
            "Cargo.toml",
            Span::call_site(),
        )
    }

    #[cfg(test)]
    pub(crate) fn parse_layered_str(
        ws_cargo: Option<(&str, &str)>,
        ws_ext: Option<(&str, &str)>,
        crate_cargo: &str,
        crate_ext: Option<(&str, &str)>,
    ) -> Result<Self> {
        parse_layered_config_toml(
            ws_cargo,
            ws_ext,
            crate_cargo,
            crate_ext,
            "Cargo.toml",
            Span::call_site(),
        )
    }
}

fn file_stamp(path: &FsPath) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    Some(FileStamp {
        len: meta.len(),
        modified: meta.modified().ok(),
    })
}

fn load_external_file(
    base_dir: &FsPath,
    rel: &str,
    section_label: &str,
    stamps: &mut StampList,
) -> StdResult<String, String> {
    let ext_path = base_dir.join(rel);
    let stamp = file_stamp(&ext_path);
    stamps.push((ext_path.clone(), stamp));
    fs::read_to_string(&ext_path)
        .map_err(|err| format!("cannot read `{section_label}` config file `{rel}`: {err}"))
}

fn load_from_manifest_dir(manifest_dir: &FsPath) -> (StdResult<CrateConfig, String>, StampList) {
    let cargo_path = manifest_dir.join("Cargo.toml");
    let cargo_stamp = file_stamp(&cargo_path);
    let mut stamps = vec![(cargo_path.clone(), cargo_stamp)];

    let Ok(raw_cargo) = fs::read_to_string(&cargo_path) else {
        return (Ok(CrateConfig::default()), stamps);
    };

    let ws_scope = discover_workspace(manifest_dir, &raw_cargo, &mut stamps);
    let mut dep_files = Vec::new();

    let ws_ext = if let Some(ws) = &ws_scope {
        let ws_rel = match extract_workspace_external_config_path(&ws.raw_cargo) {
            Ok(rel) => rel,
            Err(err) => return (Err(err.to_string()), stamps),
        };
        if ws.has_bok_table
            && !ws.same_manifest
            && let Some(prefix) = &ws.rel_prefix
        {
            dep_files.push(format!("{prefix}Cargo.toml"));
        }
        match ws_rel {
            Some(rel) => match load_external_file(
                &ws.root_dir,
                &rel,
                "[workspace.metadata.bok]",
                &mut stamps,
            ) {
                Ok(text) => {
                    if let Some(prefix) = &ws.rel_prefix {
                        dep_files.push(format!("{prefix}{rel}"));
                    }
                    Some((rel, text))
                }
                Err(err) => return (Err(err), stamps),
            },
            None => None,
        }
    } else {
        None
    };

    let crate_rel = match extract_external_config_path(&raw_cargo) {
        Ok(rel) => rel,
        Err(err) => return (Err(err.to_string()), stamps),
    };
    let crate_ext = match crate_rel {
        Some(rel) => {
            match load_external_file(manifest_dir, &rel, "[package.metadata.bok]", &mut stamps) {
                Ok(text) => {
                    dep_files.push(rel.clone());
                    Some((rel, text))
                }
                Err(err) => return (Err(err), stamps),
            }
        }
        None => None,
    };

    let ws_cargo_label = ws_scope.as_ref().map(|ws| {
        ws.rel_prefix.as_deref().map_or_else(
            || ws.root_dir.join("Cargo.toml").display().to_string(),
            |prefix| format!("{prefix}Cargo.toml"),
        )
    });
    let ws_cargo_arg = ws_scope
        .as_ref()
        .zip(ws_cargo_label.as_deref())
        .map(|(ws, label)| (label, ws.raw_cargo.as_str()));

    let parsed = parse_layered_config_toml(
        ws_cargo_arg,
        ws_ext
            .as_ref()
            .map(|(rel, text)| (rel.as_str(), text.as_str())),
        &raw_cargo,
        crate_ext
            .as_ref()
            .map(|(rel, text)| (rel.as_str(), text.as_str())),
        "Cargo.toml",
        Span::call_site(),
    )
    .map(|mut cfg| {
        cfg.dep_files = dep_files;
        cfg
    })
    .map_err(|err| err.to_string());

    (parsed, stamps)
}
