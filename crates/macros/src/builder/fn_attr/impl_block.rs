//! Emits code for `impl` blocks.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, Error, FnArg, GenericParam, Generics, Ident, ImplItem, ImplItemFn, ItemImpl,
    Lifetime, Path, ReceiverKind, Result, ReturnType, Token, Type, Visibility, WhereClause, parse2,
};

use super::super::emit::emit_method_builder;
use super::super::spec::{
    BuilderFieldSpec, BuilderSpec, BuilderTarget, ImplMethodTarget, ReceiverSpec, StartFnFieldSpec,
    resolve_crate_path,
};
use super::call_fn::{CallFnParts, build_call_fn_parts, emit_trait_call_bridge};
use super::elide::LifetimeElider;
use super::opts::{parse_method_attr_opts, reject_impl_block_naming_opts};
use super::rewrite::{
    ImplTraitDesugarer, replace_self_in_generics, replace_self_in_ty, self_type_ident,
};
use super::{FnAttrs, collect_fn_params, extract_fn_attrs, is_builder_method_attr, validate_sig};
use crate::attr::{ConstMode, DefaultImplMode, StructOptions, raw_stem};
use crate::case::{to_pascal_case, to_snake_case};
use crate::config::CrateConfig;
use crate::defaults::naming;

struct ImplContext<'a> {
    self_ty: &'a Type,
    self_stem: Option<&'a str>,
    trait_path: Option<&'a Path>,
    raw_impl_generics: &'a Generics,
    impl_generics: &'a Generics,
    impl_cfg_attrs: &'a [Attribute],
    base_opts: &'a StructOptions,
    config: &'a CrateConfig,
}

pub(super) fn expand_impl_block(
    mut item_impl: ItemImpl,
    base_opts: &StructOptions,
    config: &CrateConfig,
) -> Result<TokenStream> {
    reject_impl_block_naming_opts(base_opts)?;

    let impl_cfg_attrs: Vec<Attribute> = item_impl
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"))
        .cloned()
        .collect();

    // Bind `'_` on `impl Foo<'_>` so the builder and impl share one lifetime.
    let mut self_ty = (*item_impl.self_ty).clone();
    let mut impl_generics = item_impl.generics.clone();
    let mut impl_elider = LifetimeElider::new(&[&impl_generics]);
    impl_elider.elide_input_ty(&mut self_ty);
    if !impl_elider.synthetic.is_empty() {
        impl_elider.prepend_synthetic(&mut impl_generics);
        *item_impl.self_ty = self_ty.clone();
        item_impl.generics = impl_generics.clone();
    }

    let mut rewritten_impl_generics = impl_generics.clone();
    replace_self_in_generics(&mut rewritten_impl_generics, &self_ty);
    let trait_path = item_impl.trait_.as_ref().map(|(path, _)| path.clone());
    let self_stem = self_type_ident(&self_ty).map(raw_stem);
    let ctx = ImplContext {
        self_ty: &self_ty,
        self_stem: self_stem.as_deref(),
        trait_path: trait_path.as_ref(),
        raw_impl_generics: &impl_generics,
        impl_generics: &rewritten_impl_generics,
        impl_cfg_attrs: &impl_cfg_attrs,
        base_opts,
        config,
    };

    let mut external_items = Vec::new();
    let mut new_items = Vec::with_capacity(item_impl.items.len());
    let mut found_builder = false;

    for item in item_impl.items {
        let ImplItem::Fn(method) = item else {
            new_items.push(item);
            continue;
        };
        let Some(attr_index) = method.attrs.iter().position(is_builder_method_attr) else {
            new_items.push(ImplItem::Fn(method));
            continue;
        };
        found_builder = true;
        let (ext, start_item, maybe_call_fn) = expand_impl_method(method, attr_index, &ctx)?;
        external_items.push(ext);
        new_items.push(ImplItem::Fn(start_item));
        if let Some(call_fn) = maybe_call_fn {
            new_items.push(ImplItem::Fn(call_fn));
        }
    }

    if !found_builder {
        return Err(Error::new(
            item_impl.impl_token.span,
            "no methods marked with `#[builder]` inside `#[bok::builder]` impl block",
        ));
    }

    let dep_track = config.dep_track();
    item_impl.items = new_items;
    Ok(quote! {
        #dep_track
        #item_impl
        #(#external_items)*
    })
}

struct MethodNames {
    builder_name: Ident,
    state_mod: Ident,
    start_fn: Ident,
    finish_fn: Ident,
    call_fn_name: Ident,
    call_trait_name: Option<Ident>,
    crate_path: Path,
}

fn resolve_method_names(
    opts: &StructOptions,
    method_ident: &Ident,
    self_stem: Option<&str>,
    trait_path: Option<&Path>,
) -> Result<MethodNames> {
    let span = method_ident.span();
    let method_stem = raw_stem(method_ident);
    let builder_name = opts.builder_name.clone().unwrap_or_else(|| {
        let prefix = self_stem.map_or_else(String::new, to_pascal_case);
        format_ident!(
            "{prefix}{}{}",
            to_pascal_case(&method_stem),
            naming::BUILDER_SUFFIX,
            span = span
        )
    });
    let state_mod = opts.state_mod.clone().unwrap_or_else(|| {
        let method_snake = to_snake_case(&method_stem);
        let full_snake = self_stem.map_or_else(
            || method_snake.clone(),
            |stem| format!("{}_{method_snake}", to_snake_case(stem)),
        );
        format_ident!("{full_snake}{}", naming::STATE_MOD_SUFFIX, span = span)
    });
    let start_fn = opts
        .start_fn
        .clone()
        .unwrap_or_else(|| method_ident.clone());
    let finish_fn = opts
        .finish_fn
        .clone()
        .unwrap_or_else(|| Ident::new(naming::FN_FINISH_FN, span));
    let crate_path = resolve_crate_path(opts)?;
    let call_fn_name = format_ident!("{}{method_stem}", naming::CALL_FN_PREFIX, span = span);
    let call_trait_name = trait_path
        .is_some()
        .then(|| format_ident!("__BokTraitCall{builder_name}", span = span));
    Ok(MethodNames {
        builder_name,
        state_mod,
        start_fn,
        finish_fn,
        call_fn_name,
        call_trait_name,
        crate_path,
    })
}

fn expand_impl_method(
    mut method: ImplItemFn,
    attr_index: usize,
    ctx: &ImplContext<'_>,
) -> Result<(TokenStream, ImplItemFn, Option<ImplItemFn>)> {
    let builder_attr = method.attrs.remove(attr_index);
    if let Some(extra) = method
        .attrs
        .iter()
        .find(|attr| is_builder_method_attr(attr))
    {
        return Err(Error::new(
            extra.span(),
            "duplicate `#[builder]` attribute on method",
        ));
    }

    let mut opts = parse_method_attr_opts(&builder_attr, ctx.base_opts)?;
    validate_sig(&method.sig, &opts)?;
    if method.sig.constness.is_some() {
        opts.const_mode = ConstMode::Const;
    }
    if ctx.trait_path.is_some() && opts.const_mode.is_const() {
        return Err(Error::new(
            method.sig.ident.span(),
            "`#[bok::builder]` does not support `const` on trait `impl` methods",
        ));
    }

    let method_ident = &method.sig.ident;
    let vis = opts.vis.clone().unwrap_or_else(|| {
        if ctx.trait_path.is_some() {
            Visibility::Public(Token![pub](method_ident.span()))
        } else {
            method.vis.clone()
        }
    });
    let names = resolve_method_names(&opts, method_ident, ctx.self_stem, ctx.trait_path)?;

    let mut desugarer = ImplTraitDesugarer::new(&[ctx.impl_generics, &method.sig.generics]);
    let mut elider = LifetimeElider::new(&[ctx.impl_generics, &method.sig.generics]);
    let (receiver_spec, receiver_lt) =
        parse_receiver(&method.sig.inputs, ctx.self_ty, &mut elider)?;
    let (start_fn_fields, fields, desugared_tys) = collect_fn_params(
        &method.sig.inputs,
        Some(ctx.self_ty),
        &opts,
        &vis,
        &mut elider,
        &mut desugarer,
    )?;

    let mut return_ty = method.sig.output.clone();
    if let ReturnType::Type(_, out) = &mut return_ty {
        replace_self_in_ty(out, ctx.self_ty);
    }
    elider.bind_return_ty(&mut return_ty, receiver_lt.as_ref());

    let mut raw_method_generics = method.sig.generics.clone();
    desugarer.insert_into(&mut raw_method_generics);
    let mut method_generics = raw_method_generics.clone();
    replace_self_in_generics(&mut method_generics, ctx.self_ty);
    elider.prepend_synthetic(&mut method_generics);
    let merged_generics = merge_generics(ctx.impl_generics, &method_generics);

    let attrs = extract_fn_attrs(&method.attrs);
    let mut all_cfg_attrs = ctx.impl_cfg_attrs.to_vec();
    all_cfg_attrs.extend(attrs.cfg_attrs.iter().cloned());

    let call_parts = build_call_fn_parts(
        &method,
        &names.call_fn_name,
        &raw_method_generics,
        &desugared_tys,
        &start_fn_fields,
        &fields,
        &attrs.cfg_attrs,
        &attrs.call_attrs,
        &attrs.body_attrs,
        opts.const_mode,
    );

    let call_trait_name = names.call_trait_name.clone();
    let spec = build_impl_spec(
        &method,
        ctx,
        &opts,
        names,
        vis,
        method_generics,
        merged_generics,
        receiver_spec,
        return_ty,
        attrs,
        &all_cfg_attrs,
        start_fn_fields,
        fields,
    );
    finalize_impl_method(
        &spec,
        ctx,
        call_trait_name.as_ref(),
        &all_cfg_attrs,
        &call_parts,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal helper assembling BuilderSpec from parsed impl method parts"
)]
fn build_impl_spec(
    method: &ImplItemFn,
    ctx: &ImplContext<'_>,
    opts: &StructOptions,
    names: MethodNames,
    vis: Visibility,
    method_generics: Generics,
    merged_generics: Generics,
    receiver_spec: Option<ReceiverSpec>,
    return_ty: ReturnType,
    attrs: FnAttrs,
    all_cfg_attrs: &[Attribute],
    start_fn_fields: Vec<StartFnFieldSpec>,
    fields: Vec<BuilderFieldSpec>,
) -> BuilderSpec {
    BuilderSpec {
        target: BuilderTarget::ImplMethod(Box::new(ImplMethodTarget {
            self_ty: ctx.self_ty.clone(),
            impl_generics: ctx.raw_impl_generics.clone(),
            call_trait_name: names.call_trait_name,
            method_name: method.sig.ident.clone(),
            call_fn_name: names.call_fn_name,
            method_generics,
            receiver: receiver_spec,
            asyncness: method.sig.asyncness,
            safety: method.sig.safety.clone(),
            return_ty,
            must_use: attrs.must_use,
            start_attrs: attrs.start_attrs,
            call_attrs: attrs.call_attrs,
            fn_docs: attrs.docs,
        })),
        builder_name: names.builder_name,
        state_mod: names.state_mod,
        start_fn: names.start_fn,
        finish_fn: names.finish_fn,
        setter_prefix: opts.prefix.clone(),
        getter_prefix: opts.builder_getter_prefix.clone(),
        vis,
        cfg_attrs: all_cfg_attrs.to_vec(),
        deprecated_attrs: attrs.deprecated_attrs,
        generics: merged_generics,
        crate_path: names.crate_path,
        const_mode: opts.const_mode,
        default_impl: DefaultImplMode::Omit,
        builder_derives: opts.builder_derives,
        into_future: opts.into_future,
        extra_copy: ctx.config.copy_idents.clone(),
        dep_track: TokenStream::new(),
        start_fn_fields,
        direct_fields: Vec::new(),
        fields,
    }
}

fn finalize_impl_method(
    spec: &BuilderSpec,
    ctx: &ImplContext<'_>,
    call_trait: Option<&Ident>,
    all_cfg_attrs: &[Attribute],
    call_parts: &CallFnParts,
) -> Result<(TokenStream, ImplItemFn, Option<ImplItemFn>)> {
    spec.validate_const_and_defaults()?;
    spec.validate_method_collisions()?;

    let (mut external, start_tokens) = emit_method_builder(spec)?;
    let start_item: ImplItemFn = parse2(start_tokens)?;

    if let (Some(trait_path), Some(trait_ident)) = (ctx.trait_path, call_trait) {
        let bridge = emit_trait_call_bridge(
            ctx.self_ty,
            trait_path,
            trait_ident,
            ctx.raw_impl_generics,
            all_cfg_attrs,
            call_parts,
        );
        external.extend(bridge);
        Ok((external, start_item, None))
    } else {
        let call_fn: ImplItemFn = parse2(call_parts.full_fn.clone())?;
        Ok((external, start_item, Some(call_fn)))
    }
}

fn parse_receiver(
    inputs: &Punctuated<FnArg, Token![,]>,
    self_ty: &Type,
    elider: &mut LifetimeElider,
) -> Result<(Option<ReceiverSpec>, Option<Lifetime>)> {
    let Some(FnArg::Receiver(recv)) = inputs.first() else {
        return Ok((None, None));
    };
    match &recv.kind {
        ReceiverKind::Value => Ok((
            Some(ReceiverSpec::Owned {
                self_ty: self_ty.clone(),
            }),
            None,
        )),
        ReceiverKind::Reference(and_token, opt_lt, opt_mut) => {
            let lifetime = match opt_lt {
                Some(lt) if lt.ident != "_" => {
                    elider.record_input(lt);
                    lt.clone()
                }
                Some(lt) => elider.fresh_named("'__bok_self", lt.span()),
                None => elider.fresh_named("'__bok_self", and_token.span),
            };
            let spec = if opt_mut.is_some() {
                ReceiverSpec::RefMut {
                    lifetime: lifetime.clone(),
                    self_ty: self_ty.clone(),
                }
            } else {
                ReceiverSpec::Ref {
                    lifetime: lifetime.clone(),
                    self_ty: self_ty.clone(),
                }
            };
            Ok((Some(spec), Some(lifetime)))
        }
        ReceiverKind::Typed(_, ty) => {
            let mut orig_ty = (**ty).clone();
            elider.elide_input_ty(&mut orig_ty);
            let mut storage_ty = orig_ty.clone();
            replace_self_in_ty(&mut storage_ty, self_ty);
            let recv_lt = elider.input_lifetimes.last().cloned();
            Ok((
                Some(ReceiverSpec::Typed {
                    orig_ty: Box::new(orig_ty),
                    storage_ty: Box::new(storage_ty),
                }),
                recv_lt,
            ))
        }
        _ => Err(Error::new(
            recv.span(),
            "unsupported receiver syntax in `#[bok::builder]`",
        )),
    }
}

fn merge_generics(impl_generics: &Generics, method_generics: &Generics) -> Generics {
    let mut merged = Generics::default();
    let all_params = impl_generics.params.iter().chain(&method_generics.params);

    merged.params.extend(
        all_params
            .clone()
            .filter(|param| matches!(param, GenericParam::Lifetime(_)))
            .cloned(),
    );
    merged.params.extend(
        all_params
            .clone()
            .filter(|param| matches!(param, GenericParam::Type(_)))
            .cloned(),
    );
    merged.params.extend(
        all_params
            .filter(|param| matches!(param, GenericParam::Const(_)))
            .cloned(),
    );

    let predicates: Punctuated<_, Token![,]> = impl_generics
        .where_clause
        .iter()
        .chain(&method_generics.where_clause)
        .flat_map(|clause| clause.predicates.iter().cloned())
        .collect();
    if !predicates.is_empty() {
        merged.where_clause = Some(WhereClause {
            where_token: Token![where](Span::call_site()),
            predicates,
        });
    }

    merged
}
