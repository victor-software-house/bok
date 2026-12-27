//! Emits code for `impl` blocks.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, Error, FnArg, GenericParam, Generics, Ident, ImplItem, ImplItemFn, ItemImpl,
    Lifetime, Pat, Path, Receiver, ReceiverKind, Result, ReturnType, Token, Type, WhereClause,
    parse2,
};

use super::super::emit::emit_method_builder;
use super::super::spec::{
    BuilderFieldSpec, BuilderSpec, BuilderTarget, FieldRequirement, ImplMethodTarget, ReceiverSpec,
    resolve_crate_path,
};
use super::elide::LifetimeElider;
use super::opts::{parse_method_attr_opts, reject_impl_block_naming_opts};
use super::rewrite::{replace_self_in_generics, replace_self_in_ty, self_type_ident};
use super::{collect_fn_params, extract_fn_attrs, is_builder_method_attr, validate_sig};
use crate::attr::{StructOptions, raw_stem};
use crate::case::{to_pascal_case, to_snake_case};
use crate::defaults::MacroDefaults;

struct ImplContext<'a> {
    self_ty: &'a Type,
    self_stem: Option<&'a str>,
    impl_generics: &'a Generics,
    impl_cfg_attrs: &'a [Attribute],
    base_opts: &'a StructOptions,
}

pub(super) fn expand_impl_block(
    mut item_impl: ItemImpl,
    base_opts: &StructOptions,
) -> Result<TokenStream> {
    if let Some((trait_path, _)) = &item_impl.trait_ {
        return Err(Error::new(
            trait_path.span(),
            "`#[bok::builder]` only supports free functions and inherent `impl` blocks, not trait `impl` blocks",
        ));
    }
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

    let self_stem = self_type_ident(&self_ty).map(raw_stem);
    let ctx = ImplContext {
        self_ty: &self_ty,
        self_stem: self_stem.as_deref(),
        impl_generics: &rewritten_impl_generics,
        impl_cfg_attrs: &impl_cfg_attrs,
        base_opts,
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
        let (ext, start_item, call_fn) = expand_impl_method(method, attr_index, &ctx)?;
        external_items.push(ext);
        new_items.push(ImplItem::Fn(start_item));
        new_items.push(ImplItem::Fn(call_fn));
    }

    if !found_builder {
        return Err(Error::new(
            item_impl.impl_token.span,
            "no methods marked with `#[builder]` inside `#[bok::builder]` impl block",
        ));
    }

    item_impl.items = new_items;
    Ok(quote! {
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
    prefix: String,
    crate_path: Path,
}

fn resolve_method_names(
    opts: &StructOptions,
    method_ident: &Ident,
    self_stem: Option<&str>,
) -> Result<MethodNames> {
    let naming = &MacroDefaults::get().naming;
    let span = method_ident.span();
    let method_stem = raw_stem(method_ident);
    let builder_name = opts.builder_name.clone().unwrap_or_else(|| {
        let prefix = self_stem.map_or_else(String::new, to_pascal_case);
        format_ident!(
            "{prefix}{}{}",
            to_pascal_case(&method_stem),
            naming.builder_suffix,
            span = span
        )
    });
    let state_mod = opts.state_mod.clone().unwrap_or_else(|| {
        let method_snake = to_snake_case(&method_stem);
        let full_snake = self_stem.map_or_else(
            || method_snake.clone(),
            |stem| format!("{}_{method_snake}", to_snake_case(stem)),
        );
        format_ident!("{full_snake}{}", naming.state_mod_suffix, span = span)
    });
    let start_fn = opts
        .start_fn
        .clone()
        .unwrap_or_else(|| method_ident.clone());
    let finish_fn = opts
        .finish_fn
        .clone()
        .unwrap_or_else(|| Ident::new(&naming.fn_finish_fn, span));
    let prefix = opts.prefix.resolve(&naming.builder_prefix).to_owned();
    let crate_path = resolve_crate_path(opts.crate_path.clone(), span)?;
    let call_fn_name = format_ident!("{}{method_stem}", naming.call_fn_prefix, span = span);
    Ok(MethodNames {
        builder_name,
        state_mod,
        start_fn,
        finish_fn,
        call_fn_name,
        prefix,
        crate_path,
    })
}

fn expand_impl_method(
    mut method: ImplItemFn,
    attr_index: usize,
    ctx: &ImplContext<'_>,
) -> Result<(TokenStream, ImplItemFn, ImplItemFn)> {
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
    validate_sig(&method.sig)?;

    let opts = parse_method_attr_opts(&builder_attr, ctx.base_opts)?;
    let method_ident = &method.sig.ident;
    let vis = opts.vis.clone().unwrap_or_else(|| method.vis.clone());
    let names = resolve_method_names(&opts, method_ident, ctx.self_stem)?;

    let mut elider = LifetimeElider::new(&[ctx.impl_generics, &method.sig.generics]);
    let (receiver_spec, receiver_lt) =
        parse_receiver(&method.sig.inputs, ctx.self_ty, &mut elider)?;
    let (fields, param_muts) = collect_fn_params(
        &method.sig.inputs,
        Some(ctx.self_ty),
        &opts,
        &vis,
        &mut elider,
    )?;

    let mut return_ty = method.sig.output.clone();
    if let ReturnType::Type(_, out) = &mut return_ty {
        replace_self_in_ty(out, ctx.self_ty);
    }
    elider.bind_return_ty(&mut return_ty, receiver_lt.as_ref());

    let mut method_generics = method.sig.generics.clone();
    replace_self_in_generics(&mut method_generics, ctx.self_ty);
    elider.prepend_synthetic(&mut method_generics);

    let merged_generics = merge_generics(ctx.impl_generics, &method_generics);
    let attrs = extract_fn_attrs(&method.attrs);
    let mut all_cfg_attrs = ctx.impl_cfg_attrs.to_vec();
    all_cfg_attrs.extend(attrs.cfg_attrs.iter().cloned());

    let call_fn_name = names.call_fn_name;
    let call_fn = build_call_fn(
        &method,
        &call_fn_name,
        &fields,
        &param_muts,
        &attrs.cfg_attrs,
        &attrs.call_attrs,
        &attrs.body_attrs,
    )?;

    let spec = BuilderSpec {
        target: BuilderTarget::ImplMethod(Box::new(ImplMethodTarget {
            self_ty: ctx.self_ty.clone(),
            method_name: method_ident.clone(),
            call_fn_name,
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
        prefix: names.prefix,
        vis,
        cfg_attrs: all_cfg_attrs,
        deprecated_attrs: attrs.deprecated_attrs,
        generics: merged_generics,
        crate_path: names.crate_path,
        direct_fields: Vec::new(),
        fields,
    };
    spec.validate_method_collisions()?;

    let (external, start_tokens) = emit_method_builder(&spec)?;
    let start_item: ImplItemFn = parse2(start_tokens)?;
    Ok((external, start_item, call_fn))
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
        ReceiverKind::Typed(_, _) | _ => Err(Error::new(
            recv.span(),
            "`#[bok::builder]` does not support arbitrary `self: Type` receivers",
        )),
    }
}

fn build_call_fn(
    original: &ImplItemFn,
    call_fn_name: &Ident,
    fields: &[BuilderFieldSpec],
    param_muts: &[bool],
    cfg_attrs: &[Attribute],
    call_attrs: &[Attribute],
    body_attrs: &[Attribute],
) -> Result<ImplItemFn> {
    let mut recv_arg: Option<Receiver> = None;
    let mut tuple_pats = Vec::new();
    let mut tuple_tys = Vec::new();
    let mut default_stmts = Vec::new();
    let mut param_index = 0_usize;

    for input in &original.sig.inputs {
        match input {
            FnArg::Receiver(recv) => {
                let mut clean = recv.clone();
                clean.attrs.retain(|attr| !attr.path().is_ident("bok"));
                recv_arg = Some(clean);
            }
            FnArg::Typed(pat_ty) => {
                let is_mut = param_muts.get(param_index).copied().unwrap_or(false);
                let field_spec = fields.get(param_index);
                param_index += 1;
                let Pat::Ident(pat_ident) = pat_ty.pat.as_ref() else {
                    return Err(Error::new(
                        pat_ty.pat.span(),
                        "`#[bok::builder]` parameters must be simple identifiers",
                    ));
                };
                let ident = &pat_ident.ident;
                let mut_kw = is_mut.then(|| quote! { mut });
                let ty = &pat_ty.ty;
                if let Some(FieldRequirement::DefaultExpr(fallback)) =
                    field_spec.map(|spec| &spec.requirement)
                {
                    let opt_arg = format_ident!("__bok_opt_{ident}");
                    tuple_pats.push(quote! { #opt_arg });
                    tuple_tys.push(quote! { ::core::option::Option<#ty> });
                    default_stmts.push(quote! {
                        let #mut_kw #ident: #ty = match #opt_arg {
                            ::core::option::Option::Some(value) => value,
                            ::core::option::Option::None => #fallback,
                        };
                    });
                } else {
                    tuple_pats.push(quote! { #mut_kw #ident });
                    tuple_tys.push(quote! { #ty });
                }
            }
        }
    }

    let asyncness = original.sig.asyncness;
    let safety = &original.sig.safety;
    let generics = &original.sig.generics;
    let where_clause = &generics.where_clause;
    let output = &original.sig.output;
    let body_stmts = &original.block.stmts;

    let mut params = Vec::new();
    if let Some(recv) = recv_arg {
        params.push(quote! { #recv });
    }
    if !tuple_pats.is_empty() {
        params.push(quote! { (#(#tuple_pats,)*): (#(#tuple_tys,)*) });
    }

    let tokens = quote! {
        #(#cfg_attrs)*
        #(#call_attrs)*
        #(#body_attrs)*
        #[doc(hidden)]
        #asyncness #safety fn #call_fn_name #generics(#(#params),*) #output #where_clause {
            #(#default_stmts)*
            #(#body_stmts)*
        }
    };
    parse2(tokens)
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
