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

- [x] 2.1 Add `start_fn`, `required`, `on(...)`, builder `getter`, and `derive(...)`.
  Verify: expansion snapshots and runtime tests pass.
  Evidence (2026-12-27 UTC): Verified in [builder/parity.rs][builder-parity].
  All tests and snapshots passed.
- [x] 2.2 Add `with = path`, `Result` `with`, `const`, `into_future`, `impl Trait`, custom `self`, patterns, and trait `impl`s.
  Verify: expansion snapshots and runtime tests pass.
  Evidence (2026-12-27 UTC): Verified in [builder/parity.rs][builder-parity] and [fn_builder/parity.rs][fn-builder-parity].
  All tests passed.
- [x] 2.3 Add `set_<flag>`, `push`/`insert`, `const_fn`, `#[cfg]`, inline `Defaults`, `EnumStr` extras, `default_impl`, struct `nested`, and `suffix`.
  Verify: `INSTA_UPDATE=no mise run -c verify` passes.
  Evidence (2026-12-27 UTC): Fixed [PR 25][bok#25] review threads and verified [defaults.rs][defaults-it], [enum_str.rs][enum-str-it], [getters.rs][getters-it], and [with.rs][with-it].
  Full `verify` passed with zero warnings.

## 3. Full test suite and docs (`BOK-003`)

- [x] 3.1 Add `trybuild` UI tests for every derive, `#![no_implicit_prelude]` shadow tests, strict-lint tests, `#![no_std]` checks, 25-field tests, and `insta` snapshots replacing `assert_eq!` in `enum_str/tests.rs`.
  Verify: `INSTA_UPDATE=no mise run -c verify` passes and every `.snap` and `.stderr` file is reviewed line by line.
  Evidence (2026-12-27 UTC): Added [robustness.rs][robustness-it], UI fixtures, [features.sh][features-sh], and `insta` snapshots; fixed [PR 26][bok#26] findings.
- [x] 3.2 Update [API docs][api-docs] and add a `.changeset/` file for the release.
  Verify: `mise run -c lint:prose ::: lint:md ::: specs ::: specs:budget` passes.
  Evidence (2026-12-27 UTC): Updated [API docs][api-docs] and added the [release changeset][changeset-parity].
  Passed `lint:prose`, `lint:md`, `specs`, and `specs:budget`.

[defaults-toml]: https://github.com/victor-software-house/bok/blob/009da6b/crates/macros/src/assets/defaults.toml
[defaults-parser]: https://github.com/victor-software-house/bok/blob/009da6b/crates/macros/src/syntax/defaults/parser.rs
[api-docs]: ../../../docs/api.md
[builder-parity]: ../../../crates/bok/tests/it/builder/parity.rs
[fn-builder-parity]: ../../../crates/bok/tests/it/fn_builder/parity.rs
[defaults-it]: ../../../crates/bok/tests/it/defaults.rs
[enum-str-it]: ../../../crates/bok/tests/it/enum_str.rs
[getters-it]: ../../../crates/bok/tests/it/getters.rs
[with-it]: ../../../crates/bok/tests/it/with.rs
[robustness-it]: ../../../crates/bok/tests/it/robustness.rs
[features-sh]: ../../../mise-tasks/check/features.sh
[changeset-parity]: https://github.com/victor-software-house/bok/blob/ee1b27fcd6b32b3f22b0f96fec0a73576a6881ab/.changeset/bon-parity-and-robustness.md
[bok#25]: https://github.com/victor-software-house/bok/pull/25
[bok#26]: https://github.com/victor-software-house/bok/pull/26
