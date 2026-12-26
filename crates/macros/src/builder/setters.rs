//! Per-field setter blocks for typestate builders.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::punctuated::Punctuated;
use syn::{ExprClosure, Ident, Result, Token, Type, WhereClause, parse_quote};

use super::emit::SplitGenerics;
use super::spec::{BuilderFieldSpec, BuilderSpec};
use crate::attr::{IterMode, field_docs, prefixed_ident};
use crate::classify::CollectionShape;
use crate::defaults::MacroDefaults;
use crate::setter::{
    Conversion, SetterStrategy, custom_with_params_and_expr, direct_param_and_expr,
    iter_param_and_collect, option_params_and_exprs,
};

/// Emits the setter `impl` block for one builder field.
pub(crate) fn emit_field_setter_block(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
) -> Result<TokenStream> {
    let split = SplitGenerics::for_spec(spec);
    let state_mod = &spec.state_mod;
    let state_bound = quote! { #state_mod::State };
    let impl_header = split.impl_header(&state_bound);
    let st = split.state_ident();
    let cur_state = quote! { #st };
    let builder_args = split.builder_args(&cur_state);
    let builder_name = &spec.builder_name;
    let crate_path = &spec.crate_path;
    let slot = &field.slot_ident;

    let mut where_clause = split.where_clause.clone().unwrap_or_else(|| WhereClause {
        where_token: Token![where](Span::call_site()),
        predicates: Punctuated::new(),
    });
    if !field.overwritable {
        where_clause.predicates.push(parse_quote! {
            #st::#slot: #crate_path::state::CanAssign
        });
    }
    let where_tokens = if where_clause.predicates.is_empty() {
        TokenStream::new()
    } else {
        quote! { #where_clause }
    };

    let next_ident = &field.setter_state_ident;
    let next_state = quote! { #state_mod::#next_ident<#st> };
    let next_args = split.builder_args(&next_state);
    let return_ty = quote! { #builder_name #next_args };

    let methods = match &field.setter {
        SetterStrategy::Skip => TokenStream::new(),
        SetterStrategy::Flag => emit_flag_setters(spec, field, &return_ty)?,
        SetterStrategy::Nested(ty) => emit_nested_setter(spec, field, ty, st, &return_ty)?,
        SetterStrategy::NestedOption(inner) => {
            emit_nested_option_setters(spec, field, inner, st, &return_ty)?
        }
        SetterStrategy::Iter { mode, shape } => {
            emit_iter_setter(spec, field, *mode, shape, &return_ty)?
        }
        SetterStrategy::CustomWith(closure) => {
            emit_custom_with_setter(spec, field, closure, &return_ty)?
        }
        SetterStrategy::Optional { inner, conversion } => {
            emit_optional_setters(spec, field, inner, *conversion, &return_ty)?
        }
        SetterStrategy::Direct { ty, conversion } => {
            emit_direct_setter(spec, field, ty, *conversion, &return_ty)?
        }
    };

    let cfg_attrs = &spec.cfg_attrs;
    Ok(quote! {
        #(#cfg_attrs)*
        impl #impl_header #builder_name #builder_args #where_tokens {
            #methods
        }
    })
}

fn build_struct_transition(
    spec: &BuilderSpec,
    target: &Ident,
    assigned_expr: &TokenStream,
) -> TokenStream {
    let builder_name = &spec.builder_name;
    let receiver_init = spec
        .receiver()
        .map(|_| quote! { __bok_receiver: self.__bok_receiver, });
    let inits = spec.fields.iter().map(|other| {
        let ident = &other.ident;
        if ident == target {
            quote! { #ident: #assigned_expr }
        } else {
            quote! { #ident: self.#ident }
        }
    });
    quote! {
        #builder_name {
            #receiver_init
            #(#inits,)*
            __bok_state: ::core::marker::PhantomData,
        }
    }
}

fn emit_flag_setters(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    return_ty: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let enable_name = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let clear_prefix = &MacroDefaults::get().naming.clear_prefix;
    let disable_name = format_ident!("{clear_prefix}{}", field.stem, span = field.ident.span());
    let enable_docs = field_docs(&field.stem, field.doc_hint.as_deref(), "Sets", "to `true`");
    let disable_docs = field_docs(&field.stem, field.doc_hint.as_deref(), "Sets", "to `false`");
    let set_true = build_struct_transition(spec, &field.ident, &quote! { true });
    let set_false = build_struct_transition(spec, &field.ident, &quote! { false });

    Ok(quote! {
        #(#[doc = #enable_docs])*
        #[must_use]
        #vis fn #enable_name(self) -> #return_ty {
            #set_true
        }

        #(#[doc = #disable_docs])*
        #[must_use]
        #vis fn #disable_name(self) -> #return_ty {
            #set_false
        }
    })
}

fn emit_nested_setter(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    ty: &Type,
    st: &Ident,
    return_ty: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let method = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let docs = field_docs(
        &field.stem,
        field.doc_hint.as_deref(),
        "Configures",
        "via a closure",
    );
    let ident = &field.ident;
    let slot = &field.slot_ident;
    let crate_path = &spec.crate_path;
    let expr = quote! {
        f(<#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#ident).unwrap_or_default())
    };
    let body = build_struct_transition(spec, ident, &expr);

    Ok(quote! {
        #(#[doc = #docs])*
        #[must_use]
        #vis fn #method(self, f: impl ::core::ops::FnOnce(#ty) -> #ty) -> #return_ty
        where
            #ty: ::core::default::Default,
        {
            #body
        }
    })
}

fn emit_nested_option_setters(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    inner: &Type,
    st: &Ident,
    return_ty: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let method = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let clear_prefix = &MacroDefaults::get().naming.clear_prefix;
    let clear_method = format_ident!("{clear_prefix}{}", field.stem, span = field.ident.span());
    let docs = field_docs(
        &field.stem,
        field.doc_hint.as_deref(),
        "Configures",
        "via a closure, initializing from `Default` when absent",
    );
    let clear_docs = field_docs(
        &field.stem,
        field.doc_hint.as_deref(),
        "Clears",
        "to `None`",
    );
    let ident = &field.ident;
    let slot = &field.slot_ident;
    let crate_path = &spec.crate_path;
    let set_expr = quote! {
        ::core::option::Option::Some(f(
            <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#ident)
                .flatten()
                .unwrap_or_default()
        ))
    };
    let set_body = build_struct_transition(spec, ident, &set_expr);
    let clear_body = build_struct_transition(spec, ident, &quote! { ::core::option::Option::None });

    Ok(quote! {
        #(#[doc = #docs])*
        #[must_use]
        #vis fn #method(self, f: impl ::core::ops::FnOnce(#inner) -> #inner) -> #return_ty
        where
            #inner: ::core::default::Default,
        {
            #set_body
        }

        #(#[doc = #clear_docs])*
        #[must_use]
        #vis fn #clear_method(self) -> #return_ty {
            #clear_body
        }
    })
}

fn emit_iter_setter(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    mode: IterMode,
    shape: &CollectionShape,
    return_ty: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let method = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let docs = field_docs(
        &field.stem,
        field.doc_hint.as_deref(),
        "Sets",
        "from an iterator",
    );
    let (param_ty, collect_expr) = iter_param_and_collect(mode, shape);
    let body = build_struct_transition(spec, &field.ident, &collect_expr);

    Ok(quote! {
        #(#[doc = #docs])*
        #[must_use]
        #vis fn #method(self, items: #param_ty) -> #return_ty {
            #body
        }
    })
}

fn emit_custom_with_setter(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    closure: &ExprClosure,
    return_ty: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let method = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let docs = field_docs(
        &field.stem,
        field.doc_hint.as_deref(),
        "Sets",
        "using its custom conversion",
    );
    let (params, assign_expr) = custom_with_params_and_expr(closure)?;
    let body = build_struct_transition(spec, &field.ident, &assign_expr);

    Ok(quote! {
        #(#[doc = #docs])*
        #[must_use]
        #vis fn #method(self, #(#params),*) -> #return_ty {
            #body
        }
    })
}

fn emit_optional_setters(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    inner: &Type,
    conversion: Conversion,
    return_ty: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let naming = &MacroDefaults::get().naming;
    let set_method = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let clear_method = format_ident!(
        "{}{}",
        naming.clear_prefix,
        field.stem,
        span = field.ident.span()
    );
    let maybe_method = format_ident!(
        "{}{}",
        naming.maybe_prefix,
        field.stem,
        span = field.ident.span()
    );
    let set_docs = field_docs(
        &field.stem,
        field.doc_hint.as_deref(),
        "Sets",
        "to `Some(...)`",
    );
    let clear_docs = field_docs(
        &field.stem,
        field.doc_hint.as_deref(),
        "Clears",
        "to `None`",
    );
    let maybe_docs = field_docs(
        &field.stem,
        field.doc_hint.as_deref(),
        "Sets",
        "from an `Option`",
    );
    let (param_ty, set_expr, maybe_param_ty, maybe_expr) =
        option_params_and_exprs(inner, conversion);
    let set_body = build_struct_transition(spec, &field.ident, &set_expr);
    let clear_body =
        build_struct_transition(spec, &field.ident, &quote! { ::core::option::Option::None });
    let maybe_body = build_struct_transition(spec, &field.ident, &maybe_expr);

    Ok(quote! {
        #(#[doc = #set_docs])*
        #[must_use]
        #vis fn #set_method(self, value: #param_ty) -> #return_ty {
            #set_body
        }

        #(#[doc = #clear_docs])*
        #[must_use]
        #vis fn #clear_method(self) -> #return_ty {
            #clear_body
        }

        #(#[doc = #maybe_docs])*
        #[must_use]
        #vis fn #maybe_method(self, value: #maybe_param_ty) -> #return_ty {
            #maybe_body
        }
    })
}

fn emit_direct_setter(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    ty: &Type,
    conversion: Conversion,
    return_ty: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let method = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let docs = field_docs(&field.stem, field.doc_hint.as_deref(), "Sets", "");
    let (param_ty, value_expr) = direct_param_and_expr(ty, conversion);
    let body = build_struct_transition(spec, &field.ident, &value_expr);

    Ok(quote! {
        #(#[doc = #docs])*
        #[must_use]
        #vis fn #method(self, value: #param_ty) -> #return_ty {
            #body
        }
    })
}
