# enum-str-ergonomics Specification

## Purpose

Defines single-source serde emission, default `Copy` handling, variant aliases, and workspace-level `[workspace.metadata.bok]` configuration inheritance for `EnumStr` and other `bok` derives.

## Requirements

### Requirement: Single-source serde emission on `EnumStr`

`#[derive(bok::EnumStr)]` MUST support `serde`, `no_serde`, `serialize`,
`no_serialize`, `deserialize`, `no_deserialize`, and `serde_crate = <Path>` on
enums and in `[enum_str]` config.
Generated `Deserialize` MUST delegate to `parse_str` without heap allocation.

#### Scenario: Trim and case-insensitive serde round-trip

- **WHEN** an enum derives `bok::EnumStr` with `#[bok(trim, case_insensitive, serde)]`
  and variant `#[bok(rename = "utf-8", alias = "utf8")] Utf8`
- **THEN** `Serialize` writes `"utf-8"` and `Deserialize` accepts `"utf-8"`,
  `"UTF8"`, and `" utf-8 "` using `parse_str`

### Requirement: Deterministic errors for conflicting serde flags

Combining `serde` or `no_serde` with `serialize`, `no_serialize`,
`deserialize`, or `no_deserialize` on the same enum or in the same `[enum_str]`
table MUST fail at compile time with an explicit conflict error.

#### Scenario: Conflicting serde options rejected

- **WHEN** an enum sets `#[bok(serde, no_deserialize)]`
- **THEN** macro expansion fails with a compile error directing the user to
  `#[bok(serialize)]`

### Requirement: `Copy` receiver default on `EnumStr`

`#[derive(bok::EnumStr)]` MUST default `as_str` to `const fn as_str(self)`
without requiring `#[bok(copy)]`.
Enums that do not implement `Copy` MUST be able to opt out via
`#[bok(no_copy)]` or `copy = false` in config.

#### Scenario: Default `Copy` receiver and `no_copy` opt-out

- **WHEN** a `Copy` enum derives `bok::EnumStr` with no receiver flag
- **THEN** `as_str` takes `self` by value, while an enum with `#[bok(no_copy)]`
  emits `as_str(&self)`

### Requirement: Multi-alias list on `EnumStr` variants

`#[derive(bok::EnumStr)]` variants MUST accept `#[bok(aliases("a", "b"))]`
with one or more non-empty string literals.
Empty lists, empty strings, and duplicate tokens MUST fail at compile time.

#### Scenario: Multi-alias parsing and duplicate detection

- **WHEN** a variant declares `#[bok(aliases("yes", "true", "1"))]`
- **THEN** `parse_str`, `FromStr`, `Deserialize`, and `ALL_NAMES` include all
  listed aliases, and a duplicate alias fails on its literal span

### Requirement: Workspace-level bok configuration cascade

`bok-macros` MUST load `[workspace.metadata.bok]` and its optional `config`
file for crates that belong to an enclosing Cargo workspace, layered below
crate-level `[package.metadata.bok]`.
Excluded directories MUST NOT inherit the outer workspace config.

#### Scenario: Workspace defaults cascade into member crates

- **WHEN** a workspace root sets `[workspace.metadata.bok.enum_str]` with
  `rename_all = "snake_case"` and a member crate overrides `trim = true`
- **THEN** member enums inherit `snake_case` and `trim`, while excluded crates
  keep built-in defaults
