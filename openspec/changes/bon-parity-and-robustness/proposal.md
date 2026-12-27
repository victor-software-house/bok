# Change: Full `bon` parity, macro hygiene, and ergonomic derives

## Motivation

`bok` replaces `bon` and Lombok derives in Rust crates with one `#[bok(...)]` attribute.
A full code audit found twelve bugs, hygiene leaks, large files, and missing `bon` features.
Fixing these gaps lets crates drop hand-written builders, setters, getters, enum codecs, and bake macros.

## Changes

This work lands in three stacked pull requests tracked in the [task ledger][tasks]:

1. **Hygiene, bugs, and layout (`BOK-001`):**
   Split large files, cut functions to 100 lines, and share edit-distance code.
   Parse [defaults.toml][defaults-toml] with no parser crate on non-`defaults` features, and wire `alloc` and `std`.
   Fix all twelve bugs in [`Builder`][builder-emit], [`#[bok::builder]`][fn-attr], [`Getters`][getters], [`Defaults`][defaults-derive], [`EnumStr`][enum-str], and [`bok::state`][state].
   Harden `#![no_implicit_prelude]` hygiene, emit one `impl` block per builder, and gather all `syn::Error` items.
2. **Full `bon` parity and helpers (`BOK-002`):**
   Add `#[bok(start_fn)]`, `#[bok(required)]` on `Option<T>`, `#[bok(on(TypePattern, ...))]`, builder `#[bok(getter)]`, and `#[bok(derive(...))]`.
   Add `#[bok(with = path)]`, fallible `Result` setters, `#[bok(const)]`, `#[bok(into_future)]`, `impl Trait` args, custom `self`, arg patterns, and trait `impl`s.
   Add `bool` flag setters, `push`/`push_into`/`insert_into`, `const_fn`, `#[cfg]` forwarding, nested `Defaults` tables, `EnumStr` `trim` and `const fn parse_str`, `default_impl`, struct `nested`, and `suffix`.
3. **Full test suite and docs (`BOK-003`):**
   Add `trybuild` UI tests for every derive, `#![no_implicit_prelude]` shadow tests, strict-lint tests, `#![no_std]` checks, 25-field tests, and `rstest` plus `insta` snapshots.
   Update [API docs][api-docs] with runnable examples and option tables.

## Capabilities

### New Capabilities

- `bok-robustness`: Clean hygiene, bug fixes, full `bon` parity, ergonomic helpers, and snapshot tests for every `bok` derive.

### Modified Capabilities

None.

## Impact

- [`crates/bok`][bok-crate] and [`crates/macros`][macros-crate] add options and fix trait bounds while keeping `--no-default-features` zero-dep `#![no_std]`.
- Non-`defaults` builds drop `toml_edit` from their proc-macro graph.
- User crates drop `bon`, hand-written builders, `with_*` setters, enum codecs, and custom bake macros.

[tasks]: ../../../tasks.yaml
[defaults-toml]: https://github.com/victor-software-house/bok/blob/009da6b/crates/macros/src/assets/defaults.toml
[builder-emit]: ../../../crates/macros/src/builder/emit.rs
[fn-attr]: ../../../crates/macros/src/builder/fn_attr.rs
[getters]: ../../../crates/macros/src/getters.rs
[defaults-derive]: ../../../crates/macros/src/defaults_derive.rs
[enum-str]: ../../../crates/macros/src/enum_str.rs
[state]: ../../../crates/bok/src/state.rs
[api-docs]: ../../../docs/api.md
[bok-crate]: ../../../crates/bok/Cargo.toml
[macros-crate]: ../../../crates/macros/Cargo.toml
