---
"bok": patch
---

Add `#[derive(bok::With)]` and shared `#[bok(...)]` options for fluent struct updates.

It supports smart `Into` defaults for `String` and `PathBuf`, zero-arg flag toggles, nested `FnOnce` updates, `IntoIterator` setters, and custom `with = |...| ...` closures.
