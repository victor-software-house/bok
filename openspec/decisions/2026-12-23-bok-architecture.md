# bok architecture decisions

- **2026-12-23 Unified replacement for `bon` and Lombok:**
  `bok` owns typestate builders, `to_builder`, function builders, defaults, and Lombok derives.
  Users depend on one crate and one `#[bok(...)]` attribute.
- **2026-12-23 Standalone public workspace:**
  `bok` lives in `victor-software-house/bok` as `crates/bok` and `crates/macros`.
  Pure SDK crates can use `bok` without depending on `ctl-core`.
- **2026-12-23 Modular additive features:**
  Each derive lives behind its own additive feature so users pay only for what they use.
  `--no-default-features` stays `#![no_std]` with no dependencies.
- **2026-12-23 Derive scope:**
  `Builder` covers typestate builders, `to_builder`, and `#[bok::builder]` on functions and methods.
  `With` covers flat updates, nested `FnOnce(T) -> T` hooks, and flag toggles.
  `Getters` covers `foo()` and `foo_mut()` readers with no `get_` prefix.
  `EnumStr` covers `const fn as_str`, `Display`, and `FromStr` for unit enums.
  `Defaults` covers compile-time defaults from TOML and YAML files.
- **2026-12-23 Smart overridable defaults:**
  Hardcode no lists in Rust code.
  Provide strong defaults with opt-in `#[bok(...)]` overrides.
  Builders derive `Debug`, emit `#[must_use]`, and write docs by default.
  `String` and `PathBuf` take `impl Into<T>` unless marked `#[bok(exact)]`.
  `bool` fields emit flag toggles unless marked `#[bok(bool_param)]`.
- **2026-12-26 Declarative defaults with no parser at run time:**
  `bok` is not a TOML or YAML parser.
  Compile-time parsing lives behind `defaults-toml` (`toml_edit`) and `defaults-yaml` (`saphyr`).
  `bok-macros` stores its built-in type lists in `crates/macros/src/assets/defaults.toml`, loaded from `src/assets.rs`.
  `#[derive(Defaults)]` emits pure Rust `Default` or `const` values with no parser at run time.
- **2026-12-26 Structured errors and i18n formatting:**
  Runtime errors store structured fields, reason codes, and a short inline input preview with no heap use (`Copy`, `#![no_std]`).
  Display escapes control, bidi, and format chars via `char::escape_debug()`, suggests close typos, and supports custom locales via `ParseEnumFormatter`.
  Compile-time `#[bok(...)]` errors also suggest the closest option on typos.
- **2026-12-26 Quality and doc gates:**
  Keep `docs/api.md` current with runnable examples and option tables on each slice.
  Test each derive with `rstest` cases and reviewed `insta` snapshots (`INSTA_UPDATE=no`).
- **2026-12-23 Incremental rollout:**
  Bootstrap and reserve `bok` and `bok-macros` on crates.io at `0.0.0` first.
  Ship each slice in order: `With`, `EnumStr`, `Defaults`, `Getters`, `Builder` + `to_builder`, and `#[bok::builder]`.
