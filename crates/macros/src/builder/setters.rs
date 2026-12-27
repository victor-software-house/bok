//! Field setter methods for one builder.

mod extra;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Ident, Result, Type};

use self::extra::{
    emit_builder_accumulators, emit_custom_with_option_setters, emit_custom_with_setter,
};
use super::emit::SplitGenerics;
use super::spec::{BuilderFieldSpec, BuilderSpec, FieldRequirement};
use crate::attr::{BoolSetterPolicy, IterMode, field_docs, prefixed_ident};
use crate::classify::CollectionShape;
use crate::defaults::MacroDefaults;
use crate::setter::{
    Conversion, SetterStrategy, direct_param_and_expr, iter_param_and_collect,
    option_params_and_exprs,
};

/// Emits setter and accumulator methods for one builder field.
pub(crate) fn emit_field_setters(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    split: &SplitGenerics,
) -> Result<TokenStream> {
    let state_mod = &spec.state_mod;
    let st = split.state_ident();
    let method_where = setter_where(spec, field, st, None);

    let next_ident = &field.setter_state_ident;
    let next_state = quote! { #state_mod::#next_ident<#st> };
    let next_args = split.builder_args(&next_state);
    let builder_name = &spec.builder_name;
    let return_ty = quote! { #builder_name #next_args };

    let primary = match &field.setter {
        SetterStrategy::Skip => TokenStream::new(),
        SetterStrategy::Flag { bool_setter } => {
            emit_flag_setters(spec, field, *bool_setter, &return_ty, &method_where)?
        }
        SetterStrategy::Nested(ty) => emit_nested_setter(spec, field, ty, st, &return_ty)?,
        SetterStrategy::NestedOption(inner) => {
            emit_nested_option_setters(spec, field, inner, st, &return_ty, &method_where)?
        }
        SetterStrategy::Iter { mode, shape } => {
            emit_iter_setter(spec, field, *mode, shape, &return_ty, &method_where)?
        }
        SetterStrategy::CustomWith { target, ty } => {
            emit_custom_with_setter(spec, field, target, ty, &return_ty, &method_where)?
        }
        SetterStrategy::CustomWithOption { target, inner } => {
            emit_custom_with_option_setters(spec, field, target, inner, &return_ty, &method_where)?
        }
        SetterStrategy::Optional { inner, conversion } => {
            emit_optional_setters(spec, field, inner, *conversion, &return_ty, &method_where)?
        }
        SetterStrategy::Direct { ty, conversion } => {
            emit_direct_setter(spec, field, ty, *conversion, &return_ty, &method_where)?
        }
    };
    let accums = emit_builder_accumulators(spec, field, st, &return_ty)?;
    Ok(quote! {
        #primary
        #accums
    })
}

fn const_kw(spec: &BuilderSpec) -> TokenStream {
    if spec.const_mode.is_const() {
        quote! { const }
    } else {
        TokenStream::new()
    }
}

fn setter_where(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    st: &Ident,
    extra: Option<TokenStream>,
) -> TokenStream {
    let mut predicates = Vec::new();
    if !field.is_overwritable() {
        let slot = &field.slot_ident;
        let crate_path = &spec.crate_path;
        let state_mod = &spec.state_mod;
        predicates.push(quote! {
            #st::#slot: #crate_path::state::CanAssign<#state_mod::members::#slot>
        });
    }
    if let Some(bound) = extra {
        predicates.push(bound);
    }
    if predicates.is_empty() {
        TokenStream::new()
    } else {
        quote! { where #(#predicates,)* }
    }
}

pub(super) fn build_struct_transition(
    spec: &BuilderSpec,
    target_field: &BuilderFieldSpec,
    assigned_expr: &TokenStream,
) -> TokenStream {
    let builder_name = &spec.builder_name;
    let crate_path = &spec.crate_path;
    let target_storage = &target_field.storage_ident;
    let receiver_init = spec
        .receiver()
        .map(|_| quote! { __bok_receiver: self.__bok_receiver, });
    let start_inits = spec.start_fn_fields.iter().map(|field| {
        let storage = &field.storage_ident;
        let cfg = &field.cfg_attrs;
        quote! { #(#cfg)* #storage: self.#storage }
    });
    let direct_inits = spec.direct_fields.iter().map(|field| {
        let ident = &field.ident;
        let cfg = &field.cfg_attrs;
        quote! { #(#cfg)* #ident: self.#ident }
    });
    let forget_unset =
        (spec.const_mode.is_const() && !spec.emits_all_set() && !target_field.is_overwritable())
            .then(|| {
                quote! { #crate_path::state::const_forget_unset(self.#target_storage); }
            });
    let inits = spec.fields.iter().map(|other| {
        let storage = &other.storage_ident;
        let cfg = &other.cfg_attrs;
        if storage == target_storage {
            if spec.const_mode.is_const() {
                quote! { #(#cfg)* #storage: ::core::option::Option::Some(#assigned_expr) }
            } else {
                quote! { #(#cfg)* #storage: #assigned_expr }
            }
        } else {
            quote! { #(#cfg)* #storage: self.#storage }
        }
    });
    quote! {
        #forget_unset
        #builder_name {
            #receiver_init
            #(#start_inits,)*
            #(#direct_inits,)*
            #(#inits,)*
            __bok_state: ::core::marker::PhantomData,
        }
    }
}

fn emit_flag_setters(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    bool_setter: BoolSetterPolicy,
    return_ty: &TokenStream,
    method_where: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let cfg = &field.cfg_attrs;
    let deprecated = &field.deprecated_attrs;
    let ckw = const_kw(spec);
    let naming = &MacroDefaults::get().naming;
    let enable_name = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let disable_name = format_ident!(
        "{}{}",
        naming.clear_prefix,
        field.stem,
        span = field.ident.span()
    );
    let set_name = format_ident!(
        "{}{}",
        naming.bool_setter_prefix,
        field.stem,
        span = field.ident.span()
    );
    let enable_docs = field_docs(&field.stem, &field.doc_lines, "Sets", "to `true`");
    let disable_docs = field_docs(&field.stem, &field.doc_lines, "Sets", "to `false`");
    let set_docs = field_docs(&field.stem, &field.doc_lines, "Sets", "to `value`");
    let set_true = build_struct_transition(spec, field, &quote! { true });
    let set_false = build_struct_transition(spec, field, &quote! { false });
    let set_value = build_struct_transition(spec, field, &quote! { value });

    let runtime_setter =
        (bool_setter == BoolSetterPolicy::Emit && set_name != enable_name).then(|| {
            quote! {
                #(#[doc = #set_docs])*
                #(#cfg)*
                #(#deprecated)*
                #[must_use]
                #vis #ckw fn #set_name(self, value: bool) -> #return_ty #method_where {
                    #set_value
                }
            }
        });

    Ok(quote! {
        #(#[doc = #enable_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #ckw fn #enable_name(self) -> #return_ty #method_where {
            #set_true
        }

        #(#[doc = #disable_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #ckw fn #disable_name(self) -> #return_ty #method_where {
            #set_false
        }

        #runtime_setter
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
    let cfg = &field.cfg_attrs;
    let deprecated = &field.deprecated_attrs;
    let method = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let docs = field_docs(&field.stem, &field.doc_lines, "Configures", "via a closure");
    let storage = &field.storage_ident;
    let slot = &field.slot_ident;
    let crate_path = &spec.crate_path;

    let (init_expr, extra_bound) = match &field.requirement {
        FieldRequirement::DefaultExpr(fallback) => (
            quote! {
                match <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage) {
                    ::core::option::Option::Some(value) => value,
                    ::core::option::Option::None => #fallback,
                }
            },
            None,
        ),
        FieldRequirement::Required
        | FieldRequirement::OptionNone
        | FieldRequirement::BoolFalse
        | FieldRequirement::TraitDefault => (
            quote! {
                ::core::option::Option::unwrap_or_default(
                    <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage)
                )
            },
            Some(quote! { #ty: ::core::default::Default }),
        ),
    };
    let expr = quote! { f(#init_expr) };
    let body = build_struct_transition(spec, field, &expr);
    let method_where = setter_where(spec, field, st, extra_bound);

    Ok(quote! {
        #(#[doc = #docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #method(self, f: impl ::core::ops::FnOnce(#ty) -> #ty) -> #return_ty #method_where {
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
    clear_where: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let cfg = &field.cfg_attrs;
    let deprecated = &field.deprecated_attrs;
    let method = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let clear_prefix = &MacroDefaults::get().naming.clear_prefix;
    let clear_method = format_ident!("{clear_prefix}{}", field.stem, span = field.ident.span());
    let docs = field_docs(
        &field.stem,
        &field.doc_lines,
        "Configures",
        "via a closure, initializing from `Default` when absent",
    );
    let clear_docs = field_docs(&field.stem, &field.doc_lines, "Clears", "to `None`");
    let storage = &field.storage_ident;
    let slot = &field.slot_ident;
    let crate_path = &spec.crate_path;
    let set_expr = quote! {
        ::core::option::Option::Some(f(
            ::core::option::Option::unwrap_or_default(
                ::core::option::Option::flatten(
                    <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage)
                )
            )
        ))
    };
    let set_body = build_struct_transition(spec, field, &set_expr);
    let clear_body = build_struct_transition(spec, field, &quote! { ::core::option::Option::None });
    let set_where = setter_where(
        spec,
        field,
        st,
        Some(quote! { #inner: ::core::default::Default }),
    );

    Ok(quote! {
        #(#[doc = #docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #method(self, f: impl ::core::ops::FnOnce(#inner) -> #inner) -> #return_ty #set_where {
            #set_body
        }

        #(#[doc = #clear_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #clear_method(self) -> #return_ty #clear_where {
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
    method_where: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let cfg = &field.cfg_attrs;
    let deprecated = &field.deprecated_attrs;
    let method = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let docs = field_docs(&field.stem, &field.doc_lines, "Sets", "from an iterator");
    let (param_ty, collect_expr) = iter_param_and_collect(mode, shape);
    let body = build_struct_transition(spec, field, &collect_expr);

    Ok(quote! {
        #(#[doc = #docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #method(self, items: #param_ty) -> #return_ty #method_where {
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
    method_where: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let cfg = &field.cfg_attrs;
    let deprecated = &field.deprecated_attrs;
    let ckw = const_kw(spec);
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
    let set_docs = field_docs(&field.stem, &field.doc_lines, "Sets", "to `Some(...)`");
    let clear_docs = field_docs(&field.stem, &field.doc_lines, "Clears", "to `None`");
    let maybe_docs = field_docs(&field.stem, &field.doc_lines, "Sets", "from an `Option`");
    let (param_ty, set_expr, maybe_param_ty, maybe_expr) =
        option_params_and_exprs(inner, conversion);
    let set_body = build_struct_transition(spec, field, &set_expr);
    let clear_body = build_struct_transition(spec, field, &quote! { ::core::option::Option::None });
    let maybe_body = build_struct_transition(spec, field, &maybe_expr);

    Ok(quote! {
        #(#[doc = #set_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #ckw fn #set_method(self, value: #param_ty) -> #return_ty #method_where {
            #set_body
        }

        #(#[doc = #clear_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #ckw fn #clear_method(self) -> #return_ty #method_where {
            #clear_body
        }

        #(#[doc = #maybe_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #ckw fn #maybe_method(self, value: #maybe_param_ty) -> #return_ty #method_where {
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
    method_where: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let cfg = &field.cfg_attrs;
    let deprecated = &field.deprecated_attrs;
    let ckw = const_kw(spec);
    let method = prefixed_ident(&spec.prefix, &field.stem, field.ident.span())?;
    let docs = field_docs(&field.stem, &field.doc_lines, "Sets", "");
    let (param_ty, value_expr) = direct_param_and_expr(ty, conversion);
    let body = build_struct_transition(spec, field, &value_expr);

    Ok(quote! {
        #(#[doc = #docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #ckw fn #method(self, value: #param_ty) -> #return_ty #method_where {
            #body
        }
    })
}
