# Design: Full `bon` parity, macro hygiene, and ergonomic derives

## Context

`bok` ships two crates: [`bok`][bok-crate] (`#![no_std]` helpers and state types) and [`bok-macros`][macros-crate] (`syn` 3 proc macros).
All macro tables live in [defaults.toml][defaults-toml] rather than hardcoded Rust lists.

## Key decisions

### 1. Zero-dep static loader for `defaults.toml`

`bok-macros` turns on `dep:toml_edit` for `builder`, `with`, `getters`, and `enum-str` only to read [defaults.toml][defaults-toml].
That file uses only sections, string keys, string values, string lists, and `[str, str, int]` rows.

A small parser in [parser.rs][defaults-parser] reads that bundled file with no extra crates.
`toml_edit` stays behind `defaults-toml`, and `saphyr` stays behind `defaults-yaml`.

### 2. Clean file splits and one `impl` block

Files past 500 lines split by job:

- [`builder/emit.rs`][builder-emit] splits into `emit.rs`, `emit/generics.rs`, `emit/entry.rs`, and `emit/finish.rs`.
- [`builder/fn_attr.rs`][fn-attr] splits into `fn_attr.rs`, `fn_attr/impl_block.rs`, `fn_attr/elide.rs`, `fn_attr/opts.rs`, and `fn_attr/rewrite.rs`.
- [`defaults_derive.rs`][defaults-derive] splits into `defaults_derive.rs`, `resolve.rs`, `render.rs`, `emit.rs`, and `emit_scalar.rs`.

All setters and finish methods for one builder live in one inherent `impl` block so `clippy::multiple_inherent_impl` stays quiet.

### 3. Macro hygiene and strict-lint safety

Generated code must build under `#![no_implicit_prelude]` and denied clippy lints:

- Qualify all derives (`::core::clone::Clone`, `::core::marker::Copy`, `::core::fmt::Debug`, `::core::default::Default`).
- Qualify all method calls (`Option::flatten`, `Option::unwrap_or_default`, `String::as_str`, `PathBuf::as_path`, `Vec::as_slice`).
- Wrap `unsafe fn` method calls in `unsafe { ... }` for Edition 2024 `unsafe_op_in_unsafe_fn`.
- Replace `#[bok(default = expr)]` closures with `match` so `.await` and `?` work in `async` and fallible code.
- Drop extra `T` bounds from [`bok::state::Set<T>`][state] and `PreSet<T>` with manual impls, and add `#[diagnostic::do_not_recommend]`.
- Use `None => loop {}` inside `const { ... }` `NonZero` checks instead of `::core::panic!` after macro checks prove non-zero values.
- Use `::alloc::` in `#![no_std]` plus `alloc` builds, and `::std::` only for `std` types (`PathBuf`, `HashMap`, `HashSet`).

### 4. `bon` feature parity and helpers

- **`#[bok(start_fn)]`** fields pass by position to `builder(...)` in field order.
- **`#[bok(required)]`** on `Option<T>` makes the field required while still taking `Option<T>`.
- **`#[bok(on(TypePattern, ...))]`** sets `into`, `exact`, `required`, or `overwritable` by type pattern.
- **Builder `#[bok(getter)]`** adds typed readers on set slots for custom builder methods.
- **Builder `#[bok(derive(Clone, Debug, PartialEq, Eq))]`** adds derives with slot bounds.
- **`#[bok(with = path)]` and `Result` `with`** handle named functions, `FromIterator`, `Option<T>`, and fallible setters.
- **`#[bok(const)]`** emits `const fn` constructors, setters, and `build()`.
- **`#[bok(into_future)]`** implements `core::future::IntoFuture` on complete `async` builders.
- **`impl Trait` args, custom `self`, arg patterns/`_`, and trait `impl`s** finish `#[bok::builder]` parity.
- **Extra helpers** add runtime `bool` flag setters, `push`/`push_into`/`insert_into`, `Defaults` nested tables and `[[array_of_tables]]`, `EnumStr` `trim`/`const fn parse_str`/`err`/`ALL_NAMES`, `Builder` `default_impl`, `With` struct `nested`, and `Getters` `suffix`.

### 5. Declarative tests

Each derive has `rstest` plus `insta` expansion snapshots, runtime tests, and `trybuild` compile-fail tests.
All `assert_eq!` error-text checks move to `insta` snapshots, reviewed line by line with `INSTA_UPDATE=no`.

[bok-crate]: ../../../crates/bok/Cargo.toml
[macros-crate]: ../../../crates/macros/Cargo.toml
[defaults-toml]: https://github.com/victor-software-house/bok/blob/009da6b/crates/macros/src/assets/defaults.toml
[defaults-parser]: https://github.com/victor-software-house/bok/blob/009da6b/crates/macros/src/syntax/defaults/parser.rs
[builder-emit]: ../../../crates/macros/src/builder/emit.rs
[fn-attr]: ../../../crates/macros/src/builder/fn_attr.rs
[defaults-derive]: ../../../crates/macros/src/defaults_derive.rs
[state]: ../../../crates/bok/src/state.rs
