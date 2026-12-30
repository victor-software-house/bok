# Tasks: Unify Attribute Grammar, Errors, and Crate Config

## 1. Codegen, errors, and crate config

- [x] 1.1 Add internal Askama [`bok-codegen`][codegen-toml] (`publish = false`) turning [`grammar.toml`][grammar-toml], [`config.toml`][config-toml], and [`defaults.toml`][defaults-toml] into checked-in Rust modules verified by `mise run codegen:check`
  - Evidence (2026-12-27 UTC): `mise run codegen`, `mise run codegen:check`, and `cargo clippy --locked --manifest-path codegen/Cargo.toml --all-targets -- -D warnings` passed on Linux (`x86_64`) with zero warnings and zero drift.
- [x] 1.2 Add `thiserror::Error` [`MacroError`][error-rs] and move close-match hints to [`suggest.rs`][suggest-rs]
  - Evidence (2026-12-27 UTC): `MacroError` derives `thiserror::Error` (`default-features = false`, `syn 3`) with `SuggestHint` and `HelpLine`, adding zero `syn 2` deps and zero runtime bytes.
- [x] 1.3 Add generated `[package.metadata.bok]` and `config = "bok.toml"` loader ([`config.rs`][config-rs]) using `toml_edit` and shared [`view.rs`][view-rs]
  - Evidence (2026-12-27 UTC): `syntax::config::tests` checks manifest cascading, `bok.toml` layering, `include_bytes!` rebuild hooks, end-to-end `copy_types` flow into all five macros, and 7 bad-config snapshot cases.

## 2. Derive updates, UI test layout, and docs

- [x] 2.1 Wire `Builder`, `#[bok::builder]`, `With`, `Getters`, `Defaults`, and `EnumStr` to generated grammars, `CrateConfig`, and `view.rs`
  - Evidence (2026-12-27 UTC): `cargo clippy --locked --lib -- -D warnings` passed on Linux (`x86_64`) across `--no-default-features`, every single feature (`with`, `getters`, `builder`, `enum-str`, `defaults-toml`, `defaults-yaml`, `defaults`), and `--all-features` with zero warnings.
- [x] 2.2 Move `trybuild` tests to `crates/bok/tests/ui/`, update all `rstest` and `insta` snapshots, and update [`docs/api.md`][api-doc], [`README.md`][readme], and crate docs
  - Evidence (2026-12-27 UTC): `INSTA_UPDATE=no mise run -c verify` passed on Linux (`x86_64`) with zero warnings and 0 prose alerts across 234 files. `cargo llvm-cov` reported 90.75% line coverage and 86.14% region coverage.

[codegen-toml]: ../../../codegen/Cargo.toml
[grammar-toml]: ../../../codegen/schema/grammar.toml
[config-toml]: ../../../codegen/schema/config.toml
[defaults-toml]: ../../../codegen/schema/defaults.toml
[error-rs]: ../../../crates/macros/src/syntax/error.rs
[suggest-rs]: ../../../crates/macros/src/syntax/error/suggest.rs
[config-rs]: ../../../crates/macros/src/syntax/config.rs
[view-rs]: ../../../crates/macros/src/syntax/classify/view.rs
[api-doc]: ../../../docs/api.md
[readme]: ../../../README.md
