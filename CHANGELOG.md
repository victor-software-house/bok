# Changelog

## bok 0.0.1-rc.1 - 2026-12-24

- Add `#[derive(bok::With)]` and shared `#[bok(...)]` options for fluent struct updates ([`e0d9328`](https://github.com/victor-software-house/bok/commit/e0d9328b38023473253835d7254aae2bca35b441)).

  It supports smart `Into` defaults for `String` and `PathBuf`, zero-arg flag toggles, nested `FnOnce` updates, `IntoIterator` setters, and custom `with = |...| ...` closures.
