---
"bok": patch
---

Add full `bon` parity across `Builder`, `#[bok::builder]`, `With`, `Getters`, `EnumStr`, and `Defaults`.
Support `const` builders, `start_fn`, `on(...)` rules, `push`/`insert` accumulators, inline `Defaults`, and `EnumStr` `trim` and `parse_str`.
Harden `#![no_implicit_prelude]` and `#![no_std]` hygiene and add full robustness and UI test coverage.
