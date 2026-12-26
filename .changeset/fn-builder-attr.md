---
"bok": patch
---

Add `#[bok::builder]` for free functions and `impl` methods under `builder`.

It supports sync and `async` functions, elided lifetimes, and generic `impl` blocks.
It also supports `&self`, `&mut self`, `self`, and static methods with `#[bok(...)]` options.
