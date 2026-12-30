# Proposal: Add `#[derive(bok::Partial)]`

## Motivation

Rust config and patch structs often need a twin struct where every field is
optional.
Hand-writing that twin duplicates each field, doc comment, and `#[cfg]` gate.
Users need a derive in `bok` with no runtime deps that shares `#[bok(...)]`,
crate config, and TOML schemas.

## Changes

- Add the `partial` Cargo feature (on by default) in [`crates/bok`][bok-toml]
  and [`crates/macros`][macros-toml].
- Declare all `partial` keywords, config keys, and names once in
  [`grammar.toml`][grammar-toml], [`config.toml`][config-toml], and
  [`defaults.toml`][defaults-toml].
- Emit a `Partial<Name>` struct with `Default`, `is_empty`, `apply_to`,
  `merge`, `merged`, `apply_partial`, and `with_partial` in
  [`partial.rs`][partial-rs].
- Keep `Option<T>` flat by default, allow `wrap_option` and `nested` overlays,
  and support custom names, derives, and attrs.
- Read crate defaults from `[package.metadata.bok.partial]`.

## Capabilities

- **Partial overlay structs (`partial-derive`):** Emits companion optional
  overlay structs and merge methods for named-field structs.

## Impact

- Additive only: no existing derive API changes.
- Zero runtime deps and `#![no_std]` safe.
- Tested with expansion snapshots, error snapshots, integration tests, hygiene
  checks, strict lints, and UI fail tests.

[bok-toml]: ../../../crates/bok/Cargo.toml
[macros-toml]: ../../../crates/macros/Cargo.toml
[grammar-toml]: ../../../codegen/schema/grammar.toml
[config-toml]: ../../../codegen/schema/config.toml
[defaults-toml]: ../../../codegen/schema/defaults.toml
[partial-rs]: ../../../crates/macros/src/partial.rs
