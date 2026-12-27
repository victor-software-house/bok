---
"bok": patch
---

Redesign `bok` around strict per-derive scoping, unified field selection, per-field `with(const)`, and multi-preset `#[derive(bok::Defaults)]`.

- Rename `#[derive(bok::Getters)]` to `#[derive(bok::Getter)]`, feature `getters` to `getter`, attribute scope `getters(...)` to `getter(...)`, and config section `[getter]`.
- Require derive scoping on struct-field `skip`, `rename`, `vis`, `no_getter`, `only`, and `except`, plus struct-level `only`, `except`, `no_getter`, `preset`, and affixes.
- Add mutually exclusive `only(...)`, `except(...)`, and bare `only` + `#[bok(<derive>)]` field selection across `Getter`, `With`, `Partial`, `Builder`, and `Defaults`.
- Add per-field `with(const)` and `with(no_const)` overrides so structs with owned fields can still expose `const fn` setters on `Copy` fields.
- Add `#[bok(defaults(file = "...", preset(section = "...", default), preset(...)))]` multi-preset loading on one struct without twin helper structs.
- Publish JSON Schemas for `bok.toml` (`schemas/bok.schema.json`) and internal codegen inputs via pure-Rust `schemars` + `prettyplease` codegen.
