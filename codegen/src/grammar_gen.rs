//! Loads `codegen/schema/grammar.toml`, checks keyword names, and writes the
//! generated attribute modules from `codegen/templates/`.

mod atoms;
mod grammars;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use askama::Template;

use self::atoms::lower_atom;
use self::grammars::lower_grammar;
use crate::error::CodegenError;
use crate::grammar_schema::GrammarSchema;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fallibility {
    Infallible,
    Fallible,
}

impl Fallibility {
    const fn is_fallible(self) -> bool {
        matches!(self, Self::Fallible)
    }

    fn from_expr(expr: &str) -> Self {
        if expr.contains('?') { Self::Fallible } else { Self::Infallible }
    }

    const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Fallible, _) | (_, Self::Fallible) => Self::Fallible,
            (Self::Infallible, Self::Infallible) => Self::Infallible,
        }
    }
}

enum AtomShapeIr {
    Wrapper { inner_ty: String },
    Enum { variants: Vec<AtomEnumVariantIr> },
}

struct AtomEnumVariantIr {
    name: String,
    payload: Option<String>,
}

struct AtomArmIr {
    keyword: String,
    parse_stmt: Option<String>,
    construct_expr: String,
}

struct GroupedDiscardIr {
    pattern: String,
    discard_stmt: String,
}

struct AtomSkipIr {
    fn_name: String,
    span_param: &'static str,
    bare_pattern: Option<String>,
    grouped_parse_arms: Vec<GroupedDiscardIr>,
}

struct AtomDefIr {
    name: String,
    doc: String,
    cfg_expr: String,
    derive_attr: &'static str,
    shape: AtomShapeIr,
    input_param: &'static str,
    fallibility: Fallibility,
    parse_arms: Vec<AtomArmIr>,
    skip: Option<AtomSkipIr>,
}

impl AtomDefIr {
    const fn is_fallible(&self) -> bool {
        self.fallibility.is_fallible()
    }
}

struct GrammarVariantIr {
    name: String,
    ty: String,
    cfg_expr: Option<String>,
}

struct ScopeArmIr {
    keyword: String,
    parse_expr: String,
    construct_expr: String,
    owner_cfg_expr: Option<String>,
}

struct AtomRefIr {
    atom: String,
    skip_fn: String,
    variant: String,
    kw_pattern: String,
    item_cfg_expr: Option<String>,
    atom_cfg_expr: String,
    always_active: bool,
    fallibility: Fallibility,
}

impl AtomRefIr {
    const fn is_fallible(&self) -> bool {
        self.fallibility.is_fallible()
    }
}

struct AtomChunkIr {
    index: usize,
    fallibility: Fallibility,
    refs: Vec<AtomRefIr>,
}

impl AtomChunkIr {
    const fn is_fallible(&self) -> bool {
        self.fallibility.is_fallible()
    }
}

struct ExtraArmIr {
    keyword: String,
    parse_stmt: Option<String>,
    discard_stmt: Option<String>,
    construct_expr: String,
    owner_cfg_expr: Option<String>,
    fallibility: Fallibility,
}

struct ExtraChunkIr {
    index: usize,
    span_param: &'static str,
    input_param: &'static str,
    needs_span_guard: bool,
    placeholder_span_param: &'static str,
    placeholder_input_param: &'static str,
    fallibility: Fallibility,
    arms: Vec<ExtraArmIr>,
    placeholder_bare_pattern: Option<String>,
    placeholder_grouped_arms: Vec<GroupedDiscardIr>,
}

impl ExtraChunkIr {
    const fn is_fallible(&self) -> bool {
        self.fallibility.is_fallible()
    }
}

struct UnscopedRejectIr {
    pattern: String,
    help: String,
}

struct GrammarIr {
    name: String,
    doc: String,
    const_name: String,
    cfg_expr: String,
    narrow_owner_cfg: Option<String>,
    inactive_cfg: Option<String>,
    target_lit: String,
    expected_keywords: Vec<String>,
    variants: Vec<GrammarVariantIr>,
    scopes: Vec<ScopeArmIr>,
    atom_chunks: Vec<AtomChunkIr>,
    extra_chunks: Vec<ExtraChunkIr>,
    reject_nested_pattern: Option<String>,
    reject_ambiguous_builder_affix: bool,
    reject_struct_only_pattern: Option<String>,
    reject_unscoped: Vec<UnscopedRejectIr>,
}

impl GrammarIr {
    fn has_active_rejections(&self) -> bool {
        !self.reject_unscoped.is_empty()
            || self.reject_ambiguous_builder_affix
            || self.reject_struct_only_pattern.is_some()
            || self.reject_nested_pattern.is_some()
    }

    fn has_placeholder_rejections(&self) -> bool {
        self.reject_ambiguous_builder_affix || self.reject_nested_pattern.is_some()
    }
}

#[derive(Template)]
#[template(path = "atoms.rs.j2", escape = "none")]
struct AtomsTemplate {
    atoms: Vec<AtomDefIr>,
}

#[derive(Template)]
#[template(path = "struct_grammar.rs.j2", escape = "none")]
struct StructGrammarTemplate {
    grammars: Vec<GrammarIr>,
}

#[derive(Template)]
#[template(path = "field_grammar.rs.j2", escape = "none")]
struct FieldGrammarTemplate {
    grammars: Vec<GrammarIr>,
}

#[derive(Template)]
#[template(path = "enum_grammar.rs.j2", escape = "none")]
struct EnumGrammarTemplate {
    grammars: Vec<GrammarIr>,
}

#[derive(Template)]
#[template(path = "sub_grammars.rs.j2", escape = "none")]
struct SubGrammarsTemplate {
    grammars: Vec<GrammarIr>,
}

/// Loads `codegen/schema/grammar.toml`.
pub(crate) fn load_grammar_schema(path: &Path) -> Result<GrammarSchema, CodegenError> {
    let raw = fs::read_to_string(path).map_err(|source| CodegenError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    toml::from_str(&raw).map_err(|source| CodegenError::ParseSchema {
        path: path.to_path_buf(),
        source,
    })
}

/// Renders all generated grammar modules keyed by path relative to repo root.
pub(crate) fn render_grammars(
    schema: &GrammarSchema,
) -> Result<BTreeMap<String, String>, CodegenError> {
    let mut atom_by_name = BTreeMap::new();
    let mut atom_fallibility = BTreeMap::new();
    let mut atom_irs = Vec::with_capacity(schema.atoms.len());
    for atom in &schema.atoms {
        if atom_by_name.insert(atom.name.as_str(), atom).is_some() {
            return Err(CodegenError::InvalidSchema(format!(
                "duplicate atom `{}` in grammar.toml",
                atom.name
            )));
        }
        let ir = lower_atom(atom, &schema.cfgs)?;
        atom_fallibility.insert(atom.name.as_str(), ir.fallibility);
        atom_irs.push(ir);
    }

    let mut by_module: BTreeMap<String, Vec<GrammarIr>> = BTreeMap::new();
    for grammar in &schema.grammars {
        let ir = lower_grammar(grammar, &atom_by_name, &atom_fallibility, &schema.cfgs)?;
        by_module
            .entry(grammar.module.clone())
            .or_default()
            .push(ir);
    }

    let mut outputs = BTreeMap::new();
    let atoms_src =
        AtomsTemplate { atoms: atom_irs }
            .render()
            .map_err(|err| CodegenError::Render {
                template: "atoms.rs.j2",
                detail: err.to_string(),
            })?;
    outputs.insert(
        String::from("crates/macros/src/syntax/attr/generated/atoms.rs"),
        atoms_src,
    );

    for (module, grammars) in by_module {
        let rendered = render_module(&module, grammars)?;
        outputs.insert(
            format!("crates/macros/src/syntax/attr/generated/{module}.rs"),
            rendered,
        );
    }

    Ok(outputs)
}

fn render_module(module: &str, grammars: Vec<GrammarIr>) -> Result<String, CodegenError> {
    match module {
        "struct_grammar" => {
            StructGrammarTemplate { grammars }
                .render()
                .map_err(|err| CodegenError::Render {
                    template: "struct_grammar.rs.j2",
                    detail: err.to_string(),
                })
        }
        "field_grammar" => {
            FieldGrammarTemplate { grammars }
                .render()
                .map_err(|err| CodegenError::Render {
                    template: "field_grammar.rs.j2",
                    detail: err.to_string(),
                })
        }
        "enum_grammar" => {
            EnumGrammarTemplate { grammars }
                .render()
                .map_err(|err| CodegenError::Render {
                    template: "enum_grammar.rs.j2",
                    detail: err.to_string(),
                })
        }
        "sub_grammars" => {
            SubGrammarsTemplate { grammars }
                .render()
                .map_err(|err| CodegenError::Render {
                    template: "sub_grammars.rs.j2",
                    detail: err.to_string(),
                })
        }
        other => Err(CodegenError::InvalidSchema(format!(
            "unsupported grammar module `{other}`"
        ))),
    }
}

fn resolve_cfg(cfgs: &BTreeMap<String, String>, key: &str) -> Result<String, CodegenError> {
    cfgs.get(key)
        .cloned()
        .ok_or_else(|| CodegenError::InvalidSchema(format!("unknown cfg alias `{key}`")))
}

fn uses_input_param(code: &str) -> bool {
    code.contains("input")
}

fn uses_span_arg(code: &str) -> bool {
    code.contains("(span)") || code.contains("(span,") || code.contains(", span)")
}

fn opt_str_pattern(items: &[String]) -> Option<String> {
    (!items.is_empty()).then(|| join_str_patterns(items))
}

fn join_str_patterns(items: &[String]) -> String {
    items
        .iter()
        .map(|item| format!(r#""{item}""#))
        .collect::<Vec<_>>()
        .join(" | ")
}

fn to_screaming_snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (idx, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() && idx > 0 {
            out.push('_');
        }
        out.push(ch.to_ascii_uppercase());
    }
    out
}

fn to_lower_snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (idx, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() && idx > 0 {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}
