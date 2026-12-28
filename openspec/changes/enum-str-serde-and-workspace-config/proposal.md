# Proposal: `EnumStr` serde, `Copy` default, multi-aliases, and workspace config

## Motivation

Real consumers of `bok::EnumStr` repeat boilerplate on almost every unit enum.
They write `#[serde(rename = ..., alias = ...)]` next to matching `#[bok(...)]`
tags, repeat `#[bok(copy)]` on every `Copy` unit enum, chain repeated
`alias = "..."` entries, and repeat `[package.metadata.bok]` across workspace
crates.
Splitting `serde` from `EnumStr` also lets `trim`, `case_insensitive`, and
aliases drift between `parse_str` and `Deserialize`.

## Changes

- Emit `serde::Serialize` and zero-allocation `serde::Deserialize` from
  [`EnumStr`][enum-str-rs] via `#[bok(serde)]`, `#[bok(serialize)]`,
  `#[bok(deserialize)]`, `no_*` opt-outs, and `serde_crate = <Path>`, with zero
  new dependencies on [`crates/bok`][bok-toml].
- Flip `EnumStr`'s default `as_str` receiver from `&self` to `self` (`Copy`),
  keeping `#[bok(no_copy)]` and `copy = false` for non-`Copy` unit enums.
- Add `#[bok(aliases("a", "b"))]` on `EnumStr` variants in
  [`grammar.toml`][grammar-toml].
- Cascade workspace defaults from `[workspace.metadata.bok]` and optional
  workspace `bok.toml` before crate `[package.metadata.bok]` in
  [`config.rs`][config-rs], respecting `[workspace]` `members` and `exclude`.
- Update [`config.toml`][config-toml], [`bok.rs`][bok-schema-rs], generated
  schemas, [`docs/api.md`][api-md], and [`2026-12-23-bok-architecture.md`][arch-md].

## Capabilities

- **Single-source enum codecs (`enum-str-ergonomics`):** `EnumStr` owns `serde`
  impls, defaults to `Copy` receivers, accepts `aliases(...)`, and inherits
  workspace config.

## Impact

- Clean `0.0.x` default flip: non-`Copy` unit enums pass `#[bok(no_copy)]`.
- Zero new runtime dependencies in [`crates/bok`][bok-toml] (`#![no_std]` safe).
- Adds `serde` and `serde_json` only to `dev-dependencies` for integration tests.

[enum-str-rs]: ../../../crates/macros/src/enum_str.rs
[bok-toml]: ../../../crates/bok/Cargo.toml
[grammar-toml]: ../../../codegen/schema/grammar.toml
[config-rs]: ../../../crates/macros/src/syntax/config.rs
[config-toml]: ../../../codegen/schema/config.toml
[bok-schema-rs]: ../../../codegen/src/schema/bok.rs
[api-md]: ../../../docs/api.md
[arch-md]: ../../decisions/2026-12-23-bok-architecture.md
