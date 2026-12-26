# bok architecture decisions

- **2026-12-23 Unified replacement for `bon` and Lombok:**
  `bok` owns typestate builders, `to_builder`, function builders, and Lombok-style derives.
  Consumers depend on one crate and one `#[bok(...)]` attribute.
- **2026-12-23 Standalone public workspace:**
  `bok` lives in `victor-software-house/bok` as two crates: `crates/bok` and `crates/macros`.
  Pure SDK crates and non-CLI repos can use `bok` without depending on `ctl-core`.
- **2026-12-23 Core v0.1 derive suite:**
  v0.1 ships four additive, feature-gated derives.
  `Builder` covers typestate builders, `to_builder`, and `#[bok::builder]` on functions and methods.
  `With` covers flat updates, nested `FnOnce(T) -> T` transforms, and zero-arg flag toggles.
  `Getters` covers `foo()` and `foo_mut()` readers with no `get_` prefix.
  `EnumStr` covers `const fn as_str`, `Display`, and `FromStr` for unit enums.
- **2026-12-23 Smart overridable defaults:**
  Builders derive `Debug`, emit `#[must_use]`, and generate doc comments by default.
  `String` and `PathBuf` fields default to `impl Into<T>`, overridable via `#[bok(exact)]`.
  `bool` fields default to zero-arg flag toggles, overridable via `#[bok(bool_param)]`.
  Collections use explicit `#[bok(iter)]` or `#[bok(iter_into)]`.
  Nested updates use `#[bok(nested)]`.
- **2026-12-23 Incremental rollout:**
  Bootstrap and reserve `bok` and `bok-macros` on crates.io at `0.0.0` first.
  Then ship each derive family in tested slices: `With`, `EnumStr`, `Getters`, `Builder` + `to_builder`, and `#[bok::builder]`.
- **2026-12-26 Structured errors and i18n formatting:**
  Runtime errors store structured data and a short inline input preview with no heap use (`Copy`, `#![no_std]`).
  They escape control characters on display, suggest close typos, and support custom locales via `ParseEnumFormatter`.
  Compile-time `#[bok(...)]` errors also suggest the closest option on typos.
