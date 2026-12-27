# Design: Unify Attribute Grammar, Errors, and Crate Config

## Context

[`bok-macros`][macros-lib] used four separate `#[bok(...)]` parsers backed by flat string slices.
That setup let option names drift across derives.
It also left twin view checks, twin keyword lists beside `match` blocks, and ~80 ad-hoc `syn::Error::new` strings.

## Decisions

### 1. Askama codegen tool (`codegen/`, `publish = false`)

Each keyword, atom, scope, config key, type list, default name, case rule, format alias, and time unit lives once under [`codegen/schema/`][grammar-toml].

- [`bok-codegen`][codegen-toml] (`publish = false`) reads [`grammar.toml`][grammar-toml], [`config.toml`][config-toml], and [`defaults.toml`][defaults-toml].
  It renders Askama templates under [`codegen/templates/`][atoms-tpl] with shared macros in [`_macros.rs.j2`][macros-tpl], formats the code with nightly `rustfmt`, and writes checked-in Rust under `crates/macros/src/syntax/{attr,config,defaults}/generated*`.
- There is no `build.rs` `OUT_DIR` `include!`, no shipped codegen crate, and no runtime bytes.
- `mise run codegen:check` runs in `verify` and fails if generated code drifts from the schemas.
- Generated files build cleanly under every single feature and `--all-features` with zero warnings, zero `#[allow]`, and zero `#[expect]`.

### 2. Typed attribute grammar

Generated modules ([`atoms.rs`][atoms-rs], [`struct_grammar.rs`][struct-grammar], [`field_grammar.rs`][field-grammar], [`enum_grammar.rs`][enum-grammar], [`sub_grammars.rs`][sub-grammars]) build per-derive AST enums from shared atoms:

- **Shared atoms**: `AttrSlot<T>` stores once-set spanned slots, while `CommonAtom`, `ConstAtom`, `DefaultImplAtom`, `InputConvAtom`, `BoolAtom`, `GetterViewAtom`, `MutAtom`, `AffixAtom`, `SuffixAtom`, and `BuilderAffixAtom` each own `try_parse` and `skip_*` once.
- **Full `match` dispatch**: Every grammar splits into short `match kw` helpers under 80 lines, and every derive reads its AST with full `match` (`wildcard_enum_match_arm = "deny"`).
- **Real checks on inactive scopes**: Inactive derive scopes still parse through real grammar checks instead of flat allowlists.

### 3. Scoped affixes and clear builder prefixes

`rustc` strips `#[derive(...)]` before each derive runs, so bare struct prefixes clash when derives stack.

- Struct and field `prefix`, `no_prefix`, `suffix`, `no_suffix`, `setter_prefix`, `no_setter_prefix`, `getter_prefix`, and `no_getter_prefix` must live inside `with(...)`, `getters(...)`, or `builder(...)`.
- `Builder` and `#[bok::builder]` always reject bare `prefix` and `no_prefix`.
  They require `setter_prefix`, `no_setter_prefix`, `getter_prefix`, or `no_getter_prefix`.
- Empty affix strings (`""`) fail at compile time with a clear `help:` line.

### 4. Clean input, output, list, and `const` options

- `#[bok(const)]` and `#[bok(no_const)]` control `const` output across `Builder`, `#[bok::builder]`, `With`, and `Defaults`.
- `bool` fields emit `<flag>()` and `without_<flag>()` only; `#[bok(bool_param)]` adds `<flag>(bool)`.
- `into` and `exact` control setter inputs only; `copy`, `ref`, and `deref` control getter outputs only.
- Custom field mapping uses `#[bok(try_into)]`, `#[bok(from_str)]`, `#[bok(clone)]`, and closure-only `#[bok(map = |...| ...)]`.
- `#[bok(iter)]` and `#[bok(each = "...")]` work with smart `Into`, `#[bok(into)]`, `#[bok(exact)]`, and `#[bok(on(...))]` on known lists, sets, and maps.
- `#[bok(on(TypePattern, ...))]` adds `default`, `try_into`, `from_str`, and `clone`, and rejects duplicate or clashing flags in one rule.

### 5. Structured compile errors (`thiserror` `MacroError`)

All macro parse, check, and config errors flow through [`MacroError`][error-rs].
It derives `thiserror::Error` (`default-features = false`, `syn 3`, zero runtime bytes) and turns into `syn::Error`.
Messages stay short and lowercase, add close-match hints via [`suggest.rs`][suggest-rs], and format `help:` lines through `HelpLine`.

### 6. Crate-wide `[package.metadata.bok]` config

[`config.rs`][config-rs] reads `[package.metadata.bok]` from `CARGO_MANIFEST_DIR/Cargo.toml` at compile time via `toml_edit` (`default-features = false, features = ["parse"]`), adding no runtime bytes.

- Optional `config = "bok.toml"` tracks file edits via one shared `include_bytes!` hook.
- A cache keyed by manifest path, file size, and mtime keeps long-lived `rust-analyzer` servers fresh.
- Generated readers over [`TableReader`][reader-rs] reject unknown keys with close-match hints, and each crate toggle has a local override.
- Order from widest to tightest: [`defaults.toml`][defaults-toml] → `bok.toml` → `[package.metadata.bok]` → item `#[bok(...)]` → `#[bok(on(...))]` → field or variant `#[bok(...)]`.

### 7. Shared getter views and clean test folders

- [`view.rs`][view-rs] shares getter view rules (`ValueAccess::SelfField` and `ValueAccess::Borrowed`) across `#[derive(Getters)]` and `Builder` `#[bok(getter)]`.
  It avoids `*(&self.field)` (`clippy::deref_addrof`) and honors crate `copy_types`.
- `crates/bok/tests/fixtures/` stores input files only; `trybuild` `.rs` and `.stderr` UI tests live in `crates/bok/tests/ui/`.

[macros-lib]: ../../../crates/macros/src/lib.rs
[codegen-toml]: ../../../codegen/Cargo.toml
[grammar-toml]: ../../../codegen/schema/grammar.toml
[config-toml]: ../../../codegen/schema/config.toml
[defaults-toml]: ../../../codegen/schema/defaults.toml
[atoms-tpl]: ../../../codegen/templates/atoms.rs.j2
[macros-tpl]: ../../../codegen/templates/_macros.rs.j2
[atoms-rs]: ../../../crates/macros/src/syntax/attr/generated/atoms.rs
[struct-grammar]: ../../../crates/macros/src/syntax/attr/generated/struct_grammar.rs
[field-grammar]: ../../../crates/macros/src/syntax/attr/generated/field_grammar.rs
[enum-grammar]: ../../../crates/macros/src/syntax/attr/generated/enum_grammar.rs
[sub-grammars]: ../../../crates/macros/src/syntax/attr/generated/sub_grammars.rs
[error-rs]: ../../../crates/macros/src/syntax/error.rs
[suggest-rs]: ../../../crates/macros/src/syntax/error/suggest.rs
[config-rs]: ../../../crates/macros/src/syntax/config.rs
[reader-rs]: ../../../crates/macros/src/syntax/config/reader.rs
[view-rs]: ../../../crates/macros/src/syntax/classify/view.rs
