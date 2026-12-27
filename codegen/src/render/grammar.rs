//! Renders generated `bok-macros` grammar modules from `grammar.toml`.

mod atoms;
mod grammars;

use std::collections::BTreeMap;

use askama::Template;

use self::atoms::lower_atom;
use self::grammars::lower_grammar;
use super::render_template;
use crate::error::CodegenError;
use crate::schema::grammar::{GrammarModule, GrammarSchema};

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

/// How one keyword arm parses and builds its AST value.
/// All Rust syntax for bindings and constructors lives in Askama templates.
enum ArmLowering {
    /// Keyword with only `span`.
    UnitSpan,
    /// Value built inline with no input parsing.
    InlineExpr(String),
    /// Single parsed value, with optional `Box` or `span`.
    ParseSingle {
        expr: String,
        boxed: bool,
        with_span: bool,
    },
    /// Parsed `(value, span)` pair, with optional `Box`.
    ParseSpanned { expr: String, boxed: bool },
}

impl ArmLowering {
    fn uses_input(&self) -> bool {
        match self {
            Self::UnitSpan => false,
            Self::InlineExpr(expr)
            | Self::ParseSingle { expr, .. }
            | Self::ParseSpanned { expr, .. } => expr.contains("input"),
        }
    }

    fn uses_span(&self) -> bool {
        match self {
            Self::UnitSpan | Self::InlineExpr(_) => true,
            Self::ParseSingle {
                expr,
                boxed: _,
                with_span,
            } => *with_span || expr_uses_span(expr),
            Self::ParseSpanned { expr, boxed: _ } => expr_uses_span(expr),
        }
    }

    fn discard_expr(&self) -> Option<&str> {
        match self {
            Self::UnitSpan | Self::InlineExpr(_) => None,
            Self::ParseSingle { expr, .. } | Self::ParseSpanned { expr, .. } => {
                Some(unwrap_discard_expr(expr))
            }
        }
    }
}

/// Tuple fields for one generated enum variant.
enum VariantFieldsIr {
    SpanOnly,
    Single(String),
    Boxed(String),
    Spanned(String),
    BoxedSpanned(String),
    ScopeList(String),
    OptionalScopeList(String),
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
    variant: Option<String>,
    lowering: ArmLowering,
}

struct GroupedDiscardIr {
    keywords: Vec<String>,
    expr: String,
}

struct AtomSkipIr {
    fn_name: String,
    uses_span: bool,
    bare_keywords: Vec<String>,
    grouped_parse_arms: Vec<GroupedDiscardIr>,
}

struct AtomDefIr {
    name: String,
    doc: String,
    cfg_expr: String,
    copy: bool,
    shape: AtomShapeIr,
    uses_input: bool,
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
    fields: VariantFieldsIr,
    cfg_expr: Option<String>,
}

struct ScopeArmIr {
    keyword: String,
    variant: String,
    inner: String,
    allow_bare: bool,
    owner_cfg_expr: Option<String>,
}

struct AtomRefIr {
    atom: String,
    skip_fn: String,
    variant: String,
    keywords: Vec<String>,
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
    variant: String,
    lowering: ArmLowering,
    owner_cfg_expr: Option<String>,
    fallibility: Fallibility,
}

/// How a helper binds its `span` arg.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SpanBinding {
    /// Unused (`_span`).
    Unused,
    /// Always used (`span`).
    Used,
    /// Used only inside `#[cfg(...)]` arms (`span` plus `let _ = span;`).
    Guarded,
}

impl SpanBinding {
    const fn is_used(self) -> bool {
        matches!(self, Self::Used | Self::Guarded)
    }

    const fn needs_guard(self) -> bool {
        matches!(self, Self::Guarded)
    }
}

/// How a helper binds its `input` arg.
#[derive(Clone, Copy, PartialEq, Eq)]
enum InputBinding {
    Unused,
    Used,
}

impl InputBinding {
    const fn is_used(self) -> bool {
        matches!(self, Self::Used)
    }
}

struct ExtraChunkIr {
    index: usize,
    active_span: SpanBinding,
    active_input: InputBinding,
    placeholder_span: SpanBinding,
    placeholder_input: InputBinding,
    fallibility: Fallibility,
    arms: Vec<ExtraArmIr>,
    placeholder_bare_keywords: Vec<String>,
    placeholder_grouped_arms: Vec<GroupedDiscardIr>,
}

impl ExtraChunkIr {
    const fn is_fallible(&self) -> bool {
        self.fallibility.is_fallible()
    }
}

struct UnscopedRejectIr {
    keywords: Vec<String>,
    help: String,
}

impl UnscopedRejectIr {
    fn help_has_quotes(&self) -> bool {
        self.help.contains('"')
    }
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
    scopes_use_span: bool,
    atom_chunks: Vec<AtomChunkIr>,
    extra_chunks: Vec<ExtraChunkIr>,
    reject_nested_scopes: Vec<String>,
    reject_ambiguous_builder_affix: bool,
    reject_struct_only: Vec<String>,
    reject_unscoped: Vec<UnscopedRejectIr>,
}

impl GrammarIr {
    fn has_active_rejections(&self) -> bool {
        !self.reject_unscoped.is_empty()
            || self.reject_ambiguous_builder_affix
            || !self.reject_struct_only.is_empty()
            || !self.reject_nested_scopes.is_empty()
    }

    fn has_placeholder_rejections(&self) -> bool {
        self.reject_ambiguous_builder_affix || !self.reject_nested_scopes.is_empty()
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

/// Renders each grammar module keyed by repo path.
pub(crate) fn render_grammars(
    schema: &GrammarSchema,
) -> Result<BTreeMap<String, String>, CodegenError> {
    let mut atom_by_name = BTreeMap::new();
    let mut atom_fallibility = BTreeMap::new();
    let mut atom_irs = Vec::with_capacity(schema.atoms.len());
    for atom in &schema.atoms {
        if atom_by_name.insert(atom.name.as_str(), atom).is_some() {
            return Err(CodegenError::DuplicateEntry {
                category: "atom",
                name: atom.name.clone(),
                context: String::from("grammar.toml"),
            });
        }
        let ir = lower_atom(atom, &schema.cfgs)?;
        atom_fallibility.insert(atom.name.as_str(), ir.fallibility);
        atom_irs.push(ir);
    }

    let mut by_module: BTreeMap<GrammarModule, Vec<GrammarIr>> = BTreeMap::new();
    for grammar in &schema.grammars {
        let ir = lower_grammar(grammar, &atom_by_name, &atom_fallibility, &schema.cfgs)?;
        by_module.entry(grammar.module).or_default().push(ir);
    }

    let mut outputs = BTreeMap::new();
    let atoms_src = render_template("atoms.rs.j2", AtomsTemplate { atoms: atom_irs })?;
    outputs.insert(
        String::from("crates/macros/src/syntax/attr/generated/atoms.rs"),
        atoms_src,
    );

    for (module, grammars) in by_module {
        let rendered = render_module(module, grammars)?;
        let stem = module.file_stem();
        outputs.insert(
            format!("crates/macros/src/syntax/attr/generated/{stem}.rs"),
            rendered,
        );
    }

    Ok(outputs)
}

fn render_module(module: GrammarModule, grammars: Vec<GrammarIr>) -> Result<String, CodegenError> {
    match module {
        GrammarModule::StructGrammar => {
            render_template("struct_grammar.rs.j2", StructGrammarTemplate { grammars })
        }
        GrammarModule::FieldGrammar => {
            render_template("field_grammar.rs.j2", FieldGrammarTemplate { grammars })
        }
        GrammarModule::EnumGrammar => {
            render_template("enum_grammar.rs.j2", EnumGrammarTemplate { grammars })
        }
        GrammarModule::SubGrammars => {
            render_template("sub_grammars.rs.j2", SubGrammarsTemplate { grammars })
        }
    }
}

fn resolve_cfg(
    cfgs: &BTreeMap<String, String>,
    key: &str,
    context: &'static str,
    owner: &str,
) -> Result<String, CodegenError> {
    cfgs.get(key)
        .cloned()
        .ok_or_else(|| CodegenError::UnknownCfg {
            cfg: key.to_owned(),
            context,
            owner: owner.to_owned(),
        })
}

fn expr_uses_span(code: &str) -> bool {
    code.contains("(span)") || code.contains("(span,") || code.contains(", span)")
}

fn unwrap_discard_expr(expr: &str) -> &str {
    expr.strip_prefix("PrefixPolicy::Custom(")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(expr)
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
