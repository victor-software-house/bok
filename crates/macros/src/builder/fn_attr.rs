//! Free-function dispatch and shared helpers for `#[bok::builder]`.

mod call_fn;
mod elide;
mod impl_block;
mod opts;
mod rewrite;

use proc_macro2::TokenStream;
use quote::format_ident;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, Error, FnArg, Ident, Item, ItemFn, Pat, PatIdent, Result, Signature, Token, Type,
    Visibility, parse2,
};

use self::elide::LifetimeElider;
use self::impl_block::expand_impl_block;
use self::opts::parse_fn_builder_opts;
use self::rewrite::{ImplTraitDesugarer, replace_self_in_ty};
use super::emit::emit_builder;
use super::spec::{
    BuilderFieldSpec, BuilderNameTracker, BuilderSpec, BuilderTarget, FreeFnTarget,
    StartFnFieldSpec, build_field_spec, build_start_fn_spec, resolve_crate_path,
};
use crate::attr::{
    ConstMode, DefaultImplMode, FieldInclusion, FieldOptions, ParamMut, StructOptions, raw_stem,
};
use crate::case::{to_pascal_case, to_snake_case};
use crate::config::CrateConfig;
use crate::defaults::naming;
use crate::error::{MacroError, combine_error};

/// Expands `#[bok::builder(...)]` on a free function or `impl` block.
pub(crate) fn expand_attr_with_config(
    attr: TokenStream,
    item: TokenStream,
    config: &CrateConfig,
) -> Result<TokenStream> {
    let base_opts = parse_fn_builder_opts(attr, config)?;
    let parsed: Item = parse2(item)?;

    match parsed {
        Item::Fn(item_fn) => expand_free_fn(&item_fn, &base_opts, config),
        Item::Impl(item_impl) => expand_impl_block(item_impl, &base_opts, config),
        Item::Struct(item_struct) => Err(MacroError::InvalidUsage {
            message: String::from(
                "use `#[derive(bok::Builder)]` on structs; `#[bok::builder]` is for functions and `impl` blocks",
            ),
            help: None,
            span: item_struct.ident.span(),
        }
        .into()),
        other @ (Item::Const(_)
        | Item::Enum(_)
        | Item::ExternCrate(_)
        | Item::ForeignMod(_)
        | Item::Macro(_)
        | Item::Mod(_)
        | Item::Static(_)
        | Item::Trait(_)
        | Item::TraitAlias(_)
        | Item::Type(_)
        | Item::Union(_)
        | Item::Use(_)
        | Item::Verbatim(_)
        | _) => Err(MacroError::InvalidUsage {
            message: String::from(
                "`#[bok::builder]` only supports free functions and `impl` blocks",
            ),
            help: None,
            span: other.span(),
        }
        .into()),
    }
}

pub(super) fn validate_sig(sig: &Signature, opts: &StructOptions) -> Result<()> {
    if (sig.constness.is_some() || opts.const_mode.is_const()) && sig.asyncness.is_some() {
        return Err(Error::new(
            sig.ident.span(),
            "`#[bok::builder]` cannot combine `const` and `async`",
        ));
    }
    if opts.into_future.is_some() && sig.asyncness.is_none() {
        return Err(Error::new(
            sig.ident.span(),
            "`#[bok(into_future)]` requires an `async fn`",
        ));
    }
    if let Some(abi) = &sig.abi {
        return Err(Error::new(
            abi.span(),
            "`#[bok::builder]` does not support `extern` functions",
        ));
    }
    if let Some(variadic) = &sig.variadic {
        return Err(Error::new(
            variadic.span(),
            "`#[bok::builder]` does not support variadic functions",
        ));
    }
    Ok(())
}

fn expand_free_fn(
    item_fn: &ItemFn,
    base_opts: &StructOptions,
    config: &CrateConfig,
) -> Result<TokenStream> {
    validate_sig(&item_fn.sig, base_opts)?;
    let mut opts = base_opts.clone();
    if item_fn.sig.constness.is_some() {
        opts.const_mode = ConstMode::Const;
    }

    let fn_ident = &item_fn.sig.ident;
    let span = fn_ident.span();
    let vis = opts.vis.clone().unwrap_or_else(|| item_fn.vis.clone());
    let fn_stem = raw_stem(fn_ident);

    let builder_name = opts.builder_name.clone().unwrap_or_else(|| {
        format_ident!(
            "{}{}",
            to_pascal_case(&fn_stem),
            naming::BUILDER_SUFFIX,
            span = span
        )
    });
    let state_mod = opts.state_mod.clone().unwrap_or_else(|| {
        format_ident!(
            "{}{}",
            to_snake_case(&fn_stem),
            naming::STATE_MOD_SUFFIX,
            span = span
        )
    });
    let start_fn = opts.start_fn.clone().unwrap_or_else(|| fn_ident.clone());
    let finish_fn = opts
        .finish_fn
        .clone()
        .unwrap_or_else(|| Ident::new(naming::FN_FINISH_FN, span));
    let crate_path = resolve_crate_path(&opts)?;

    let mut generics = item_fn.sig.generics.clone();
    let mut desugarer = ImplTraitDesugarer::new(&[&generics]);
    let mut elider = LifetimeElider::new(&[&generics]);
    let (start_fn_fields, fields, _desugared_tys) = collect_fn_params(
        &item_fn.sig.inputs,
        None,
        &opts,
        &vis,
        &mut elider,
        &mut desugarer,
    )?;

    let mut return_ty = item_fn.sig.output.clone();
    elider.bind_return_ty(&mut return_ty, None);
    elider.prepend_synthetic(&mut generics);
    desugarer.insert_into(&mut generics);

    let attrs = extract_fn_attrs(&item_fn.attrs);
    let spec = BuilderSpec {
        target: BuilderTarget::FreeFn(Box::new(FreeFnTarget {
            fn_name: fn_ident.clone(),
            asyncness: item_fn.sig.asyncness,
            safety: item_fn.sig.safety.clone(),
            return_ty,
            must_use: attrs.must_use,
            start_attrs: attrs.start_attrs,
            call_attrs: attrs.call_attrs,
            body_attrs: attrs.body_attrs,
            body_stmts: item_fn.block.stmts.clone(),
            fn_docs: attrs.docs,
        })),
        builder_name,
        state_mod,
        start_fn,
        finish_fn,
        setter_prefix: opts.prefix,
        getter_prefix: opts.builder_getter_prefix,
        vis,
        cfg_attrs: attrs.cfg_attrs,
        deprecated_attrs: attrs.deprecated_attrs,
        generics,
        crate_path,
        const_mode: opts.const_mode,
        default_impl: DefaultImplMode::Omit,
        builder_derives: opts.builder_derives,
        into_future: opts.into_future,
        extra_copy: config.copy_idents.clone(),
        dep_track: config.dep_track(),
        start_fn_fields,
        direct_fields: Vec::new(),
        fields,
    };
    spec.validate_const_and_defaults()?;
    spec.validate_method_collisions()?;

    emit_builder(&spec)
}

type CollectedFnParams = (Vec<StartFnFieldSpec>, Vec<BuilderFieldSpec>, Vec<Type>);

fn collect_fn_params(
    inputs: &Punctuated<FnArg, Token![,]>,
    self_ty: Option<&Type>,
    opts: &StructOptions,
    default_vis: &Visibility,
    elider: &mut LifetimeElider,
    desugarer: &mut ImplTraitDesugarer,
) -> Result<CollectedFnParams> {
    let mut names = BuilderNameTracker::default();
    let mut start_fn_fields = Vec::new();
    let mut fields = Vec::new();
    let mut desugared_tys = Vec::new();
    let mut errors: Option<Error> = None;
    let mut param_index = 0_usize;

    for input in inputs {
        let FnArg::Typed(pat_ty) = input else {
            continue;
        };
        let cur_index = param_index;
        param_index += 1;

        let field_opts = match FieldOptions::parse_fn_param(&pat_ty.attrs) {
            Ok(parsed) => parsed,
            Err(err) => {
                combine_error(&mut errors, err);
                continue;
            }
        };
        if let Some(field_span) = field_opts.builder_field.span() {
            combine_error(
                &mut errors,
                MacroError::InvalidUsage {
                    message: String::from(
                        "`#[bok(field)]` is only supported on `#[derive(Builder)]` structs",
                    ),
                    help: None,
                    span: field_span,
                }
                .into(),
            );
            continue;
        }
        let (ident, custom_pat, is_mut) =
            match resolve_param_pat(&pat_ty.pat, &field_opts, cur_index) {
                Ok(resolved) => resolved,
                Err(err) => {
                    combine_error(&mut errors, err);
                    continue;
                }
            };

        let mut raw_ty = (*pat_ty.ty).clone();
        desugarer.desugar_ty(&mut raw_ty);
        desugared_tys.push(raw_ty.clone());

        let mut ty = raw_ty;
        if let Some(concrete_self) = self_ty {
            replace_self_in_ty(&mut ty, concrete_self);
        }
        elider.elide_input_ty(&mut ty);

        if field_opts.start_fn.is_set() {
            start_fn_fields.push(build_start_fn_spec(
                &ident,
                custom_pat,
                cur_index,
                is_mut,
                &ty,
                &pat_ty.attrs,
                opts,
                &field_opts,
                default_vis,
                &mut names,
            ));
            continue;
        }
        match build_field_spec(
            &ident,
            custom_pat,
            cur_index,
            is_mut,
            &ty,
            &pat_ty.attrs,
            opts,
            &field_opts,
            FieldInclusion::Included,
            default_vis,
            &mut names,
        ) {
            Ok(spec) => fields.push(spec),
            Err(err) => combine_error(&mut errors, err),
        }
    }

    if let Some(err) = errors {
        return Err(err);
    }
    Ok((start_fn_fields, fields, desugared_tys))
}

fn resolve_param_pat(
    pat: &Pat,
    field_opts: &FieldOptions,
    index: usize,
) -> Result<(Ident, Option<Pat>, ParamMut)> {
    match pat {
        Pat::Ident(PatIdent {
            attrs: _,
            by_ref: None,
            mutability,
            ident,
            subpat: None,
        }) => {
            let param_mut =
                if mutability.is_some() { ParamMut::Mutable } else { ParamMut::Immutable };
            Ok((ident.clone(), None, param_mut))
        }
        Pat::Wild(wild) => {
            match (
                field_opts.rename.pair(),
                field_opts.skip.is_set() || field_opts.default.is_set(),
            ) {
                (Some((renamed, span)), _) => {
                    let ident = Ident::new(renamed, span);
                    Ok((ident, Some(pat.clone()), ParamMut::Immutable))
                }
                (None, true) => {
                    let ident = format_ident!("__bok_wild_{index}", span = wild.span());
                    Ok((ident, Some(pat.clone()), ParamMut::Immutable))
                }
                (None, false) => Err(MacroError::InvalidUsage {
                    message: String::from(
                        r#"wildcard `_` parameter in `#[bok::builder]` requires `#[bok(rename = "...")]`, `#[bok(skip)]`, or `#[bok(default)]`"#,
                    ),
                    help: None,
                    span: wild.span(),
                }
                .into()),
            }
        }
        other @ (Pat::Const(_)
        | Pat::Guard(_)
        | Pat::Ident(_)
        | Pat::Lit(_)
        | Pat::Macro(_)
        | Pat::Or(_)
        | Pat::Paren(_)
        | Pat::Path(_)
        | Pat::Range(_)
        | Pat::Reference(_)
        | Pat::Rest(_)
        | Pat::Slice(_)
        | Pat::Struct(_)
        | Pat::Tuple(_)
        | Pat::TupleStruct(_)
        | Pat::Type(_)
        | Pat::Verbatim(_)
        | _) => {
            if let Some((renamed, span)) = field_opts.rename.pair() {
                let ident = Ident::new(renamed, span);
                Ok((ident, Some(other.clone()), ParamMut::Immutable))
            } else {
                Err(MacroError::InvalidUsage {
                    message: String::from(
                        r#"destructured parameter pattern in `#[bok::builder]` requires `#[bok(rename = "...")]`"#,
                    ),
                    help: None,
                    span: other.span(),
                }
                .into())
            }
        }
    }
}

pub(super) struct FnAttrs {
    pub(super) docs: Vec<Attribute>,
    pub(super) must_use: Option<Attribute>,
    pub(super) cfg_attrs: Vec<Attribute>,
    pub(super) deprecated_attrs: Vec<Attribute>,
    pub(super) start_attrs: Vec<Attribute>,
    pub(super) call_attrs: Vec<Attribute>,
    pub(super) body_attrs: Vec<Attribute>,
}

pub(super) fn extract_fn_attrs(attrs: &[Attribute]) -> FnAttrs {
    let mut out = FnAttrs {
        docs: Vec::new(),
        must_use: None,
        cfg_attrs: Vec::new(),
        deprecated_attrs: Vec::new(),
        start_attrs: Vec::new(),
        call_attrs: Vec::new(),
        body_attrs: Vec::new(),
    };
    for attr in attrs {
        match attr.path().get_ident().map(Ident::to_string).as_deref() {
            Some("doc") => out.docs.push(attr.clone()),
            Some("must_use") => out.must_use = Some(attr.clone()),
            Some("cfg") => out.cfg_attrs.push(attr.clone()),
            Some("deprecated") => {
                out.deprecated_attrs.push(attr.clone());
                out.start_attrs.push(attr.clone());
            }
            Some("track_caller") => {
                out.start_attrs.push(attr.clone());
                out.call_attrs.push(attr.clone());
            }
            Some("target_feature" | "cfg_attr" | "inline" | "cold") => {
                out.call_attrs.push(attr.clone());
            }
            Some("bok") => {}
            _ if is_builder_method_attr(attr) => {}
            _ => out.body_attrs.push(attr.clone()),
        }
    }
    out
}

pub(super) fn is_builder_method_attr(attr: &Attribute) -> bool {
    let path = attr.path();
    if path.is_ident("builder") {
        return true;
    }
    let mut segs = path.segments.iter();
    match (segs.next(), segs.next(), segs.next()) {
        (Some(first), Some(second), None) => first.ident == "bok" && second.ident == "builder",
        _ => false,
    }
}
