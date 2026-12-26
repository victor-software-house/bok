//! Rust struct and enum helpers between `bon` and Lombok.
//!
//! `bok` pairs typestate builders with functional `with_*` updates, getters,
//! and enum string codecs under one `#[bok(...)]` attribute.
//!
//! # Quick example
//!
//! ```
//! # #[cfg(all(feature = "with", feature = "std"))]
//! # fn main() {
//! use core::time::Duration;
//!
//! #[derive(Clone, Debug, Default, PartialEq, Eq, bok::With)]
//! pub struct HttpConfig {
//!     pub timeout: Duration,
//!     pub allow_private_hosts: bool,
//!     pub user_agent: Option<String>,
//! }
//!
//! #[derive(Clone, Debug, Default, PartialEq, Eq, bok::With)]
//! pub struct Config {
//!     #[bok(nested)]
//!     pub http: HttpConfig,
//! }
//!
//! let cfg = Config::default().with_http(|http| {
//!     http.with_timeout(Duration::from_secs(5))
//!         .with_allow_private_hosts()
//!         .with_user_agent("bok/0.1")
//! });
//!
//! assert!(cfg.http.allow_private_hosts);
//! assert_eq!(cfg.http.user_agent.as_deref(), Some("bok/0.1"));
//! # }
//! # #[cfg(not(all(feature = "with", feature = "std")))]
//! # fn main() {}
//! ```
//!
//! # Features
//!
//! - `builder`: typestate struct and function builders with `to_builder`.
//! - `with`: consuming `with_*` updates, nested transforms, and flag toggles.
//! - `getters`: readers (`foo()`, `foo_mut()`) with no `get_` prefix.
//! - `enum-str`: `const fn as_str`, `Display`, and `FromStr` for unit enums.
//! - `defaults-toml`: compile-time TOML defaults via `#[derive(Defaults)]`.
//! - `defaults-yaml`: compile-time YAML defaults via `#[derive(Defaults)]`.
//! - `defaults`: enables both `defaults-toml` and `defaults-yaml`.
//! - `alloc`: heap helpers in `no_std` builds.
//! - `std`: standard library support (on by default).

#![no_std]
#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "enum-str")]
pub mod enum_str;
#[cfg(feature = "builder")]
pub mod state;

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
pub use bok_macros::Defaults;
#[cfg(feature = "enum-str")]
pub use bok_macros::EnumStr;
#[cfg(feature = "getters")]
pub use bok_macros::Getters;
#[cfg(feature = "with")]
pub use bok_macros::With;
#[cfg(feature = "builder")]
pub use bok_macros::{Builder, builder};

#[cfg(feature = "enum-str")]
pub use crate::enum_str::{
    CaseSensitivity, DefaultEnumFormatter, ParseEnumError, ParseEnumFormatter, ParseEnumReason,
    UserEnumFormatter,
};
