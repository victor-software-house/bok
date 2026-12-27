//! Attribute parsing and validation for `#[derive(bok::Partial)]`.

use proc_macro2::{Span, TokenStream};
use quote::format_ident;
use syn::spanned::Spanned;
use syn::{
    Attribute, DeriveInput, Field, Ident, Path as RustPath, Result, Type, TypePath, Visibility,
    parse_str,
};

use crate::attr::atoms::{
    AffixAtom, CommonAtom, DefaultImplAtom, FieldSelectionAtom, PartialNestedAtom,
    PartialWrapOptionAtom, SuffixAtom,
};
use crate::attr::field_grammar::{FieldAttr, PartialFieldAttr};
use crate::attr::struct_grammar::{PartialStructAttr, StructAttr};
use crate::attr::{
    AttrSlot, DefaultImplMode, FieldMarkState, FieldSelection, PartialNestedMode, PrefixPolicy,
    WrapOptionMode, cfg_attrs, deprecated_attrs, parse_bok_attrs,
};
use crate::classify::option_inner;
use crate::config::CrateConfig;
use crate::defaults::naming;
use crate::error::MacroError;

/// Resolved struct-level settings for `#[derive(bok::Partial)]`.
pub(super) struct PartialStructOptions {
    pub(super) struct_name: Ident,
    pub(super) vis: Visibility,
    pub(super) prefix: String,
    pub(super) suffix: String,
    pub(super) selection: FieldSelection,
    pub(super) default_impl: DefaultImplMode,
    pub(super) wrap_option: WrapOptionMode,
    pub(super) derives: Vec<RustPath>,
    pub(super) extra_attrs: Vec<TokenStream>,
    pub(super) deprecated_attrs: Vec<Attribute>,
}

/// Resolved field projection on `Partial<Name>`.
pub(super) enum PartialFieldShape {
    /// Plain `T` field projected as `Option<T>`.
    Plain(Type),
    /// Original `Option<Inner>` kept flat as `Option<Inner>`.
    FlattenedOption(Type),
    /// Original `Option<Inner>` wrapped as `Option<Option<Inner>>`.
    WrappedOption(Type),
    /// Composite field projected as `Option<PartialChild>` with recursive
    /// merge.
    Nested(Type),
}

/// One non-skipped field on the generated `Partial<Name>` struct.
pub(super) struct PartialFieldSpec {
    pub(super) ident: Ident,
    pub(super) vis: Visibility,
    pub(super) shape: PartialFieldShape,
    pub(super) doc_attrs: Vec<Attribute>,
    pub(super) cfg_attrs: Vec<Attribute>,
    pub(super) deprecated_attrs: Vec<Attribute>,
    pub(super) extra_attrs: Vec<TokenStream>,
}

#[derive(Default)]
struct StructSlots {
    name: AttrSlot<Ident>,
    prefix: AttrSlot<PrefixPolicy>,
    suffix: AttrSlot<PrefixPolicy>,
    selection: AttrSlot<FieldSelection>,
    top_default_impl: AttrSlot<DefaultImplMode>,
    scoped_default_impl: AttrSlot<DefaultImplMode>,
    wrap_option: AttrSlot<WrapOptionMode>,
    top_vis: AttrSlot<Visibility>,
    scoped_vis: AttrSlot<Visibility>,
    derives: Vec<RustPath>,
    derive_span: Option<Span>,
    no_derive: AttrSlot<()>,
    extra_attrs: Vec<TokenStream>,
}

impl StructSlots {
    fn apply_scoped(&mut self, clauses: Vec<PartialStructAttr>) -> Result<()> {
        for clause in clauses {
            match clause {
                PartialStructAttr::Common(CommonAtom::Vis(val, span)) => {
                    self.scoped_vis.set(val, span, "vis")?;
                }
                PartialStructAttr::Common(CommonAtom::Crate(path, span)) => {
                    let _ = (path, span);
                }
                PartialStructAttr::Selection(FieldSelectionAtom(sel, span)) => {
                    self.selection.set(sel, span, "only/except")?;
                }
                PartialStructAttr::DefaultImpl(DefaultImplAtom(mode, span)) => {
                    self.scoped_default_impl
                        .set(mode, span, "default/no_default")?;
                }
                PartialStructAttr::Affix(AffixAtom(policy, span)) => {
                    self.prefix.set(policy, span, "prefix/no_prefix")?;
                }
                PartialStructAttr::Suffix(SuffixAtom(policy, span)) => {
                    self.suffix.set(policy, span, "suffix/no_suffix")?;
                }
                PartialStructAttr::WrapOption(PartialWrapOptionAtom(mode, span)) => {
                    self.wrap_option
                        .set(mode, span, "wrap_option/flatten_option")?;
                }
                PartialStructAttr::Name(ident, span) => self.name.set(ident, span, "name")?,
                PartialStructAttr::Derive(paths, span) => {
                    self.derive_span.get_or_insert(span);
                    self.derives.extend(paths);
                }
                PartialStructAttr::NoDerive(span) => self.no_derive.set_flag(span, "no_derive")?,
                PartialStructAttr::Attr(attrs) => self.extra_attrs.extend(attrs),
            }
        }
        Ok(())
    }

    fn apply_top_level(&mut self, clause: StructAttr) -> Result<()> {
        match clause {
            StructAttr::PartialScope(clauses) => self.apply_scoped(clauses),
            StructAttr::Common(CommonAtom::Vis(val, span)) => self.top_vis.set(val, span, "vis"),
            StructAttr::Common(CommonAtom::Crate(path, span)) => {
                let _ = (path, span);
                Ok(())
            }
            StructAttr::DefaultImpl(DefaultImplAtom(mode, span)) => {
                self.top_default_impl.set(mode, span, "default/no_default")
            }
            #[cfg(any(feature = "with", feature = "builder"))]
            StructAttr::Input(_) | StructAttr::Bool(_) | StructAttr::On(_) => Ok(()),
            #[cfg(any(
                feature = "with",
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            StructAttr::Const(_) => Ok(()),
            #[cfg(feature = "with")]
            StructAttr::Nested(_) | StructAttr::WithScope(_) => Ok(()),
            #[cfg(feature = "getter")]
            StructAttr::View(_) | StructAttr::Mut(_) | StructAttr::GetterScope(_) => Ok(()),
            #[cfg(feature = "builder")]
            StructAttr::Naming(_)
            | StructAttr::ToBuilder(_)
            | StructAttr::Overwrite(_)
            | StructAttr::Derive(_)
            | StructAttr::BuilderScope(_) => Ok(()),
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            StructAttr::Defaults(_) | StructAttr::DefaultsScope(_) => Ok(()),
            #[cfg(not(all(
                feature = "with",
                feature = "getter",
                feature = "builder",
                feature = "partial",
                any(feature = "defaults-toml", feature = "defaults-yaml")
            )))]
            StructAttr::Inactive => Ok(()),
        }
    }
}

/// Parses struct-level `#[bok(...)]` options layered over `config`.
pub(super) fn parse_struct_options(
    parsed: &DeriveInput,
    config: &CrateConfig,
) -> Result<PartialStructOptions> {
    let mut slots = StructSlots::default();
    for clause in parse_bok_attrs::<StructAttr>(&parsed.attrs)? {
        slots.apply_top_level(clause)?;
    }

    if let (Some(name_span), Some(_)) = (
        slots.name.span(),
        slots.prefix.span().or_else(|| slots.suffix.span()),
    ) {
        return Err(MacroError::Conflict {
            left: "name",
            right: "prefix/suffix",
            span: name_span,
        }
        .into());
    }
    if let (Some(span), Some(_)) = (slots.derive_span, slots.no_derive.span()) {
        return Err(MacroError::Conflict {
            left: "derive(...)",
            right: "no_derive",
            span,
        }
        .into());
    }

    let prefix_policy = slots
        .prefix
        .get()
        .unwrap_or(&PrefixPolicy::Default)
        .layer_over(&config.partial.prefix);
    let suffix_policy = slots
        .suffix
        .get()
        .unwrap_or(&PrefixPolicy::Default)
        .layer_over(&config.partial.suffix);
    let prefix = prefix_policy.resolve(naming::PARTIAL_PREFIX).to_owned();
    let suffix = suffix_policy.resolve("").to_owned();

    let struct_name = if let Some(explicit) = slots.name.get() {
        explicit.clone()
    } else {
        if prefix.is_empty() && suffix.is_empty() {
            return Err(MacroError::InvalidUsage {
                message: String::from(
                    "partial struct name would match the target struct with both `no_prefix` and no `suffix`",
                ),
                help: Some(
                    r#"set `#[bok(partial(name = "..."))]` or a non-empty `prefix`/`suffix`"#,
                ),
                span: parsed.ident.span(),
            }
            .into());
        }
        format_ident!(
            "{prefix}{}{suffix}",
            parsed.ident,
            span = parsed.ident.span()
        )
    };

    let mut derives = Vec::new();
    if !slots.no_derive.is_set() {
        for raw in &config.partial.derives {
            if let Ok(path) = parse_str::<RustPath>(raw) {
                derives.push(path);
            }
        }
    }
    derives.extend(slots.derives);

    Ok(PartialStructOptions {
        struct_name,
        vis: slots
            .scoped_vis
            .get()
            .or_else(|| slots.top_vis.get())
            .cloned()
            .unwrap_or_else(|| parsed.vis.clone()),
        prefix,
        suffix,
        selection: slots.selection.get().cloned().unwrap_or_default(),
        default_impl: slots
            .scoped_default_impl
            .get()
            .or_else(|| slots.top_default_impl.get())
            .copied()
            .or(config.partial.default_impl)
            .unwrap_or(DefaultImplMode::Emit),
        wrap_option: slots
            .wrap_option
            .get()
            .copied()
            .or(config.partial.wrap_option)
            .unwrap_or(WrapOptionMode::Flatten),
        derives,
        extra_attrs: slots.extra_attrs,
        deprecated_attrs: deprecated_attrs(&parsed.attrs),
    })
}

#[derive(Default)]
pub(super) struct PartialFieldSlots {
    pub(super) mark: FieldMarkState,
    skip: AttrSlot<()>,
    vis: AttrSlot<Visibility>,
    wrap_option: AttrSlot<WrapOptionMode>,
    nested: AttrSlot<PartialNestedMode>,
    extra_attrs: Vec<TokenStream>,
}

impl PartialFieldSlots {
    pub(super) fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut slots = Self::default();
        for clause in parse_bok_attrs::<FieldAttr>(attrs)? {
            slots.apply_top_level(clause)?;
        }
        Ok(slots)
    }

    pub(super) fn mark_state(&self) -> FieldMarkState {
        FieldMarkState {
            skip_span: self.skip.span(),
            ..self.mark
        }
    }

    pub(super) fn check_excluded_conflicts(&self) -> Result<()> {
        if let (Some(skip_span), Some(_)) = (self.skip.span(), self.nested.span()) {
            return Err(MacroError::Conflict {
                left: "skip",
                right: "nested",
                span: skip_span,
            }
            .into());
        }
        Ok(())
    }

    fn apply_scoped(&mut self, clauses: Vec<PartialFieldAttr>) -> Result<()> {
        for clause in clauses {
            match clause {
                PartialFieldAttr::Skip(span) => self.skip.set_flag(span, "skip")?,
                PartialFieldAttr::Vis(val, span) => {
                    self.vis.set(val, span, "vis")?;
                }
                PartialFieldAttr::WrapOption(PartialWrapOptionAtom(mode, span)) => {
                    self.wrap_option
                        .set(mode, span, "wrap_option/flatten_option")?;
                }
                PartialFieldAttr::Nested(PartialNestedAtom(mode, span)) => {
                    self.nested.set(mode, span, "nested")?;
                }
                PartialFieldAttr::Attr(attrs) => self.extra_attrs.extend(attrs),
            }
        }
        Ok(())
    }

    fn apply_top_level(&mut self, clause: FieldAttr) -> Result<()> {
        match clause {
            FieldAttr::PartialScope(clauses, span) => {
                self.mark.record_scope(&clauses, span);
                self.apply_scoped(clauses)
            }
            #[cfg(any(feature = "with", feature = "builder"))]
            FieldAttr::Input(_)
            | FieldAttr::Bool(_)
            | FieldAttr::Iter(_)
            | FieldAttr::TryInto(_)
            | FieldAttr::FromStr(_)
            | FieldAttr::Clone(_)
            | FieldAttr::Each(_) => Ok(()),
            #[cfg(any(
                feature = "with",
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            FieldAttr::Nested(_) | FieldAttr::Map(_, _) => Ok(()),
            #[cfg(feature = "with")]
            FieldAttr::NoNested(_) | FieldAttr::WithScope(_, _) => Ok(()),
            #[cfg(feature = "getter")]
            FieldAttr::View(_) | FieldAttr::Mut(_) | FieldAttr::GetterScope(_, _) => Ok(()),
            #[cfg(any(
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            FieldAttr::Default(_, _) => Ok(()),
            #[cfg(feature = "builder")]
            FieldAttr::Overwrite(_)
            | FieldAttr::DirectField(_, _)
            | FieldAttr::StartFn(_)
            | FieldAttr::Required(_)
            | FieldAttr::BuilderScope(_, _) => Ok(()),
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            FieldAttr::Key(_, _) | FieldAttr::Inline(_, _) | FieldAttr::DefaultsScope(_, _) => {
                Ok(())
            }
            #[cfg(not(all(
                feature = "with",
                feature = "getter",
                feature = "builder",
                feature = "partial",
                any(feature = "defaults-toml", feature = "defaults-yaml")
            )))]
            FieldAttr::Inactive => Ok(()),
        }
    }
}

/// Builds a [`PartialFieldSpec`] for an included field.
pub(super) fn build_field_spec(
    field: &Field,
    ident: Ident,
    slots: PartialFieldSlots,
    opts: &PartialStructOptions,
) -> Result<PartialFieldSpec> {
    let wrap_mode = slots.wrap_option.get().copied().unwrap_or(opts.wrap_option);

    let shape = match slots.nested.get() {
        Some(nested_mode) => {
            let nested_span = slots.nested.span().unwrap_or_else(|| field.ty.span());
            if slots.wrap_option.is_set() {
                return Err(MacroError::Conflict {
                    left: "nested",
                    right: "wrap_option/flatten_option",
                    span: nested_span,
                }
                .into());
            }
            if option_inner(&field.ty).is_some() {
                return Err(MacroError::InvalidUsage {
                    message: String::from(
                        "`#[bok(partial(nested))]` requires a non-`Option` composite field",
                    ),
                    help: Some("remove `nested` or unwrap the field type"),
                    span: nested_span,
                }
                .into());
            }
            let partial_ty = match nested_mode {
                PartialNestedMode::Auto => {
                    infer_nested_partial_ty(&field.ty, &opts.prefix, &opts.suffix, nested_span)?
                }
                PartialNestedMode::Custom(ty) => (**ty).clone(),
            };
            PartialFieldShape::Nested(partial_ty)
        }
        None => match (option_inner(&field.ty), wrap_mode) {
            (Some(inner), WrapOptionMode::Flatten) => {
                PartialFieldShape::FlattenedOption(inner.clone())
            }
            (Some(_), WrapOptionMode::Wrap) => PartialFieldShape::WrappedOption(field.ty.clone()),
            (None, _) => PartialFieldShape::Plain(field.ty.clone()),
        },
    };

    let doc_attrs = field
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("doc"))
        .cloned()
        .collect();

    Ok(PartialFieldSpec {
        ident,
        vis: slots
            .vis
            .get()
            .cloned()
            .unwrap_or_else(|| field.vis.clone()),
        shape,
        doc_attrs,
        cfg_attrs: cfg_attrs(&field.attrs),
        deprecated_attrs: deprecated_attrs(&field.attrs),
        extra_attrs: slots.extra_attrs,
    })
}

fn infer_nested_partial_ty(ty: &Type, prefix: &str, suffix: &str, span: Span) -> Result<Type> {
    let Type::Path(TypePath {
        qself: None,
        path,
        attrs,
    }) = ty
    else {
        return Err(MacroError::InvalidUsage {
            message: String::from(
                "cannot infer nested partial type name for a non-path field type",
            ),
            help: Some("pass an explicit type with `#[bok(partial(nested = PartialType))]`"),
            span,
        }
        .into());
    };
    let mut updated = path.clone();
    let Some(last) = updated.segments.last_mut() else {
        return Err(MacroError::InvalidUsage {
            message: String::from("cannot infer nested partial type name for empty path"),
            help: Some("pass an explicit type with `#[bok(partial(nested = PartialType))]`"),
            span,
        }
        .into());
    };
    last.ident = format_ident!("{prefix}{}{suffix}", last.ident, span = last.ident.span());
    Ok(Type::Path(TypePath {
        attrs: attrs.clone(),
        qself: None,
        path: updated,
    }))
}
