---
"bok": patch
---

Add `#[derive(bok::Defaults)]` behind opt-in `defaults-toml`, `defaults-yaml`, and `defaults` features.
Move `bok-macros` type lists into `crates/macros/src/assets/defaults.toml`.

`Defaults` reads TOML or YAML at build time via `toml_edit` or `saphyr`.
It tracks file edits with `include_bytes!`, hints on key typos, and emits pure Rust `Default` or `const` values with no parser at run time.
