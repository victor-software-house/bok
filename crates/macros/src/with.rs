//! Code generation for `#[derive(bok::With)]`.

#[cfg(test)]
mod tests;

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{
    Data, DeriveInput, Error, ExprClosure, Field, Fields, Ident, Pat, PatType, Result, Type,
    Visibility, parse2,
};

use crate::attr::{
    BoolPolicy, FieldMode, FieldOptions, IntoPolicy, IterMode, StructOptions, first_doc_line,
    raw_stem,
};
use crate::classify::{CollectionShape, collection_shape, is_bool, is_default_into, option_inner};
use crate::defaults::MacroDefaults;

/// Expands `#[derive(With)]` for a named-field struct.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let struct_opts = StructOptions::parse(&parsed.attrs)?;
    let fields = named_fields(&parsed)?;

    let mut methods = Vec::with_capacity(fields.len());
    for field in fields {
        let field_opts = FieldOptions::parse(&field.attrs)?;
        methods.push(expand_field(field, &struct_opts, &field_opts, &parsed.vis)?);
    }

    let name = &parsed.ident;
    let (impl_generics, ty_generics, where_clause) = parsed.generics.split_for_impl();

    Ok(quote! {
        impl #impl_generics #name #ty_generics #where_clause {
            #(#methods)*
        }
    })
}

fn named_fields(input: &DeriveInput) -> Result<Vec<&Field>> {
    match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(named) => Ok(named.named.iter().collect()),
            Fields::Unnamed(_) => Err(Error::new(
                input.ident.span(),
                "`#[derive(With)]` requires a struct with named fields; tuple structs are not supported",
            )),
            Fields::Unit => Err(Error::new(
                input.ident.span(),
                "`#[derive(With)]` requires a struct with named fields; unit structs have no fields to update",
            )),
        },
        Data::Enum(_) => Err(Error::new(
            input.ident.span(),
            "`#[derive(With)]` only supports structs with named fields, not enums",
        )),
        Data::Union(_) => Err(Error::new(
            input.ident.span(),
            "`#[derive(With)]` only supports structs with named fields, not unions",
        )),
    }
}

#[derive(Clone, Copy)]
enum Conversion {
    Exact,
    Into,
}

enum FieldStrategy<'a> {
    Skip,
    Flag,
    Nested(&'a Type),
    NestedOption(&'a Type),
    Iter {
        mode: IterMode,
        shape: CollectionShape<'a>,
    },
    CustomWith(&'a ExprClosure),
    Optional {
        inner: &'a Type,
        conversion: Conversion,
    },
    Direct {
        ty: &'a Type,
        conversion: Conversion,
    },
}

struct FieldContext<'a> {
    ident: &'a Ident,
    stem: String,
    vis: &'a Visibility,
    prefix: &'a str,
    doc_hint: Option<String>,
}

fn expand_field(
    field: &Field,
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
    struct_vis: &Visibility,
) -> Result<TokenStream> {
    let Some(ident) = field.ident.as_ref() else {
        return Err(Error::new(field.span(), "expected a named struct field"));
    };
    let vis = field_opts
        .vis
        .as_ref()
        .map(|(vis, _)| vis)
        .or(struct_opts.vis.as_ref())
        .unwrap_or(struct_vis);
    let stem = field_opts
        .rename
        .as_ref()
        .map_or_else(|| raw_stem(ident), |(name, _)| name.clone());
    let ctx = FieldContext {
        ident,
        stem,
        vis,
        prefix: struct_opts.prefix.as_str(),
        doc_hint: first_doc_line(&field.attrs),
    };
    let strategy = resolve_strategy(field, struct_opts, field_opts)?;
    emit_strategy(&ctx, &strategy)
}

fn resolve_strategy<'a>(
    field: &'a Field,
    struct_opts: &StructOptions,
    field_opts: &'a FieldOptions,
) -> Result<FieldStrategy<'a>> {
    match (&field_opts.skip, &field_opts.mode) {
        (Some(_), _) => Ok(FieldStrategy::Skip),
        (None, Some((FieldMode::CustomWith(closure), _))) => Ok(FieldStrategy::CustomWith(closure)),
        (None, Some((FieldMode::Nested, _))) => Ok(option_inner(&field.ty).map_or(
            FieldStrategy::Nested(&field.ty),
            FieldStrategy::NestedOption,
        )),
        (None, Some((FieldMode::Iter(mode), span))) => {
            let shape = collection_shape(&field.ty).ok_or_else(|| {
                Error::new(
                    *span,
                    "`#[bok(iter)]` and `#[bok(iter_into)]` require a standard collection type such as `Vec<T>`, `BTreeSet<T>`, or `BTreeMap<K, V>`",
                )
            })?;
            Ok(FieldStrategy::Iter { mode: *mode, shape })
        }
        (None, None) => resolve_default_strategy(field, struct_opts, field_opts),
    }
}

fn resolve_default_strategy<'a>(
    field: &'a Field,
    struct_opts: &StructOptions,
    field_opts: &'a FieldOptions,
) -> Result<FieldStrategy<'a>> {
    if is_bool(&field.ty) {
        let policy = field_opts
            .bool_policy
            .map_or(struct_opts.bool_policy, |(policy, _)| policy);
        return Ok(match policy {
            BoolPolicy::Flag => FieldStrategy::Flag,
            BoolPolicy::Param => FieldStrategy::Direct {
                ty: &field.ty,
                conversion: Conversion::Exact,
            },
        });
    }
    if let Some((_, span)) = field_opts.bool_policy {
        return Err(Error::new(
            span,
            "`flag` and `bool_param` only apply to `bool` fields",
        ));
    }
    let into_policy = field_opts
        .into
        .map_or(struct_opts.into, |(policy, _)| policy);
    Ok(option_inner(&field.ty).map_or_else(
        || FieldStrategy::Direct {
            ty: &field.ty,
            conversion: resolve_conversion(into_policy, &field.ty),
        },
        |inner| FieldStrategy::Optional {
            inner,
            conversion: resolve_conversion(into_policy, inner),
        },
    ))
}

fn resolve_conversion(policy: IntoPolicy, ty: &Type) -> Conversion {
    match policy {
        IntoPolicy::Smart if is_default_into(ty) => Conversion::Into,
        IntoPolicy::Smart | IntoPolicy::Exact => Conversion::Exact,
        IntoPolicy::Into => Conversion::Into,
    }
}

fn emit_strategy(ctx: &FieldContext<'_>, strategy: &FieldStrategy<'_>) -> Result<TokenStream> {
    match strategy {
        FieldStrategy::Skip => Ok(TokenStream::new()),
        FieldStrategy::Flag => emit_flag(ctx),
        FieldStrategy::Nested(ty) => emit_nested(ctx, ty),
        FieldStrategy::NestedOption(inner) => emit_nested_option(ctx, inner),
        FieldStrategy::Iter { mode, shape } => emit_iter(ctx, *mode, shape),
        FieldStrategy::CustomWith(closure) => emit_custom_with(ctx, closure),
        FieldStrategy::Optional { inner, conversion } => emit_option(ctx, inner, *conversion),
        FieldStrategy::Direct { ty, conversion } => emit_direct(ctx, ty, *conversion),
    }
}

fn emit_flag(ctx: &FieldContext<'_>) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let enable_name = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let disable_name = format_ident!("without_{}", ctx.stem, span = field.span());
    let enable_docs = field_docs(ctx, "Sets", "to `true`");
    let disable_docs = field_docs(ctx, "Sets", "to `false`");

    Ok(quote! {
        #(#[doc = #enable_docs])*
        #[must_use]
        #vis fn #enable_name(mut self) -> Self {
            self.#field = true;
            self
        }

        #(#[doc = #disable_docs])*
        #[must_use]
        #vis fn #disable_name(mut self) -> Self {
            self.#field = false;
            self
        }
    })
}

fn emit_nested(ctx: &FieldContext<'_>, ty: &Type) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = field_docs(ctx, "Transforms", "in place via a closure");

    Ok(quote! {
        #(#[doc = #docs])*
        #[must_use]
        #vis fn #method(mut self, update: impl ::core::ops::FnOnce(#ty) -> #ty) -> Self {
            self.#field = update(self.#field);
            self
        }
    })
}

fn emit_nested_option(ctx: &FieldContext<'_>, inner: &Type) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let clear_method = format_ident!("without_{}", ctx.stem, span = field.span());
    let docs = field_docs(
        ctx,
        "Transforms",
        "via a closure, initializing from `Default` when absent",
    );
    let clear_docs = field_docs(ctx, "Clears", "to `None`");

    Ok(quote! {
        #(#[doc = #docs])*
        #[must_use]
        #vis fn #method(mut self, update: impl ::core::ops::FnOnce(#inner) -> #inner) -> Self
        where
            #inner: ::core::default::Default,
        {
            let current = ::core::option::Option::unwrap_or_default(self.#field);
            self.#field = ::core::option::Option::Some(update(current));
            self
        }

        #(#[doc = #clear_docs])*
        #[must_use]
        #vis fn #clear_method(mut self) -> Self {
            self.#field = ::core::option::Option::None;
            self
        }
    })
}

fn emit_iter(
    ctx: &FieldContext<'_>,
    mode: IterMode,
    shape: &CollectionShape<'_>,
) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = field_docs(ctx, "Replaces", "from an iterator");

    let (param_ty, collect_expr) = match (mode, shape) {
        (IterMode::Exact, CollectionShape::Sequence(elem)) => (
            quote! { impl ::core::iter::IntoIterator<Item = #elem> },
            quote! { ::core::iter::Iterator::collect(::core::iter::IntoIterator::into_iter(items)) },
        ),
        (IterMode::Into, CollectionShape::Sequence(elem)) => (
            quote! { impl ::core::iter::IntoIterator<Item = impl ::core::convert::Into<#elem>> },
            quote! {
                ::core::iter::Iterator::collect(
                    ::core::iter::Iterator::map(
                        ::core::iter::IntoIterator::into_iter(items),
                        ::core::convert::Into::into,
                    )
                )
            },
        ),
        (IterMode::Exact, CollectionShape::Map { key, val }) => (
            quote! { impl ::core::iter::IntoIterator<Item = (#key, #val)> },
            quote! { ::core::iter::Iterator::collect(::core::iter::IntoIterator::into_iter(items)) },
        ),
        (IterMode::Into, CollectionShape::Map { key, val }) => (
            quote! {
                impl ::core::iter::IntoIterator<
                    Item = (impl ::core::convert::Into<#key>, impl ::core::convert::Into<#val>),
                >
            },
            quote! {
                ::core::iter::Iterator::collect(
                    ::core::iter::Iterator::map(
                        ::core::iter::IntoIterator::into_iter(items),
                        |(key, val)| (::core::convert::Into::into(key), ::core::convert::Into::into(val)),
                    )
                )
            },
        ),
    };

    Ok(quote! {
        #(#[doc = #docs])*
        #[must_use]
        #vis fn #method(mut self, items: #param_ty) -> Self {
            self.#field = #collect_expr;
            self
        }
    })
}

fn emit_custom_with(ctx: &FieldContext<'_>, closure: &ExprClosure) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = field_docs(ctx, "Updates", "using its custom conversion");

    let mut params = Vec::with_capacity(closure.inputs.len());
    let mut arg_names = Vec::with_capacity(closure.inputs.len());
    for (index, input) in closure.inputs.iter().enumerate() {
        let Pat::Type(PatType {
            pat,
            ty,
            attrs: _,
            colon_token: _,
        }) = input
        else {
            return Err(Error::new(
                input.span(),
                "`#[bok(with = |param: Type| ...)]` requires explicit parameter types",
            ));
        };
        let arg_ident = if let Pat::Ident(pat_ident) = pat.as_ref()
            && pat_ident.ident != "self"
        {
            pat_ident.ident.clone()
        } else {
            format_ident!("__bok_arg{index}", span = pat.span())
        };
        params.push(quote! { #arg_ident: #ty });
        arg_names.push(arg_ident);
    }
    let signature = if params.is_empty() {
        quote! { mut self }
    } else {
        quote! { mut self, #(#params),* }
    };

    Ok(quote! {
        #(#[doc = #docs])*
        #[must_use]
        #vis fn #method(#signature) -> Self {
            self.#field = ::core::convert::identity(#closure)(#(#arg_names),*);
            self
        }
    })
}

fn emit_option(
    ctx: &FieldContext<'_>,
    inner: &Type,
    conversion: Conversion,
) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let set_method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let clear_method = format_ident!("without_{}", ctx.stem, span = field.span());
    let maybe_method = format_ident!("maybe_{}", ctx.stem, span = field.span());
    let set_docs = field_docs(ctx, "Sets", "to `Some(...)`");
    let clear_docs = field_docs(ctx, "Clears", "to `None`");
    let maybe_docs = field_docs(ctx, "Sets", "from an `Option`");

    let (param_ty, value_expr) = match conversion {
        Conversion::Into => (
            quote! { impl ::core::convert::Into<#inner> },
            quote! { ::core::convert::Into::into(value) },
        ),
        Conversion::Exact => (quote! { #inner }, quote! { value }),
    };

    let (maybe_param_ty, maybe_expr) = match conversion {
        Conversion::Into => (
            quote! { ::core::option::Option<impl ::core::convert::Into<#inner>> },
            quote! { ::core::option::Option::map(value, ::core::convert::Into::into) },
        ),
        Conversion::Exact => (quote! { ::core::option::Option<#inner> }, quote! { value }),
    };

    Ok(quote! {
        #(#[doc = #set_docs])*
        #[must_use]
        #vis fn #set_method(mut self, value: #param_ty) -> Self {
            self.#field = ::core::option::Option::Some(#value_expr);
            self
        }

        #(#[doc = #clear_docs])*
        #[must_use]
        #vis fn #clear_method(mut self) -> Self {
            self.#field = ::core::option::Option::None;
            self
        }

        #(#[doc = #maybe_docs])*
        #[must_use]
        #vis fn #maybe_method(mut self, value: #maybe_param_ty) -> Self {
            self.#field = #maybe_expr;
            self
        }
    })
}

fn emit_direct(ctx: &FieldContext<'_>, ty: &Type, conversion: Conversion) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = field_docs(ctx, "Returns `self` with", "updated");

    let (param_ty, value_expr) = match conversion {
        Conversion::Into => (
            quote! { impl ::core::convert::Into<#ty> },
            quote! { ::core::convert::Into::into(value) },
        ),
        Conversion::Exact => (quote! { #ty }, quote! { value }),
    };

    Ok(quote! {
        #(#[doc = #docs])*
        #[must_use]
        #vis fn #method(mut self, value: #param_ty) -> Self {
            self.#field = #value_expr;
            self
        }
    })
}

fn prefixed_ident(prefix: &str, stem: &str, span: Span) -> Result<Ident> {
    if prefix.is_empty() {
        if MacroDefaults::get().is_reserved_bare(stem) {
            return Err(Error::new(
                span,
                format!(
                    r#"cannot generate method `{stem}` without a prefix; add a prefix or `#[bok(rename = "...")]`"#
                ),
            ));
        }
        if syn::parse_str::<Ident>(stem).is_ok() {
            Ok(Ident::new(stem, span))
        } else {
            Ok(Ident::new_raw(stem, span))
        }
    } else {
        Ok(format_ident!("{prefix}{stem}", span = span))
    }
}

fn field_docs(ctx: &FieldContext<'_>, verb: &str, tail: &str) -> Vec<String> {
    let stem = &ctx.stem;
    let summary = format!(" {verb} `{stem}` {tail}.");
    match &ctx.doc_hint {
        Some(hint) => vec![summary, String::new(), format!(" {hint}")],
        None => vec![summary],
    }
}
