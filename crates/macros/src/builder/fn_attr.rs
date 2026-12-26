//! Function and inherent `impl` expansion for `#[bok::builder]`.

use std::collections::BTreeSet;

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, Error, FnArg, GenericParam, Generics, Ident, ImplItem, ImplItemFn, Item, ItemFn,
    ItemImpl, Lifetime, Pat, PatIdent, Path, Receiver, ReceiverKind, Result, ReturnType, Signature,
    Token, Type, Visibility, WhereClause, parse2,
};

use super::emit::{emit_builder, emit_method_builder};
use super::fn_opts::{
    parse_fn_builder_opts, parse_method_attr_opts, reject_impl_block_naming_opts,
};
use super::rewrite::{
    LifetimeElider, reject_impl_trait, replace_self_in_generics, replace_self_in_ty,
    self_type_ident,
};
use super::spec::{
    BuilderFieldSpec, BuilderSpec, BuilderTarget, FreeFnTarget, ImplMethodTarget, ReceiverSpec,
    build_param_spec, resolve_crate_path,
};
use crate::attr::{DeriveTarget, FieldOptions, StructOptions, raw_stem};
use crate::case::{to_pascal_case, to_snake_case};
use crate::defaults::MacroDefaults;

/// Expands `#[bok::builder(...)]` on a free function or inherent `impl` block.
pub(crate) fn expand_attr(attr: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let base_opts = parse_fn_builder_opts(attr)?;
    let parsed: Item = parse2(item)?;

    match parsed {
        Item::Fn(item_fn) => expand_free_fn(&item_fn, &base_opts),
        Item::Impl(item_impl) => expand_impl_block(item_impl, &base_opts),
        Item::Struct(item_struct) => Err(Error::new(
            item_struct.ident.span(),
            "use `#[derive(bok::Builder)]` on structs; `#[bok::builder]` is for functions and inherent `impl` blocks",
        )),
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
        | _) => Err(Error::new(
            other.span(),
            "`#[bok::builder]` only supports free functions and inherent `impl` blocks",
        )),
    }
}

fn validate_sig(sig: &Signature) -> Result<()> {
    if let Some(constness) = sig.constness {
        return Err(Error::new(
            constness.span,
            "`#[bok::builder]` does not support `const fn`",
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

fn expand_free_fn(item_fn: &ItemFn, opts: &StructOptions) -> Result<TokenStream> {
    validate_sig(&item_fn.sig)?;
    let naming = &MacroDefaults::get().naming;
    let fn_ident = &item_fn.sig.ident;
    let span = fn_ident.span();
    let vis = opts.vis.clone().unwrap_or_else(|| item_fn.vis.clone());
    let fn_stem = raw_stem(fn_ident);

    let builder_name = opts.builder_name.clone().unwrap_or_else(|| {
        format_ident!(
            "{}{}",
            to_pascal_case(&fn_stem),
            naming.builder_suffix,
            span = span
        )
    });
    let state_mod = opts.state_mod.clone().unwrap_or_else(|| {
        format_ident!(
            "{}{}",
            to_snake_case(&fn_stem),
            naming.state_mod_suffix,
            span = span
        )
    });
    let start_fn = opts.start_fn.clone().unwrap_or_else(|| fn_ident.clone());
    let finish_fn = opts
        .finish_fn
        .clone()
        .unwrap_or_else(|| Ident::new(&naming.fn_finish_fn, span));
    let prefix = opts.prefix.resolve(&naming.builder_prefix).to_owned();
    let crate_path = resolve_crate_path(opts.crate_path.clone(), span)?;

    let mut generics = item_fn.sig.generics.clone();
    let mut elider = LifetimeElider::new();
    let (fields, param_muts) =
        collect_fn_params(&item_fn.sig.inputs, None, opts, &vis, &mut elider)?;

    let mut return_ty = item_fn.sig.output.clone();
    elider.bind_return_ty(&mut return_ty, None);
    elider.prepend_synthetic(&mut generics);

    let attrs = extract_fn_attrs(&item_fn.attrs);
    let spec = BuilderSpec {
        target: BuilderTarget::FreeFn(Box::new(FreeFnTarget {
            fn_name: fn_ident.clone(),
            asyncness: item_fn.sig.asyncness,
            safety: item_fn.sig.safety.clone(),
            return_ty,
            must_use: attrs.must_use,
            start_attrs: attrs.start_attrs,
            body_attrs: attrs.body_attrs,
            body_stmts: item_fn.block.stmts.clone(),
            param_muts,
            fn_docs: attrs.docs,
        })),
        builder_name,
        state_mod,
        start_fn,
        finish_fn,
        prefix,
        vis,
        cfg_attrs: attrs.cfg_attrs,
        generics,
        crate_path,
        fields,
    };

    emit_builder(&spec)
}

struct ImplContext<'a> {
    self_ty: &'a Type,
    self_stem: Option<&'a str>,
    impl_generics: &'a Generics,
    impl_cfg_attrs: &'a [Attribute],
    base_opts: &'a StructOptions,
}

fn expand_impl_block(mut item_impl: ItemImpl, base_opts: &StructOptions) -> Result<TokenStream> {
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
        .filter(|attr| is_cfg_attr(attr))
        .cloned()
        .collect();
    let self_ty = (*item_impl.self_ty).clone();
    let self_stem = self_type_ident(&self_ty).map(raw_stem);
    let impl_generics = item_impl.generics.clone();
    let ctx = ImplContext {
        self_ty: &self_ty,
        self_stem: self_stem.as_deref(),
        impl_generics: &impl_generics,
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
        let (ext, start_item, helper_item) = expand_impl_method(method, attr_index, &ctx)?;
        external_items.push(ext);
        new_items.push(ImplItem::Fn(start_item));
        new_items.push(ImplItem::Fn(helper_item));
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
    helper_name: Ident,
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
    let helper_name = format_ident!("__bok_call_{method_stem}", span = span);
    Ok(MethodNames {
        builder_name,
        state_mod,
        start_fn,
        finish_fn,
        helper_name,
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

    let mut elider = LifetimeElider::new();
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

    let helper_name = names.helper_name;
    let spec = BuilderSpec {
        target: BuilderTarget::ImplMethod(Box::new(ImplMethodTarget {
            self_ty: ctx.self_ty.clone(),
            method_name: method_ident.clone(),
            helper_name: helper_name.clone(),
            method_generics,
            receiver: receiver_spec,
            asyncness: method.sig.asyncness,
            safety: method.sig.safety.clone(),
            return_ty,
            must_use: attrs.must_use,
            start_attrs: attrs.start_attrs,
            fn_docs: attrs.docs,
        })),
        builder_name: names.builder_name,
        state_mod: names.state_mod,
        start_fn: names.start_fn,
        finish_fn: names.finish_fn,
        prefix: names.prefix,
        vis,
        cfg_attrs: all_cfg_attrs,
        generics: merged_generics,
        crate_path: names.crate_path,
        fields,
    };

    let (external, start_tokens) = emit_method_builder(&spec)?;
    let start_item: ImplItemFn = parse2(start_tokens)?;
    let helper_item = build_helper_method(
        &method,
        &helper_name,
        &param_muts,
        &attrs.cfg_attrs,
        &attrs.body_attrs,
    )?;
    Ok((external, start_item, helper_item))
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

fn collect_fn_params(
    inputs: &Punctuated<FnArg, Token![,]>,
    self_ty: Option<&Type>,
    opts: &StructOptions,
    default_vis: &Visibility,
    elider: &mut LifetimeElider,
) -> Result<(Vec<BuilderFieldSpec>, Vec<bool>)> {
    let mut seen_slots = BTreeSet::new();
    let mut fields = Vec::new();
    let mut param_muts = Vec::new();

    for input in inputs {
        let FnArg::Typed(pat_ty) = input else {
            continue;
        };
        let Pat::Ident(PatIdent {
            attrs: _,
            by_ref: None,
            mutability,
            ident,
            subpat: None,
        }) = pat_ty.pat.as_ref()
        else {
            return Err(Error::new(
                pat_ty.pat.span(),
                "`#[bok::builder]` parameters must be simple identifiers",
            ));
        };
        let field_opts = FieldOptions::parse(&pat_ty.attrs, DeriveTarget::Builder)?;
        let mut ty = (*pat_ty.ty).clone();
        reject_impl_trait(&ty)?;
        if let Some(concrete_self) = self_ty {
            replace_self_in_ty(&mut ty, concrete_self);
        }
        elider.elide_input_ty(&mut ty);
        let spec = build_param_spec(
            ident.clone(),
            ty,
            &pat_ty.attrs,
            opts,
            &field_opts,
            default_vis,
            &mut seen_slots,
        )?;
        fields.push(spec);
        param_muts.push(mutability.is_some());
    }

    Ok((fields, param_muts))
}

fn build_helper_method(
    original: &ImplItemFn,
    helper_name: &Ident,
    param_muts: &[bool],
    cfg_attrs: &[Attribute],
    body_attrs: &[Attribute],
) -> Result<ImplItemFn> {
    let mut recv_arg: Option<Receiver> = None;
    let mut tuple_pats = Vec::new();
    let mut tuple_tys = Vec::new();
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
                param_index += 1;
                let Pat::Ident(pat_ident) = pat_ty.pat.as_ref() else {
                    return Err(Error::new(
                        pat_ty.pat.span(),
                        "`#[bok::builder]` parameters must be simple identifiers",
                    ));
                };
                let ident = &pat_ident.ident;
                let mut_kw = is_mut.then(|| quote! { mut });
                tuple_pats.push(quote! { #mut_kw #ident });
                let ty = &pat_ty.ty;
                tuple_tys.push(quote! { #ty });
            }
        }
    }

    let asyncness = original.sig.asyncness;
    let safety = &original.sig.safety;
    let generics = &original.sig.generics;
    let where_clause = &generics.where_clause;
    let output = &original.sig.output;
    let block = &original.block;

    let mut params = Vec::new();
    if let Some(recv) = recv_arg {
        params.push(quote! { #recv });
    }
    if !tuple_pats.is_empty() {
        params.push(quote! { (#(#tuple_pats,)*): (#(#tuple_tys,)*) });
    }

    let tokens = quote! {
        #(#cfg_attrs)*
        #(#body_attrs)*
        #[doc(hidden)]
        #asyncness #safety fn #helper_name #generics(#(#params),*) #output #where_clause #block
    };
    parse2(tokens)
}

fn merge_generics(impl_generics: &Generics, method_generics: &Generics) -> Generics {
    let mut merged = Generics::default();

    for source in [impl_generics, method_generics] {
        for param in &source.params {
            if matches!(param, GenericParam::Lifetime(_)) {
                merged.params.push(param.clone());
            }
        }
    }
    for source in [impl_generics, method_generics] {
        for param in &source.params {
            if matches!(param, GenericParam::Type(_)) {
                merged.params.push(param.clone());
            }
        }
    }
    for source in [impl_generics, method_generics] {
        for param in &source.params {
            if matches!(param, GenericParam::Const(_)) {
                merged.params.push(param.clone());
            }
        }
    }

    let mut predicates = Punctuated::new();
    for source in [impl_generics, method_generics] {
        if let Some(clause) = &source.where_clause {
            for pred in &clause.predicates {
                predicates.push(pred.clone());
            }
        }
    }
    if !predicates.is_empty() {
        merged.where_clause = Some(WhereClause {
            where_token: Token![where](Span::call_site()),
            predicates,
        });
    }

    merged
}

struct FnAttrs {
    docs: Vec<Attribute>,
    must_use: Option<Attribute>,
    cfg_attrs: Vec<Attribute>,
    start_attrs: Vec<Attribute>,
    body_attrs: Vec<Attribute>,
}

fn is_cfg_attr(attr: &Attribute) -> bool {
    attr.path().is_ident("cfg") || attr.path().is_ident("cfg_attr")
}

fn extract_fn_attrs(attrs: &[Attribute]) -> FnAttrs {
    let mut out = FnAttrs {
        docs: Vec::new(),
        must_use: None,
        cfg_attrs: Vec::new(),
        start_attrs: Vec::new(),
        body_attrs: Vec::new(),
    };
    for attr in attrs {
        match attr.path().get_ident().map(Ident::to_string).as_deref() {
            Some("doc") => out.docs.push(attr.clone()),
            Some("must_use") => out.must_use = Some(attr.clone()),
            Some("cfg" | "cfg_attr") => out.cfg_attrs.push(attr.clone()),
            Some("deprecated") => out.start_attrs.push(attr.clone()),
            Some("bok") => {}
            _ if is_builder_method_attr(attr) => {}
            _ => out.body_attrs.push(attr.clone()),
        }
    }
    out
}

fn is_builder_method_attr(attr: &Attribute) -> bool {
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
