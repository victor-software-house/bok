---
"bok": patch
---

Add `#[bok(copy)]` on `#[derive(EnumStr)]` for by-value `as_str(self)`.
Make generated `*_mut` getters `const fn`.
