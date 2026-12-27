---
"bok": patch
---

Clean up `#[bok(...)]` flags across all derives with no old aliases.
Scope struct and field prefixes, split setter and getter prefixes on `Builder`, and add `try_into`, `from_str`, `clone`, `map`, `iter`, `each`, and `on(..., default)`.
Read crate defaults from `[package.metadata.bok]` or `bok.toml`, route macro errors through `MacroError`, and build macro tables from TOML with Askama.
