//! Rust struct and enum helpers between `bon` and Lombok.
//!
//! `bok` pairs typestate builders with functional `with_*` updates, getters,
//! and enum string codecs under one `#[bok(...)]` attribute.
//!
//! # Features
//!
//! - `builder`: typestate struct and function builders with `to_builder`.
//! - `with`: consuming `with_*` updates, nested transforms, and flag toggles.
//! - `getters`: readers (`foo()`, `foo_mut()`) with no `get_` prefix.
//! - `enum-str`: `const fn as_str`, `Display`, and `FromStr` for unit enums.
//! - `alloc`: heap helpers in `no_std` builds.
//! - `std`: standard library support (on by default).

#![no_std]

#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "std")]
extern crate std;

#[cfg(feature = "builder")]
pub mod state;
