# bok-robustness Specification

## Purpose

State hygiene, bug-fix, `bon` parity, helper, and test rules for `bok`.

## ADDED Requirements

### Requirement: Zero-dep static macro tables

`bok-macros` SHALL load [defaults.toml][defaults-toml] without `toml_edit` unless `defaults-toml` is on.

#### Scenario: Building the builder feature alone

- **WHEN** a crate uses `bok` with `default-features = false, features = ["builder"]`
- **THEN** `toml_edit` and `saphyr` stay out of the build graph.

### Requirement: Strict macro hygiene and clean lints

Every macro in `bok` SHALL build under `#![no_implicit_prelude]` and denied clippy lints with no shadowed std items and one inherent `impl` per builder.

#### Scenario: Shadowed prelude items

- **WHEN** a module sets `#![no_implicit_prelude]` and defines local `Option`, `Result`, `Clone`, and `Default`
- **THEN** all `bok` derives and `#[bok::builder]` items still build and pass tests.

### Requirement: Sound generic, lifetime, unsafe, and default codegen

`Builder` and `#[bok::builder]` SHALL handle `unsafe fn`, `Self` in `impl` generics and nested types, unused `const` generics, elided lifetimes in `impl Trait`/`dyn Trait`, and `.await`/`?` in `default = expr`.

#### Scenario: Edition 2024 unsafe method builder

- **WHEN** an inherent `impl` method uses `#[builder]` and `unsafe fn`
- **THEN** `call()` wraps the call in `unsafe { ... }` and builds under `unsafe_op_in_unsafe_fn = "deny"`.

### Requirement: Full `bon` builder parity

`Builder` and `#[bok::builder]` SHALL support `#[bok(start_fn)]`, `#[bok(required)]` on `Option<T>`, `#[bok(on(TypePattern, ...))]`, builder `#[bok(getter)]` and `#[bok(derive(...))]`, `#[bok(with = path)]` and `Result` `with`, `#[bok(const)]`, `#[bok(into_future)]`, `impl Trait` args, custom `self`, arg patterns, and trait `impl`s.

#### Scenario: Positional start_fn with required Option and fallible with

- **WHEN** a builder has a `start_fn` arg, a `#[bok(required)]` `Option<T>` field, and a `Result` `with` setter
- **THEN** callers pass the arg to `builder(...)`, must set the `Option`, and get a `Result` from the setter.

### Requirement: High-value helper options

`bok` SHALL provide runtime `bool` flag setters, `push`/`push_into`/`insert_into`, `Defaults` inline sub-structs and arrays of tables, `EnumStr` `trim` and `const fn parse_str`, `Builder` `default_impl`, `With` struct `nested`, and `Getters` `suffix`.

#### Scenario: Array of tables in Defaults

- **WHEN** a struct derives `Defaults` with `&'static [Entry]` or `Vec<Entry>` backed by `[[entries]]` in TOML
- **THEN** the macro emits pure Rust slice or vector values with no parser at run time.

### Requirement: Snapshot and UI test suite

Every `bok` derive SHALL have `rstest` tables, reviewed `insta` snapshots, `trybuild` fail tests, and `#![no_std]` checks.

#### Scenario: Snapshot check without string search

- **WHEN** `INSTA_UPDATE=no mise run -c verify` runs
- **THEN** all unit, integration, doctest, `trybuild`, and `#![no_std]` tests pass with zero warnings.

[defaults-toml]: https://github.com/victor-software-house/bok/blob/009da6b/crates/macros/src/assets/defaults.toml
