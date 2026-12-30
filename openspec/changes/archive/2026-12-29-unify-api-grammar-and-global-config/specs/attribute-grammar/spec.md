# Attribute Grammar Specification

## Purpose

Defines the typed `#[bok(...)]` attribute grammar, scoped affix rules, unified conversion and collection options, structured compile-time diagnostics, and crate-level `[package.metadata.bok]` defaults.

## ADDED Requirements

### Requirement: Typed composed attribute grammar

`bok-macros` SHALL parse `#[bok(...)]` attributes into composed typed AST enums whose semantic families own their keywords and validation, rather than flat allowlists.

#### Scenario: Inactive derive scope validates through its real grammar

- **WHEN** a struct derives `Builder` with `#[bok(getters(setter_prefix = "set_"))]`
- **THEN** macro expansion fails with a `Getters` grammar error even though `Getters` is not derived.

### Requirement: Derive-scoped affixes and explicit builder prefixes

On structs and struct fields, `prefix`, `no_prefix`, `suffix`, `no_suffix`, `setter_prefix`, `no_setter_prefix`, `getter_prefix`, and `no_getter_prefix` SHALL be scoped to their owning derive.
On `Builder` and `#[bok::builder]`, bare `prefix` and `no_prefix` MUST be rejected in favor of explicit `setter_prefix` or `getter_prefix`.
Empty affix strings (`""`) MUST fail at compile time.

#### Scenario: Unscoped struct prefix fails with scoping guidance

- **WHEN** a struct carries top-level `#[bok(prefix = "set_")]`
- **THEN** compilation fails with a `MacroError` directing the caller to `with(prefix = ...)`, `getters(prefix = ...)`, or `builder(setter_prefix = ...)`.

#### Scenario: Builder allows independent setter and getter prefixes

- **WHEN** a struct carries `#[bok(builder(setter_prefix = "set_", getter, no_getter_prefix))]`
- **THEN** the generated builder exposes `set_<field>(...)` setters and bare `<field>(&self)` readers.

### Requirement: Unified const, bool, and default toggles

`#[bok(const)]` and `#[bok(no_const)]` SHALL control `const` emission uniformly across `Builder`, `#[bok::builder]`, `With`, and `Defaults`.
`bool` fields SHALL emit zero-argument flag toggles (`<flag>()` and `without_<flag>()`) only, unless `#[bok(bool_param)]` is active.
Struct-level `#[bok(default)]` and `#[bok(no_default)]` SHALL toggle `impl Default` emission symmetrically across `Builder` and `Defaults`.

#### Scenario: Bool field emits zero bool-parameter methods by default

- **WHEN** a struct with `dry_run: bool` derives `Builder` or `With` without `bool_param`
- **THEN** expansion emits flag toggles only and does not emit `set_dry_run(bool)`.

### Requirement: Orthogonal input conversions and getter views

`into` and `exact` SHALL control setter inputs only, while `copy`, `ref`, and `deref` SHALL control what getters return.
Custom conversions SHALL use `#[bok(try_into)]`, `#[bok(from_str)]`, `#[bok(clone)]`, and closure-only `#[bok(map = |...| ...)]`.

#### Scenario: Exact setter keeps smart borrowed getter on combined derives

- **WHEN** a struct derives `Builder` and `Getters` with `#[bok(exact)] host: String`
- **THEN** the builder setter takes `String` and the getter still returns `&str`.

### Requirement: Composable iter and unified each accumulators

`#[bok(iter)]` and `#[bok(each = "method")]` SHALL support known sequences and maps while honoring smart `Into`, `#[bok(into)]`, `#[bok(exact)]`, and `#[bok(on(...))]`.
`#[bok(on(TypePattern, ...))]` SHALL support `default`, `try_into`, `from_str`, and `clone` and MUST reject duplicate or conflicting options within one rule.

#### Scenario: Each adapts automatically to sequence and map fields

- **WHEN** a struct has `#[bok(each = "tag")] tags: Vec<String>` and `#[bok(each = "header")] headers: BTreeMap<String, String>`
- **THEN** expansion emits `tag(impl Into<String>)` and `header(impl Into<String>, impl Into<String>)`.

### Requirement: Crate-level global defaults via manifest metadata

`bok-macros` SHALL load crate defaults from `[package.metadata.bok]` in `CARGO_MANIFEST_DIR/Cargo.toml` and an optional `config = "<path>"` TOML file tracked via `include_bytes!`.
Unknown keys or invalid values MUST fail at compile time with suggestions, and crate-configured `copy_types` SHALL apply to both `Getters` and `Builder` getters.

#### Scenario: Crate metadata overrides defaults and yields to local attributes

- **WHEN** `[package.metadata.bok]` sets `copy_types = ["TenantId"]` and `[package.metadata.bok.with]` sets `no_prefix = true`
- **THEN** `Getters` returns `TenantId` by value, `With` emits bare setters by default, and local `#[bok(ref)]` or `#[bok(with(prefix = "set_"))]` overrides them.

### Requirement: Structured compile-time diagnostics and clean UI test layout

Compile-time errors in `bok-macros` SHALL route through `MacroError` for uniform lowercase diagnostics with typo suggestions and `help:` text.
`trybuild` compile-fail UI suites SHALL live under `crates/bok/tests/ui/`, keeping `crates/bok/tests/fixtures/` strictly for declarative input fixtures.

#### Scenario: Unknown option reports uniform suggestion

- **WHEN** a user writes a misspelled option in `#[bok(...)]`
- **THEN** `MacroError` reports the span, invalid option, and closest valid keyword in that grammar scope.
