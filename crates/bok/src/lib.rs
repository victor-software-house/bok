//! Rust struct and enum ergonomics between `bon` and Lombok.
//!
//! `bok` combines compile-time typestate builders ([`Builder`], [`builder`]),
//! functional `with_*` updates ([`With`]), borrowed readers ([`Getters`]),
//! `#![no_std]` unit-enum codecs ([`EnumStr`]), and compile-time declarative
//! defaults ([`Defaults`]) behind one shared `#[bok(...)]` attribute.
//!
//! ## Quick start
//!
//! ```
//! # #[cfg(all(feature = "builder", feature = "with", feature = "getters", feature = "std"))]
//! # {
//! use core::time::Duration;
//! use bok::{Builder, Getters, With};
//!
//! #[derive(Clone, Debug, Default, PartialEq, Eq, With, Getters)]
//! pub struct HttpConfig {
//!     pub timeout: Duration,
//!     pub allow_private_hosts: bool,
//!     pub user_agent: Option<String>,
//! }
//!
//! #[derive(Clone, Debug, PartialEq, Eq, Builder, Getters)]
//! pub struct AppConfig {
//!     pub host: String,
//!     #[bok(nested, default)]
//!     pub http: HttpConfig,
//! }
//!
//! let cfg = AppConfig::builder()
//!     .host("api.example.com")
//!     .http(|http| {
//!         http.with_timeout(Duration::from_secs(5))
//!             .with_allow_private_hosts()
//!             .with_user_agent("bok/0.1")
//!     })
//!     .build();
//!
//! assert_eq!(cfg.host(), "api.example.com");
//! assert!(cfg.http().allow_private_hosts());
//! assert_eq!(cfg.http().user_agent(), Some("bok/0.1"));
//! # }
//! ```
//!
//! ## Structured errors, crate config, and typestate
//!
//! - `[package.metadata.bok]` (or an external `config = "bok.toml"` file) sets
//!   crate-wide defaults, per-derive policies, and custom `copy_types` shared
//!   across [`Getters`] and [`Builder`] getters.
//! - [`ParseEnumError`], [`ParseEnumReason`], [`CaseSensitivity`], and
//!   [`ParseEnumFormatter`] provide `#![no_std]` `Copy` error metadata and
//!   deferred i18n formatting for [`EnumStr`].
//! - [`state`] defines the zero-overhead typestate markers and slot storage
//!   used by [`Builder`] and [`builder`].
//!
//! ## Cargo features
//!
//! Every feature is additive. Compiling with `--no-default-features` stays
//! `#![no_std]` with zero dependencies.
//!
//! - `builder` *(default)*: [`Builder`] derive, `.to_builder()`, and
//!   [`builder`] attribute for functions and inherent `impl` blocks.
//! - `with` *(default)*: [`With`] derive for consuming `with_*` updates, nested
//!   transforms, and flag toggles.
//! - `getters` *(default)*: [`Getters`] derive for `foo()` and `foo_mut()`
//!   readers with no `get_` prefix.
//! - `enum-str` *(default)*: [`EnumStr`] derive and [`ParseEnumError`].
//! - `partial` *(default)*: [`Partial`] derive for companion `Partial<Name>`
//!   overlay structs with `.apply_to()`, `.merge()`, and `.is_empty()`.
//! - `defaults-toml`: [`Defaults`] derive for compile-time TOML files.
//! - `defaults-yaml`: [`Defaults`] derive for compile-time YAML files.
//! - `defaults`: enables both `defaults-toml` and `defaults-yaml`.
//! - `alloc`: heap helpers in `#![no_std]` builds.
//! - `std` *(default)*: standard library support.

#![no_std]
#![cfg_attr(docsrs, feature(doc_cfg))]

/// Internal re-exports used by `bok` procedural macros for `#![no_std]`
/// hygiene.
#[doc(hidden)]
pub mod __private {
    #[cfg(feature = "alloc")]
    pub extern crate alloc;
    #[cfg(feature = "std")]
    pub extern crate std;

    /// Compares two strings ignoring ASCII case in `const` contexts.
    #[must_use]
    pub const fn eq_ignore_ascii_case(left: &str, right: &str) -> bool {
        let mut a = left.as_bytes();
        let mut b = right.as_bytes();
        if a.len() != b.len() {
            return false;
        }
        while let (Some((&ab, a_rest)), Some((&bb, b_rest))) = (a.split_first(), b.split_first()) {
            if !ab.eq_ignore_ascii_case(&bb) {
                return false;
            }
            a = a_rest;
            b = b_rest;
        }
        true
    }
}

#[cfg(feature = "enum-str")]
mod enum_str;
#[cfg(feature = "builder")]
pub mod state;

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
pub use bok_macros::Defaults;
#[cfg(feature = "enum-str")]
pub use bok_macros::EnumStr;
#[cfg(feature = "getters")]
pub use bok_macros::Getters;
#[cfg(feature = "partial")]
pub use bok_macros::Partial;
#[cfg(feature = "with")]
pub use bok_macros::With;
#[cfg(feature = "builder")]
pub use bok_macros::{Builder, builder};

#[cfg(feature = "enum-str")]
pub use crate::enum_str::{
    CaseSensitivity, DefaultEnumFormatter, FormattedParseEnumError, ParseEnumError,
    ParseEnumFormatter, ParseEnumReason, SanitizedInput, UserEnumFormatter,
};
