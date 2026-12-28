# Changelog

## bok [0.0.5](https://github.com/victor-software-house/bok/compare/v0.0.4...v0.0.5) - 2026-12-28

- Add serde support, `Copy` defaults, multi-aliases, and workspace config to `bok` ([`10a4d37`](https://github.com/victor-software-house/bok/commit/10a4d3711965e71540c7917d1b915c33984528c0)).

  - Emit `serde::Serialize` and zero-copy `serde::Deserialize` from `#[derive(bok::EnumStr)]` with `serde`, `serialize`, `deserialize`, `no_*`, and `serde_crate`.
    No new deps are added to `bok`.
  - Default `EnumStr::as_str` to `self` by value (`Copy`).
    Use `#[bok(no_copy)]` or `copy = false` for non-`Copy` enums.
  - Add `#[bok(aliases("a", "b"))]` on `EnumStr` variants.
  - Cascade `[workspace.metadata.bok]` and workspace `bok.toml` before crate `[package.metadata.bok]`.
    Excluded folders do not inherit outer workspace settings.

## bok [0.0.4](https://github.com/victor-software-house/bok/compare/v0.0.3...v0.0.4) - 2026-12-27

- Redesign `bok` around strict per-derive scoping, unified field selection, per-field `with(const)`, and multi-preset `#[derive(bok::Defaults)]` ([`7fa444d`](https://github.com/victor-software-house/bok/commit/7fa444d322ec0100b07db953e40adc34a5831c30)).

  - Rename `#[derive(bok::Getters)]` to `#[derive(bok::Getter)]`, feature `getters` to `getter`, attribute scope `getters(...)` to `getter(...)`, and config section `[getter]`.
  - Require derive scoping on struct-field `skip`, `rename`, `vis`, `no_getter`, `only`, and `except`, plus struct-level `only`, `except`, `no_getter`, `preset`, and affixes.
  - Add mutually exclusive `only(...)`, `except(...)`, and bare `only` + `#[bok(<derive>)]` field selection across `Getter`, `With`, `Partial`, `Builder`, and `Defaults`.
  - Add per-field `with(const)` and `with(no_const)` overrides so structs with owned fields can still expose `const fn` setters on `Copy` fields.
  - Add `#[bok(defaults(file = "...", preset(section = "...", default), preset(...)))]` multi-preset loading on one struct without twin helper structs.
  - Publish JSON Schemas for `bok.toml` (`schemas/bok.schema.json`) and internal codegen inputs via pure-Rust `schemars` + `prettyplease` codegen.
- Graduate `bok` `0.0.4` from the release train to a stable patch release ([`6e6db5b`](https://github.com/victor-software-house/bok/commit/6e6db5bb153145f7b0d066d91a83695d69941aa9)).

## bok [0.0.4-rc.1](https://github.com/victor-software-house/bok/compare/v0.0.3...v0.0.4-rc.1) - 2026-12-27

- Redesign `bok` around strict per-derive scoping, unified field selection, per-field `with(const)`, and multi-preset `#[derive(bok::Defaults)]` ([`7fa444d`](https://github.com/victor-software-house/bok/commit/7fa444d322ec0100b07db953e40adc34a5831c30)).

  - Rename `#[derive(bok::Getters)]` to `#[derive(bok::Getter)]`, feature `getters` to `getter`, attribute scope `getters(...)` to `getter(...)`, and config section `[getter]`.
  - Require derive scoping on struct-field `skip`, `rename`, `vis`, `no_getter`, `only`, and `except`, plus struct-level `only`, `except`, `no_getter`, `preset`, and affixes.
  - Add mutually exclusive `only(...)`, `except(...)`, and bare `only` + `#[bok(<derive>)]` field selection across `Getter`, `With`, `Partial`, `Builder`, and `Defaults`.
  - Add per-field `with(const)` and `with(no_const)` overrides so structs with owned fields can still expose `const fn` setters on `Copy` fields.
  - Add `#[bok(defaults(file = "...", preset(section = "...", default), preset(...)))]` multi-preset loading on one struct without twin helper structs.
  - Publish JSON Schemas for `bok.toml` (`schemas/bok.schema.json`) and internal codegen inputs via pure-Rust `schemars` + `prettyplease` codegen.

## bok [0.0.3](https://github.com/victor-software-house/bok/compare/v0.0.2...v0.0.3) - 2026-12-27

- Clean up `#[bok(...)]` flags across all derives with no old aliases.
  Scope struct and field prefixes, split setter and getter prefixes on `Builder`, and add `try_into`, `from_str`, `clone`, `map`, `iter`, `each`, and `on(..., default)`.
  Read crate defaults from `[package.metadata.bok]` or `bok.toml`, route macro errors through `MacroError`, and build macro tables from TOML with Askama ([`422071f`](https://github.com/victor-software-house/bok/commit/422071fee581dddf410d104df3c6d6745a06326e)).
- Add `#[derive(bok::Partial)]` under the default `partial` feature.
  It builds a `Partial<Name>` struct with `apply_to`, `merge`, `merged`, `is_empty`, `apply_partial`, and `with_partial`.
  It keeps `Option<T>` flat by default, lets callers opt in to `wrap_option` and `nested` overlays, and reads crate defaults from `[package.metadata.bok.partial]` ([`579f39b`](https://github.com/victor-software-house/bok/commit/579f39b370f3f2ceda3990077afbb42760771049)).
- Graduate `bok` `0.0.3` from the release train to a stable patch release ([`b16ba56`](https://github.com/victor-software-house/bok/commit/b16ba56d4302117a8456affefd511281b26bac15)).

## bok [0.0.3-rc.2](https://github.com/victor-software-house/bok/compare/v0.0.3-rc.1...v0.0.3-rc.2) - 2026-12-27

- Add `#[derive(bok::Partial)]` under the default `partial` feature.
  It builds a `Partial<Name>` struct with `apply_to`, `merge`, `merged`, `is_empty`, `apply_partial`, and `with_partial`.
  It keeps `Option<T>` flat by default, lets callers opt in to `wrap_option` and `nested` overlays, and reads crate defaults from `[package.metadata.bok.partial]` ([`579f39b`](https://github.com/victor-software-house/bok/commit/579f39b370f3f2ceda3990077afbb42760771049)).

## bok [0.0.3-rc.1](https://github.com/victor-software-house/bok/compare/v0.0.2...v0.0.3-rc.1) - 2026-12-27

- Clean up `#[bok(...)]` flags across all derives with no old aliases.
  Scope struct and field prefixes, split setter and getter prefixes on `Builder`, and add `try_into`, `from_str`, `clone`, `map`, `iter`, `each`, and `on(..., default)`.
  Read crate defaults from `[package.metadata.bok]` or `bok.toml`, route macro errors through `MacroError`, and build macro tables from TOML with Askama ([`422071f`](https://github.com/victor-software-house/bok/commit/422071fee581dddf410d104df3c6d6745a06326e)).

## bok [0.0.2](https://github.com/victor-software-house/bok/compare/v0.0.1...v0.0.2) - 2026-12-27

- Add full `bon` parity across `Builder`, `#[bok::builder]`, `With`, `Getters`, `EnumStr`, and `Defaults`.
  Support `const` builders, `start_fn`, `on(...)` rules, `push`/`insert` accumulators, inline `Defaults`, and `EnumStr` `trim` and `parse_str`.
  Harden `#![no_implicit_prelude]` and `#![no_std]` hygiene and add full robustness and UI test coverage ([`ee1b27f`](https://github.com/victor-software-house/bok/commit/ee1b27fcd6b32b3f22b0f96fec0a73576a6881ab)).

## bok [0.0.1](https://github.com/victor-software-house/bok/compare/v0.0.1-rc.3...v0.0.1) - 2026-12-26

- Add `#[derive(bok::With)]` and shared `#[bok(...)]` options for fluent struct updates ([`e0d9328`](https://github.com/victor-software-house/bok/commit/e0d9328b38023473253835d7254aae2bca35b441)).

  It supports smart `Into` defaults for `String` and `PathBuf`, zero-arg flag toggles, nested `FnOnce` updates, `IntoIterator` setters, and custom `with = |...| ...` closures.
- Add `#[derive(bok::Getters)]` behind the `getters` feature.
  Add scoped `#[bok(with(...))]` and `#[bok(getters(...))]` attribute blocks for multi-derive structs ([`b893722`](https://github.com/victor-software-house/bok/commit/b8937224d171dd1def252977a25cd49f733bf13e)).

  Getters return `&str`, `&Path`, `&[T]`, `Option<&str>`, and `Copy` primitives by value with no `get_` prefix.
  Override with `copy`, `ref`, `deref`, `mut`, `no_mut`, `exact`, and `prefix`.
- Add `#[bok::builder]` for free functions and `impl` methods under `builder` ([`45bd01f`](https://github.com/victor-software-house/bok/commit/45bd01f189461bb2e6a02fb95fe2d10f284c9f15)).

  It supports sync and `async` functions, elided lifetimes, and generic `impl` blocks.
  It also supports `&self`, `&mut self`, `self`, and static methods with `#[bok(...)]` options.
- Add `#[derive(bok::EnumStr)]` and zero-alloc `ParseEnumError` behind the `enum-str` feature ([`72594af`](https://github.com/victor-software-house/bok/commit/72594afa1f173c6bb743c7d1d45e2146971258e6)).

  It emits `VARIANTS`, `NAMES`, `const fn as_str`, `AsRef<str>`, `Display`, and `FromStr` with `rename_all`, `alias`, `case_insensitive`, and compile-time duplicate checks.
- Add `#[derive(bok::Defaults)]` behind opt-in `defaults-toml`, `defaults-yaml`, and `defaults` features.
  Move `bok-macros` type lists into `crates/macros/src/assets/defaults.toml` ([`46be18e`](https://github.com/victor-software-house/bok/commit/46be18eccad1a97569071a8a4656f3a2766e30a2)).

  `Defaults` reads TOML or YAML at build time via `toml_edit` or `saphyr`.
  It tracks file edits with `include_bytes!`, hints on key typos, and emits pure Rust `Default` or `const` values with no parser at run time.
- Add `#[derive(bok::Builder)]` and `.to_builder()` behind the `builder` feature.
  Move all macro lists, naming defaults, formats, and units into `crates/macros/src/assets/defaults.toml` ([`9eda4d8`](https://github.com/victor-software-house/bok/commit/9eda4d8d7519b80efb3f68aafb06f10245ed957e)).

  `Builder` uses safe slot storage in `bok::state` (`Unset`, `PreSet`, `Set`) with no `Option::unwrap` or `unsafe`.
  It emits `Debug`, `#[must_use]`, and shared `#[bok(...)]` setters, and fixes `&mut T` getters, `f32` underflow checks, and runtime `Defaults` constructors.
- Export `EnumStr` error and format types at the crate root and hide the `enum_str` module ([`0c39ddb`](https://github.com/victor-software-house/bok/commit/0c39ddbdfa51451d60583b6fa3c4d0a94a90c63f)).
- Move builder state bounds to methods so rustc reports `E0277` with field names.
  Prefix private builder fields and add `trybuild` compile-fail tests ([`044147e`](https://github.com/victor-software-house/bok/commit/044147e5fb8c1782eff748cf2500d1b252c8543b)).
- Add `#[bok(field)]` and `#[bok(field = expr)]` for private builder-local fields in `#[derive(Builder)]` ([`c02fd62`](https://github.com/victor-software-house/bok/commit/c02fd62efce57e33f05e8a518ae46251125789fc)).
- Add `#[bok(copy)]` on `#[derive(EnumStr)]` for by-value `as_str(self)`.
  Make generated `*_mut` getters `const fn` ([`81792ca`](https://github.com/victor-software-house/bok/commit/81792cae2403ddfdd366fd18f1d6fe0c56a1fa7b)).
- Graduate `bok` to its first `0.0.1` release ([`04a0c1f`](https://github.com/victor-software-house/bok/commit/04a0c1f1041432c63e77fb357ad10b7b4eedd14a)).

## bok [0.0.1-rc.3](https://github.com/victor-software-house/bok/compare/v0.0.1-rc.2...v0.0.1-rc.3) - 2026-12-26

- Move builder state bounds to methods so rustc reports `E0277` with field names.
  Prefix private builder fields and add `trybuild` compile-fail tests ([`044147e`](https://github.com/victor-software-house/bok/commit/044147e5fb8c1782eff748cf2500d1b252c8543b)).
- Export `EnumStr` error and format types at the crate root and hide the `enum_str` module ([`0c39ddb`](https://github.com/victor-software-house/bok/commit/0c39ddbdfa51451d60583b6fa3c4d0a94a90c63f)).

## bok [0.0.1-rc.2](https://github.com/victor-software-house/bok/compare/v0.0.1-rc.1...v0.0.1-rc.2) - 2026-12-26

- Add `#[derive(bok::Builder)]` and `.to_builder()` behind the `builder` feature.
  Move all macro lists, naming defaults, formats, and units into `crates/macros/src/assets/defaults.toml` ([`9eda4d8`](https://github.com/victor-software-house/bok/commit/9eda4d8d7519b80efb3f68aafb06f10245ed957e)).

  `Builder` uses safe slot storage in `bok::state` (`Unset`, `PreSet`, `Set`) with no `Option::unwrap` or `unsafe`.
  It emits `Debug`, `#[must_use]`, and shared `#[bok(...)]` setters, and fixes `&mut T` getters, `f32` underflow checks, and runtime `Defaults` constructors.
- Add `#[derive(bok::Defaults)]` behind opt-in `defaults-toml`, `defaults-yaml`, and `defaults` features.
  Move `bok-macros` type lists into `crates/macros/src/assets/defaults.toml` ([`46be18e`](https://github.com/victor-software-house/bok/commit/46be18eccad1a97569071a8a4656f3a2766e30a2)).

  `Defaults` reads TOML or YAML at build time via `toml_edit` or `saphyr`.
  It tracks file edits with `include_bytes!`, hints on key typos, and emits pure Rust `Default` or `const` values with no parser at run time.
- Add `#[derive(bok::EnumStr)]` and zero-alloc `ParseEnumError` behind the `enum-str` feature ([`72594af`](https://github.com/victor-software-house/bok/commit/72594afa1f173c6bb743c7d1d45e2146971258e6)).

  It emits `VARIANTS`, `NAMES`, `const fn as_str`, `AsRef<str>`, `Display`, and `FromStr` with `rename_all`, `alias`, `case_insensitive`, and compile-time duplicate checks.
- Add `#[bok::builder]` for free functions and `impl` methods under `builder` ([`45bd01f`](https://github.com/victor-software-house/bok/commit/45bd01f189461bb2e6a02fb95fe2d10f284c9f15)).

  It supports sync and `async` functions, elided lifetimes, and generic `impl` blocks.
  It also supports `&self`, `&mut self`, `self`, and static methods with `#[bok(...)]` options.
- Add `#[derive(bok::Getters)]` behind the `getters` feature.
  Add scoped `#[bok(with(...))]` and `#[bok(getters(...))]` attribute blocks for multi-derive structs ([`b893722`](https://github.com/victor-software-house/bok/commit/b8937224d171dd1def252977a25cd49f733bf13e)).

  Getters return `&str`, `&Path`, `&[T]`, `Option<&str>`, and `Copy` primitives by value with no `get_` prefix.
  Override with `copy`, `ref`, `deref`, `mut`, `no_mut`, `exact`, and `prefix`.

## bok 0.0.1-rc.1 - 2026-12-24

- Add `#[derive(bok::With)]` and shared `#[bok(...)]` options for fluent struct updates ([`e0d9328`](https://github.com/victor-software-house/bok/commit/e0d9328b38023473253835d7254aae2bca35b441)).

  It supports smart `Into` defaults for `String` and `PathBuf`, zero-arg flag toggles, nested `FnOnce` updates, `IntoIterator` setters, and custom `with = |...| ...` closures.
