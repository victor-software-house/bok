---
"bok": patch
---

Add `#[derive(bok::EnumStr)]` and zero-alloc `ParseEnumError` behind the `enum-str` feature.

It emits `VARIANTS`, `NAMES`, `const fn as_str`, `AsRef<str>`, `Display`, and `FromStr` with `rename_all`, `alias`, `case_insensitive`, and compile-time duplicate checks.
