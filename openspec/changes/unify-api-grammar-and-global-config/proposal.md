# Proposal: Unify Attribute Grammar, Errors, and Crate Config

## Motivation

`bok` is at `0.0.x` and must stay clean with no legacy shims or twin parsers.

An audit of [`bok-macros`][macros-lib] found four separate `#[bok(...)]` parsers, flat word lists, and twin view checks.
It also found three names for `const`, a default `set_<flag>(bool)` setter breaking `max-fn-params-bools = 0`, and overlap between `exact` and `ref`.
Unscoped struct prefixes clashed across derives while `Builder` skipped them, and errors used ad-hoc strings.

## Changes

- Add an internal Askama tool ([`bok-codegen`][codegen-toml], `publish = false`) that builds Rust code from [`grammar.toml`][grammar-toml], [`config.toml`][config-toml], and [`defaults.toml`][defaults-toml], checked by `mise run codegen:check`.
- Replace all four `#[bok(...)]` parsers with one generated AST parsed by `match` and `AttrSlot<T>` slots.
- Route all compile errors through one `thiserror::Error` [`MacroError`][error-rs] enum (`default-features = false`, `syn 3`) with short lowercase text, close-match hints, and `help:` lines.
- Clean up the macro options with no legacy aliases:
  - `#[bok(const)]` and `#[bok(no_const)]` work across `Builder`, `#[bok::builder]`, `With`, and `Defaults`.
  - Drop `no_bool_setter` and the default `set_<flag>(bool)` setter.
  - Replace `with = ...` with `#[bok(try_into)]`, `#[bok(from_str)]`, `#[bok(clone)]`, and closure-only `#[bok(map = |...| ...)]`.
  - Keep `into` and `exact` for setter inputs, and `copy`, `ref`, and `deref` for getter outputs.
  - Scope struct and field affixes to each derive, require `setter_prefix` or `getter_prefix` on `Builder`, and reject empty strings.
  - Replace `iter_into` and `push*`/`insert*` with `#[bok(iter)]` and `#[bok(each = "...")]`.
  - Support `#[bok(on(TypePattern, default))]` and paired struct `#[bok(default)]` and `#[bok(no_default)]`.
- Add crate-wide defaults in `[package.metadata.bok]` plus optional `config = "bok.toml"` tracked via `include_bytes!`, sharing `copy_types` across `Getters` and `Builder` getters via [`view.rs`][view-rs].
- Move `trybuild` UI tests out of `crates/bok/tests/fixtures/` into `crates/bok/tests/ui/`.

## Capabilities

- `attribute-grammar`: Generated attribute grammar, `MacroError`, scoped affixes, clean input/output options, and `[package.metadata.bok]` defaults.

## Impact

- Replaces pre-`0.0.3` option names (`const_fn`, `const_defaults`, `no_bool_setter`, `with = ...`, `iter_into`, `push*`/`insert*`, `default_impl`/`no_default_impl`, bare `prefix`, `exact` on `Getters`) in `0.0.3-rc.1` with no shims.
- Keeps `bok-codegen` out of the workspace (`publish = false`, zero shipped deps).
- Adds optional `dep:toml_edit` and `dep:thiserror` (`default-features = false`, `syn 3`) to derive features only, with zero runtime bytes and zero deps under `--no-default-features`.
- Keeps each source file under 500 lines, each function under 100 lines, and each folder at most 8 files.

[macros-lib]: ../../../crates/macros/src/lib.rs
[codegen-toml]: ../../../codegen/Cargo.toml
[grammar-toml]: ../../../codegen/schema/grammar.toml
[config-toml]: ../../../codegen/schema/config.toml
[defaults-toml]: ../../../codegen/schema/defaults.toml
[error-rs]: ../../../crates/macros/src/syntax/error.rs
[view-rs]: ../../../crates/macros/src/syntax/classify/view.rs
