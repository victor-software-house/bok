//! Crate-level global configuration loaded from `[package.metadata.bok]` in
//! `Cargo.toml` and an optional referenced `config = "bok.toml"` file.

#[rustfmt::skip]
mod generated;
pub(crate) mod reader;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
#[cfg(any(feature = "getter", feature = "builder"))]
use std::collections::BTreeSet;
use std::path::{Path as FsPath, PathBuf};
use std::result::Result as StdResult;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::SystemTime;
use std::{env, fs};

use proc_macro2::{Span, TokenStream};
use syn::{Error, Result};
#[cfg(any(
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use syn::{Path as RustPath, parse_str};

use self::generated::{extract_external_config_path, parse_crate_config_toml};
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
use crate::attr::emit_dep_track;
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

/// Resolved crate-level configuration loaded from `[package.metadata.bok]`.
#[derive(Clone, Default)]
pub(crate) struct CrateConfig {
    pub(crate) config_file: Option<String>,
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

#[derive(Clone, Copy, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

struct CachedConfig {
    cargo_stamp: Option<FileStamp>,
    extra_rel: Option<String>,
    extra_stamp: Option<FileStamp>,
    outcome: StdResult<Arc<CrateConfig>, String>,
}

static CACHE: LazyLock<Mutex<BTreeMap<PathBuf, CachedConfig>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));

impl CrateConfig {
    /// Loads and caches `[package.metadata.bok]` for the crate being
    /// compiled (`CARGO_MANIFEST_DIR`).
    pub(crate) fn for_current_crate(span: Span) -> Result<Arc<Self>> {
        let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") else {
            return Ok(Arc::new(Self::default()));
        };
        Self::for_manifest_dir(FsPath::new(&manifest_dir), span)
    }

    /// Loads and caches `[package.metadata.bok]` for `manifest_dir`, checking
    /// file metadata so edits in long-lived proc-macro servers are never stale.
    pub(crate) fn for_manifest_dir(manifest_dir: &FsPath, span: Span) -> Result<Arc<Self>> {
        let cargo_path = manifest_dir.join("Cargo.toml");
        let cargo_stamp = file_stamp(&cargo_path);

        if let Ok(guard) = CACHE.lock()
            && let Some(entry) = guard.get(manifest_dir)
            && entry.cargo_stamp == cargo_stamp
        {
            let extra_matches = entry
                .extra_rel
                .as_ref()
                .is_none_or(|rel| file_stamp(&manifest_dir.join(rel)) == entry.extra_stamp);
            if extra_matches {
                return entry.outcome.clone().map_err(|msg| Error::new(span, msg));
            }
        }

        let (loaded, extra_rel, extra_stamp) = load_from_manifest_dir(manifest_dir, &cargo_path);
        let outcome = loaded.map(Arc::new);

        if let Ok(mut guard) = CACHE.lock() {
            guard.insert(
                manifest_dir.to_path_buf(),
                CachedConfig {
                    cargo_stamp,
                    extra_rel,
                    extra_stamp,
                    outcome: outcome.clone(),
                },
            );
        }

        outcome.map_err(|msg| Error::new(span, msg))
    }

    /// Emits a zero-runtime-cost `include_bytes!` rebuild hook when an external
    /// `config = "..."` file is referenced.
    pub(crate) fn dep_track(&self) -> TokenStream {
        self.config_file
            .as_deref()
            .map_or_else(TokenStream::new, emit_dep_track)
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
}

fn file_stamp(path: &FsPath) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    Some(FileStamp {
        len: meta.len(),
        modified: meta.modified().ok(),
    })
}

fn load_from_manifest_dir(
    manifest_dir: &FsPath,
    cargo_path: &FsPath,
) -> (
    StdResult<CrateConfig, String>,
    Option<String>,
    Option<FileStamp>,
) {
    let Ok(raw_cargo) = fs::read_to_string(cargo_path) else {
        return (Ok(CrateConfig::default()), None, None);
    };
    let config_rel = match extract_external_config_path(&raw_cargo) {
        Ok(rel) => rel,
        Err(err) => return (Err(err.to_string()), None, None),
    };
    let (external_raw, extra_stamp) = match &config_rel {
        Some(rel) => {
            let ext_path = manifest_dir.join(rel);
            // Stamp before reading so a concurrent edit never caches old
            // contents under the newer stamp.
            let stamp = file_stamp(&ext_path);
            match fs::read_to_string(&ext_path) {
                Ok(text) => (Some((rel.as_str(), text)), stamp),
                Err(err) => {
                    return (
                        Err(format!(
                            "cannot read `[package.metadata.bok]` config file `{rel}`: {err}"
                        )),
                        config_rel,
                        stamp,
                    );
                }
            }
        }
        None => (None, None),
    };
    let parsed = parse_crate_config_toml(
        &raw_cargo,
        external_raw
            .as_ref()
            .map(|(rel, text)| (*rel, text.as_str())),
        "Cargo.toml",
        Span::call_site(),
    )
    .map_err(|err| err.to_string());
    (parsed, config_rel, extra_stamp)
}
