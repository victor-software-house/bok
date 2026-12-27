# Tasks: `#[derive(bok::Partial)]`

## 1. Feature, Schema, and Codegen

- [x] Add the additive `partial` feature in [`crates/bok`][bok-toml] and [`crates/macros`][macros-toml], and extend [`features.sh`][features-sh].
  Verify: `mise run check:features` compiles `partial` alone and with every other feature.
  - 2026-12-27 UTC: `mise run check:features` passed on Linux (x86_64) with zero warnings across all eight single-feature and combined builds.
- [x] Declare `partial` keywords, config keys, and defaults in [`grammar.toml`][grammar-toml], [`config.toml`][config-toml], and [`defaults.toml`][defaults-toml] and run `mise run codegen`.
  Verify: `mise run codegen:check` exits 0 with zero drift.
  - 2026-12-27 UTC: `mise run codegen` and `mise run codegen:check` passed on Linux (x86_64) with zero drift.

## 2. Macro Parsing and Emission

- [x] Implement [`partial.rs`][partial-rs], [`parse.rs`][parse-rs], and [`emit.rs`][emit-rs] with full `match` dispatch and clean `MacroError` spans.
  Verify: `cargo test -p bok-macros --all-features` passes all expansion and diagnostic snapshots.
  - 2026-12-27 UTC: 309 unit tests passed on Linux (x86_64) and every new expansion and diagnostic snapshot was reviewed line by line.

## 3. Integration, Hygiene, UI, and Docs

- [x] Add [`partial.rs`][it-partial], update [`hygiene.rs`][hygiene-rs], [`strict.rs`][strict-rs], [`compile_fail.rs`][compile-fail-rs], [`api.md`][api-md], [`README.md`][readme-md], and [`.changeset/partial-derive.md`][changeset].
  Verify: `INSTA_UPDATE=no mise run -c verify` passes with zero warnings or prose alerts.
  - 2026-12-27 UTC: `INSTA_UPDATE=no mise run -c verify` passed on Linux (x86_64) across 15 unit tests, 72 integration tests, 3 doctests, lints, and specs.

[bok-toml]: ../../../crates/bok/Cargo.toml
[macros-toml]: ../../../crates/macros/Cargo.toml
[features-sh]: ../../../mise-tasks/check/features.sh
[grammar-toml]: ../../../codegen/schema/grammar.toml
[config-toml]: ../../../codegen/schema/config.toml
[defaults-toml]: ../../../codegen/schema/defaults.toml
[partial-rs]: ../../../crates/macros/src/partial.rs
[parse-rs]: ../../../crates/macros/src/partial/parse.rs
[emit-rs]: ../../../crates/macros/src/partial/emit.rs
[it-partial]: ../../../crates/bok/tests/it/partial.rs
[hygiene-rs]: ../../../crates/bok/tests/it/robustness/hygiene.rs
[strict-rs]: ../../../crates/bok/tests/it/robustness/strict.rs
[compile-fail-rs]: ../../../crates/bok/tests/it/robustness/compile_fail.rs
[api-md]: ../../../docs/api.md
[readme-md]: ../../../README.md
[changeset]: ../../../.changeset/partial-derive.md
