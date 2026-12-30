# partial-derive Specification

## Purpose

Defines `#[derive(bok::Partial)]` companion overlay struct generation, field-level merge and apply semantics, and emptiness checks.

## Requirements

### Requirement: Companion partial struct generation

`#[derive(bok::Partial)]` MUST generate a companion struct (`Partial<Name>` by
default) whose non-skipped fields are wrapped in `Option`.
It MUST preserve generics, lifetimes, const generics, field docs, `#[cfg]`, and
`#[deprecated]` attributes.

#### Scenario: Basic struct projection

- **WHEN** a named-field struct derives `bok::Partial`
- **THEN** `Partial<Name>` is emitted with `Option<T>` for each plain field and
  skips fields marked `#[bok(skip)]` or `#[bok(partial(skip))]`

### Requirement: Option flattening and wrap opt-in

Existing `Option<T>` fields MUST flatten to `Option<T>` by default.
Setting `wrap_option` MUST wrap them as `Option<Option<T>>`, and per-field
`flatten_option` MUST restore flat `Option<T>`.

#### Scenario: Wrapped option distinguishes unset and clear

- **WHEN** a struct enables `#[bok(partial(wrap_option))]` on an `Option<String>` field
- **THEN** `None` leaves the target unchanged, `Some(None)` clears it to `None`,
  and `Some(Some(val))` replaces it with `Some(val)`

### Requirement: Overlay application and recursive merge

The companion struct MUST emit `is_empty`, `apply_to`, `merge`, and `merged`.
The target struct MUST emit `apply_partial` and `with_partial`.
Fields marked `#[bok(partial(nested))]` or `#[bok(partial(nested = Type))]`
MUST recurse through `is_empty`, `merge`, and `apply_to`.

#### Scenario: Nested overlays merge without clobbering siblings

- **WHEN** two `Partial<Name>` overlays each set distinct fields on a `nested` child
- **THEN** `merged` combines both child fields and `apply_to` updates only those fields

### Requirement: Crate config and customization

`[package.metadata.bok.partial]` MUST support `prefix`, `no_prefix`, `suffix`,
`no_suffix`, `default`, `wrap_option`, and `derives`.
Struct `#[bok(partial(...))]` MUST allow `name`, `prefix`, `suffix`, `vis`,
`default`, `no_default`, `derive(...)`, `no_derive`, and `attr(...)`.

#### Scenario: Conflicting naming options fail at compile time

- **WHEN** a struct sets both `name` and `prefix`, or `no_prefix` with no `suffix`
- **THEN** macro expansion fails with a clear compile-time error
