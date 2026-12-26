---
"bok": patch
---

Add `#[derive(bok::Getters)]` behind the `getters` feature.
Add scoped `#[bok(with(...))]` and `#[bok(getters(...))]` attribute blocks for multi-derive structs.

Getters return `&str`, `&Path`, `&[T]`, `Option<&str>`, and `Copy` primitives by value with no `get_` prefix.
Override with `copy`, `ref`, `deref`, `mut`, `no_mut`, `exact`, and `prefix`.
