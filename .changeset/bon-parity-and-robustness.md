---
"bok": patch
---

- Add full `bon` parity across `Builder`, `#[bok::builder]`, `With`, `Getters`, `EnumStr`, and `Defaults`.
- Support `start_fn`, `required`, `on(...)` type rules, builder getters, `derive(...)`, `const` builders, `into_future`, `impl Trait`, custom `self`, patterns, and trait `impl` blocks.
- Support `set_<flag>(bool)`, `push` and `insert` helpers, `const_fn`, `#[cfg]` forwarding, inline `Defaults`, `EnumStr` `trim`/`parse_str`/`ALL_NAMES`/`err`, `default_impl`, struct `nested`, and `Getters` `suffix`.
- Harden `#![no_implicit_prelude]` and `#![no_std]` hygiene, drop `toml_edit` outside `defaults`, and collect all errors in one pass.
