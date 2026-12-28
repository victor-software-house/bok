---
"bok": patch
---

Add serde support, `Copy` defaults, multi-aliases, and workspace config to `bok`.

- Emit `serde::Serialize` and zero-copy `serde::Deserialize` from `#[derive(bok::EnumStr)]` with `serde`, `serialize`, `deserialize`, `no_*`, and `serde_crate`.
  No new deps are added to `bok`.
- Default `EnumStr::as_str` to `self` by value (`Copy`).
  Use `#[bok(no_copy)]` or `copy = false` for non-`Copy` enums.
- Add `#[bok(aliases("a", "b"))]` on `EnumStr` variants.
- Cascade `[workspace.metadata.bok]` and workspace `bok.toml` before crate `[package.metadata.bok]`.
  Excluded folders do not inherit outer workspace settings.
