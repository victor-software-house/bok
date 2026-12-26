//! Code generation for `#[derive(bok::Getters)]`.

#[cfg(test)]
mod tests;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Field, Fields, Ident, Result, Type, Visibility, parse2};

use crate::attr::{
    DeriveTarget, FieldOptions, GetterReturn, MutPolicy, StructOptions, field_docs, first_doc_line,
    prefixed_ident, raw_stem,
};
use crate::classify::{FieldShape, classify};

/// Expands `#[derive(Getters)]` for a named-field struct.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let struct_opts = StructOptions::parse(&parsed.attrs, DeriveTarget::Getters)?;
    let fields = named_fields(&parsed)?;

    let mut methods = Vec::with_capacity(fields.len());
    for field in fields {
        let field_opts = FieldOptions::parse(&field.attrs, DeriveTarget::Getters)?;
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
                "`#[derive(Getters)]` requires a struct with named fields; tuple structs are not supported",
            )),
            Fields::Unit => Err(Error::new(
                input.ident.span(),
                "`#[derive(Getters)]` requires a struct with named fields; unit structs have no fields",
            )),
        },
        Data::Enum(_) => Err(Error::new(
            input.ident.span(),
            "`#[derive(Getters)]` only supports structs with named fields, not enums",
        )),
        Data::Union(_) => Err(Error::new(
            input.ident.span(),
            "`#[derive(Getters)]` only supports structs with named fields, not unions",
        )),
    }
}

enum GetterView<'a> {
    Copied(&'a Type),
    SharedRef(&'a Type),
    DerefTarget(&'a Type),
    StrSlice,
    PathSlice,
    VecSlice(&'a Type),
    OptionCopy(&'a Type),
    OptionStr,
    OptionPath,
    OptionVec(&'a Type),
    OptionRef(&'a Type),
}

fn expand_field(
    field: &Field,
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
    struct_vis: &Visibility,
) -> Result<TokenStream> {
    if field_opts.skip.is_some() {
        return Ok(TokenStream::new());
    }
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
    let prefix = struct_opts.prefix.resolve("");
    let doc_hint = first_doc_line(&field.attrs);

    let mode = field_opts
        .getter_return
        .map_or(struct_opts.getter_return, |(policy, _)| policy);
    let view = resolve_view(&field.ty, mode);
    let method = prefixed_ident(prefix, &stem, ident.span())?;
    let docs = field_docs(&stem, doc_hint.as_deref(), "Returns", "");
    let getter = emit_getter(vis, &method, ident, &view, &docs);

    let mut_policy = field_opts
        .mut_policy
        .map_or(struct_opts.mut_policy, |(policy, _)| policy);
    let mut_getter = match mut_policy {
        MutPolicy::ReadOnly => TokenStream::new(),
        MutPolicy::WithMut => {
            let mut_name = format_ident!("{prefix}{stem}_mut", span = ident.span());
            let mut_docs = field_docs(
                &stem,
                doc_hint.as_deref(),
                "Returns a mutable reference to",
                "",
            );
            let ty = &field.ty;
            quote! {
                #(#[doc = #mut_docs])*
                #[must_use]
                #vis fn #mut_name(&mut self) -> &mut #ty {
                    &mut self.#ident
                }
            }
        }
    };

    Ok(quote! {
        #getter
        #mut_getter
    })
}

fn resolve_view(ty: &Type, mode: GetterReturn) -> GetterView<'_> {
    match mode {
        GetterReturn::Copy => GetterView::Copied(ty),
        GetterReturn::Ref => GetterView::SharedRef(ty),
        GetterReturn::Deref => GetterView::DerefTarget(ty),
        GetterReturn::Smart => resolve_smart_view(ty),
    }
}

fn resolve_smart_view(ty: &Type) -> GetterView<'_> {
    match classify(ty) {
        FieldShape::Bool | FieldShape::CopyPrim | FieldShape::Reference => GetterView::Copied(ty),
        FieldShape::OwnedString => GetterView::StrSlice,
        FieldShape::OwnedPath => GetterView::PathSlice,
        FieldShape::Vec(elem) => GetterView::VecSlice(elem),
        FieldShape::Option(inner) => match classify(inner) {
            FieldShape::Bool | FieldShape::CopyPrim | FieldShape::Reference => {
                GetterView::OptionCopy(ty)
            }
            FieldShape::OwnedString => GetterView::OptionStr,
            FieldShape::OwnedPath => GetterView::OptionPath,
            FieldShape::Vec(elem) => GetterView::OptionVec(elem),
            FieldShape::Option(_) | FieldShape::Other => GetterView::OptionRef(inner),
        },
        FieldShape::Other => GetterView::SharedRef(ty),
    }
}

fn emit_getter(
    vis: &Visibility,
    method: &Ident,
    field: &Ident,
    view: &GetterView<'_>,
    docs: &[String],
) -> TokenStream {
    match view {
        GetterView::Copied(ty) | GetterView::OptionCopy(ty) => quote! {
            #(#[doc = #docs])*
            #[must_use]
            #vis const fn #method(&self) -> #ty {
                self.#field
            }
        },
        GetterView::SharedRef(ty) => quote! {
            #(#[doc = #docs])*
            #[must_use]
            #vis const fn #method(&self) -> &#ty {
                &self.#field
            }
        },
        GetterView::DerefTarget(ty) => quote! {
            #(#[doc = #docs])*
            #[must_use]
            #vis fn #method(&self) -> &<#ty as ::core::ops::Deref>::Target {
                ::core::ops::Deref::deref(&self.#field)
            }
        },
        GetterView::StrSlice => quote! {
            #(#[doc = #docs])*
            #[must_use]
            #vis fn #method(&self) -> &str {
                self.#field.as_str()
            }
        },
        GetterView::PathSlice => quote! {
            #(#[doc = #docs])*
            #[must_use]
            #vis fn #method(&self) -> &::std::path::Path {
                self.#field.as_path()
            }
        },
        GetterView::VecSlice(elem) => quote! {
            #(#[doc = #docs])*
            #[must_use]
            #vis fn #method(&self) -> &[#elem] {
                self.#field.as_slice()
            }
        },
        GetterView::OptionStr => quote! {
            #(#[doc = #docs])*
            #[must_use]
            #vis fn #method(&self) -> ::core::option::Option<&str> {
                ::core::option::Option::as_deref(&self.#field)
            }
        },
        GetterView::OptionPath => quote! {
            #(#[doc = #docs])*
            #[must_use]
            #vis fn #method(&self) -> ::core::option::Option<&::std::path::Path> {
                ::core::option::Option::as_deref(&self.#field)
            }
        },
        GetterView::OptionVec(elem) => quote! {
            #(#[doc = #docs])*
            #[must_use]
            #vis fn #method(&self) -> ::core::option::Option<&[#elem]> {
                ::core::option::Option::as_deref(&self.#field)
            }
        },
        GetterView::OptionRef(inner) => quote! {
            #(#[doc = #docs])*
            #[must_use]
            #vis fn #method(&self) -> ::core::option::Option<&#inner> {
                ::core::option::Option::as_ref(&self.#field)
            }
        },
    }
}
