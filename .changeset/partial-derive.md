---
"bok": patch
---

Add `#[derive(bok::Partial)]` under the default `partial` feature.
It builds a `Partial<Name>` struct with `apply_to`, `merge`, `merged`, `is_empty`, `apply_partial`, and `with_partial`.
It keeps `Option<T>` flat by default, lets callers opt in to `wrap_option` and `nested` overlays, and reads crate defaults from `[package.metadata.bok.partial]`.
