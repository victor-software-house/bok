//! Shared getter view resolution and emission used by both `#[derive(Getter)]`
//! and `Builder` `#[bok(builder(getter))]` readers.

use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Ident, Type};

use super::{FieldShape, classify_with_copy};
use crate::attr::GetterReturn;

/// How the getter accesses the underlying field value.
pub(crate) enum ValueAccess<'a> {
    /// Direct field access `self.<ident>` (avoids `*(&self.field)`).
    SelfField(&'a Ident),
    /// Borrowed expression yielding `&T`.
    #[cfg(feature = "builder")]
    Borrowed(TokenStream),
}

impl ValueAccess<'_> {
    fn copy_expr(self) -> TokenStream {
        match self {
            Self::SelfField(ident) => quote! { self.#ident },
            #[cfg(feature = "builder")]
            Self::Borrowed(expr) => quote! { *(#expr) },
        }
    }

    fn ref_expr(self) -> TokenStream {
        match self {
            Self::SelfField(ident) => quote! { &self.#ident },
            #[cfg(feature = "builder")]
            Self::Borrowed(expr) => expr,
        }
    }
}

/// Resolved read-only return view for one field type.
pub(crate) enum ResolvedView<'a> {
    Copied(&'a Type),
    SharedRef(&'a Type),
    DerefTarget(&'a Type),
    OptionDerefTarget(&'a Type),
    StrSlice,
    PathSlice,
    VecSlice(&'a Type),
    OptionCopy(&'a Type),
    OptionStr,
    OptionPath,
    OptionVec(&'a Type),
    OptionRef(&'a Type),
}

/// Resolves the return view for `ty` under `mode`, honoring crate-level
/// `copy_types`.
pub(crate) fn resolve_getter_view<'a>(
    ty: &'a Type,
    mode: GetterReturn,
    extra_copy: &BTreeSet<String>,
) -> ResolvedView<'a> {
    match mode {
        GetterReturn::Copy => ResolvedView::Copied(ty),
        GetterReturn::Ref => ResolvedView::SharedRef(ty),
        GetterReturn::Deref => match classify_with_copy(ty, extra_copy) {
            FieldShape::Option(inner) => ResolvedView::OptionDerefTarget(inner),
            FieldShape::Bool
            | FieldShape::CopyPrim
            | FieldShape::OwnedString
            | FieldShape::OwnedPath
            | FieldShape::Reference
            | FieldShape::Vec(_)
            | FieldShape::Other => ResolvedView::DerefTarget(ty),
        },
        GetterReturn::Smart => resolve_smart_view(ty, extra_copy),
    }
}

fn resolve_smart_view<'a>(ty: &'a Type, extra_copy: &BTreeSet<String>) -> ResolvedView<'a> {
    match classify_with_copy(ty, extra_copy) {
        FieldShape::Bool | FieldShape::CopyPrim | FieldShape::Reference => ResolvedView::Copied(ty),
        FieldShape::OwnedString => ResolvedView::StrSlice,
        FieldShape::OwnedPath => ResolvedView::PathSlice,
        FieldShape::Vec(elem) => ResolvedView::VecSlice(elem),
        FieldShape::Option(inner) => match classify_with_copy(inner, extra_copy) {
            FieldShape::Bool | FieldShape::CopyPrim | FieldShape::Reference => {
                ResolvedView::OptionCopy(ty)
            }
            FieldShape::OwnedString => ResolvedView::OptionStr,
            FieldShape::OwnedPath => ResolvedView::OptionPath,
            FieldShape::Vec(elem) => ResolvedView::OptionVec(elem),
            FieldShape::Option(_) | FieldShape::Other => ResolvedView::OptionRef(inner),
        },
        FieldShape::Other => ResolvedView::SharedRef(ty),
    }
}

/// Renders `(return_ty, body_expr, is_const_safe)` for a direct field or
/// assigned required builder slot.
pub(crate) fn render_direct_view(
    view: &ResolvedView<'_>,
    access: ValueAccess<'_>,
) -> (TokenStream, TokenStream, bool) {
    let deref = |ret_ty: TokenStream, ref_expr: TokenStream| {
        (
            ret_ty,
            quote! { ::core::ops::Deref::deref(#ref_expr) },
            false,
        )
    };
    let as_deref = |ret_ty: TokenStream, ref_expr: TokenStream| {
        (
            ret_ty,
            quote! { ::core::option::Option::as_deref(#ref_expr) },
            false,
        )
    };
    match view {
        ResolvedView::Copied(ty) | ResolvedView::OptionCopy(ty) => {
            (quote! { #ty }, access.copy_expr(), true)
        }
        ResolvedView::SharedRef(ty) => (quote! { &#ty }, access.ref_expr(), true),
        ResolvedView::DerefTarget(ty) => deref(
            quote! { &<#ty as ::core::ops::Deref>::Target },
            access.ref_expr(),
        ),
        ResolvedView::OptionDerefTarget(inner) => as_deref(
            quote! { ::core::option::Option<&<#inner as ::core::ops::Deref>::Target> },
            access.ref_expr(),
        ),
        ResolvedView::StrSlice => deref(quote! { &str }, access.ref_expr()),
        ResolvedView::PathSlice => deref(quote! { &::std::path::Path }, access.ref_expr()),
        ResolvedView::VecSlice(elem) => deref(quote! { &[#elem] }, access.ref_expr()),
        ResolvedView::OptionStr => {
            as_deref(quote! { ::core::option::Option<&str> }, access.ref_expr())
        }
        ResolvedView::OptionPath => as_deref(
            quote! { ::core::option::Option<&::std::path::Path> },
            access.ref_expr(),
        ),
        ResolvedView::OptionVec(elem) => as_deref(
            quote! { ::core::option::Option<&[#elem]> },
            access.ref_expr(),
        ),
        ResolvedView::OptionRef(inner) => {
            let ref_expr = access.ref_expr();
            (
                quote! { ::core::option::Option<&#inner> },
                quote! { ::core::option::Option::as_ref(#ref_expr) },
                false,
            )
        }
    }
}

/// Renders `(return_ty, body_expr)` for an optional builder slot
/// (`Option<&T>`).
#[cfg(feature = "builder")]
pub(crate) fn render_optional_view(
    ty: &Type,
    mode: GetterReturn,
    extra_copy: &BTreeSet<String>,
    opt_ref: TokenStream,
) -> (TokenStream, TokenStream) {
    let copied_expr = quote! {
        match #opt_ref {
            ::core::option::Option::Some(__bok_v) => ::core::option::Option::Some(*__bok_v),
            ::core::option::Option::None => ::core::option::Option::None,
        }
    };
    match resolve_getter_view(ty, mode, extra_copy) {
        ResolvedView::Copied(inner) => (quote! { ::core::option::Option<#inner> }, copied_expr),
        ResolvedView::SharedRef(inner) => (quote! { ::core::option::Option<&#inner> }, opt_ref),
        ResolvedView::DerefTarget(inner) => (
            quote! { ::core::option::Option<&<#inner as ::core::ops::Deref>::Target> },
            quote! { ::core::option::Option::map(#opt_ref, ::core::ops::Deref::deref) },
        ),
        ResolvedView::OptionDerefTarget(inner) => (
            quote! { ::core::option::Option<&<#inner as ::core::ops::Deref>::Target> },
            quote! { ::core::option::Option::and_then(#opt_ref, ::core::option::Option::as_deref) },
        ),
        ResolvedView::StrSlice => (
            quote! { ::core::option::Option<&str> },
            quote! { ::core::option::Option::map(#opt_ref, ::core::ops::Deref::deref) },
        ),
        ResolvedView::PathSlice => (
            quote! { ::core::option::Option<&::std::path::Path> },
            quote! { ::core::option::Option::map(#opt_ref, ::core::ops::Deref::deref) },
        ),
        ResolvedView::VecSlice(elem) => (
            quote! { ::core::option::Option<&[#elem]> },
            quote! { ::core::option::Option::map(#opt_ref, ::core::ops::Deref::deref) },
        ),
        ResolvedView::OptionCopy(_) => {
            let FieldShape::Option(inner) = classify_with_copy(ty, extra_copy) else {
                return (quote! { ::core::option::Option<&#ty> }, opt_ref);
            };
            (
                quote! { ::core::option::Option<#inner> },
                quote! { ::core::option::Option::flatten(#copied_expr) },
            )
        }
        ResolvedView::OptionStr => (
            quote! { ::core::option::Option<&str> },
            quote! { ::core::option::Option::and_then(#opt_ref, ::core::option::Option::as_deref) },
        ),
        ResolvedView::OptionPath => (
            quote! { ::core::option::Option<&::std::path::Path> },
            quote! { ::core::option::Option::and_then(#opt_ref, ::core::option::Option::as_deref) },
        ),
        ResolvedView::OptionVec(elem) => (
            quote! { ::core::option::Option<&[#elem]> },
            quote! { ::core::option::Option::and_then(#opt_ref, ::core::option::Option::as_deref) },
        ),
        ResolvedView::OptionRef(inner) => (
            quote! { ::core::option::Option<&#inner> },
            quote! { ::core::option::Option::and_then(#opt_ref, ::core::option::Option::as_ref) },
        ),
    }
}
