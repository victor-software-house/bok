//! Serde schema structs for `codegen/schema/grammar.toml`.

use std::collections::BTreeMap;

use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrammarSchema {
    pub(crate) cfgs: BTreeMap<String, String>,
    pub(crate) atoms: Vec<AtomSchema>,
    pub(crate) grammars: Vec<GrammarDefSchema>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AtomSchema {
    pub(crate) name: String,
    pub(crate) doc: String,
    pub(crate) cfg: String,
    pub(crate) shape: String,
    pub(crate) inner_ty: Option<String>,
    #[serde(default)]
    pub(crate) copy: bool,
    pub(crate) variants: Vec<AtomVariantSchema>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AtomVariantSchema {
    pub(crate) keyword: String,
    pub(crate) variant: Option<String>,
    pub(crate) payload: Option<String>,
    pub(crate) parse: Option<String>,
    pub(crate) expr: Option<String>,
    #[serde(default)]
    pub(crate) returns_span: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrammarDefSchema {
    pub(crate) name: String,
    pub(crate) doc: String,
    pub(crate) module: String,
    pub(crate) cfg: String,
    pub(crate) owner: Option<String>,
    pub(crate) target: String,
    #[serde(default)]
    pub(crate) scopes: Vec<ScopeEntrySchema>,
    #[serde(default)]
    pub(crate) atoms: Vec<AtomRefSchema>,
    #[serde(default)]
    pub(crate) extras: Vec<ExtraEntrySchema>,
    #[serde(default)]
    pub(crate) reject_nested_scopes: Vec<String>,
    #[serde(default)]
    pub(crate) reject_ambiguous_builder_affix: bool,
    #[serde(default)]
    pub(crate) reject_struct_only: Vec<String>,
    #[serde(default)]
    pub(crate) reject_unscoped_affixes: Vec<UnscopedAffixSchema>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScopeEntrySchema {
    pub(crate) keyword: String,
    pub(crate) variant: String,
    pub(crate) inner: String,
    pub(crate) owner: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AtomRefSchema {
    pub(crate) variant: String,
    pub(crate) atom: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExtraEntrySchema {
    pub(crate) keyword: String,
    pub(crate) variant: String,
    pub(crate) payload: Option<String>,
    pub(crate) parse: Option<String>,
    #[serde(default)]
    pub(crate) no_span: bool,
    #[serde(default)]
    pub(crate) returns_span: bool,
    #[serde(default)]
    pub(crate) boxed: bool,
    pub(crate) owner: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UnscopedAffixSchema {
    pub(crate) keywords: Vec<String>,
    pub(crate) help: String,
}
