//! Typestate module generation for `bok` builders.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::punctuated::Punctuated;
use syn::token::Paren;
use syn::{Ident, Path, PathSegment, Token, VisRestricted, Visibility, parse_quote};

use super::spec::{BuilderFieldSpec, BuilderSpec};
use crate::attr::cfg_pred;

/// Emits the companion typestate module (`<struct>_builder`).
pub(crate) fn emit_state_mod(spec: &BuilderSpec) -> TokenStream {
    let mod_ident = &spec.state_mod;
    let mod_vis = &spec.vis;
    let item_vis = child_vis(mod_vis, 1);
    let member_vis = child_vis(mod_vis, 2);
    let crate_path = &spec.crate_path;
    let builder_name = &spec.builder_name;
    let mod_doc = format!(" Typestate markers for [`{builder_name}`].");

    let slot_assoc_defs = spec.fields.iter().map(|field| {
        let slot = &field.slot_ident;
        let doc = format!(" Typestate slot for `{}`.", field.ident);
        quote! {
            #[doc = #doc]
            type #slot: #crate_path::state::FieldSlot;
        }
    });

    let empty_assoc_impls = spec.fields.iter().map(|field| {
        let slot = &field.slot_ident;
        cfg_pred(&field.cfg_attrs).map_or_else(
            || quote! { type #slot = #crate_path::state::Unset; },
            |pred| {
                quote! {
                    #[cfg(#pred)]
                    type #slot = #crate_path::state::Unset;
                    #[cfg(not(#pred))]
                    type #slot = #crate_path::state::Set<members::#slot>;
                }
            },
        )
    });

    let all_set_block = spec.emits_all_set().then(|| emit_all_set(spec, &item_vis));
    let transitions = emit_transitions(spec, &item_vis);
    let is_complete_block = emit_is_complete(spec, &item_vis);

    let member_defs = spec.fields.iter().map(|field| {
        let slot = &field.slot_ident;
        let doc = format!(" Field marker for `{}`.", field.ident);
        quote! {
            #[doc = #doc]
            #[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
            #member_vis struct #slot;
        }
    });

    let cfg_attrs = &spec.cfg_attrs;
    quote! {
        #(#cfg_attrs)*
        #[doc = #mod_doc]
        #mod_vis mod #mod_ident {
            /// Sealed marker trait describing the assignment state of each field.
            #item_vis trait State: private::Sealed {
                #(#slot_assoc_defs)*
            }

            /// Initial builder state with no fields set.
            #[derive(
                ::core::clone::Clone,
                ::core::marker::Copy,
                ::core::fmt::Debug,
                ::core::default::Default
            )]
            #item_vis struct Empty;

            impl private::Sealed for Empty {}

            #[diagnostic::do_not_recommend]
            impl State for Empty {
                #(#empty_assoc_impls)*
            }

            #all_set_block

            #transitions

            #is_complete_block

            /// Field marker types for readable compiler errors.
            #item_vis mod members {
                #(#member_defs)*
            }

            mod private {
                pub trait Sealed {}
            }
        }
    }
}

fn emit_all_set(spec: &BuilderSpec, item_vis: &Visibility) -> TokenStream {
    let crate_path = &spec.crate_path;
    let preset_impls = spec.fields.iter().map(|field| {
        let slot = &field.slot_ident;
        cfg_pred(&field.cfg_attrs).map_or_else(
            || quote! { type #slot = #crate_path::state::PreSet<members::#slot>; },
            |pred| {
                quote! {
                    #[cfg(#pred)]
                    type #slot = #crate_path::state::PreSet<members::#slot>;
                    #[cfg(not(#pred))]
                    type #slot = #crate_path::state::Set<members::#slot>;
                }
            },
        )
    });
    quote! {
        /// State where every field is pre-populated by `to_builder()`.
        #[derive(
            ::core::clone::Clone,
            ::core::marker::Copy,
            ::core::fmt::Debug,
            ::core::default::Default
        )]
        #item_vis struct AllSet;

        impl private::Sealed for AllSet {}

        #[diagnostic::do_not_recommend]
        impl State for AllSet {
            #(#preset_impls)*
        }
    }
}

fn emit_transitions(spec: &BuilderSpec, item_vis: &Visibility) -> TokenStream {
    let crate_path = &spec.crate_path;
    let transitions = spec.fields.iter().filter(|field| !field.is_skipped()).map(|field| {
        let set_ident = &field.setter_state_ident;
        let target_slot = &field.slot_ident;
        let field_cfg = &field.cfg_attrs;
        let doc = format!(" Transition marking `{}` as set.", field.ident);
        let assoc_impls = spec.fields.iter().map(|other| {
            let slot = &other.slot_ident;
            if other.slot_ident == *target_slot {
                quote! {
                    type #slot = #crate_path::state::Set<members::#slot>;
                }
            } else {
                quote! {
                    type #slot = S::#slot;
                }
            }
        });
        quote! {
            #(#field_cfg)*
            #[doc = #doc]
            #[derive(
                ::core::clone::Clone,
                ::core::marker::Copy,
                ::core::fmt::Debug,
                ::core::default::Default
            )]
            #item_vis struct #set_ident<S: State = Empty>(::core::marker::PhantomData<fn() -> S>);

            #(#field_cfg)*
            impl<S: State> private::Sealed for #set_ident<S> {}

            #(#field_cfg)*
            #[diagnostic::do_not_recommend]
            impl<S: State> State for #set_ident<S> {
                #(#assoc_impls)*
            }
        }
    });
    quote! { #(#transitions)* }
}

fn emit_is_complete(spec: &BuilderSpec, item_vis: &Visibility) -> TokenStream {
    let crate_path = &spec.crate_path;
    let required: Vec<&BuilderFieldSpec> = spec
        .fields
        .iter()
        .filter(|field| field.is_required())
        .collect();

    if required.is_empty() {
        return quote! {
            /// State bound satisfied once every required field is set.
            #item_vis trait IsComplete: State {}

            #[diagnostic::do_not_recommend]
            impl<S: State> IsComplete for S {}
        };
    }

    let super_bounds = required.iter().map(|field| {
        let slot = &field.slot_ident;
        quote! { #slot: #crate_path::state::AssignedSlot<members::#slot> }
    });
    let where_bounds = required.iter().map(|field| {
        let slot = &field.slot_ident;
        quote! { S::#slot: #crate_path::state::AssignedSlot<members::#slot> }
    });

    quote! {
        /// State bound satisfied once every required field is set.
        #item_vis trait IsComplete: State<#(#super_bounds),*> {}

        #[diagnostic::do_not_recommend]
        impl<S> IsComplete for S
        where
            S: State,
            #(#where_bounds,)*
        {}
    }
}

/// Computes the exact visibility for items nested `depth` child modules below
/// `parent_vis` so `unreachable_pub` never fires.
pub(crate) fn child_vis(parent_vis: &Visibility, depth: usize) -> Visibility {
    match parent_vis {
        Visibility::Public(_) => parent_vis.clone(),
        Visibility::Inherited => super_vis(depth),
        Visibility::Restricted(restricted) => {
            let Some(first) = restricted.path.segments.first() else {
                return super_vis(depth);
            };
            match first.ident.to_string().as_str() {
                "self" => {
                    let rest: Vec<&PathSegment> = restricted.path.segments.iter().skip(1).collect();
                    prepend_supers(&rest, depth)
                }
                "super" => {
                    let all: Vec<&PathSegment> = restricted.path.segments.iter().collect();
                    prepend_supers(&all, depth)
                }
                _ => parent_vis.clone(),
            }
        }
    }
}

fn super_vis(depth: usize) -> Visibility {
    match depth {
        0 | 1 => parse_quote!(pub(super)),
        _ => prepend_supers(&[], depth),
    }
}

fn prepend_supers(tail: &[&PathSegment], depth: usize) -> Visibility {
    let mut segments = Punctuated::new();
    for _ in 0..depth {
        segments.push(PathSegment::from(Ident::new("super", Span::call_site())));
    }
    for segment in tail {
        segments.push((*segment).clone());
    }
    Visibility::Restricted(VisRestricted {
        pub_token: Token![pub](Span::call_site()),
        paren_token: Paren::default(),
        in_token: Some(Token![in](Span::call_site())),
        path: Box::new(Path {
            leading_colon: None,
            segments,
        }),
    })
}
