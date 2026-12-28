//! Lowers `grammar.toml` and emits `bok-macros` grammar modules with `quote!`.

mod atoms;
mod emit_atoms;
mod emit_grammars;
mod emit_placeholder;
mod grammars;
mod preamble;

use std::collections::BTreeMap;

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use self::atoms::lower_atom;
use self::emit_atoms::emit_atoms;
use self::emit_grammars::emit_grammar_module;
use self::grammars::lower_grammar;
use crate::error::CodegenError;
use crate::schema::grammar::{GrammarModule, GrammarSchema};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fallibility {
    Infallible,
    Fallible,
}

impl Fallibility {
    fn from_expr(expr: &str) -> Self {
        if expr.contains('?') { Self::Fallible } else { Self::Infallible }
    }

    const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Fallible, _) | (_, Self::Fallible) => Self::Fallible,
            (Self::Infallible, Self::Infallible) => Self::Infallible,
        }
    }

    fn opt_ret_ty(self) -> TokenStream {
        match self {
            Self::Fallible => quote! { Result<Option<Self>> },
            Self::Infallible => quote! { Option<Self> },
        }
    }

    fn bool_ret_ty(self) -> TokenStream {
        match self {
            Self::Fallible => quote! { Result<bool> },
            Self::Infallible => quote! { bool },
        }
    }

    fn try_op(self) -> Option<TokenStream> {
        match self {
            Self::Fallible => Some(quote! { ? }),
            Self::Infallible => None,
        }
    }

    fn wrap_ok(self, expr: &TokenStream) -> TokenStream {
        match self {
            Self::Fallible => quote! { Ok(#expr) },
            Self::Infallible => expr.clone(),
        }
    }

    fn wrap_some(self, expr: &TokenStream) -> TokenStream {
        match self {
            Self::Fallible => quote! { Ok(Some(#expr)) },
            Self::Infallible => quote! { Some(#expr) },
        }
    }

    fn wrap_none(self) -> TokenStream {
        match self {
            Self::Fallible => quote! { Ok(None) },
            Self::Infallible => quote! { None },
        }
    }

    fn wrap_bool(self, val: &TokenStream) -> TokenStream {
        match self {
            Self::Fallible => quote! { Ok(#val) },
            Self::Infallible => val.clone(),
        }
    }
}

/// How one keyword arm parses and builds its AST value.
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
            | Self::ParseSingle {
                expr,
                boxed: _,
                with_span: _,
            }
            | Self::ParseSpanned { expr, boxed: _ } => expr.contains("input"),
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
            Self::ParseSingle {
                expr,
                boxed: _,
                with_span: _,
            }
            | Self::ParseSpanned { expr, boxed: _ } => Some(unwrap_discard_expr(expr)),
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
    span_binding: SpanBinding,
    bare_keywords: Vec<String>,
    grouped_parse_arms: Vec<GroupedDiscardIr>,
}

struct AtomDefIr {
    name: String,
    doc: String,
    cfg_expr: String,
    copy: bool,
    shape: AtomShapeIr,
    input_binding: InputBinding,
    fallibility: Fallibility,
    parse_arms: Vec<AtomArmIr>,
    skip: Option<AtomSkipIr>,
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

struct AtomChunkIr {
    index: usize,
    fallibility: Fallibility,
    refs: Vec<AtomRefIr>,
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
    fn ident(self) -> Ident {
        match self {
            Self::Unused => format_ident!("_span"),
            Self::Used | Self::Guarded => format_ident!("span"),
        }
    }

    fn guard_stmt(self) -> Option<TokenStream> {
        match self {
            Self::Guarded => Some(quote! { let _ = span; }),
            Self::Unused | Self::Used => None,
        }
    }
}

/// How a helper binds its `input` arg.
#[derive(Clone, Copy, PartialEq, Eq)]
enum InputBinding {
    Unused,
    Used,
}

impl InputBinding {
    fn ident(self) -> Ident {
        match self {
            Self::Unused => format_ident!("_input"),
            Self::Used => format_ident!("input"),
        }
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

struct UnscopedRejectIr {
    keywords: Vec<String>,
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
    scopes_span: SpanBinding,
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

/// Emits each grammar module keyed by repo-relative path.
pub(crate) fn render_grammars(
    schema: &GrammarSchema,
) -> Result<BTreeMap<String, TokenStream>, CodegenError> {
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
    outputs.insert(
        String::from("crates/macros/src/syntax/attr/generated/atoms.rs"),
        emit_atoms(&atom_irs)?,
    );

    for (module, grammars) in by_module {
        let stem = module.file_stem();
        outputs.insert(
            format!("crates/macros/src/syntax/attr/generated/{stem}.rs"),
            emit_grammar_module(module, &grammars)?,
        );
    }

    Ok(outputs)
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
