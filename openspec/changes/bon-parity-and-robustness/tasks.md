# Tasks: Full `bon` parity, macro hygiene, and ergonomic derives

## 1. Hygiene, bugs, and layout (`BOK-001`)

- [x] 1.1 Split files past 500 lines (`builder/emit.rs`, `builder/fn_attr.rs`, `defaults_derive.rs`, `defaults_derive/tests.rs`) and keep functions under 100 lines.
  Verify: `mise run check:structure` passes with zero warnings.
  Evidence (2026-12-27 UTC): Split `builder/emit.rs`, `builder/fn_attr.rs`, `defaults_derive.rs`, and `defaults_derive/tests.rs` into submodules under 500 lines and 100 lines per fn. `mise run check:structure` passed with zero warnings.
- [x] 1.2 Parse [defaults.toml][defaults-toml] with no parser crate on non-`defaults` features, wire `alloc`/`std`, and share edit-distance code.
  Verify: `mise run check:features` passes and `cargo tree --no-default-features --features builder` omits `toml_edit`.
  Evidence (2026-12-27 UTC): Added static parser in [parser.rs][defaults-parser], moved `toml_edit` behind `defaults-toml`, and wired `__private::alloc` and `__private::std`. `mise run check:features` passed. `cargo tree --locked --package bok --no-default-features --features builder` uses only `proc-macro2`, `quote`, and `syn`.
- [x] 1.3 Fix all twelve bugs across the derives and `bok::state`, harden `#![no_implicit_prelude]` hygiene, emit one `impl` per builder, and gather all errors.
  Verify: `INSTA_UPDATE=no mise run -c verify` passes.
  Evidence (2026-12-27 UTC): Fixed all twelve bugs, added `#[diagnostic::do_not_recommend]`, merged builder `impl` blocks, and checked each `.snap` and `.stderr` file. `INSTA_UPDATE=no mise run -c verify` passed.

## 2. Full `bon` parity and helpers (`BOK-002`)

- [ ] 2.1 Add `#[bok(start_fn)]`, `#[bok(required)]` on `Option<T>`, `#[bok(on(TypePattern, ...))]`, builder `#[bok(getter)]`, and `#[bok(derive(...))]`.
  Verify: expansion snapshots and runtime `rstest` tests pass.
- [ ] 2.2 Add `#[bok(with = path)]`, `Result` `with`, `with` on `Option<T>`, `#[bok(const)]`, `#[bok(into_future)]`, `impl Trait` args, custom `self`, arg patterns/`_`, and trait `impl`s.
  Verify: expansion snapshots and runtime `rstest` tests pass.
- [ ] 2.3 Add runtime `bool` flag setters, `push`/`push_into`/`insert_into`, `const_fn`, `#[cfg]` forwarding, `Defaults` inline sub-structs/`[[array_of_tables]]`/full std types, `EnumStr` `trim`/`const fn parse_str`/`err`/`ALL_NAMES`, `Builder` `default_impl`, `With` struct `nested`, and `Getters` `suffix`.
  Verify: `INSTA_UPDATE=no mise run -c verify` passes with zero warnings.

## 3. Full test suite and docs (`BOK-003`)

- [ ] 3.1 Add `trybuild` UI tests for every derive, `#![no_implicit_prelude]` shadow tests, strict-lint tests, `#![no_std]` checks, 25-field tests, and `insta` snapshots replacing `assert_eq!` in `enum_str/tests.rs`.
  Verify: `INSTA_UPDATE=no mise run -c verify` passes and every `.snap` and `.stderr` file is reviewed line by line.
- [ ] 3.2 Update [API docs][api-docs] and add a `.changeset/` file for the release.
  Verify: `mise run -c lint:prose ::: lint:md ::: specs ::: specs:budget` passes.

[defaults-toml]: ../../../crates/macros/src/assets/defaults.toml
[defaults-parser]: ../../../crates/macros/src/syntax/defaults/parser.rs
[api-docs]: ../../../docs/api.md
