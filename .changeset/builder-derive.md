---
"bok": patch
---

Add `#[derive(bok::Builder)]` and `.to_builder()` behind the `builder` feature.
Move all macro lists, naming defaults, formats, and units into `crates/macros/src/assets/defaults.toml`.

`Builder` uses safe slot storage in `bok::state` (`Unset`, `PreSet`, `Set`) with no `Option::unwrap` or `unsafe`.
It emits `Debug`, `#[must_use]`, and shared `#[bok(...)]` setters, and fixes `&mut T` getters, `f32` underflow checks, and runtime `Defaults` constructors.
