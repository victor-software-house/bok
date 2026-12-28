# bok design choices

- **2026-12-23 One crate for `bon` and Lombok:**
  `bok` owns typestate builders, `to_builder`, function builders, defaults, and Lombok derives.
  Users add one crate and write one `#[bok(...)]` tag.
- **2026-12-23 Standalone public repo:**
  `bok` lives in [`victor-software-house/bok`][bok-repo] as [`crates/bok`][bok-crate] and [`crates/macros`][macros-crate].
  Pure SDK crates can depend on `bok` without `ctl-core`.
- **2026-12-23 Additive features:**
  Each derive sits behind its own feature using `dep:*` entries so users pay only for what they turn on.
  `--no-default-features` stays `#![no_std]` with no deps.
- **2026-12-23 Five derives:**
  `Builder` builds structs, `to_builder`, and `#[bok::builder]` on functions and `impl` blocks.
  `With` emits flat setters, nested `FnOnce(T) -> T` hooks, and flag toggles.
  `Getters` emits `foo()` and `foo_mut()` readers with no `get_` prefix.
  `EnumStr` emits `const fn as_str`, `const fn parse_str`, `Display`, and `FromStr`.
  `Defaults` loads compile-time defaults from TOML and YAML files.
- **2026-12-27 Pure-Rust `quote!` codegen (`codegen/`, `publish = false`):**
  Every keyword, config key, type list, name, case rule, format alias, and unit lives in [`grammar.toml`][grammar-toml], [`config.toml`][config-toml], and [`defaults.toml`][defaults-toml].
  [`bok-codegen`][codegen-toml] emits Rust with `quote!` and formats via `prettyplease`, checked by `mise run codegen:check`.
- **2026-12-27 Typed grammar with full `match`:**
  Generated atoms own their keyword rules once and dispatch via `match kw` with `AttrSlot<T>` slots.
  Derives read the AST with full `match`, and inactive scopes parse through real grammar checks.
- **2026-12-27 Scoped affixes and clear builder prefixes:**
  Struct and field affixes (`prefix`, `suffix`, `setter_prefix`, `getter_prefix`, and `no_*` forms) must sit inside their derive scope.
  `Builder` and `#[bok::builder]` always require `setter_prefix` or `getter_prefix`, and empty affix strings fail at compile time.
- **2026-12-27 Clean options with no `bon` shims:**
  `bok` stays clean on `0.0.x` patch releases with no old aliases.
  `#[bok(const)]` and `#[bok(no_const)]` unify `const` across derives, and `bool` fields emit flags only unless `#[bok(bool_param)]` is set.
- **2026-12-27 Split input, output, and list options:**
  `into` and `exact` control setter inputs only, while `copy`, `ref`, and `deref` control getter outputs only.
  Custom mapping uses `try_into`, `from_str`, `clone`, and `map`, while lists and maps use `iter` and `each`.
- **2026-12-27 Crate defaults via `[package.metadata.bok]`:**
  `bok-macros` reads `[package.metadata.bok]` and optional `config = "bok.toml"` at compile time via `toml_edit` with no runtime bytes.
  Each setting has a local override and shares [`view.rs`][view-rs] with `copy_types`.
- **2026-12-26 Safe typestate builders with GATs:**
  `bok::state::FieldSlot` stores `()` for `Unset` and `T` directly for `Set<M>` and `PreSet<M>`, while `IsSlot`, `IsSet`, and `IsUnset` stay empty markers.
  Generated `build()` and `to_builder()` need no `Option::unwrap`, no `panic!`, and no `unsafe`.
- **2026-12-27 Clear runtime and compile errors:**
  Runtime `ParseEnumError` stores structured fields, error codes, safe previews, close-match hints, and `ParseEnumFormatter` (`Copy`, `#![no_std]`).
  Compile errors flow through `thiserror::Error` [`MacroError`][error-rs] (`default-features = false`, `syn 3`) for clean spans, hints, and `help:` lines.
- **2026-12-27 Split input fixtures and UI tests:**
  `crates/bok/tests/fixtures/` stores input files only (`defaults.toml`, `defaults.yaml`, `inline_defaults.toml`).
  `trybuild` UI tests live in `crates/bok/tests/ui/`, and macro expansion snapshots live in `crates/macros/src/**/snapshots/`.
- **2026-12-27 Companion `#[derive(bok::Partial)]` overlays:**
  The `partial` feature emits a companion `Partial<Name>` struct with `is_empty`, `apply_to`, and `merge`.
  It keeps `Option<T>` flat by default, supports `wrap_option` and `nested`, and reads `[package.metadata.bok.partial]` from the shared TOML schemas.
- **2026-12-28 `EnumStr` serde, `Copy` default, `aliases(...)`, and workspace config:**
  `EnumStr` defaults `as_str` to `Copy`, keeps `no_copy` as an opt-out, and accepts `aliases("a", "b")`.
  `#[bok(serde)]`, `serialize`, `deserialize`, and `serde_crate` emit `Serialize` and zero-alloc `Deserialize` with no runtime deps on `bok`.
  Config cascades `[workspace.metadata.bok]` (respecting `members` and `exclude`) before `[package.metadata.bok]`.

[bok-repo]: https://github.com/victor-software-house/bok
[bok-crate]: ../../crates/bok/Cargo.toml
[macros-crate]: ../../crates/macros/Cargo.toml
[codegen-toml]: ../../codegen/Cargo.toml
[grammar-toml]: ../../codegen/schema/grammar.toml
[config-toml]: ../../codegen/schema/config.toml
[defaults-toml]: ../../codegen/schema/defaults.toml
[view-rs]: ../../crates/macros/src/syntax/classify/view.rs
[error-rs]: ../../crates/macros/src/syntax/error.rs
