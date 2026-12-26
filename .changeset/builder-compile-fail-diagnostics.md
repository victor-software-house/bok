---
"bok": patch
"bok-macros": patch
---

Move builder state bounds to methods so rustc reports `E0277` with field names.
Prefix private builder fields and add `trybuild` compile-fail tests.
