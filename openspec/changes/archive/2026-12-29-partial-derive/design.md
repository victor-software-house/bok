# Design: `#[derive(bok::Partial)]`

## Schema and Codegen

All `partial` grammar clauses live in [`grammar.toml`][grammar-toml] under
`PartialStructAttr` and `PartialFieldAttr`, wired into `StructAttr` and
`FieldAttr` as the `partial(...)` scope.
Crate-level settings (`prefix`, `no_prefix`, `suffix`, `no_suffix`, `default`,
`wrap_option`, and `derives`) live in [`config.toml`][config-toml], and the
default `Partial` prefix lives in [`defaults.toml`][defaults-toml].
[`bok-codegen`][codegen-toml] renders the parsers and config loaders from those
files so no keyword list is hand-written.

## Field Projection Rules

- Plain field `T` becomes `Option<T>`.
- Optional field `Option<T>` flattens to `Option<T>` by default so most patches
  stay ergonomic.
- Opting into `wrap_option` wraps `Option<T>` as `Option<Option<T>>` so callers
  can tell unset (`None`), clear (`Some(None)`), and replace (`Some(Some(v))`)
  apart.
  Per-field `flatten_option` opts back out.
- `#[bok(partial(nested))]` projects a non-`Option` composite field `Child` as
  `Option<PartialChild>` (or `Option<Custom>` with `nested = Custom`).
  `is_empty`, `merge`, and `apply_to` recurse into nested overlays.
- `#[bok(skip)]` or `#[bok(partial(skip))]` omits a field from the companion
  struct and all overlay methods.

## Naming and Hygiene

Default naming uses `Partial<Name>`, overridable via `name = "..."`, `prefix`,
`no_prefix`, `suffix`, or `no_suffix`.
Combining `no_prefix` with no suffix fails at compile time to stop name clashes.
Every emitted path uses `::core::option::Option` and `::core::default::Default`
so generated code passes `#![no_implicit_prelude]` hygiene and strict Clippy
lints.

[grammar-toml]: ../../../codegen/schema/grammar.toml
[config-toml]: ../../../codegen/schema/config.toml
[defaults-toml]: ../../../codegen/schema/defaults.toml
[codegen-toml]: ../../../codegen/Cargo.toml
