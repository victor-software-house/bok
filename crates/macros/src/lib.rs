//! Procedural macros for the `bok` crate.
//!
//! Consumers should depend on `bok` directly instead of calling `bok-macros`.
//! Each macro family is gated behind its own additive feature (`builder`,
//! `with`, `getters`, `enum-str`).

#![cfg_attr(docsrs, feature(doc_cfg))]
